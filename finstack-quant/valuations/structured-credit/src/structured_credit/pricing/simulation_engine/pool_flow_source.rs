use super::pool_flows::{
    AssetSeasonedRates, PeriodDefaultOutcome, PoolFlowRates, PoolFlows, RatedPoolFlowRequest,
    SpecialServicingFees, calculate_pool_flows_with_rates,
};
use super::recovery::RecoveryFactor;
use super::state::SimulationState;
use crate::structured_credit::types::StructuredCredit;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::credit::pool::{PerNameCopulaDefault, PoolGranularity};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::seed::derive_stream_id;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use std::ops::Range;
use std::sync::Arc;

use finstack_quant_cashflows::builder::{DefaultCurve, DefaultModelSpec};
use finstack_quant_models::correlation::RecoveryModel;

/// Source of pool-level prepayment/default/recovery assumptions for each period.
pub(crate) trait PoolFlowSource {
    /// Calculate pool cashflows for the next legal payment period.
    fn calculate_pool_flows(&mut self, request: PoolFlowRequest<'_, '_>) -> Result<PoolFlows>;
}

/// Inputs required to calculate pool flows for one legal payment period.
pub(crate) struct PoolFlowRequest<'a, 's> {
    pub(super) state: &'a mut SimulationState<'s>,
    pub(super) instrument: &'a StructuredCredit,
    pub(super) pay_date: Date,
    /// Unadjusted contractual end; payment may roll before maturity.
    pub(super) accrual_end: Date,
    pub(super) prev_date: Date,
    /// Pool age in whole model months at the start and end of the period. The
    /// period runs over curve months `start + 1` to `end`.
    pub(super) seasoning: Range<u32>,
    pub(super) months_per_period: f64,
    pub(super) context: &'a MarketContext,
}

impl PoolFlowRequest<'_, '_> {
    /// Retain the primary input selected by this period's economic default month.
    pub(super) fn deal_recovery_factor(&self) -> Result<RecoveryFactor> {
        use finstack_quant_cashflows::builder::RecoveryCurve;
        let spec = &self.instrument.credit_model.recovery_spec;
        let month = self.seasoning.end.max(1);
        match spec.curve() {
            RecoveryCurve::Constant { .. } => Ok(RecoveryFactor::Rate(spec.get_rate(month)?)),
            RecoveryCurve::Vector { .. } => Ok(RecoveryFactor::Severity(spec.get_severity(month)?)),
        }
    }

    /// The deal model's recovery rate for defaults of this period: the flat
    /// rate, or the severity vector at the pool's month of default.
    pub(super) fn deal_recovery_rate(&self) -> Result<f64> {
        self.instrument
            .credit_model
            .recovery_spec
            .get_rate(self.seasoning.end.max(1))
    }
}

/// Compound a conditional prepayment or default rate in log-survival space.
/// Direct subtraction from one can erase the entire cash flow at small rates.
///
/// # Arguments
///
/// * `rate` - Conditional probability per base interval, in [0, 1].
/// * `intervals` - Positive number of base intervals in the target period.
pub(super) fn period_mortality(rate: f64, intervals: f64) -> f64 {
    -(intervals * (-rate).ln_1p()).exp_m1()
}

/// Day-weighted monthly-equivalent rate over `[start_date, end_date]` relative
/// to collateral seasoning anchor `anchor` (Record 03 item 1).
///
/// Each model month `m >= 1` covers `[anchor + (m-1)M, anchor + mM)`. The
/// intersection weight is `w_m = overlap_days / month_days`, and total
/// log-survival is `Σ w_m * ln(1 - rate(m))` converted back to a monthly-
/// equivalent rate over `Σ w_m` so downstream `period_mortality` reproduces
/// the exact day-weighted survival across irregular or stub periods.
pub(super) fn period_averaged_monthly_rate_dated(
    anchor: Date,
    start_date: Date,
    end_date: Date,
    rate_at: impl Fn(u32) -> Result<f64>,
) -> Result<f64> {
    use finstack_quant_core::dates::DateExt;
    if end_date <= start_date {
        return Ok(0.0);
    }
    let start_month = if start_date > anchor {
        anchor.months_until(start_date)?
    } else {
        0
    };
    let end_month = if end_date > anchor {
        anchor.months_until(end_date)? + 1
    } else {
        1
    };
    let mut log_survival = 0.0_f64;
    let mut total_weight = 0.0_f64;
    for m_zero in start_month..=end_month {
        let m_start = anchor.add_months(i32::try_from(m_zero).map_err(|_| {
            finstack_quant_core::Error::Validation("model month index overflow".into())
        })?)?;
        let m_end = anchor.add_months(i32::try_from(m_zero + 1).map_err(|_| {
            finstack_quant_core::Error::Validation("model month index overflow".into())
        })?)?;
        let overlap_start = start_date.max(m_start);
        let overlap_end = end_date.min(m_end);
        if overlap_end <= overlap_start {
            continue;
        }
        let month_days = (m_end - m_start).whole_days() as f64;
        let overlap_days = (overlap_end - overlap_start).whole_days() as f64;
        let weight = overlap_days / month_days.max(1.0);
        let month_idx = m_zero + 1;
        let rate = rate_at(month_idx)?.clamp(0.0, 1.0);
        log_survival += weight * (-rate).ln_1p();
        total_weight += weight;
    }
    if total_weight <= 0.0 {
        let r = rate_at(start_month + 1)?.clamp(0.0, 1.0);
        return Ok(r);
    }
    Ok(-(log_survival / total_weight).exp_m1())
}

/// Monthly-equivalent rate averaged over integer model months (kept for
/// internal tests that supply a pure month range without dates).
#[cfg(test)]
pub(super) fn period_averaged_monthly_rate(
    seasoning: Range<u32>,
    rate_at: impl Fn(u32) -> Result<f64>,
) -> Result<f64> {
    let end = seasoning.end.max(seasoning.start + 1);
    let mut log_survival = 0.0;
    for month in seasoning.start + 1..=end {
        log_survival += (-rate_at(month)?.clamp(0.0, 1.0)).ln_1p();
    }
    Ok(-(log_survival / f64::from(end - seasoning.start)).exp_m1())
}

