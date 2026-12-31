//! Tranche measures on `CdsTranchePricer` — par spread, spread
//! DV01, expected loss, correlation delta, single-name defaults — and their helpers.

use super::pool::PoolPayoff;
use super::pricer::{
    CORR_BOUNDARY_WIDTH, CdsTranchePricer, MAX_CORRELATION, MIN_CORRELATION, NUMERICAL_TOLERANCE,
    PAR_SPREAD_TOLERANCE,
};
use crate::CdsDateRegime;
use crate::cds_tranche::{CdsTranche, TrancheCreditEvent};
use crate::per_name::PerName;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::{Error, FxHashMap, Result};
use std::collections::BTreeMap;

#[cfg(test)]
thread_local! {
    static PMF_EVALUATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn take_pmf_evaluations() -> usize {
    PMF_EVALUATIONS.with(|count| count.replace(0))
}

impl CdsTranchePricer {
    /// Apply smooth correlation boundary handling to avoid numerical discontinuities.
    ///
    /// A C¹ soft clamp into `(min_corr, max_corr)`:
    ///
    /// - Interior (`min+w ≤ ρ ≤ max−w`): identity (no adjustment).
    /// - Lower wing (`ρ < min+w`): `min + w·exp((ρ − min)/w − 1)`, which
    ///   equals `min+w` with unit slope at the seam (value- and
    ///   derivative-continuous with the identity) and decays smoothly toward
    ///   the open bound `min` as `ρ → −∞`.
    /// - Upper wing (`ρ > max−w`): mirrored, approaching `max` from below.
    ///
    /// Both seams are exactly continuous in value and first derivative —
    /// correlation-sensitivity finite differences that straddle a seam see no
    /// spurious jump (the previous tanh patches were discontinuous at both
    /// seams by ≈ 0.12·w).
    pub(super) fn smooth_correlation_boundary(&self, correlation: f64) -> f64 {
        // The checked Student-t integral admits the actual parameter, including
        // a shared scale at zero and an exact common default event at one.
        if self.copula_spec.is_student_t() {
            return correlation;
        }
        let min_corr = MIN_CORRELATION;
        let max_corr = MAX_CORRELATION;
        let width = CORR_BOUNDARY_WIDTH;

        if correlation < min_corr + width {
            // Lower wing: u = (ρ − min)/w ≤ 1; g = min + w·e^{u−1}.
            // g(min+w) = min+w, g'(min+w) = 1, g → min as ρ → −∞.
            let u = (correlation - min_corr) / width;
            min_corr + width * (u - 1.0).exp()
        } else if correlation > max_corr - width {
            // Upper wing (mirror): u = (max − ρ)/w ≤ 1; g = max − w·e^{u−1}.
            let u = (max_corr - correlation) / width;
            max_corr - width * (u - 1.0).exp()
        } else {
            // Normal range: the branch conditions already guarantee
            // `min_corr + width ≤ correlation ≤ max_corr - width`, so no
            // adjustment (and no clamp) is needed here.
            correlation
        }
    }

    /// Average a cap or normalized band over the conditional default count.
    pub(super) fn conditional_pool_expectation(
        &self,
        num_constituents: usize,
        payoff: PoolPayoff,
        conditional_default_prob: f64,
        exposure: f64,
    ) -> Result<f64> {
        let individual_notional = 1.0 / num_constituents as f64; // Normalized to 1.0 total

        with_conditional_pmf(num_constituents, conditional_default_prob, |pmf| {
            let mut expected = 0.0;

            // Sum over all possible numbers of defaults
            for (k, &prob_k_defaults) in pmf.iter().enumerate() {
                // Pool quantity (loss or recovered notional) given k defaults
                let pool_amount = k as f64 * individual_notional * exposure;

                expected += prob_k_defaults * payoff.value(pool_amount);
            }

            expected
        })
    }

    /// Loss and recovery capped expectations from one conditional default
    /// distribution.
    pub(super) fn conditional_equity_tranche_pair(
        &self,
        num_constituents: usize,
        loss_cap: f64,
        recovery_cap: f64,
        conditional_default_prob: f64,
        loss_exposure: f64,
        recovery_exposure: f64,
    ) -> Result<(f64, f64)> {
        let individual_notional = 1.0 / num_constituents as f64;
        with_conditional_pmf(num_constituents, conditional_default_prob, |pmf| {
            let mut loss = 0.0;
            let mut recovery = 0.0;
            for (k, &prob_k_defaults) in pmf.iter().enumerate() {
                let defaulted = k as f64 * individual_notional;
                loss += prob_k_defaults * (defaulted * loss_exposure).min(loss_cap);
                recovery += prob_k_defaults * (defaulted * recovery_exposure).min(recovery_cap);
            }
            (loss, recovery)
        })
    }

    pub(in crate::cds_tranche) fn generate_coupon_periods(
        &self,
        tranche: &CdsTranche,
        as_of: Date,
    ) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        // No valuation-date fallback: a bespoke tranche states its start, and
        // a standard one accrues from a CDS roll date (records
        // CORE-CONVENTIONS-008, CALIBRATION-FRAMEWORK-007 O7).
        let start = tranche.contractual_start_date(as_of).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CDS tranche {} needs a start_date under the bespoke date regime",
                tranche.id
            ))
        })?;
        if tranche.date_regime == CdsDateRegime::Standard
            && !finstack_quant_core::dates::is_cds_date(start)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS tranche {}: the standard date regime accrues from a CDS roll date, got {start}",
                tranche.id
            )));
        }
        if start >= tranche.maturity {
            return Ok(Vec::new());
        }
        finstack_quant_cashflows::builder::build_periods(
            finstack_quant_cashflows::builder::BuildPeriodsParams {
                start,
                end: tranche.maturity,
                frequency: tranche.frequency,
                // The standard regime owns its stub: a short final period for
                // an off-grid maturity (record CALIBRATION-FRAMEWORK-007, O7).
                stub: match tranche.date_regime {
                    CdsDateRegime::Standard => finstack_quant_core::dates::StubKind::ShortBack,
                    CdsDateRegime::Bespoke => tranche.stub,
                },
                business_day_convention: tranche.business_day_convention,
                calendar_id: Some(
                    tranche
                        .calendar_id
                        .as_deref()
                        .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID),
                ),
                grid: finstack_quant_core::dates::GridMode::Natural,
                day_count: tranche.day_count,
                payment_lag_days: 0,
                end_is_termination_date: Some(true),
                fixing_calendar_id: None,
                reset_lag_days: None,
                adjust_accrual_dates: false,
            },
        )
    }

    fn coupon_projection(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(
        Vec<super::pricer::ProjectedDiscountedRow>,
        std::sync::Arc<dyn finstack_quant_core::market_data::traits::Discounting>,
    )> {
        tranche.validate()?;
        let curve = market.get_discounting(&tranche.discount_curve_id)?;
        let rows =
            self.project_coupon_rows(tranche, market, as_of, 1.0 / BASIS_POINTS_PER_UNIT, true)?;
        Ok((rows, curve))
    }

    /// Calculate the signed premium present value for one basis point of running coupon.
    ///
    /// Credit losses, amortization and accrual on default are independent of the
    /// coupon. The unit projection includes tiny premium rows so this derivative
    /// also exists at zero coupon; upfront and protection do not contribute.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Valid tranche, including protection side and outstanding note balance.
    /// * `market` - Credit-index and discount curves used to project and discount the premium leg.
    /// * `as_of` - Valuation date defining unsettled flows and relative discount factors.
    pub fn calculate_premium_pv01(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let (rows, curve) = self.coupon_projection(tranche, market, as_of)?;
        let premium: Vec<_> = rows
            .into_iter()
            .filter(|row| row.cashflow.get_kind() == CFKind::Fixed)
            .collect();
        let pv = self.discount_projected_rows(&premium, curve.as_ref(), as_of)?;
        finstack_quant_core::money::Money::new(pv, tranche.notional.currency())
            .map(|amount| amount.amount())
    }

    /// Calculate the running coupon in basis points that sets the signed present value to zero.
    ///
    /// A single unit-premium projection supplies the coupon coefficient and
    /// the constant protection and dated-upfront terms. A negligible premium
    /// coefficient returns zero. Otherwise the solution is restricted to
    /// [0, 100000] bp and checked against the same projected rows, retaining
    /// premium-row suppression and the notional-scaled residual tolerance.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Valid tranche, including protection side, realized losses and any dated upfront.
    /// * `market` - Credit-index and discount curves for the canonical cashflow projection.
    /// * `as_of` - Valuation date used to select unsettled payments and rebase discounting.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid inputs or market data, or when no coupon
    /// within the accepted domain meets the present-value tolerance.
    #[must_use = "par spread result should be used"]
    pub fn calculate_par_spread(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let (mut rows, curve) = self.coupon_projection(tranche, market, as_of)?;
        let premium: Vec<_> = rows
            .iter()
            .filter(|row| row.cashflow.get_kind() == CFKind::Fixed)
            .cloned()
            .collect();
        let premium_per_bp = self.discount_projected_rows(&premium, curve.as_ref(), as_of)?;
        if premium_per_bp.abs() < NUMERICAL_TOLERANCE {
            return Ok(0.0);
        }
        let constants: Vec<_> = rows
            .iter()
            .filter(|row| row.cashflow.get_kind() != CFKind::Fixed)
            .cloned()
            .collect();
        let constant_pv = self.discount_projected_rows(&constants, curve.as_ref(), as_of)?;
        let spread = (-constant_pv / premium_per_bp).clamp(0.0, 100000.0);
        for row in &mut rows {
            if row.cashflow.get_kind() == CFKind::Fixed {
                row.cashflow = finstack_quant_core::cashflow::CashFlowParams {
                    amount: finstack_quant_core::money::Money::new(
                        row.cashflow.get_amount().amount() * spread,
                        row.cashflow.get_amount().currency(),
                    )?,
                    rate: Some(spread / BASIS_POINTS_PER_UNIT),
                    ..finstack_quant_core::cashflow::CashFlowParams::from(&row.cashflow)
                }
                .build()?;
            }
        }
        rows.retain(|row| {
            row.cashflow.get_kind() != CFKind::Fixed
                || row.cashflow.get_amount().amount().abs() > f64::EPSILON
        });
        let npv = self.discount_projected_rows(&rows, curve.as_ref(), as_of)?;
        let tolerance = PAR_SPREAD_TOLERANCE * tranche.notional.amount();
        if npv.abs() < tolerance {
            Ok(spread)
        } else {
            Err(Error::Validation(format!(
                "CDS tranche par spread {spread:.4} bp leaves NPV {npv:.3e} (tolerance {tolerance:.3e}); no par coupon within [0, 100000] bp"
            )))
        }
    }

    /// Calculate expected loss metric (the total expected loss at maturity).
    pub fn calculate_expected_loss(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
    ) -> Result<f64> {
        tranche.validate()?;
        let index_data_arc = self.resolve_index(tranche, market)?;
        let points = self
            .prepare_el_wd_curve(tranche, index_data_arc.as_ref(), &[tranche.maturity])?
            .evaluate(self, index_data_arc.base_correlation_curve())?;
        let prior_loss = tranche.erosion()?.prior_loss;
        Ok((points[0].el_fraction - prior_loss).max(0.0) * tranche.notional.amount())
    }

    /// Calculate correlation delta (Correlation01) using a central difference.
    ///
    /// # Units
    ///
    /// Returns the PV change for a **+1% (0.01 absolute)** parallel shift of
    /// the base-correlation curve, matching the per-1% convention of
    /// `Recovery01`. The curve is bumped by `CORRELATION_BUMP` (0.01 absolute),
    /// the same shift the quanto Correlation01 uses, which is also the
    /// reporting unit. Both shocked curves must stay within the closed unit interval.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Index tranche whose mark is repriced under both correlation shifts.
    /// * `market` - Base snapshot containing its index, hazard, correlation and discount curves.
    /// * `as_of` - Valuation date for both shocked marks.
    ///
    /// # Errors
    ///
    /// Returns an error if either parallel shock leaves the correlation domain, or if repricing fails.
    #[must_use = "Correlation01 result should be used for hedging"]
    pub fn calculate_correlation_delta(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let bump_abs = finstack_quant_valuations_core::metrics::CORRELATION_BUMP;
        if let Some(rho) = self.fixed_correlation {
            let low = rho - bump_abs;
            let high = rho + bump_abs;
            if low < 0.0 || high >= 1.0 {
                return Err(Error::Validation(
                    "Student-t correlation shock exceeds the fixed asset correlation domain [0,1)"
                        .into(),
                ));
            }
            let trial = |value| {
                let mut pricer = self.clone();
                pricer.fixed_correlation = Some(value);
                pricer
                    .price_tranche(tranche, market, as_of)
                    .map(|pv| pv.amount())
            };
            return Ok((trial(high)? - trial(low)?) * bump_abs / (high - low));
        }
        let prepared = self.prepare(tranche, market, as_of)?;
        let original_index_arc = market.get_tranche_index(
            &tranche.credit_index_id,
            tranche.series,
            tranche.index_version,
            tranche.maturity,
        )?;
        let curve = original_index_arc.base_correlation_curve();

        let pv_up = prepared
            .price(&curve.apply_bucket_bump(None, bump_abs)?)?
            .amount();
        let pv_down = prepared
            .price(&curve.apply_bucket_bump(None, -bump_abs)?)?
            .amount();

        // Central difference per unit ρ, rescaled to the per-1% (0.01 absolute
        // correlation) reporting convention shared with Recovery01.
        Ok((pv_up - pv_down) / (2.0 * bump_abs) * bump_abs)
    }

    /// Change in tranche value when one surviving name defaults, averaged over
    /// the surviving names.
    ///
    /// The name defaults at the close of `as_of`. The holder settles the
    /// tranche's share of the loss `weight × (1 - R)`, the part above the
    /// remaining subordination, and keeps the tranche that is left: less
    /// subordination or width below, principal retired from the top by the
    /// recovered `weight × R`, and one name fewer in the pool. That tranche is
    /// repriced on the same market, original-strike correlations and curves of
    /// the other names. A tranche whose subordination absorbs the loss pays
    /// nothing now and still moves in value.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche to stress, with its protection side and realized
    ///   credit events, none dated after `as_of`.
    /// * `market` - Discount curve and credit index. Issuer curves in the index
    ///   default each surviving issuer in turn; otherwise all names are equal
    ///   and one default stands for each.
    /// * `as_of` - Valuation close at which the name defaults.
    ///
    /// # Returns
    ///
    /// Signed change in the holder's value in the notional currency. Zero at or
    /// after maturity and for a tranche with nothing outstanding.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid terms or market data, or when the tranche
    /// cannot be priced before or after a default.
    #[must_use = "JTD result should be used for risk management"]
    pub fn calculate_jump_to_default(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        Ok(self.jumps_to_default(tranche, market, as_of)?.average)
    }

    /// Gross protection payment when one surviving name defaults, averaged
    /// over the surviving names.
    ///
    /// The tranche's share of the loss `weight × (1 - R)`, the part above the
    /// remaining subordination, before any change in the value of the rest.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche to stress, with its protection side and realized
    ///   credit events, none dated after `as_of`.
    /// * `market` - Credit index with the pool size, recoveries and any issuer
    ///   curves and weights.
    /// * `as_of` - Valuation close at which the name defaults.
    ///
    /// # Returns
    ///
    /// Signed payment in the notional currency: received by the protection
    /// buyer, paid by the seller. Zero at or after maturity and for a tranche
    /// with nothing outstanding.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid terms or a pool with no whole surviving name.
    pub fn calculate_default_payout(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        Ok(self.default_payouts(tranche, market, as_of)?.average)
    }

    /// [`Self::calculate_default_payout`] with the value of each issuer.
    pub(in crate::cds_tranche) fn default_payouts(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<PerName> {
        self.stressed_names(tranche, market, as_of, |name| Ok(name.payout))
    }

    /// [`Self::calculate_jump_to_default`] with the value of each issuer.
    pub(in crate::cds_tranche) fn jumps_to_default(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<PerName> {
        let base = self.price_tranche(tranche, market, as_of)?.amount();
        // The pricer treats a recognized event as settled, so its payment is
        // added here and nowhere else.
        self.stressed_names(tranche, market, as_of, |name| {
            let remaining = match &name.remaining {
                Some(remaining) => self.price_tranche(remaining, market, as_of)?.amount(),
                None => {
                    // No name is left: only earned premium and booked cash stay due.
                    let coupon = tranche.coupon_bp / BASIS_POINTS_PER_UNIT;
                    let discount = market.get_discounting(&tranche.discount_curve_id)?;
                    let rows = self.eroded_rows(tranche, as_of, coupon)?;
                    self.discount_projected_rows(&rows, discount.as_ref(), as_of)?
                }
            };
            Ok(name.payout + remaining - base)
        })
    }

    /// Default each surviving name in turn and value the result with `value`.
    fn stressed_names(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        value: impl Fn(&DefaultedName) -> Result<f64>,
    ) -> Result<PerName> {
        tranche.validate()?;
        if tranche.credit_events.iter().any(|e| e.date > as_of) {
            return Err(Error::Validation(
                "tranche event follows the valuation close".into(),
            ));
        }
        let erosion = tranche.erosion()?;
        if as_of >= tranche.maturity || erosion.exhausted() {
            return Ok(PerName::anonymous(0.0));
        }
        let index = self.resolve_index(tranche, market)?;
        let Some(curves) = index.members().filter(|curves| !curves.is_empty()) else {
            let count = index.num_constituents();
            let live = super::pool::live_name_count(count, erosion.pool_factor)?;
            let name = DefaultedName::new(
                tranche,
                as_of,
                None,
                1.0 / f64::from(count),
                index
                    .recovery_rate()
                    .ok_or_else(|| Error::Validation("expected homogeneous pool".into()))?,
                live == 1,
            )?;
            return Ok(PerName::anonymous(value(&name)?));
        };
        let exited = tranche.exited_issuers();
        let live: Vec<_> = curves
            .iter()
            .filter(|(id, _)| !exited.contains(id.as_str()))
            .filter(|(_, m)| m.weight > 0.0)
            .map(|(id, m)| (id, m.curve.id(), m.weight))
            .collect();
        if live.is_empty() {
            return Err(Error::Validation(
                "positive live pool notional requires a surviving issuer".into(),
            ));
        }
        // Issuers alike in curve, weight and recovery have the same value.
        let mut alike = FxHashMap::default();
        let mut by_name = BTreeMap::new();
        for &(id, curve_id, weight) in &live {
            let recovery = index.get_issuer_recovery(id)?;
            let key = (curve_id, weight.to_bits(), recovery.to_bits());
            let result = match alike.get(&key) {
                Some(result) => *result,
                None => {
                    let last = live.len() == 1;
                    let name =
                        DefaultedName::new(tranche, as_of, Some(id), weight, recovery, last)?;
                    let result = value(&name)?;
                    alike.insert(key, result);
                    result
                }
            };
            by_name.insert(id.clone(), result);
        }
        Ok(PerName::identified(by_name))
    }
}

/// A tranche after one more name of its pool has defaulted.
struct DefaultedName {
    /// Signed gross protection payment on the default.
    payout: f64,
    /// The tranche with the default recognized, or `None` when it was the last
    /// name of the pool.
    remaining: Option<CdsTranche>,
}

impl DefaultedName {
    fn new(
        tranche: &CdsTranche,
        as_of: Date,
        issuer: Option<&str>,
        weight: f64,
        recovery: f64,
        last: bool,
    ) -> Result<Self> {
        let erosion = tranche.erosion()?;
        let loss = weight * (1.0 - recovery);
        let recovered = weight * recovery;
        let width_pct = erosion.interval.detachment_pct() - erosion.interval.attachment_pct();
        let hit = loss.mul_add(100.0, -erosion.remaining_attach_pct) / width_pct;
        let payout =
            -tranche.side.sign() * tranche.notional.amount() * hit.clamp(0.0, erosion.outstanding);
        if last {
            return Ok(Self {
                payout,
                remaining: None,
            });
        }
        let mut remaining = tranche.clone();
        let exits = issuer.map(str::to_owned);
        // One event per date: a default may already be recognized today.
        match remaining
            .credit_events
            .last_mut()
            .filter(|event| event.date == as_of)
        {
            Some(event) => {
                event.loss += loss;
                event.recovered += recovered;
                event.exited_issuers.extend(exits);
            }
            None => remaining.credit_events.push(TrancheCreditEvent {
                date: as_of,
                exited_issuers: exits.into_iter().collect(),
                loss,
                recovered,
            }),
        }
        Ok(Self {
            payout,
            remaining: Some(remaining),
        })
    }
}

/// Run `f` on the binomial PMF of defaults among `num_constituents` names with
/// conditional default probability `conditional_default_prob`.
///
/// The whole PMF is evaluated once (O(n)) instead of reconstructing a
/// distribution per `k`, into a per-thread scratch buffer reused across
/// quadrature-node evaluations, so the integrand allocates no
/// `(N + 1)`-element vector on every call. The buffer is thread-local, so
/// parallel tranche pricing remains correct and deterministic.
pub(super) fn with_conditional_pmf<T>(
    num_constituents: usize,
    conditional_default_prob: f64,
    f: impl FnOnce(&[f64]) -> T,
) -> Result<T> {
    #[cfg(test)]
    PMF_EVALUATIONS.with(|count| count.set(count.get() + 1));
    thread_local! {
        static PMF_SCRATCH: std::cell::RefCell<Vec<f64>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    PMF_SCRATCH.with(|cell| {
        let mut pmf = cell.borrow_mut();
        binomial_pmf_all_into(&mut pmf, num_constituents, conditional_default_prob)?;
        Ok(f(&pmf))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::distributions::binomial_pmf_all_into;

    /// Freshly allocated binomial PMF over `0..=n`.
    fn binomial_pmf(n: usize, p: f64) -> finstack_quant_core::Result<Vec<f64>> {
        let mut out = Vec::new();
        binomial_pmf_all_into(&mut out, n, p)?;
        Ok(out)
    }

    /// W-20: `conditional_equity_tranche_loss` evaluates the conditional binomial
    /// PMF for every `k` in `0..=N` via [`binomial_pmf_all_into`]. With `N = 125` a
    /// naive factorial-based binomial would overflow `C(125, 62)` and yield
    /// `inf`/`0`. Confirm the recurrence stays numerically stable:
    /// `C(125, 62) * 0.5^125` is finite and matches `0.07094031336820422`.
    #[test]
    fn binomial_pmf_all_finite_for_large_n() {
        let pmf = binomial_pmf(125, 0.5).expect("valid probability should produce a PMF");
        let p = pmf[62];
        assert!(
            p.is_finite(),
            "binomial_pmf_all(125,0.5)[62] must be finite, got {p}"
        );
        assert!(p > 0.0, "probability must be strictly positive, got {p}");
        // Exact: comb(125,62) * 0.5^125.
        assert!(
            (p - 0.070_940_313_368_204_22).abs() < 1e-12,
            "binomial_pmf_all(125,0.5)[62] = {p}, expected 0.07094031336820422"
        );
    }

    /// W-20: the conditional equity-tranche loss must be a finite, sane number
    /// for a full 125-name index. A binomial overflow inside the `0..=N` sum
    /// would propagate `inf`/`NaN` into the expected loss.
    #[test]
    fn conditional_equity_tranche_loss_finite_for_full_index() {
        let pricer = CdsTranchePricer::new();
        let el = pricer
            .conditional_pool_expectation(
                125,                   // num_constituents
                PoolPayoff::Cap(0.03), // 3% equity tranche
                0.10,                  // conditional default probability
                0.60,                  // exposure = LGD at 40% recovery
            )
            .expect("valid probability should produce an expected loss");
        assert!(
            el.is_finite(),
            "conditional equity tranche loss must be finite, got {el}"
        );
        // Offline exact binomial coefficients for the 125-name pool.
        assert!((el - 0.029_886_530_480_440_64).abs() < 1e-13);
        let pmf = binomial_pmf(125, 0.10).expect("valid PMF");
        assert_eq!(pmf.len(), 126);
        assert!((pmf[0] - 1.906_837_481_167_966_2e-6).abs() < 1e-17);
        assert!((pmf[12] - 0.118_933_820_681_558_15).abs() < 1e-13);
        assert!((pmf[125] - 1e-125).abs() < 1e-136);
    }

    /// Index-sized homogeneous pools keep the exact conditional binomial.
    ///
    /// Routing pools above a size threshold (previously 64 names) to
    /// the large-homogeneous-pool limit `min(p·e, cap)` collapses the
    /// conditional loss variance to zero and mis-priced the Hull-White (2004)
    /// Table 7 benchmark spreads by up to 30% on thin tranches. The finite-n
    /// binomial must stay in force at index pool sizes.
    #[test]
    fn index_sized_homogeneous_pool_uses_finite_binomial() {
        let binomial = CdsTranchePricer::new()
            .conditional_pool_expectation(125, PoolPayoff::Cap(0.08), 0.20, 0.60)
            .expect("binomial");
        // Exact rational binomial sum over default counts 0 through 125.
        assert!((binomial - 0.079_802_458_901_759_06).abs() < 1e-13);
    }

    #[test]
    fn conditional_band_keeps_the_representable_default_tail() -> Result<()> {
        let pricer = CdsTranchePricer::new();
        // 80-digit Decimal sum of capped linear band payments times
        // C(65535,k)/2^65535. Terms below 1e-70 of mode are negligible.
        let thin = PoolPayoff::Band {
            attach_pct: 52.0,
            width_pct: 0.125,
        };
        let tail = pricer.conditional_pool_expectation(65_535, thin, 0.5, 1.0)?;
        assert!((tail - 9.688753494497199e-26).abs() < 1e-37);
        // A two-name 50–100% band pays one only for two defaults.
        // For p=2^-537 its value is precisely one subnormal unit. At
        // 2^-600, even a full unit payout cannot rescue the erased mass.
        let last = PoolPayoff::Band {
            attach_pct: 50.0,
            width_pct: 50.0,
        };
        assert_eq!(
            pricer.conditional_pool_expectation(2, last, 2.2227587494850775e-162, 1.0)?,
            f64::from_bits(1)
        );
        assert_eq!(
            pricer.conditional_pool_expectation(2, last, 2.409919865102884e-181, 1.0)?,
            0.0
        );
        Ok(())
    }

    #[test]
    fn conditional_equity_tranche_rejects_invalid_probabilities() {
        let pricer = CdsTranchePricer::new();
        for probability in [f64::NAN, -0.01, 1.01, f64::INFINITY] {
            let error = pricer
                .conditional_pool_expectation(125, PoolPayoff::Cap(0.03), probability, 0.60)
                .expect_err("invalid conditional probability must fail before integration");
            assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        }
    }
}
