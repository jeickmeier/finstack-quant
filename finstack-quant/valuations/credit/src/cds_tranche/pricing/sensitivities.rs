//! Tranche measures on `CdsTranchePricer` — par spread, spread
//! DV01, expected loss, correlation delta, single-name defaults — and their helpers.

use super::pool::PoolPayoff;
use super::pricer::{CdsTranchePricer, PAR_SPREAD_TOLERANCE};
use crate::cds_tranche::TrancheQuoteBasis;
use crate::cds_tranche::metrics::risk::DefaultRisk;
use crate::cds_tranche::metrics::risk::Estimate;
use crate::cds_tranche::{CdsTranche, TrancheCreditEvent};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::{Error, FxHashMap, Result};
use std::collections::BTreeMap;

#[cfg(test)]
thread_local! {
    static PMF_EVALUATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn add_pmf_evaluations(visits: usize) {
    PMF_EVALUATIONS.with(|count| count.set(count.get() + visits));
}

#[cfg(test)]
pub(super) fn take_pmf_evaluations() -> usize {
    PMF_EVALUATIONS.with(|count| count.replace(0))
}

/// Buyer-axis residual quote excluding booked upfront, confirmed claims and completed coupons.
#[derive(Debug, Clone, Copy)]
pub struct TrancheQuote {
    /// Protection-leg present value in native currency.
    pub protection: f64,
    /// Unit-coupon dirty annuity in native currency.
    pub dirty_annuity: f64,
    /// Unit-coupon annuity excluding accrued premium at settlement.
    pub clean_annuity: f64,
    /// Running par in basis points on the selected basis.
    pub par_bp: f64,
    /// Propagated protection and annuity allowance in basis points.
    pub par_allowance_bp: f64,
    /// Allowance for unit-coupon PV including the clean subtraction.
    pub annuity_allowance: f64,
    /// Absolute allowance for the buyer-paid upfront cash in trade currency.
    pub upfront_allowance: f64,
    /// Clean present value at the contractual coupon, buyer axis.
    pub clean_mark: f64,
    /// Clean buyer-paid upfront on the specified settlement date.
    pub clean_upfront: f64,
    /// Clean settlement amount as a fraction of original tranche notional.
    pub clean_fraction: f64,
    /// Break-even buyer-paid cash after retaining accrued premium.
    pub actual_upfront: f64,
    /// Actual settlement cash as a fraction of original tranche notional.
    pub actual_fraction: f64,
}

struct ResidualLegs {
    protection_allowance: f64,
    premium_allowance: f64,
    protection: f64,
    dirty_annuity: f64,
    clean_annuity: f64,
    df: f64,
    elapsed: f64,
}

impl ResidualLegs {
    fn selected(&self, tranche: &CdsTranche) -> f64 {
        match tranche.settlement.quote {
            TrancheQuoteBasis::Clean { .. } => self.clean_annuity,
            TrancheQuoteBasis::Dirty => self.dirty_annuity,
        }
    }
}

fn correlation_stencil(
    levels: &[f64],
    trial: impl Fn(f64) -> Result<Estimate>,
) -> Result<Estimate> {
    let bump = finstack_quant_valuations_core::metrics::CORRELATION_BUMP;
    let up = levels.iter().all(|rho| rho + bump <= 1.0);
    let down = levels.iter().all(|rho| rho - bump >= 0.0);
    let (low, high, steps) = match (down, up) {
        (true, true) => (-bump, bump, 2.0),
        (true, false) => (-bump, 0.0, 1.0),
        (false, true) => (0.0, bump, 1.0),
        (false, false) => {
            return Err(Error::Validation(
                "neither full correlation shock stays in [0, 1] for every knot".into(),
            ));
        }
    };
    trial(high)?.difference(trial(low)?, steps)
}

impl CdsTranchePricer {
    /// Average a cap or normalized band over the conditional default count.
    pub(super) fn conditional_pool_expectation(
        &self,
        num_constituents: usize,
        payoff: PoolPayoff,
        conditional_default_prob: f64,
        exposure: f64,
    ) -> Result<f64> {
        let individual_notional = 1.0 / num_constituents as f64;

        with_conditional_pmf(self, num_constituents, conditional_default_prob, |pmf| {
            let mut expected = NeumaierAccumulator::new();
            // Visit every count. A stored zero cannot contribute to these
            // bounded payoffs. Preserve every positive weight, including tails.
            for (k, &weight) in pmf.iter().enumerate() {
                if weight != 0.0 {
                    let pool_amount = k as f64 * individual_notional * exposure;
                    expected.add(weight * payoff.value(pool_amount))?;
                }
            }
            expected.get_total()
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
        with_conditional_pmf(self, num_constituents, conditional_default_prob, |pmf| {
            let mut loss = NeumaierAccumulator::new();
            let mut recovery = NeumaierAccumulator::new();
            for (k, &weight) in pmf.iter().enumerate() {
                if weight != 0.0 {
                    let defaulted = k as f64 * individual_notional;
                    loss.add(weight * (defaulted * loss_exposure).min(loss_cap))?;
                    recovery.add(weight * (defaulted * recovery_exposure).min(recovery_cap))?;
                }
            }
            Ok((loss.get_total()?, recovery.get_total()?))
        })
    }

    /// Signed holder PV change for one extra running coupon basis point
    /// on the selected clean or dirty residual basis.
    ///
    /// # Arguments
    /// * `tranche` - Trade including side, notional, terms and confirmed balances.
    /// * `market` - Snapshot for loss and premium discounting.
    /// * `as_of` - Valuation close, included in accrued premium.
    pub fn calculate_premium_pv01(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        Ok(tranche.side.sign() * self.premium_coefficient(tranche, market, as_of)?.value)
    }

    pub(in crate::cds_tranche) fn premium_coefficient(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Estimate> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return Estimate::bounded(0.0, 0.0, 0.0);
        }
        let settlement = match tranche.settlement.quote {
            TrancheQuoteBasis::Clean { settlement } => settlement,
            TrancheQuoteBasis::Dirty => as_of,
        };
        let legs = self.residual_legs(tranche, market, as_of, settlement)?;
        let annuity = legs.selected(tranche);
        if !annuity.is_finite() || annuity < 0.0 {
            return Err(Error::Validation(
                "tranche risky PV01 requires a nonnegative residual annuity".into(),
            ));
        }
        let bound = (legs.premium_allowance
            + 8.0 * f64::EPSILON * (legs.dirty_annuity.abs() + legs.df * legs.elapsed.abs()))
            / BASIS_POINTS_PER_UNIT;
        Estimate::bounded(annuity / BASIS_POINTS_PER_UNIT, bound, bound)
    }

    /// Running par in basis points on the elected residual basis.
    ///
    /// # Arguments
    /// * `tranche` - Trade whose booked upfront and earned-only obligations are excluded.
    /// * `market` - Snapshot supplying credit and discount sources.
    /// * `as_of` - Valuation close of an unexpired trade.
    pub fn calculate_par_spread(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        Ok(self.par_risk(tranche, market, as_of)?.value)
    }

    pub(in crate::cds_tranche) fn par_risk(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Estimate> {
        let settlement = match tranche.settlement.quote {
            TrancheQuoteBasis::Clean { settlement } => settlement,
            TrancheQuoteBasis::Dirty => as_of,
        };
        let quote = self.residual_quote(tranche, market, as_of, settlement)?;
        Estimate::bounded(
            quote.par_bp,
            quote.par_allowance_bp.min(quote.par_bp),
            quote.par_allowance_bp,
        )
    }

    /// Price the live residual on clean and dirty bases at explicit settlement.
    ///
    /// # Arguments
    /// * `tranche` - Trade supplying the running coupon and elected par basis.
    /// * `market` - Active credit and discount curves.
    /// * `as_of` - Valuation close for marginal PDs and accrued premium.
    /// * `settlement` - Quoted upfront date on or after valuation. A clean election must agree.
    pub fn residual_quote(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        settlement: Date,
    ) -> Result<TrancheQuote> {
        let legs = self.residual_legs(tranche, market, as_of, settlement)?;
        let annuity = legs.selected(tranche);
        let ResidualLegs {
            premium_allowance,
            protection_allowance,
            protection,
            dirty_annuity,
            clean_annuity,
            df,
            elapsed,
        } = legs;
        let roundoff = 8.0 * f64::EPSILON * (dirty_annuity.abs() + df * elapsed.abs());
        let annuity_allowance = roundoff + premium_allowance;
        if !(annuity.is_finite() && annuity > annuity_allowance) {
            return Err(Error::Validation(
                "tranche par requires a positive resolved annuity".into(),
            ));
        }
        let par_bp = protection / (annuity / BASIS_POINTS_PER_UNIT);
        let coupon = tranche.coupon_bp / BASIS_POINTS_PER_UNIT;
        let par_allowance_bp = (protection_allowance * BASIS_POINTS_PER_UNIT
            + par_bp.abs() * annuity_allowance)
            / (annuity - annuity_allowance);
        let upfront_allowance = (protection_allowance + coupon.abs() * annuity_allowance) / df;
        if !par_allowance_bp.is_finite() || !upfront_allowance.is_finite() {
            return Err(Error::Validation(
                "non-finite tranche quote allowance".into(),
            ));
        }
        let clean_mark = (-coupon).mul_add(clean_annuity, protection);
        let clean_upfront = clean_mark / df;
        let actual_upfront = (-coupon).mul_add(dirty_annuity, protection) / df;
        let clean_fraction = clean_upfront / tranche.notional.amount();
        let actual_fraction = actual_upfront / tranche.notional.amount();
        if [
            clean_mark,
            clean_upfront,
            actual_upfront,
            clean_fraction,
            actual_fraction,
            par_bp,
        ]
        .iter()
        .any(|v| !v.is_finite())
            || par_bp < 0.0
            || (par_bp == 0.0 && protection != 0.0)
            || (-par_bp / BASIS_POINTS_PER_UNIT)
                .mul_add(annuity, protection)
                .abs()
                > PAR_SPREAD_TOLERANCE * tranche.notional.amount()
        {
            return Err(Error::Validation(
                "unresolved residual tranche quote".into(),
            ));
        }
        Ok(TrancheQuote {
            par_allowance_bp,
            annuity_allowance,
            upfront_allowance,
            protection,
            dirty_annuity,
            clean_annuity,
            par_bp,
            clean_mark,
            clean_upfront,
            clean_fraction,
            actual_upfront,
            actual_fraction,
        })
    }

    fn residual_legs(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        settlement: Date,
    ) -> Result<ResidualLegs> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return Err(Error::Validation(
                "no live residual tranche for par spread".into(),
            ));
        }
        if settlement < as_of
            || matches!(tranche.settlement.quote, TrancheQuoteBasis::Clean { settlement:date } if date != settlement)
        {
            return Err(Error::Validation(
                "invalid tranche quote settlement date".into(),
            ));
        }
        let report = self.qualified_projection(
            tranche,
            market,
            as_of,
            None,
            super::prepared::ProjectionPurpose::Residual,
        )?;
        let sign = tranche.side.sign();
        let mut protection = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut dirty = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut elapsed = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for (row, contribution) in report.rows.iter().zip(report.contributions) {
            if row.cashflow.get_kind() == CFKind::Fixed {
                dirty.add(sign * contribution)?;
                elapsed.add(row.elapsed)?;
            } else {
                protection.add(-sign * contribution)?;
            }
        }
        let protection = protection.get_total()?;
        let dirty_annuity = dirty.get_total()?;
        let elapsed = elapsed.get_total()?;
        let df = if settlement == as_of {
            1.0
        } else {
            market
                .get_discounting(&tranche.discount_curve_id)?
                .df_between_dates(as_of, settlement)?
        };
        if !(df.is_finite() && df > 0.0) {
            return Err(Error::Validation(
                "invalid tranche quote discount factor".into(),
            ));
        }
        let clean_annuity = (-df).mul_add(elapsed, dirty_annuity);
        Ok(ResidualLegs {
            protection_allowance: report.protection_allowance + report.arithmetic_allowance,
            premium_allowance: report.premium_allowance + report.arithmetic_allowance,
            protection,
            dirty_annuity,
            clean_annuity,
            df,
            elapsed,
        })
    }

    /// Future expected protection loss in native currency, excluding recognized loss.
    ///
    /// # Arguments
    /// * `tranche` - Original tranche terms, dated pool history and currency notional.
    /// * `market` - Snapshot providing the pool, hazard sources and correlation basis.
    /// * `as_of` - Valuation close from which all live marginal default probabilities run.
    ///   An expired or exhausted trade has zero future loss.
    pub fn calculate_expected_loss(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return Ok(0.0);
        }
        let inputs = self.prepare_projection_inputs(tranche, market, as_of)?;
        let points = inputs.el_curve(self, inputs.index.base_correlation_curve())?;
        let terminal = points
            .last()
            .ok_or_else(|| Error::Internal("active tranche has no terminal close".into()))?;
        Ok((terminal.el_fraction - tranche.erosion()?.prior_loss) * tranche.notional.amount())
    }

    /// Signed native PV change per +0.01 parallel correlation move.
    ///
    /// Use the central stencil when both full moves fit. At a boundary use
    /// the center and the one admissible full move. Never clip individual knots.
    ///
    /// # Arguments
    /// * `tranche` - Trade whose signed value is repriced under the selected law.
    /// * `market` - Base snapshot containing the active credit and discount sources.
    /// * `as_of` - Valuation close held fixed throughout the experiment.
    ///
    /// # Errors
    /// Returns an error if neither direction fits the source or any required price fails.
    #[must_use = "Correlation01 result should be used for hedging"]
    pub fn calculate_correlation_delta(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        Ok(self.correlation_risk(tranche, market, as_of)?.value)
    }

    pub(in crate::cds_tranche) fn correlation_risk(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Estimate> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return Estimate::bounded(0.0, 0.0, 0.0);
        }
        let index = self.resolve_index(tranche, market, as_of)?;
        let curve = index.base_correlation_curve();
        let levels = self
            .fixed_correlation
            .as_ref()
            .map_or_else(|| curve.correlations(), std::slice::from_ref);
        correlation_stencil(levels, |shift| {
            if let Some(rho) = self.fixed_correlation {
                // The dated fit was validated on the base snapshot above.
                // A shocked scalar is a trial under that same law, not a
                // published recalibration of the fitted market record.
                let mut trial = tranche.clone();
                trial.copula = crate::cds_tranche::TrancheCopula::Explicit {
                    spec: self.copula_spec.clone(),
                };
                let pricer = Self::with_fixed_correlation(self.copula_spec.clone(), rho + shift)?;
                return Estimate::projection(&pricer.project(&trial, market, as_of)?);
            }
            let trial = (shift != 0.0)
                .then(|| curve.apply_bucket_bump(None, shift))
                .transpose()?;
            Estimate::projection(&self.project_with_correlation(
                tranche,
                market,
                as_of,
                trial.as_ref(),
            )?)
        })
    }

    pub(in crate::cds_tranche) fn correlation_buckets(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Vec<(String, String, Estimate)>> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return Ok(Vec::new());
        }
        if self.fixed_correlation.is_some() {
            return Err(Error::Validation(
                "a fitted scalar correlation has no detachment knots".into(),
            ));
        }
        let index = self.resolve_index(tranche, market, as_of)?;
        let curve = index.base_correlation_curve();
        curve
            .detachment_points()
            .iter()
            .zip(curve.correlations())
            .map(|(&detachment, level)| {
                let delta = correlation_stencil(std::slice::from_ref(level), |shift| {
                    let trial = (shift != 0.0)
                        .then(|| curve.apply_bucket_bump(Some(&[detachment]), shift))
                        .transpose()?;
                    Estimate::projection(&self.project_with_correlation(
                        tranche,
                        market,
                        as_of,
                        trial.as_ref(),
                    )?)
                })?;
                Ok((
                    curve.id().as_str().to_owned(),
                    detachment.to_string(),
                    delta,
                ))
            })
            .collect()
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
        Ok(self
            .jumps_to_default(tranche, market, as_of, None)?
            .average
            .value)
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
        Ok(self.default_payouts(tranche, market, as_of)?.average.value)
    }

    /// [`Self::calculate_default_payout`] with the value of each issuer.
    pub(in crate::cds_tranche) fn default_payouts(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<DefaultRisk> {
        self.stressed_names(tranche, market, as_of, |name| name.payout())
    }

    /// [`Self::calculate_jump_to_default`] with the value of each issuer.
    pub(in crate::cds_tranche) fn jumps_to_default(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        seed: Option<&super::BaseProjection>,
    ) -> Result<DefaultRisk> {
        tranche.validate_at(as_of)?;
        if as_of >= tranche.maturity || tranche.erosion()?.exhausted() {
            return Ok(DefaultRisk::anonymous(Estimate::bounded(0.0, 0.0, 0.0)?));
        }
        // Native registry pricing already qualified this exact base. Direct
        // callers have no seed and must perform the same full projection.
        let base = match seed {
            Some(seed) => Estimate::projection(&seed.0)?,
            None => Estimate::projection(&self.project(tranche, market, as_of)?)?,
        };
        // The pricer treats a recognized event as settled, so its payment is
        // added here and nowhere else.
        self.stressed_names(tranche, market, as_of, |name| {
            let remaining = match &name.remaining {
                Some(remaining) => Estimate::projection(&self.project(remaining, market, as_of)?)?,
                None => {
                    // No name is left: only earned premium and booked cash stay due.
                    let coupon = tranche.coupon_bp / BASIS_POINTS_PER_UNIT;
                    let rows = self.eroded_rows(tranche, as_of, coupon)?;
                    let amount = self.discount_market_rows(tranche, &rows, market, as_of)?;
                    let mut gross =
                        finstack_quant_core::math::summation::NeumaierAccumulator::new();
                    for row in &rows {
                        gross.add(
                            self.discount_market_rows(
                                tranche,
                                std::slice::from_ref(row),
                                market,
                                as_of,
                            )?
                            .abs(),
                        )?;
                    }
                    let bound = 8.0 * f64::EPSILON * gross.get_total()?;
                    Estimate::bounded(amount, bound, bound)?
                }
            };
            Estimate::sum([name.payout()?, remaining])?.difference(base, 1.0)
        })
    }

    /// Default each surviving name in turn and value the result with `value`.
    fn stressed_names(
        &self,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
        value: impl Fn(&DefaultedName) -> Result<Estimate>,
    ) -> Result<DefaultRisk> {
        tranche.validate_at(as_of)?;
        let erosion = tranche.erosion()?;
        if as_of >= tranche.maturity || erosion.exhausted() {
            return Ok(DefaultRisk::anonymous(Estimate::bounded(0.0, 0.0, 0.0)?));
        }
        let index = self.resolve_index(tranche, market, as_of)?;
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
            return Ok(DefaultRisk::anonymous(value(&name)?));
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
        DefaultRisk::identified(by_name)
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
    fn payout(&self) -> Result<Estimate> {
        let bound = 8.0 * f64::EPSILON * self.payout.abs();
        Estimate::bounded(self.payout, bound, bound)
    }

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
    pricer: &CdsTranchePricer,
    num_constituents: usize,
    conditional_default_prob: f64,
    f: impl FnOnce(&[f64]) -> Result<T>,
) -> Result<T> {
    pricer.charge_work(0, num_constituents + 1)?;
    #[cfg(test)]
    PMF_EVALUATIONS.with(|count| count.set(count.get() + 1));
    thread_local! {
        static PMF_SCRATCH: std::cell::RefCell<Vec<f64>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    PMF_SCRATCH.with(|cell| {
        let mut pmf = cell.borrow_mut();
        binomial_pmf_all_into(&mut pmf, num_constituents, conditional_default_prob)?;
        f(&pmf)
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
        let pricer = CdsTranchePricer::gaussian();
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
        let binomial = CdsTranchePricer::gaussian()
            .conditional_pool_expectation(125, PoolPayoff::Cap(0.08), 0.20, 0.60)
            .expect("binomial");
        // Exact rational binomial sum over default counts 0 through 125.
        assert!((binomial - 0.079_802_458_901_759_06).abs() < 1e-13);
    }

    #[test]
    fn conditional_band_keeps_the_representable_default_tail() -> Result<()> {
        let pricer = CdsTranchePricer::gaussian();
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
        let pricer = CdsTranchePricer::gaussian();
        for probability in [f64::NAN, -0.01, 1.01, f64::INFINITY] {
            let error = pricer
                .conditional_pool_expectation(125, PoolPayoff::Cap(0.03), probability, 0.60)
                .expect_err("invalid conditional probability must fail before integration");
            assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        }
    }
}