/// Prepayment and default rates from each DATED asset's own seasoning using
/// exact day-weighted intersections across model-month boundaries.
fn asset_seasoned_rates(request: &PoolFlowRequest<'_, '_>) -> Result<AssetSeasonedRates> {
    use finstack_quant_cashflows::builder::PrepaymentCurve;
    let model = &request.instrument.credit_model;
    let prepay_seasoned = !matches!(
        model.prepayment_spec.curve(),
        PrepaymentCurve::Constant { .. }
    );
    let default_seasoned = matches!(
        model.default_spec.curve(),
        DefaultCurve::SdaAge { .. } | DefaultCurve::Vector { .. }
    );
    if !(prepay_seasoned || default_seasoned) {
        return Ok(AssetSeasonedRates::default());
    }
    let dates = &request.state.pool_state.origination_dates;
    let mut rates = AssetSeasonedRates {
        smm: vec![None; dates.len()],
        mdr: vec![None; dates.len()],
    };
    for (i, anchor) in dates.iter().enumerate() {
        let Some(anchor) = anchor else { continue };
        if prepay_seasoned {
            rates.smm[i] = Some(period_averaged_monthly_rate_dated(
                *anchor,
                request.prev_date,
                request.accrual_end,
                |month| model.prepayment_spec.smm(month),
            )?);
        }
        if default_seasoned {
            rates.mdr[i] = Some(period_averaged_monthly_rate_dated(
                *anchor,
                request.prev_date,
                request.accrual_end,
                |month| model.default_spec.mdr(month, None),
            )?);
        }
    }
    Ok(rates)
}

/// The deal credit model's rates for one payment period: the pool-level
/// monthly-equivalent SMM and MDR at the pool's seasoning plus each dated
/// asset's own seasoned rates.
///
/// Every pool-flow source starts from these rates. The deterministic source
/// uses them as they are; the OAS and Monte Carlo sources scale them by their
/// scenario multipliers, so a scenario with no shock runs exactly the
/// deterministic engine's rates.
pub(super) struct BasePeriodRates {
    /// Pool-level monthly-equivalent prepayment rate.
    pub(super) smm: f64,
    /// Pool-level monthly-equivalent default rate.
    pub(super) mdr: f64,
    /// Per-asset seasoned rates overriding the pool level for dated rows.
    pub(super) asset: AssetSeasonedRates,
}

/// Resolve [`BasePeriodRates`] for `request` from the deal's credit model.
///
/// # Arguments
///
/// * `request` - Period being projected: its pay date, pool seasoning in
///   months, period length and simulation state (performing and delinquent
///   balances) that the default curves are stated against.
pub(super) fn base_period_rates(request: &PoolFlowRequest<'_, '_>) -> Result<BasePeriodRates> {
    let (smm, mdr) = pool_period_rates(request)?;
    Ok(BasePeriodRates {
        smm,
        mdr,
        asset: asset_seasoned_rates(request)?,
    })
}

/// Pool-level monthly-equivalent `(SMM, MDR)` of the deal's credit model for
/// one payment period, read at the pool's own seasoning.
///
/// # Arguments
///
/// * `request` - Period being projected; see [`base_period_rates`].
pub(super) fn pool_period_rates(request: &PoolFlowRequest<'_, '_>) -> Result<(f64, f64)> {
    use finstack_quant_core::dates::DateExt;
    let model = &request.instrument.credit_model;
    // Anchor the pool's seasoning clock so day-weighted intersections across
    // model-month boundaries cover the exact `[prev_date, accrual_end]` span
    // (Record 03 item 1).
    let closing_age_i32 = i32::try_from(request.state.closing_seasoning_months).map_err(|_| {
        finstack_quant_core::Error::Validation("pool closing seasoning months overflow".into())
    })?;
    let pool_anchor = request
        .instrument
        .closing_date
        .add_months(-closing_age_i32)?;
    let smm = period_averaged_monthly_rate_dated(
        pool_anchor,
        request.prev_date,
        request.accrual_end,
        |month| model.prepayment_spec.smm(month),
    )?;
    let spec = &model.default_spec;
    let mdr = if spec.is_target() {
        target_default_rate(request, spec)?
    } else {
        period_averaged_monthly_rate_dated(
            pool_anchor,
            request.prev_date,
            request.accrual_end,
            |month| spec.mdr(month, None),
        )?
    };
    Ok((smm, mdr))
}

/// Monthly-equivalent default rate that posts a cumulative-loss or timing
/// curve's original-par increments due in the period directly without
/// `roll_through` lookahead inversion (Record 03 item 2 / Record 04 item 1).
fn target_default_rate(request: &PoolFlowRequest<'_, '_>, spec: &DefaultModelSpec) -> Result<f64> {
    let invalid = |message: &str| finstack_quant_core::Error::Validation(message.into());
    if request.instrument.credit_model.delinquency.is_some() {
        return Err(invalid(
            "target default curves (CumulativeLoss/Timing) cannot be combined with a \
             DelinquencyModel via roll-through lookahead inversion (Record 03 item 2 / \
             Record 04 item 1); specify an explicit delinquency entry_rate or conditional \
             default model instead",
        ));
    }
    let reference = request
        .instrument
        .pool
        .original_balance
        .ok_or_else(|| invalid("target defaults require explicit pool original_balance"))?
        .amount();
    if !reference.is_finite() || reference <= 0.0 {
        return Err(invalid(
            "default targets require positive fixed original pool balance",
        ));
    }
    // Only par receiving the deal conditional rate is available for its target.
    let pool = &request.state.pool_state;
    let mut eligible = 0.0;
    for (i, &balance) in pool.balances.iter().enumerate() {
        if pool.defaulted[i] || pool.liquidation[i].is_some() || pool.mdr_overrides[i].is_some() {
            continue;
        }
        eligible += balance - super::delinquency::delinquent_balance(&pool.delinquent[i]);
    }
    let first_month = request
        .seasoning
        .start
        .checked_add(1)
        .ok_or_else(|| invalid("default month overflow"))?;
    let mut survival = eligible / reference;
    let mut log_survival = 0.0;
    for month in first_month..=request.seasoning.end {
        let rate = spec.mdr(month, Some(survival))?;
        log_survival += (-rate).ln_1p();
        survival *= 1.0 - rate;
    }
    if !request.months_per_period.is_finite() || request.months_per_period <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "months_per_period must be finite and positive".into(),
        ));
    }
    Ok(-(log_survival / request.months_per_period).exp_m1())
}

