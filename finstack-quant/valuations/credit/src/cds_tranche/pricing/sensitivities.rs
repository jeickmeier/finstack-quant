//! Tranche measures on `CdsTranchePricer` — par spread, spread
//! DV01, expected loss, correlation delta, jump-to-default — and their helpers.

use super::pricer::{
    CORR_BOUNDARY_WIDTH, CdsTranchePricer, MAX_CORRELATION, MIN_CORRELATION, NUMERICAL_TOLERANCE,
    PAR_SPREAD_TOLERANCE,
};
use crate::CdsDateRegime;
use crate::cds_tranche::CdsTranche;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::{context::MarketContext, term_structures::CreditIndexData};
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::{Error, Result};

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

    /// Conditional expected capped pool quantity `E[min(Σᵢ eᵢ·Bᵢ, cap) | Z]`
    /// for a homogeneous pool, where `eᵢ = exposure / n` per name.
    ///
    /// With `exposure = 1 − R` (loss given default) this is the conditional
    /// equity-tranche LOSS `E[min(L, K) | Z]`; with `exposure = R` it is the
    /// conditional capped RECOVERED notional `E[min(G, cap) | Z]` used for
    /// senior-side recovery amortization (see
    /// `calculate_equity_tranche_capped` with `PoolExposure::Recovery`).
    ///
    /// Uses the binomial distribution to sum over all possible numbers of defaults.
    pub(super) fn conditional_equity_tranche_capped(
        &self,
        num_constituents: usize,
        cap_notional: f64,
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

                // Capped at the strike (equity tranche [0, cap_notional])
                let capped = pool_amount.min(cap_notional);

                expected += prob_k_defaults * capped;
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

    /// Get default probability for the index at a given maturity.
    ///
    /// Clamps the result to `[0.0, 1.0]` to guard against floating-point rounding
    /// in the credit-curve interpolation producing a survival probability marginally
    /// outside `[0, 1]`. Downstream copula transforms require a probability.
    pub(super) fn get_default_probability(
        &self,
        index_data: &CreditIndexData,
        maturity_years: f64,
    ) -> Result<f64> {
        let survival_prob = index_data.index_credit_curve().sp(maturity_years)?;
        Ok((1.0 - survival_prob).clamp(0.0, 1.0))
    }

    /// Calculate years from the credit curve base date.
    pub(super) fn years_from_base(&self, index_data: &CreditIndexData, date: Date) -> Result<f64> {
        let day_count = index_data.index_credit_curve().day_count();
        day_count.year_fraction(
            index_data.index_credit_curve().base_date(),
            date,
            finstack_quant_core::dates::DayCountContext::default(),
        )
    }

    /// Calculate prior realized loss on the tranche as a fraction of original tranche notional.
    pub(super) fn calculate_prior_tranche_loss(&self, tranche: &CdsTranche) -> f64 {
        let l = tranche.recognized_loss();
        let attach = tranche.attach_pct / 100.0;
        let detach = tranche.detach_pct / 100.0;
        let width = detach - attach;

        if width <= 1e-9 {
            return 0.0;
        }

        // Fraction of tranche already wiped out
        let loss_in_tranche = (l - attach).clamp(0.0, width);
        loss_in_tranche / width
    }

    /// Realized gross default and recovery fractions, in original pool units.
    pub(super) fn realized_default_state(&self, tranche: &CdsTranche) -> (f64, f64) {
        let recovered: f64 = tranche.credit_events.iter().map(|e| e.recovered).sum();
        (tranche.recognized_loss() + recovered, recovered)
    }

    /// Fraction of the tranche notional already WRITTEN DOWN from the top by
    /// realized recoveries (senior-side amortization).
    ///
    /// Recovered notional `G` erodes the pool from `1.0` downward, so the
    /// tranche `[A, D]` loses `(G − (1−D))⁺ − (G − (1−A))⁺` of notional from
    /// the top. Returned as a fraction of tranche width, clamped so the sum
    /// with `calculate_prior_tranche_loss` never exceeds `1`.
    pub(super) fn calculate_prior_tranche_writedown(&self, tranche: &CdsTranche) -> f64 {
        let attach = tranche.attach_pct / 100.0;
        let detach = tranche.detach_pct / 100.0;
        let width = detach - attach;

        if width <= 1e-9 {
            return 0.0;
        }

        let (_, recovered) = self.realized_default_state(tranche);
        let wd_top = (recovered - (1.0 - detach)).max(0.0) - (recovered - (1.0 - attach)).max(0.0);
        let wd_fraction = (wd_top / width).clamp(0.0, 1.0);

        // Joint cap: realized loss (bottom-up) + writedown (top-down) cannot
        // exceed the whole tranche.
        let loss_fraction = self.calculate_prior_tranche_loss(tranche);
        wd_fraction.min(1.0 - loss_fraction)
    }

    /// Generate payment schedule for the tranche using canonical schedule builder.
    ///
    /// Uses the robust date scheduling utilities with proper business day
    /// conventions and calendar support.
    #[cfg(test)]
    pub(super) fn generate_payment_schedule(
        &self,
        tranche: &CdsTranche,
        as_of: Date,
    ) -> Result<Vec<Date>> {
        let dates = self.generate_full_payment_schedule(tranche, as_of)?;
        Ok(dates.into_iter().filter(|&date| date > as_of).collect())
    }

    /// Generate the complete contractual schedule before valuation-date filtering.
    #[cfg(test)]
    pub(super) fn generate_full_payment_schedule(
        &self,
        tranche: &CdsTranche,
        as_of: Date,
    ) -> Result<Vec<Date>> {
        let periods = self.generate_coupon_periods(tranche, as_of)?;
        Ok(periods
            .first()
            .map(|period| period.accrual_start)
            .into_iter()
            .chain(periods.iter().map(|period| period.payment_date))
            .collect())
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
                calendar_id: tranche
                    .calendar_id
                    .as_deref()
                    .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID),
                end_of_month: false,
                day_count: tranche.day_count,
                payment_lag_days: 0,
                reset_lag_days: None,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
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

    /// Calculate spread DV01 from the signed premium present value for one basis point of running coupon.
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
    pub fn calculate_spread_dv01(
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
        let prior_loss = self.calculate_prior_tranche_loss(tranche);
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

    /// Calculate jump-to-default (immediate loss from specific entity default).
    ///
    /// Each constituent's instantaneous default erodes the tranche by its
    /// weighted loss given default (per-issuer weight and recovery when
    /// issuer curves are present, otherwise the equal index weight and
    /// index recovery). Returns the average tranche-notional impact across
    /// all constituents. This is distinct from correlation sensitivity.
    #[must_use = "JTD result should be used for risk management"]
    pub fn calculate_jump_to_default(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        tranche.validate()?;
        if tranche.credit_events.iter().any(|e| e.date > as_of) {
            return Err(Error::Validation(
                "tranche event follows the valuation close".into(),
            ));
        }
        if tranche.fully_eroded() {
            return Ok(0.0);
        }
        let index_data = market.get_credit_index(&tranche.credit_index_id)?;

        let attach_frac = tranche.attach_pct / 100.0;
        let detach_frac = tranche.detach_pct / 100.0;
        let width = detach_frac - attach_frac;
        let tranche_notional = tranche.notional.amount();

        // Handle zero-width tranche edge case
        if width <= NUMERICAL_TOLERANCE {
            return Ok(0.0);
        }

        let num_constituents = index_data.num_constituents() as usize;
        let base_weight = 1.0 / (num_constituents as f64);
        let base_recovery = index_data.recovery_rate();
        let current_loss = tranche.recognized_loss();
        let recovered: f64 = tranche
            .credit_events
            .iter()
            .map(|event| event.recovered)
            .sum();
        let available = (detach_frac.min(1.0 - recovered) - attach_frac).max(0.0);
        let loss_in_tranche_before = (current_loss - attach_frac).clamp(0.0, available);
        let impact_of = |individual_loss: f64| {
            let loss_in_tranche_after =
                (current_loss + individual_loss - attach_frac).clamp(0.0, available);
            let incremental = (loss_in_tranche_after - loss_in_tranche_before).max(0.0);
            if incremental > 0.0 {
                tranche_notional * (incremental / width)
            } else {
                0.0
            }
        };

        // Collect JTD impacts for all names
        let mut impacts: Vec<f64> = Vec::with_capacity(num_constituents);
        if let Some(curves) = index_data
            .issuer_credit_curves()
            .filter(|curves| !curves.is_empty())
        {
            let mut sorted_ids: Vec<&str> = curves.keys().map(String::as_str).collect();
            sorted_ids.sort();
            let exited = tranche.exited_issuers();
            for id in sorted_ids.into_iter().filter(|id| !exited.contains(id)) {
                let individual_weight = index_data.get_issuer_weight(id)?;
                let recovery = index_data.get_issuer_recovery(id)?;
                impacts.push(impact_of(individual_weight * (1.0 - recovery)));
            }
        } else {
            return Ok(impact_of(base_weight * (1.0 - base_recovery)));
        }

        if impacts.is_empty() {
            return Ok(0.0);
        }
        Ok(impacts.iter().sum::<f64>() / (impacts.len() as f64))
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
fn with_conditional_pmf<T>(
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
            .conditional_equity_tranche_capped(
                125,        // num_constituents
                0.03,       // cap_notional (3% equity tranche)
                0.10,       // conditional default probability
                1.0 - 0.40, // exposure = LGD at 40% recovery
            )
            .expect("valid probability should produce an expected loss");
        assert!(
            el.is_finite(),
            "conditional equity tranche loss must be finite, got {el}"
        );
        // Expected loss of a [0, 3%] tranche is bounded by the detachment.
        assert!(
            (0.0..=0.03 + 1e-12).contains(&el),
            "equity tranche EL {el} must lie in [0, detachment]"
        );

        // The binomial pmf over 0..=N must form a valid probability mass.
        let total: f64 = binomial_pmf(125, 0.10)
            .expect("valid probability should produce a PMF")
            .iter()
            .sum();
        assert!(
            (total - 1.0).abs() < 1e-9,
            "binomial pmf over 0..=125 must sum to 1, got {total}"
        );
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
            .conditional_equity_tranche_capped(125, 0.08, 0.20, 0.60)
            .expect("binomial");
        let lhp = (0.20_f64 * 0.60).min(0.08);
        assert!(
            (binomial - lhp).abs() > 1e-6,
            "125-name pool must use the finite-n binomial, not the LHP limit: \
             binomial={binomial}, lhp={lhp}"
        );
    }

    #[test]
    fn conditional_equity_tranche_rejects_invalid_probabilities() {
        let pricer = CdsTranchePricer::new();
        for probability in [f64::NAN, -0.01, 1.01, f64::INFINITY] {
            let error = pricer
                .conditional_equity_tranche_capped(125, 0.03, probability, 0.60)
                .expect_err("invalid conditional probability must fail before integration");
            assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        }
    }
}