/// Deterministic pool-flow source using the instrument's base credit model.
pub(crate) struct DeterministicPoolFlowSource;

impl PoolFlowSource for DeterministicPoolFlowSource {
    fn calculate_pool_flows(&mut self, request: PoolFlowRequest<'_, '_>) -> Result<PoolFlows> {
        let base = base_period_rates(&request)?;
        let recovery_rate = request.deal_recovery_factor()?;
        calculate_pool_flows_with_rates(RatedPoolFlowRequest {
            state: request.state,
            pay_date: request.pay_date,
            accrual_end: request.accrual_end,
            prev_date: request.prev_date,
            months_per_period: request.months_per_period,
            context: request.context,
            rates: PoolFlowRates {
                smm: base.smm,
                mdr: base.mdr,
                recovery_rate,
            },
            asset_rates: base.asset,
            copula_outcome: None,
            delinquency: request.instrument.credit_model.delinquency.as_ref(),
            special_servicing: SpecialServicingFees::from_deal(request.instrument.fees.as_ref()),
            card: request.instrument.credit_model.card.as_ref(),
        })
    }
}

/// Pool-flow source for option-adjusted-spread (OAS) scenario pricing.
///
/// For one Monte-Carlo scenario this modulates the deal's base prepayment and
/// default rates by an optional Hull-White short-rate path (rate-dependent
/// prepayment) and/or an optional systematic credit factor `z` (correlated
/// stress on default and prepayment), then defers to the deterministic
/// pool-flow engine. Discounting — including the trial OAS spread — is applied
/// by the caller to the resulting cashflows, not here.
///
/// Computing the shock per period (from the request's `pay_date`/seasoning)
/// rather than from a pre-built vector keeps it automatically aligned to the
/// engine's payment schedule.
pub(crate) struct OasPathFlowSource {
    as_of: Date,
    /// Monthly short-rate path from `as_of` (`None` ⇒ rates not stochastic).
    rate_path: Option<Vec<f64>>,
    /// Per-month departure of the simulated short rate from the
    /// deterministic forward curve, `rate_path[m] − forwards[m]`. Applied to
    /// FLOATING coupon projection so a floater's coupons follow the same path
    /// its discount factors do.
    rate_shift_path: Option<Vec<f64>>,
    /// Systematic credit factor for the scenario (`None` ⇒ credit not stochastic).
    credit_z: Option<f64>,
    /// Rate-dependent prepayment sensitivity (β in `exp(-β·(r-r₀))`).
    prepay_beta: f64,
    /// Base (initial) short rate `r₀`.
    base_rate: f64,
    /// Credit factor loading for the lognormal default/prepayment shocks.
    credit_loading: f64,
}

impl OasPathFlowSource {
    pub(crate) fn new(
        as_of: Date,
        rate_path: Option<Vec<f64>>,
        rate_shift_path: Option<Vec<f64>>,
        credit_z: Option<f64>,
        prepay_beta: f64,
        base_rate: f64,
        credit_loading: f64,
    ) -> Self {
        Self {
            as_of,
            rate_path,
            rate_shift_path,
            credit_z,
            prepay_beta,
            base_rate,
            credit_loading,
        }
    }
}

/// Apply a positive scenario multiplier `mult` in integrated-intensity space
/// (`λ = -log1p(-p)`, reconstructed via `-expm1(-λ * mult)`), preserving
/// literal `0.0` and `1.0` without an arbitrary `0.9999` probability cap
/// (Record 17 item 3).
#[inline]
pub(super) fn scale_probability_by_intensity(prob: f64, mult: f64) -> f64 {
    if prob <= 0.0 || mult <= 0.0 {
        return 0.0;
    }
    if prob >= 1.0 {
        return 1.0;
    }
    let lambda = -(-prob).ln_1p();
    -(-lambda * mult).exp_m1()
}

impl OasPathFlowSource {
    /// This scenario's period rates: the deal's [`BasePeriodRates`] (pool
    /// level and per dated asset) scaled in integrated-intensity space by the
    /// rate-path prepayment response and the systematic credit stress, plus
    /// the rate-path shift applied to floating coupons.
    fn scenario_rates(
        &self,
        request: &PoolFlowRequest<'_, '_>,
    ) -> Result<(PeriodShock, AssetSeasonedRates)> {
        let month = usize::try_from(self.as_of.months_until(request.pay_date)?).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "OAS scenario payment date cannot precede valuation date".into(),
            )
        })?;
        let rate_shift = match &self.rate_shift_path {
            Some(shifts) => *shifts.get(month).ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "OAS rate_shift_path horizon ({} months) does not cover payment month {month} ({})",
                    shifts.len(),
                    request.pay_date
                ))
            })?,
            None => 0.0,
        };
        let base = base_period_rates(request)?;

        // Rate-dependent prepayment (Record 17 items 2-3): compare the scenario
        // rate against its matching dated deterministic baseline (`rate_shift =
        // r(t_m) - r_det(t_m)`) so zero volatility recovers deterministic
        // projection identically on any curve shape.
        let mut smm_mult = match &self.rate_path {
            Some(rate_path) => {
                if month >= rate_path.len() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "OAS rate_path horizon ({} months) does not cover payment month {month} ({})",
                        rate_path.len(),
                        request.pay_date
                    )));
                }
                let deviation = if self.rate_shift_path.is_some() {
                    rate_shift
                } else {
                    rate_path[month] - self.base_rate
                };
                (-self.prepay_beta * deviation).exp()
            }
            None => 1.0,
        };
        let mut mdr_mult = 1.0;
        // Systematic credit stress (canonical convention: low `z` is the stress
        // state). Mean-corrected lognormal multipliers act on integrated
        // intensity `-log1p(-p)` without a probability-space cap.
        if let Some(z) = self.credit_z {
            let l = self.credit_loading;
            mdr_mult = (-l * z - 0.5 * l * l).exp();
            smm_mult *= (l * z - 0.5 * l * l).exp();
        }

        let mdr = if request.instrument.credit_model.default_spec.is_target() {
            if self.credit_z.is_some() {
                return Err(finstack_quant_core::Error::Validation(
                    "stochastic credit shocks require conditional default curves".into(),
                ));
            }
            base.mdr
        } else {
            scale_probability_by_intensity(base.mdr, mdr_mult)
        };
        let mut shock = PeriodPoolShock::pool_wide(
            scale_probability_by_intensity(base.smm, smm_mult),
            mdr,
            request.deal_recovery_rate()?,
        );
        shock.systematic_z = self.credit_z.unwrap_or(0.0);
        let mut asset = base.asset;
        for rate in asset.smm.iter_mut().flatten() {
            *rate = scale_probability_by_intensity(*rate, smm_mult);
        }
        for rate in asset.mdr.iter_mut().flatten() {
            *rate = scale_probability_by_intensity(*rate, mdr_mult);
        }
        Ok((PeriodShock { shock, rate_shift }, asset))
    }
}

impl PeriodShockSource for OasPathFlowSource {
    fn period_shock(&mut self, request: &PoolFlowRequest<'_, '_>) -> Result<PeriodShock> {
        Ok(self.scenario_rates(request)?.0)
    }
}

impl PoolFlowSource for OasPathFlowSource {
    fn calculate_pool_flows(&mut self, request: PoolFlowRequest<'_, '_>) -> Result<PoolFlows> {
        let (period, asset_rates) = self.scenario_rates(&request)?;
        let recovery_rate = request.deal_recovery_factor()?;
        request.state.floating_rate_shift = period.rate_shift;
        calculate_pool_flows_with_rates(RatedPoolFlowRequest {
            state: request.state,
            pay_date: request.pay_date,
            accrual_end: request.accrual_end,
            prev_date: request.prev_date,
            months_per_period: request.months_per_period,
            context: request.context,
            rates: PoolFlowRates {
                smm: period.shock.smm,
                mdr: period.shock.mdr,
                recovery_rate,
            },
            asset_rates,
            copula_outcome: None,
            delinquency: request.instrument.credit_model.delinquency.as_ref(),
            special_servicing: SpecialServicingFees::from_deal(request.instrument.fees.as_ref()),
            card: request.instrument.credit_model.card.as_ref(),
        })
    }
}

/// Per-period systematic inputs for finite-pool per-name copula default
/// simulation.
///
/// When present on a [`PeriodPoolShock`], the engine realizes each pool
/// asset's default individually (latent variable `Aᵢ = √ρ·Z + √(1−ρ)·εᵢ`)
/// instead of applying the pool-wide MDR uniformly.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PerNamePeriodInput {
    /// Systematic factor `Z` for the payment period, shared by every name.
    pub(crate) systematic_z: f64,
    /// Per-name *unconditional* marginal default probability for the period.
    /// Homogeneous pools share one value; the threshold `Φ⁻¹(PDₜ)` is
    /// recomputed per name to support heterogeneous pools.
    pub(crate) marginal_pd: f64,
}

/// Aggregated scenario assumptions for a legal payment period.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PeriodPoolShock {
    /// Equivalent monthly SMM for the payment period.
    pub(crate) smm: f64,
    /// Equivalent monthly MDR for the payment period.
    ///
    /// Non-copula models apply this rate directly. Copula models resolve
    /// defaults from the period plan under the configured granularity.
    pub(crate) mdr: f64,
    /// Recovery rate applied to defaults in the payment period.
    pub(crate) recovery_rate: f64,
    /// Mean monthly raw credit factor after the stochastic gate, used by
    /// both conditional recovery and obligor samples (not the copula z-score).
    pub(crate) recovery_factor: f64,
    /// Copula inputs for either realized indicators or conditional fractions.
    /// Absent for models that supply the monthly rate directly.
    pub(crate) per_name: Option<PerNamePeriodInput>,
    /// Period systematic credit factor `Z` (standard normal, low is stress),
    /// available to instrument collateral whether or not the default model
    /// is a copula; `0.0` when the scenario has no stochastic credit.
    pub(crate) systematic_z: f64,
}

impl PeriodPoolShock {
    /// Construct a pool-wide (LHP / non-copula) shock with no per-name plan.
    pub(crate) fn pool_wide(smm: f64, mdr: f64, recovery_rate: f64) -> Self {
        Self {
            smm,
            mdr,
            recovery_rate,
            recovery_factor: 0.0,
            per_name: None,
            systematic_z: 0.0,
        }
    }
}

/// One period's scenario inputs for instrument collateral.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PeriodShock {
    /// Pool-level prepayment, default and recovery assumptions.
    pub(super) shock: PeriodPoolShock,
    /// Additive shift of the simulated rate path over the forward curve,
    /// applied to floating coupons; `0.0` without a rate path.
    pub(super) rate_shift: f64,
}

/// Per-period scenario inputs consumed by the instrument path source.
///
/// Implemented by the pre-generated shock vector of the Monte Carlo engine
/// and by the OAS scenario modulation, so both engines drive the same
/// instrument path source.
pub(crate) trait PeriodShockSource {
    /// Scenario inputs for the period described by `request`.
    fn period_shock(&mut self, request: &PoolFlowRequest<'_, '_>) -> Result<PeriodShock>;
}

/// Pre-generated period shocks of one Monte Carlo path.
pub(crate) struct PathShocks {
    shocks: Vec<PeriodPoolShock>,
    next_period: usize,
}

impl PathShocks {
    /// Wrap one path's period shocks, consumed in order.
    pub(crate) fn new(shocks: Vec<PeriodPoolShock>) -> Self {
        Self {
            shocks,
            next_period: 0,
        }
    }
}

impl PeriodShockSource for PathShocks {
    fn period_shock(&mut self, _request: &PoolFlowRequest<'_, '_>) -> Result<PeriodShock> {
        let shock = self.shocks.get(self.next_period).copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "stochastic path has no pool shock for payment period {}",
                self.next_period + 1
            ))
        })?;
        self.next_period += 1;
        Ok(PeriodShock {
            shock,
            rate_shift: 0.0,
        })
    }
}

/// One paired path. Period, original asset identity and draw role address
/// separate Philox streams, including during counterfactual replay.
#[derive(Clone)]
pub(crate) struct PerNameDefaultEngine {
    simulator: Arc<PerNameCopulaDefault>,
    granularity: PoolGranularity,
    path_key: u64,
    antithetic: bool,
    recovery_model: RecoveryModel,
    default_stream_ids: Option<Arc<[u64]>>,
    recovery_stream_ids: Option<Arc<[u64]>>,
    mixing_stream_id: u64,
}

impl PerNameDefaultEngine {
    pub(crate) fn new(
        simulator: Arc<PerNameCopulaDefault>,
        granularity: PoolGranularity,
        path_key: u64,
        antithetic: bool,
        recovery_model: RecoveryModel,
    ) -> Self {
        Self {
            simulator,
            granularity,
            path_key,
            antithetic,
            recovery_model,
            default_stream_ids: None,
            recovery_stream_ids: None,
            mixing_stream_id: derive_stream_id("", "mixing"),
        }
    }

    pub(crate) fn with_stream_ids(
        mut self,
        default_stream_ids: Arc<[u64]>,
        recovery_stream_ids: Arc<[u64]>,
        mixing_stream_id: u64,
    ) -> Self {
        self.default_stream_ids = Some(default_stream_ids);
        self.recovery_stream_ids = Some(recovery_stream_ids);
        self.mixing_stream_id = mixing_stream_id;
        self
    }

    /// Derive a collision-free per-period Philox seed via SplitMix64 mixing
    /// rather than `wrapping_add(period)` (Record 15 item 5).
    #[inline]
    fn period_seed(&self, period: usize) -> u64 {
        let mut x = self.path_key ^ (period as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    #[inline]
    fn stream(&self, period: usize, id: &str, role: &str) -> PhiloxRng {
        PhiloxRng::with_stream(self.period_seed(period), derive_stream_id(id, role))
    }

    #[inline]
    fn mixing_stream(&self, period: usize) -> PhiloxRng {
        PhiloxRng::with_stream(self.period_seed(period), self.mixing_stream_id)
    }

    #[inline]
    fn normal_from_stream_id(&self, period: usize, stream_id: u64) -> Result<f64> {
        let draw = PhiloxRng::with_stream(self.period_seed(period), stream_id).next_std_normal()?;
        Ok(if self.antithetic { -draw } else { draw })
    }

    fn normal(&self, period: usize, id: &str, role: &str) -> Result<f64> {
        self.normal_from_stream_id(period, derive_stream_id(id, role))
    }

    #[inline]
    fn default_normal_at(&self, period: usize, asset_idx: usize, id: &str) -> Result<f64> {
        if let Some(stream_id) = self
            .default_stream_ids
            .as_deref()
            .and_then(|ids| ids.get(asset_idx).copied())
        {
            self.normal_from_stream_id(period, stream_id)
        } else {
            self.normal(period, id, "default")
        }
    }

    #[inline]
    fn sample_recovery_at(
        &self,
        period: usize,
        asset_idx: usize,
        id: &str,
        recovery_factor: f64,
    ) -> Result<f64> {
        let eps = if self.recovery_model.has_idiosyncratic_dispersion() {
            if let Some(stream_id) = self
                .recovery_stream_ids
                .as_deref()
                .and_then(|ids| ids.get(asset_idx).copied())
            {
                self.normal_from_stream_id(period, stream_id)?
            } else {
                self.normal(period, id, "recovery")?
            }
        } else {
            0.0
        };
        self.recovery_model
            .sample_recovery(recovery_factor, eps)
            .map_err(Into::into)
    }
}

/// Which buffer [`PerNameDefaultEngine::resolve`] filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PerNameResolution {
    /// `defaults` holds one realized indicator per name.
    Realized,
    /// `conditional` holds one LHP conditional probability per name.
    Conditional,
}

impl PerNameDefaultEngine {
    pub(super) fn sample_recovery(
        &self,
        period: usize,
        id: &str,
        recovery_factor: f64,
    ) -> Result<f64> {
        let eps = if self.recovery_model.has_idiosyncratic_dispersion() {
            self.normal(period, id, "recovery")?
        } else {
            0.0
        };
        self.recovery_model
            .sample_recovery(recovery_factor, eps)
            .map_err(Into::into)
    }

    fn realize(
        &self,
        period: usize,
        z: f64,
        marginal_pd: &[f64],
        ids: &[&str],
        defaults: &mut Vec<bool>,
    ) -> Result<()> {
        if ids.len() != marginal_pd.len() {
            return Err(finstack_quant_core::Error::Validation(
                "expected one original asset ID per live marginal".into(),
            ));
        }
        self.simulator.simulate_period(
            z,
            marginal_pd,
            &mut self.stream(period, "", "mixing"),
            |i| self.normal(period, ids[i], "default"),
            defaults,
        )
    }

    pub(super) fn resolve(
        &self,
        period: usize,
        systematic_z: f64,
        marginal_pd: &[f64],
        ids: &[&str],
        defaults: &mut Vec<bool>,
        conditional: &mut Vec<f64>,
    ) -> Result<PerNameResolution> {
        match self.granularity {
            PoolGranularity::PerName => {
                self.realize(period, systematic_z, marginal_pd, ids, defaults)?;
                Ok(PerNameResolution::Realized)
            }
            PoolGranularity::ConditionalFraction => {
                self.simulator.conditional_default_probs(
                    systematic_z,
                    marginal_pd,
                    &mut self.stream(period, "", "mixing"),
                    conditional,
                )?;
                Ok(PerNameResolution::Conditional)
            }
        }
    }
}

/// Stochastic path pool-flow source using pre-generated period shocks.
pub(crate) struct StochasticPathFlowSource {
    shocks: Vec<PeriodPoolShock>,
    next_period: usize,
    /// Per-name copula engine. `Some` when the scenario uses finite-pool
    /// per-name default simulation.
    per_name: Option<PerNameDefaultEngine>,
    /// Scratch buffer for per-name default indicators, reused each period to
    /// avoid per-period allocation.
    default_scratch: Vec<bool>,
    /// Scratch buffer for per-name recovery rates, index-aligned with
    /// `default_scratch`. Entry `k` is the recovery the `k`-th performing
    /// asset realizes if it defaults this period.
    recovery_scratch: Vec<f64>,
    /// Scratch buffer of asset indices for still-performing names.
    live_indices_scratch: Vec<usize>,
    /// Cached prepared marginal `(pd_bits, marginal)` reused across periods.
    cached_marginal: Option<(u64, finstack_quant_models::correlation::PreparedMarginal)>,
}

impl StochasticPathFlowSource {
    /// Create a flow source for one scenario path (pool-wide / LHP shocks).
    pub(crate) fn new(shocks: Vec<PeriodPoolShock>) -> Self {
        Self {
            shocks,
            next_period: 0,
            per_name: None,
            default_scratch: Vec::new(),
            recovery_scratch: Vec::new(),
            live_indices_scratch: Vec::new(),
            cached_marginal: None,
        }
    }

    /// Create a flow source that realizes per-name copula defaults.
    pub(crate) fn with_per_name(
        shocks: Vec<PeriodPoolShock>,
        per_name: PerNameDefaultEngine,
    ) -> Self {
        Self {
            shocks,
            next_period: 0,
            per_name: Some(per_name),
            default_scratch: Vec::new(),
            recovery_scratch: Vec::new(),
            live_indices_scratch: Vec::new(),
            cached_marginal: None,
        }
    }
}

impl PoolFlowSource for StochasticPathFlowSource {
    fn calculate_pool_flows(&mut self, request: PoolFlowRequest<'_, '_>) -> Result<PoolFlows> {
        let shock = self.shocks.get(self.next_period).copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "stochastic path has no pool shock for payment period {}",
                self.next_period + 1
            ))
        })?;
        self.next_period += 1;

        // Copula default resolution: when the per-name engine and the
        // period's per-name plan are both present, the copula owns the
        // period's default rate. `PerName` granularity realizes each asset
        // individually (latent variable `Aᵢ`); `ConditionalFraction` applies the
        // closed-form LHP conditional default probability uniformly — the
        // `N → ∞` limit of the per-name model.
        let copula_outcome = match (self.per_name.as_ref(), shock.per_name) {
            (Some(engine), Some(plan)) => match engine.granularity {
                PoolGranularity::PerName => {
                    self.live_indices_scratch.clear();
                    for (i, (defaulted, balance)) in request
                        .state
                        .pool_state
                        .defaulted
                        .iter()
                        .zip(&request.state.pool_state.balances)
                        .enumerate()
                    {
                        if !*defaulted && *balance > 0.0 {
                            self.live_indices_scratch.push(i);
                        }
                    }
                    let period = self.next_period - 1;
                    let pd_bits = plan.marginal_pd.to_bits();
                    let marginal = match self.cached_marginal {
                        Some((bits, m)) if bits == pd_bits => m,
                        _ => {
                            let m = engine.simulator.prepare_marginal(plan.marginal_pd)?;
                            self.cached_marginal = Some((pd_bits, m));
                            m
                        }
                    };
                    let assets = &request.state.pool.assets;
                    let live = &self.live_indices_scratch;
                    engine.simulator.simulate_homogeneous_period(
                        plan.systematic_z,
                        marginal,
                        live.len(),
                        &mut engine.mixing_stream(period),
                        |k| {
                            let asset_idx = live[k];
                            engine.default_normal_at(
                                period,
                                asset_idx,
                                assets[asset_idx].id.as_str(),
                            )
                        },
                        &mut self.default_scratch,
                    )?;
                    let has_pool_wide_charge_off =
                        request.instrument.credit_model.delinquency.is_some()
                            || request.instrument.credit_model.card.is_some();
                    self.recovery_scratch.clear();
                    self.recovery_scratch.reserve(live.len());
                    for (k, &asset_idx) in live.iter().enumerate() {
                        let needs_recovery = self.default_scratch[k]
                            || has_pool_wide_charge_off
                            || request.state.pool_state.mdr_overrides[asset_idx].is_some();
                        let recovery = if needs_recovery {
                            engine.sample_recovery_at(
                                period,
                                asset_idx,
                                assets[asset_idx].id.as_str(),
                                shock.recovery_factor,
                            )?
                        } else {
                            0.0
                        };
                        self.recovery_scratch.push(recovery);
                    }

                    Some(PeriodDefaultOutcome::PerName {
                        defaults: &self.default_scratch,
                        recoveries: &self.recovery_scratch,
                    })
                }
                PoolGranularity::ConditionalFraction => {
                    // Closed-form LHP limit: apply E[1{Aᵢ ≤ c} | Z, W] to the
                    // whole pool as a period-level default rate. The simulator
                    // draws the same shared mixing `W` per period as the
                    // per-name path, so this is the genuine `N → ∞` limit.
                    let rate = engine.simulator.conditional_default_prob(
                        plan.systematic_z,
                        plan.marginal_pd,
                        &mut engine.stream(self.next_period - 1, "", "mixing"),
                    )?;
                    Some(PeriodDefaultOutcome::PoolWidePeriodRate(rate))
                }
            },
            (None, None) => None,
            _ => {
                return Err(finstack_quant_core::Error::Validation(
                    "copula engine and period plan must be supplied together".into(),
                ));
            }
        };

        // The path's pool-level shock is the scenario model's rate at the
        // pool's average age; dated rows keep their own seasoning on the
        // deal's curves, scaled by the path's ratio to the deal's pool-level
        // rate, so a path with no shock runs the deterministic rates.
        let base = base_period_rates(&request)?;
        let ratio = |shocked: f64, base: f64| (base > 0.0).then(|| shocked / base);
        let asset_rates =
            base.asset
                .scaled(ratio(shock.smm, base.smm), ratio(shock.mdr, base.mdr), 1.0);

        calculate_pool_flows_with_rates(RatedPoolFlowRequest {
            state: request.state,
            pay_date: request.pay_date,
            accrual_end: request.accrual_end,
            prev_date: request.prev_date,
            months_per_period: request.months_per_period,
            context: request.context,
            rates: PoolFlowRates {
                smm: shock.smm,
                mdr: shock.mdr,
                recovery_rate: RecoveryFactor::Rate(shock.recovery_rate),
            },
            asset_rates,
            copula_outcome,
            delinquency: request.instrument.credit_model.delinquency.as_ref(),
            special_servicing: SpecialServicingFees::from_deal(request.instrument.fees.as_ref()),
            card: request.instrument.credit_model.card.as_ref(),
        })
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use finstack_quant_models::correlation::{CopulaSpec, RecoverySpec};

    /// Offline Random123 Philox4x32-10 vectors for names 0..999, key 1921.
    /// QuantLib 1.43 Student and chi-square quantiles and a logit-normal
    /// recovery schedule give the USD amounts before workout lag.
    #[test]
    fn finite_gaussian_and_student_t_pool_defaults_and_recoveries() {
        use crate::structured_credit::PoolAsset;
        use finstack_quant_core::{currency::Currency, dates::DayCount, money::Money};
        use time::macros::date;

        let mut deal = StructuredCredit::example().expect("CLO");
        deal.pool.assets = (0..1_000)
            .map(|id| {
                PoolAsset::fixed_rate_bond(
                    id.to_string(),
                    Money::from((100_000_i64, Currency::USD)),
                    0.07,
                    deal.maturity,
                    DayCount::Act360,
                )
            })
            .collect();
        let recovery = RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4)
            .expect("spec")
            .build()
            .expect("model");
        for (spec, cases) in [
            (
                CopulaSpec::Gaussian,
                [
                    (-1.0, 35_200_000.0, 11_262_624.048_269_583),
                    (0.0, 16_200_000.0, 6_390_002.722_652_107_5),
                    (1.0, 3_900_000.0, 1_824_975.424_320_265_7),
                ],
            ),
            (
                CopulaSpec::student_t(6.0).expect("student"),
                [
                    (-1.0, 39_400_000.0, 12_752_780.979_368_044),
                    (0.0, 20_200_000.0, 7_862_550.901_737_936),
                    (1.0, 5_300_000.0, 2_423_447.743_406_585),
                ],
            ),
        ] {
            let simulator = Arc::new(PerNameCopulaDefault::new(&spec, 0.3).expect("copula"));
            for (z, default, recovered) in cases {
                let engine = PerNameDefaultEngine::new(
                    Arc::clone(&simulator),
                    PoolGranularity::PerName,
                    1921,
                    false,
                    recovery,
                );
                let shock = PeriodPoolShock {
                    smm: 0.0,
                    mdr: 0.071_682_233_277_444_22,
                    recovery_rate: recovery
                        .conditional_recovery(z)
                        .expect("conditional recovery"),
                    recovery_factor: z,
                    systematic_z: z,
                    per_name: Some(PerNamePeriodInput {
                        systematic_z: z,
                        marginal_pd: 0.2,
                    }),
                };
                let mut source = StochasticPathFlowSource::with_per_name(vec![shock], engine);
                let mut state = SimulationState::new(
                    &deal.pool,
                    &deal.tranches,
                    deal.closing_date,
                    deal.closing_date,
                    0,
                )
                .expect("opening state");
                let result = source
                    .calculate_pool_flows(PoolFlowRequest {
                        state: &mut state,
                        instrument: &deal,
                        pay_date: date!(2024 - 04 - 01),
                        accrual_end: date!(2024 - 04 - 01),
                        prev_date: date!(2024 - 01 - 01),
                        seasoning: 0..3,
                        months_per_period: 3.0,
                        context: &MarketContext::new(),
                    })
                    .expect("pool cashflows");
                assert_eq!(result.default.amount(), default, "{spec:?} / {z}");
                assert!(
                    (result.recovery.amount() - recovered).abs() < 1e-6,
                    "{spec:?} / {z}: {:?}",
                    result.recovery
                );
            }
        }
    }

    /// Law of large numbers for one period at a fixed common factor: the
    /// realized default frequency and the mean sampled recovery of 200,000
    /// names converge to the production conditional default probability and
    /// conditional recovery. Path key 1921, period 0.
    ///
    /// Both statistics average values in [0, 1], so each has a standard error
    /// of at most 0.5 / sqrt(200,000) = 0.001118. The bound is four standard
    /// errors, 0.0045.
    #[test]
    fn finite_gaussian_and_student_t_frequencies_converge_to_conditional_expectations() {
        const NAMES: usize = 200_000;
        const FOUR_STANDARD_ERRORS: f64 = 0.0045;
        for spec in [
            CopulaSpec::Gaussian,
            CopulaSpec::student_t(6.0).expect("student"),
        ] {
            let simulator = Arc::new(PerNameCopulaDefault::new(&spec, 0.3).expect("copula"));
            let recovery = RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4)
                .expect("spec")
                .build()
                .expect("model");
            for z in [-1.0, 0.0, 1.0] {
                let engine = PerNameDefaultEngine::new(
                    Arc::clone(&simulator),
                    PoolGranularity::PerName,
                    1921,
                    false,
                    recovery,
                );
                let mut mixing = engine.stream(0, "", "mixing");
                let probability = simulator
                    .conditional_default_prob(z, 0.2, &mut mixing)
                    .expect("probability");
                let conditional_recovery =
                    recovery.conditional_recovery(z).expect("conditional mean");
                let names: Vec<_> = (0..NAMES).map(|i| i.to_string()).collect();
                let ids: Vec<_> = names.iter().map(String::as_str).collect();
                let mut defaults = Vec::new();
                engine
                    .realize(0, z, &vec![0.2; NAMES], &ids, &mut defaults)
                    .expect("defaults");
                assert_eq!(defaults.len(), NAMES);
                let defaulted = defaults.iter().filter(|defaulted| **defaulted).count();
                let mut recovery_sum = 0.0;
                for id in ids {
                    recovery_sum += engine.sample_recovery(0, id, z).expect("sample");
                }
                let frequency = defaulted as f64 / NAMES as f64;
                let mean_recovery = recovery_sum / NAMES as f64;
                assert!(
                    (frequency - probability).abs() < FOUR_STANDARD_ERRORS,
                    "{spec:?}/{z}: default frequency {frequency} vs {probability}"
                );
                assert!(
                    (mean_recovery - conditional_recovery).abs() < FOUR_STANDARD_ERRORS,
                    "{spec:?}/{z}: mean recovery {mean_recovery} vs {conditional_recovery}"
                );
            }
        }
    }

    #[test]
    fn conditional_fractions_use_the_period_mixing_coordinate() {
        // Common-factor Z = -1.2. Offline inversions of the closed-form t5 and chi-square(5) CDFs
        // and clipped-normal second moments for Philox keys 37 through 40.
        for (spec, cases) in [
            (
                CopulaSpec::student_t(5.0).unwrap(),
                [
                    [0.001_331_660_026_407_934_6, 0.045_560_435_527_674_82],
                    [0.016_158_477_757_565_324, 0.131_758_218_263_633_4],
                    [0.062_406_862_287_685_994, 0.236_542_997_504_072_23],
                    [0.004_447_770_926_177_263, 0.075_964_189_274_217_93],
                ],
            ),
            (
                CopulaSpec::random_factor_loading(0.25).unwrap(),
                [
                    [0.0, 1.0],
                    [0.129_935_410_705_848_88, 0.340_610_118_639_164_5],
                    [0.121_096_716_295_093_55, 0.275_001_006_318_079_94],
                    [0.101_991_182_617_391_24, 0.408_397_402_091_805_53],
                ],
            ),
        ] {
            let copula = spec.build().unwrap();
            let simulator = Arc::new(PerNameCopulaDefault::new(&spec, 0.35).unwrap());
            let recovery = RecoverySpec::constant(0.4).unwrap().build().unwrap();
            let engine = PerNameDefaultEngine::new(
                simulator,
                PoolGranularity::ConditionalFraction,
                37,
                false,
                recovery,
            );
            let mut conditional = Vec::new();
            let mut defaults = Vec::new();
            for (period, [b, c]) in cases.into_iter().enumerate() {
                // Control: the period's mixing draw is not the degenerate
                // value at which the copula reduces to the Gaussian case, so
                // the references below depend on the mixing stream.
                let mixing = copula
                    .sample_mixing(engine.stream(period, "", "mixing").next_u01().unwrap())
                    .unwrap();
                assert_ne!(mixing, if spec.is_student_t() { 1.0 } else { 0.0 });
                let outcome = engine
                    .resolve(
                        period,
                        -1.2,
                        &[0.0, 0.05, 0.12, 1.0],
                        &["A", "B", "C", "D"],
                        &mut defaults,
                        &mut conditional,
                    )
                    .expect("conditional outcomes");
                assert_eq!(outcome, PerNameResolution::Conditional);
                assert!(defaults.is_empty());
                assert_eq!(conditional.len(), 4);
                for (actual, expected) in conditional.iter().zip([0.0, b, c, 1.0]) {
                    assert!(
                        (actual - expected).abs() < 1e-10,
                        "{spec:?}, {period}: {actual}, expected {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn survivor_compaction_and_reordering_preserve_period_draws() {
        for spec in [
            CopulaSpec::student_t(4.0).unwrap(),
            CopulaSpec::random_factor_loading(0.3).unwrap(),
        ] {
            let simulator = Arc::new(PerNameCopulaDefault::new(&spec, 0.3).unwrap());
            let model = RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4)
                .unwrap()
                .build()
                .unwrap();
            let engine =
                PerNameDefaultEngine::new(simulator, PoolGranularity::PerName, 1921, false, model);
            let anti = PerNameDefaultEngine::new(
                Arc::clone(&engine.simulator),
                PoolGranularity::PerName,
                1921,
                true,
                model,
            );
            for period in 0..20 {
                let mut full = Vec::new();
                let mut compact = Vec::new();
                engine
                    .realize(period, 0.3, &[0.2, 0.4, 0.7], &["A", "B", "C"], &mut full)
                    .unwrap();
                engine
                    .realize(period, 0.3, &[0.7, 0.4], &["C", "B"], &mut compact)
                    .unwrap();
                assert_eq!(compact, [full[2], full[1]]);
                // Control: one name's recovery and default draws come from
                // separate streams, in both members of an antithetic pair.
                assert_ne!(
                    engine.normal(period, "C", "recovery").unwrap(),
                    engine.normal(period, "C", "default").unwrap()
                );
                assert_ne!(
                    anti.normal(period, "C", "recovery").unwrap(),
                    anti.normal(period, "C", "default").unwrap()
                );
            }
            // Independent Box–Muller recovery and mixing vectors for C.
            for (period, (recovery, antithetic, mixing)) in [
                (
                    0.634_302_023_767_436_4,
                    0.203_972_647_418_844_88,
                    0.333_957_293_030_236,
                ),
                (
                    0.415_080_515_658_047_27,
                    0.385_106_650_500_558_7,
                    0.076_316_098_530_804_79,
                ),
                (
                    0.597_012_830_703_046_6,
                    0.230_770_776_296_535_7,
                    0.944_876_692_020_185_5,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                assert!(
                    (engine.sample_recovery(period, "C", 0.7).unwrap() - recovery).abs() < 1e-12
                );
                assert!(
                    (anti.sample_recovery(period, "C", -0.7).unwrap() - antithetic).abs() < 1e-12
                );
                assert_eq!(
                    engine.stream(period, "", "mixing").next_u01().unwrap(),
                    mixing
                );
                assert_eq!(
                    anti.stream(period, "", "mixing").next_u01().unwrap(),
                    mixing
                );
            }
        }
    }

    #[test]
    fn oas_path_flow_source_rejects_out_of_horizon_payment_month() {
        use time::macros::date;

        let deal = StructuredCredit::example().expect("CLO");
        let as_of = deal.closing_date;
        let mut state =
            SimulationState::new(&deal.pool, &deal.tranches, deal.closing_date, as_of, 0)
                .expect("opening state");
        // Short 2-month rate path queried at month 6 must return Validation error (Rec 17 item 2).
        let source = OasPathFlowSource::new(
            as_of,
            Some(vec![0.04, 0.04]),
            Some(vec![0.0, 0.0]),
            None,
            7.0,
            0.04,
            0.3,
        );
        let err = source
            .scenario_rates(&PoolFlowRequest {
                state: &mut state,
                instrument: &deal,
                pay_date: date!(2024 - 07 - 01),
                accrual_end: date!(2024 - 07 - 01),
                prev_date: date!(2024 - 04 - 01),
                seasoning: 3..6,
                months_per_period: 3.0,
                context: &MarketContext::new(),
            })
            .expect_err("out-of-horizon OAS payment month must error");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
    }
}
