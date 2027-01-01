use super::period_helpers::collateral_asset_rate_for_period;
use super::pool_flow_source::period_mortality;
use super::recovery::RecoveryFactor;
use super::state::SimulationState;
use crate::structured_credit::types::{
    AdvancingPolicy, CardPortfolioSpec, DealFees, DelinquencyModel, PoolState,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

use super::*;
use crate::structured_credit::utils::amortization::level_payment_per_unit;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;

/// AssetPool flow results for a single period.
pub(crate) struct PoolFlows {
    pub(super) interest: Money,
    pub(super) scheduled_principal: Money,
    pub(super) prepayment: Money,
    pub(super) default: Money,
    pub(super) recovery: Money,
    /// Collateral draws funded from this period's principal collections;
    /// the engine keeps this amount out of the waterfall. Draws funded from
    /// the reserve and unfunded draws are accumulated on the simulation state
    /// by `reserve::fund_collateral_draws`.
    pub(super) draw_from_principal: Money,
    /// Revolver repayments diverted to replenish the reserve toward its
    /// target; the engine keeps this amount out of the waterfall.
    pub(super) reserve_replenished: Money,
    /// Call/put redemption premium above par, treated as interest proceeds.
    pub(super) call_premium: Money,
    /// Below-par call/put redemption discount, kept separate from gross credit
    /// default and realized credit loss (Record 09 item 3).
    pub(super) redemption_discount: Money,
    /// Special-servicing workout and liquidation fees taken inside the pool
    /// flows; `interest` / `recovery` are already net of them.
    pub(super) special_servicing_fees: Money,
    /// Workouts as (contractual receipt date, recovery, defaulted par).
    /// The recovery queue takes the receipt date directly, without reversing a month shift.
    pub(super) workout_claims: Vec<(Date, Money, Money)>,
    /// Gross liquidation proceeds from NPL resolutions before carry costs (Rec 05 item 5).
    pub(super) npl_gross_proceeds: Money,
    /// Carry costs deducted on NPL resolutions (Rec 05 item 5).
    pub(super) npl_carry_costs: Money,
    /// Net principal shortfall on NPL liquidations (`liquidated - net_recovery`, Rec 05 item 5).
    pub(super) npl_net_shortfall: Money,
    /// Unpaid non-recoverable servicer advance residual kept separate from
    /// borrower arrears and reimbursable advance claims (Rec 04 item 5).
    pub(super) unpaid_advance_residual: Money,
}

impl PoolFlows {
    /// Zero flows in `currency`.
    pub(super) fn zero(currency: Currency) -> Self {
        let zero = Money::from((0_i64, currency));
        Self {
            interest: zero,
            scheduled_principal: zero,
            prepayment: zero,
            default: zero,
            recovery: zero,
            draw_from_principal: zero,
            reserve_replenished: zero,
            workout_claims: Vec::new(),
            call_premium: zero,
            redemption_discount: zero,
            special_servicing_fees: zero,
            npl_gross_proceeds: zero,
            npl_carry_costs: zero,
            npl_net_shortfall: zero,
            unpaid_advance_residual: zero,
        }
    }
}

/// Calculate all pool flows for the period.
///
/// Implements:
/// - M1: Scheduled amortization for amortizing assets (mortgages, auto, etc.)
/// - M3: Maturity/balloon payment when an asset reaches maturity
/// - m2: Sequential default → scheduled principal → prepay application
///   (Intex/Moody's Analytics & SIFMA convention: MDR on the BOP balance,
///   scheduled principal on the survivor, SMM on the remainder)
#[derive(Debug, Clone, Copy)]
pub(super) struct PoolFlowRates {
    pub(super) smm: f64,
    pub(super) mdr: f64,
    pub(super) recovery_rate: RecoveryFactor,
}

/// Per-asset monthly prepayment and default rates resolved from each dated
/// asset's own seasoning; empty (or `None` per asset) when the pool-level
/// rate applies.
#[derive(Debug, Clone, Default)]
pub(super) struct AssetSeasonedRates {
    /// Single-month mortality per asset.
    pub(super) smm: Vec<Option<f64>>,
    /// Monthly default rate per asset.
    pub(super) mdr: Vec<Option<f64>>,
}

impl AssetSeasonedRates {
    /// Apply scenario multipliers to every per-asset rate, clamping each
    /// scaled rate to `[0, cap]`. A `None` multiplier drops that channel's
    /// per-asset rates so the pool-level rate applies to every row.
    ///
    /// # Arguments
    ///
    /// * `smm_mult` - Factor on each asset's monthly prepayment rate.
    /// * `mdr_mult` - Factor on each asset's monthly default rate.
    /// * `cap` - Upper bound on a scaled monthly rate (decimal, below 1).
    pub(super) fn scaled(mut self, smm_mult: Option<f64>, mdr_mult: Option<f64>, cap: f64) -> Self {
        fn scale(rates: &mut Vec<Option<f64>>, mult: Option<f64>, cap: f64) {
            match mult {
                Some(mult) => rates
                    .iter_mut()
                    .flatten()
                    .for_each(|rate| *rate = (*rate * mult).clamp(0.0, cap)),
                None => rates.clear(),
            }
        }
        scale(&mut self.smm, smm_mult, cap);
        scale(&mut self.mdr, mdr_mult, cap);
        self
    }

    fn smm(&self, i: usize) -> Option<f64> {
        self.smm.get(i).copied().flatten()
    }

    fn mdr(&self, i: usize) -> Option<f64> {
        self.mdr.get(i).copied().flatten()
    }
}

/// Copula-resolved default outcome for one payment period.
///
/// Present only when the scenario default model is a copula; otherwise the
/// engine uses the legacy monthly-equivalent `PoolFlowRates::mdr`.
pub(super) enum PeriodDefaultOutcome<'a> {
    /// Per-name finite-pool simulation. Entry `k` of each slice describes the
    /// `k`-th still-performing asset (`!defaulted && balance > 0`) in the
    /// pool's intrinsic asset order.
    PerName {
        /// `true` ⇒ the asset defaults in full this period.
        defaults: &'a [bool],
        /// The recovery rate the asset realizes if it defaults this period,
        /// scattered idiosyncratically around the period systematic recovery.
        recoveries: &'a [f64],
    },

    /// LHP fast-path: a single **period-level** default rate (already
    /// aggregated over the period — *not* a monthly-equivalent rate) applied
    /// uniformly to every performing asset.
    PoolWidePeriodRate(f64),
}

/// Deal-level special-servicing fee terms applied inside the pool flows.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SpecialServicingFees {
    /// Workout fee as a decimal fraction of the P&I collected on specially
    /// serviced loans.
    pub(super) workout: f64,
    /// Liquidation fee as a decimal fraction of liquidation proceeds.
    pub(super) liquidation: f64,
}

impl SpecialServicingFees {
    /// Read the deal's fee schedule (`None` for a fee-free deal).
    pub(super) fn from_deal(fees: Option<&DealFees>) -> Self {
        Self {
            workout: fees.and_then(|f| f.workout_fee_pct).unwrap_or(0.0) / 100.0,
            liquidation: fees.and_then(|f| f.liquidation_fee_pct).unwrap_or(0.0) / 100.0,
        }
    }

    /// Split liquidation `proceeds` into `(net proceeds, fee)`.
    fn liquidation_split(self, proceeds: Money) -> Result<(Money, f64)> {
        let fee = proceeds.checked_mul_f64(self.liquidation.clamp(0.0, 1.0))?;
        Ok((proceeds.checked_sub(fee)?, fee.amount()))
    }
}

/// Write off `share` of asset `i`'s arrears and advances against a
/// charge-off. The written-off advances are reimbursed from the charge-off's
/// `proceeds` first; the shortfall is non-recoverable and is added to
/// `non_recoverable` when the policy reimburses it from pool collections
/// (otherwise the servicer absorbs it). Returns the proceeds net of the
/// reimbursement.
fn settle_charged_off_advances(
    pool_state: &mut PoolState,
    i: usize,
    share: f64,
    proceeds: Money,
    reimburse_from_collections: bool,
    non_recoverable: &mut f64,
) -> Result<Money> {
    let share = share.clamp(0.0, 1.0);
    if share <= 0.0 {
        return Ok(proceeds);
    }
    pool_state.arrears_interest[i] *= 1.0 - share;
    pool_state.arrears_principal[i] *= 1.0 - share;
    let written_off = pool_state.advances[i] * share;
    pool_state.advances[i] -= written_off;
    let reimbursed = proceeds.amount().max(0.0).min(written_off);
    if reimburse_from_collections {
        *non_recoverable += written_off - reimbursed;
    }
    proceeds.checked_sub(Money::from_model_value(reimbursed, proceeds.currency())?)
}

pub(super) struct RatedPoolFlowRequest<'a, 's> {
    pub(super) state: &'a mut SimulationState<'s>,
    pub(super) pay_date: Date,
    /// Unadjusted contractual end; payment may roll before maturity.
    pub(super) accrual_end: Date,
    pub(super) prev_date: Date,
    pub(super) months_per_period: f64,
    pub(super) context: &'a MarketContext,
    pub(super) rates: PoolFlowRates,
    /// Per-asset monthly rates from each dated asset's own seasoning
    /// (`None` entries and an empty vector fall back to `rates`).
    pub(super) asset_rates: AssetSeasonedRates,
    /// `Some` when the scenario default model is a copula (per-name or LHP);
    /// `None` for the legacy pool-wide MDR / deterministic path.
    pub(super) copula_outcome: Option<PeriodDefaultOutcome<'a>>,
    /// Roll-rate delinquency model, when the deal carries one.
    pub(super) delinquency: Option<&'a DelinquencyModel>,
    /// Card master-trust portfolio model, when the deal carries one.
    pub(super) card: Option<&'a CardPortfolioSpec>,
    /// Deal-level special-servicing fee terms.
    pub(super) special_servicing: SpecialServicingFees,
}

struct PoolFlowTotals {
    currency: Currency,
    half_minor_unit: f64,
    interest: Money,
    scheduled: Money,
    prepay: Money,
    default: Money,
    recovery: Money,
    workout_claims: Vec<(Date, Money, Money)>,
    special_servicing_fees: f64,
    /// Non-recoverable servicer advances to take off the top of this period's
    /// collections (only under `reimburse_from_collections`).
    non_recoverable_advances: f64,
    npl_gross_proceeds: Money,
    npl_carry_costs: Money,
    npl_net_shortfall: Money,
    reimburse_from_collections: bool,
    special_servicing: SpecialServicingFees,
}

impl PoolFlowTotals {
    fn new(
        currency: Currency,
        delinquency: Option<&DelinquencyModel>,
        special_servicing: SpecialServicingFees,
    ) -> Self {
        let zero = Money::from((0_i64, currency));
        Self {
            currency,
            half_minor_unit: 0.5 * 10_f64.powi(-i32::from(currency.decimals())),
            interest: zero,
            scheduled: zero,
            prepay: zero,
            default: zero,
            recovery: zero,
            workout_claims: Vec::new(),
            special_servicing_fees: 0.0,
            non_recoverable_advances: 0.0,
            npl_gross_proceeds: zero,
            npl_carry_costs: zero,
            npl_net_shortfall: zero,
            reimburse_from_collections: matches!(
                delinquency.map(|model| model.advancing),
                Some(AdvancingPolicy::PrincipalAndInterest {
                    reimburse_from_collections: true,
                    ..
                })
            ),
            special_servicing,
        }
    }

    fn book_default_and_recovery(&mut self, default_amt: f64, recovery_amt: Money) -> Result<()> {
        if default_amt != 0.0 {
            self.default = self
                .default
                .checked_add(Money::from_model_value(default_amt, self.currency)?)?;
        }
        self.recovery = self.recovery.checked_add(recovery_amt)?;
        Ok(())
    }

    fn into_pool_flows(self, unpaid_advance_residual: f64) -> Result<PoolFlows> {
        Ok(PoolFlows {
            interest: self.interest,
            scheduled_principal: self.scheduled,
            prepayment: self.prepay,
            default: self.default,
            recovery: self.recovery,
            workout_claims: self.workout_claims,
            special_servicing_fees: if self.special_servicing_fees == 0.0 {
                Money::zero(self.currency)
            } else {
                Money::from_model_value(self.special_servicing_fees, self.currency)?
            },
            npl_gross_proceeds: self.npl_gross_proceeds,
            npl_carry_costs: self.npl_carry_costs,
            npl_net_shortfall: self.npl_net_shortfall,
            unpaid_advance_residual: if unpaid_advance_residual <= 0.0 {
                Money::zero(self.currency)
            } else {
                Money::from_model_value(unpaid_advance_residual, self.currency)?
            },
            ..PoolFlows::zero(self.currency)
        })
    }
}

struct DelinquencyStep {
    outcome: super::delinquency::PeriodOutcome,
    performing_bop: f64,
    delinquent_bop: f64,
    performing_after: f64,
    charged_share: f64,
}

fn validate_per_name_lengths(
    state: &SimulationState<'_>,
    per_name_outcome: Option<(&[bool], &[f64])>,
    pay_date: Date,
) -> Result<()> {
    let Some((mask, recoveries)) = per_name_outcome else {
        return Ok(());
    };
    let performing = (0..state.pool_state.len())
        .filter(|&i| state.pool_state.balances[i] > 0.0 && !state.pool_state.defaulted[i])
        .count();
    if mask.len() != performing {
        return Err(finstack_quant_core::Error::Validation(format!(
            "per-name copula default mask is misaligned with the asset \
             loop: mask carries {} entries but {} assets are performing \
             at period start (pay_date {})",
            mask.len(),
            performing,
            pay_date,
        )));
    }
    // The recovery slice is built name-aligned with the default mask in
    // the same period; guard the invariant so a future regression cannot
    // silently mis-pair recoveries with defaults.
    if recoveries.len() != mask.len() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "per-name recovery slice ({} entries) is misaligned with the \
             default mask ({} entries) at pay_date {}",
            recoveries.len(),
            mask.len(),
            pay_date,
        )));
    }
    Ok(())
}

/// Resolve an NPL/RPL loan on or after its liquidation resolution date
/// (literal `resolution_date` or `months_to_resolution` from the explicit
/// `anchor`), recording gross proceeds, carry costs, net recovery, and net
/// principal shortfall separately (Record 05 items 1 & 5).
fn resolve_npl_asset(
    state: &mut SimulationState<'_>,
    i: usize,
    balance: f64,
    pay_date: Date,
    totals: &mut PoolFlowTotals,
) -> Result<()> {
    let Some(spec) = state.pool_state.liquidation[i] else {
        return Ok(());
    };
    let resolution_date = match spec.resolution_date {
        Some(date) => date,
        None => {
            let months = super::period_helpers::months_i32(
                spec.months_to_resolution,
                "liquidation resolution months",
            )?;
            let anchor = match spec.anchor {
                crate::structured_credit::types::NplResolutionAnchor::Acquisition => {
                    state.pool_state.acquisition_dates[i].unwrap_or(state.closing_date)
                }
                crate::structured_credit::types::NplResolutionAnchor::Closing => state.closing_date,
            };
            anchor.add_months(months)?
        }
    };
    if pay_date < resolution_date {
        return Ok(());
    }
    state.pool_state.liquidation[i] = None;
    let liquidated = balance * (1.0 - spec.reperformance_prob.clamp(0.0, 1.0));
    let liquidated_money = Money::from_model_value(liquidated, totals.currency)?;
    let gross_proceeds = liquidated_money.checked_mul_f64(spec.gross_proceeds_fraction())?;
    let carry_costs = liquidated_money.checked_mul_f64(spec.carry_cost_fraction())?;
    let proceeds = liquidated_money.checked_mul_f64(spec.net_proceeds_fraction())?;
    let net_shortfall = liquidated_money.checked_sub(proceeds)?;
    totals.npl_gross_proceeds = totals.npl_gross_proceeds.checked_add(gross_proceeds)?;
    totals.npl_carry_costs = totals.npl_carry_costs.checked_add(carry_costs)?;
    totals.npl_net_shortfall = totals.npl_net_shortfall.checked_add(net_shortfall)?;
    totals.book_default_and_recovery(liquidated, proceeds)?;
    if liquidated > 0.0 {
        totals
            .workout_claims
            .push((pay_date, proceeds, liquidated_money));
    }
    let reperforming = balance - liquidated;
    if reperforming <= balance * 1e-10 {
        state.pool_state.defaulted[i] = true;
        state.pool_state.balances[i] = 0.0;
        return Ok(());
    }
    state.pool_state.balances[i] = reperforming;
    state.pool_state.level_payments[i] = None;
    if let Some(rate) = spec.modified_rate {
        state.pool_state.rates[i] = rate;
        state.pool_state.spread_bp[i] = None;
        state.pool_state.curve_indices[i] = None;
    }
    Ok(())
}

/// Settle a matured asset: charge off remaining delinquent balances, process
/// balloon workout/extension specs, and book the balloon principal payment.
fn settle_matured_asset(
    state: &mut SimulationState<'_>,
    i: usize,
    balance_after_default: f64,
    has_delinquency: bool,
    asset_recovery_rate: RecoveryFactor,
    pay_date: Date,
    totals: &mut PoolFlowTotals,
) -> Result<()> {
    // Balances still delinquent at maturity never pay: charge them off
    // (with recovery) and pay the performing balance as the balloon.
    let matured_delinquent = if has_delinquency {
        let buckets = &mut state.pool_state.delinquent[i];
        let amount = super::delinquency::delinquent_balance(buckets);
        buckets.iter_mut().for_each(|bucket| *bucket = 0.0);
        amount.min(balance_after_default)
    } else {
        0.0
    };
    if matured_delinquent > 0.0 {
        state.pool_state.special_serviced[i] = true;
        let (matured_recovery, liquidation_fee) =
            totals
                .special_servicing
                .liquidation_split(asset_recovery_rate.proceeds(Money::from_model_value(
                    matured_delinquent,
                    totals.currency,
                )?)?)?;
        totals.special_servicing_fees += liquidation_fee;
        // Everything still delinquent charges off: its arrears and
        // the advances on them are written off against the proceeds.
        let matured_recovery = settle_charged_off_advances(
            &mut state.pool_state,
            i,
            1.0,
            matured_recovery,
            totals.reimburse_from_collections,
            &mut totals.non_recoverable_advances,
        )?;
        totals.book_default_and_recovery(matured_delinquent, matured_recovery)?;
    }
    // Balloon: the loss share defaults into a workout, the extension
    // share is extended at the extension coupon and pays at the
    // extended maturity, and the rest pays as the balloon.
    let performing_at_maturity = balance_after_default - matured_delinquent;
    let (extended, workout) = match state.pool_state.balloon[i].take() {
        Some(spec) if spec.extension_prob > 0.0 || spec.loss_prob > 0.0 => {
            let extension_prob = spec.extension_prob.clamp(0.0, 1.0);
            let workout = performing_at_maturity * spec.loss_prob.clamp(0.0, 1.0);
            if workout > 0.0 {
                // A balloon loss enters special servicing; the
                // liquidation fee comes out of the workout proceeds.
                state.pool_state.special_serviced[i] = true;
                let (recovery, liquidation_fee) = totals.special_servicing.liquidation_split(
                    RecoveryFactor::Severity(spec.severity_pct / 100.0)
                        .proceeds(Money::from_model_value(workout, totals.currency)?)?,
                )?;
                totals.special_servicing_fees += liquidation_fee;
                // The contract uses the deal lag when no separate workout term applies.
                let lag = if spec.workout_months == 0 {
                    state.recovery_lag_months
                } else {
                    spec.workout_months
                };
                let claim_date = pay_date
                    .add_months(super::period_helpers::months_i32(lag, "workout months")?)?;
                totals.book_default_and_recovery(workout, recovery)?;
                totals.workout_claims.push((
                    claim_date,
                    recovery,
                    Money::from_model_value(workout, totals.currency)?,
                ));
            }
            let extended = performing_at_maturity * extension_prob;
            if extended > 0.0 {
                // Keep extended balloon par in its own separate cohort row so
                // the original loan's contractual maturity and terms stay intact
                // (Record 06 item 1).
                let extended_maturity = state.pool_state.maturities[i].add_months(
                    super::period_helpers::months_i32(spec.extension_months, "extension months")?,
                )?;
                let mut cohort = state.pool.assets[i].clone();
                cohort.id = format!("{}-EXT", cohort.id).into();
                cohort.balance = Money::from_model_value(extended, totals.currency)?;
                cohort.maturity = extended_maturity;
                cohort.balloon = None;
                cohort.defaulted = false;
                cohort.delinquency_buckets = None;
                cohort.arrears_interest = None;
                cohort.arrears_principal = None;
                cohort.advances = None;
                if let Some(extension_rate) = spec.extension_rate {
                    cohort.rate = extension_rate;
                    cohort.spread_bp = None;
                    cohort.forward_curve_id = None;
                }
                if let Some(io) = cohort.io_months.as_mut() {
                    *io = io.saturating_add(spec.extension_months);
                }
                let scaled_payment =
                    state.pool_state.level_payments[i].map(|payment| payment * extension_prob);
                cohort.contractual_payment = scaled_payment
                    .map(|p| Money::from_model_value(p, totals.currency))
                    .transpose()?;
                let rate_floor = state.pool_state.rate_floors[i];
                let special_serviced_flag = state.pool_state.special_serviced[i];
                state.pool_state.push_asset(&cohort, rate_floor);
                let new_idx = state.pool_state.len() - 1;
                state.pool_state.special_serviced[new_idx] = special_serviced_flag;
                state.pool_state.level_payments[new_idx] = scaled_payment;
                state.pool.to_mut().assets.push(cohort);
            }
            (extended, workout)
        }
        _ => (0.0, 0.0),
    };
    let balloon =
        Money::from_model_value(performing_at_maturity - extended - workout, totals.currency)?;
    if !balloon.amount_decimal().is_zero() {
        totals.scheduled = totals.scheduled.checked_add(balloon)?;
    }
    state.pool_state.balances[i] = 0.0;
    Ok(())
}

struct ScheduledPrincipalCtx<'a> {
    rate: f64,
    balance: f64,
    performing_after: f64,
    attrition_frac: f64,
    period_smm: f64,
    prev_date: Date,
    accrual_end: Date,
    months_per_period: f64,
    half_minor_unit: f64,
    delinquency_model: Option<&'a DelinquencyModel>,
    delinquency: Option<&'a DelinquencyStep>,
}

/// Level-pay scheduled principal for asset `i`, retiring sub-half-minor-unit
/// floating-point residues.
fn scheduled_principal_for_asset(
    state: &mut SimulationState<'_>,
    i: usize,
    ctx: ScheduledPrincipalCtx<'_>,
) -> Result<f64> {
    let scheduled_principal = if state.pool_state.is_amortizing[i] {
        if !ctx.rate.is_finite() || ctx.rate <= -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "invalid amortization rate for pool asset '{}': {}",
                state.pool_state.ids[i], ctx.rate
            )));
        }
        // Nominal periodic rate `rate × months/12` (US mortgage convention;
        // matches mbs_passthrough/pricer.rs `wac / 12.0`).
        let period_rate = ctx.rate * ctx.months_per_period / 12.0;
        if !period_rate.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "invalid amortization math for pool asset '{}': rate={}, period_rate={period_rate}",
                state.pool_state.ids[i], ctx.rate
            )));
        }

        // Resolve the frozen contractual level payment, computing it once
        // on the first period the asset amortizes (period-native math:
        // level_payment = P * r_p / (1 − (1+r_p)^−n_p)).
        let months_per_period_u32 = ctx.months_per_period.round().max(1.0) as u32;
        let origination = state.pool_state.origination_dates[i].unwrap_or(state.closing_date);
        let age_months = if origination < ctx.prev_date {
            origination.months_until(ctx.prev_date)?
        } else {
            0
        };
        let remaining_months = if ctx.accrual_end < state.pool_state.maturities[i] {
            ctx.accrual_end
                .months_until(state.pool_state.maturities[i])?
        } else {
            0
        };
        let remaining_periods_f64 = f64::from(
            crate::structured_credit::utils::amortization::remaining_schedule_periods(
                age_months,
                state.pool_state.amortization_term_months[i],
                remaining_months,
                months_per_period_u32,
            ),
        );
        let in_io_window = state.pool_state.io_months[i].is_some_and(|io| age_months < io);
        if in_io_window {
            0.0
        } else {
            let level_payment = match state.pool_state.level_payments[i] {
                Some(lp) => lp,
                None => {
                    let lp =
                        ctx.balance * level_payment_per_unit(period_rate, remaining_periods_f64);
                    if !lp.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "invalid level payment for pool asset '{}': {lp}",
                            state.pool_state.ids[i]
                        )));
                    }
                    state.pool_state.level_payments[i] = Some(lp);
                    lp
                }
            };

            let mut surviving_payment = level_payment * (1.0 - ctx.attrition_frac);
            if let (Some(_model), Some(dlq)) = (ctx.delinquency_model, ctx.delinquency) {
                let per_unit = if dlq.performing_bop > 0.0 {
                    level_payment / dlq.performing_bop
                } else {
                    level_payment_per_unit(period_rate, remaining_periods_f64)
                };
                surviving_payment += dlq.outcome.cured * per_unit;
                // Modified balances are carved into their own separate expected
                // cohort (Record 04 item 4), so they do not blend into the
                // unmodified asset's level payment.
            }

            // `period_smm` scales the payment PERSISTED for future periods, not
            // the one used for this period's scheduled principal (SIFMA/BMA pool
            // convention: defaults off BOP balance, prepayments off survivor).
            state.pool_state.level_payments[i] =
                Some(surviving_payment * (1.0 - ctx.period_smm).clamp(0.0, 1.0));

            (surviving_payment - ctx.performing_after * period_rate)
                .max(0.0)
                .min(ctx.performing_after)
        }
    } else {
        0.0
    };
    let residue = ctx.performing_after - scheduled_principal;
    Ok(
        if scheduled_principal > 0.0 && residue > 0.0 && residue < ctx.half_minor_unit {
            ctx.performing_after
        } else {
            scheduled_principal
        },
    )
}

struct ArrearsAdvanceCtx<'a> {
    model: &'a DelinquencyModel,
    dlq: &'a DelinquencyStep,
    rate: f64,
    accrual_factor: f64,
    scheduled_principal: f64,
}

/// Update P&I arrears on cures/modifications, reimburse servicer advances, and
/// record new recoverable advances. Modified balances are carved into separate
/// expected cohorts in `calculate_pool_flows_with_rates` (Record 04 item 4).
fn settle_delinquency_arrears_and_advances(
    pool_state: &mut PoolState,
    i: usize,
    ctx: ArrearsAdvanceCtx<'_>,
    totals: &mut PoolFlowTotals,
) -> Result<f64> {
    let dlq = ctx.dlq;
    let missed_interest = dlq.delinquent_bop * ctx.rate * ctx.accrual_factor;
    let missed_principal = if dlq.performing_after > 0.0 {
        ctx.scheduled_principal * dlq.delinquent_bop / dlq.performing_after
    } else {
        0.0
    };
    let before = dlq.delinquent_bop + dlq.outcome.entered;
    let survivor = 1.0 - dlq.charged_share;
    let share_of_survivor = |amount: f64| {
        if before > 0.0 && survivor > 0.0 {
            (amount / before / survivor).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let cured_share = share_of_survivor(dlq.outcome.cured);
    let modified_share = share_of_survivor(dlq.outcome.modified);
    pool_state.arrears_interest[i] += missed_interest;
    pool_state.arrears_principal[i] += missed_principal;
    let repaid_interest = pool_state.arrears_interest[i] * cured_share;
    let repaid_principal = pool_state.arrears_principal[i] * cured_share;
    let kept = (1.0 - cured_share - modified_share).max(0.0);
    pool_state.arrears_interest[i] *= kept;
    pool_state.arrears_principal[i] *= kept;
    let repaid = repaid_interest + repaid_principal;
    let reimbursed = repaid.min(pool_state.advances[i]);
    pool_state.advances[i] -= reimbursed;
    let to_trust = repaid - reimbursed;
    if to_trust > 0.0 {
        let interest_part = to_trust * repaid_interest / repaid;
        totals.interest = totals
            .interest
            .checked_add(Money::from_model_value(interest_part, totals.currency)?)?;
        totals.scheduled = totals.scheduled.checked_add(Money::from_model_value(
            to_trust - interest_part,
            totals.currency,
        )?)?;
    }
    if let AdvancingPolicy::PrincipalAndInterest {
        recoverability_cap_pct,
        ..
    } = ctx.model.advancing
    {
        let delinquent_after = super::delinquency::delinquent_balance(&pool_state.delinquent[i]);
        // Appraisal reduction (ASER) cuts eligible interest advances without
        // altering borrower contractual dues or gross par (Record 06 item 3).
        let appraisal_factor = 1.0 - pool_state.appraisal_reduction[i].clamp(0.0, 1.0);
        let eligible_interest = missed_interest * appraisal_factor;
        let eligible_missed = eligible_interest + missed_principal;
        let room =
            (recoverability_cap_pct / 100.0 * delinquent_after - pool_state.advances[i]).max(0.0);
        let advanced = eligible_missed.min(room);
        if advanced > 0.0 && eligible_missed > 0.0 {
            let advanced_interest = advanced * eligible_interest / eligible_missed;
            totals.interest = totals
                .interest
                .checked_add(Money::from_model_value(advanced_interest, totals.currency)?)?;
            totals.scheduled = totals.scheduled.checked_add(Money::from_model_value(
                advanced - advanced_interest,
                totals.currency,
            )?)?;
            pool_state.advances[i] += advanced;
        }
    }
    Ok(repaid_principal)
}

pub(super) fn calculate_pool_flows_with_rates(
    request: RatedPoolFlowRequest<'_, '_>,
) -> Result<PoolFlows> {
    let state = request.state;
    let currency = state.currency;
    let mut totals = PoolFlowTotals::new(currency, request.delinquency, request.special_servicing);
    let mut last_accrual: Option<(finstack_quant_core::dates::DayCount, Date, f64)> = None;

    // Compound the monthly-equivalent SMM/MDR across the payment period.
    let global_period_smm = period_mortality(request.rates.smm, request.months_per_period);
    let global_period_mdr = period_mortality(request.rates.mdr, request.months_per_period);

    // Pre-resolve all curves
    let mut resolved_curves = Vec::with_capacity(state.pool_state.unique_curves.len());
    for idx_str in state.pool_state.unique_curves.iter() {
        resolved_curves.push(request.context.get_forward(idx_str)?);
    }

    let (per_name_outcome, lhp_period_rate) = match &request.copula_outcome {
        Some(PeriodDefaultOutcome::PerName {
            defaults,
            recoveries,
        }) => (Some((*defaults, *recoveries)), None),
        Some(PeriodDefaultOutcome::PoolWidePeriodRate(rate)) => {
            finstack_quant_core::validation::validate_f64_unit_interval(
                *rate,
                "conditional fraction",
            )?;
            (None, Some(*rate))
        }
        None => (None, None),
    };
    let mut alive_idx = 0usize;
    let n = state.pool_state.len();
    validate_per_name_lengths(state, per_name_outcome, request.pay_date)?;

    for i in 0..n {
        let balance = state.pool_state.balances[i];
        if balance <= 0.0 {
            continue;
        }
        let card_base = request
            .card
            .and(state.card_flow_base.as_ref())
            .and_then(|base| base.get(i).copied());

        if state.pool_state.liquidation[i].is_some() {
            resolve_npl_asset(state, i, balance, request.pay_date, &mut totals)?;
            continue;
        }
        if state.pool_state.defaulted[i] {
            continue;
        }

        // Card master trusts run gross collections on a monthly collection grid
        // with interim replenishment (even on quarterly distribution cadence;
        // Record 07 item 1).
        if let Some(card) = request.card
            && state.pool_state.mdr_overrides[i].is_none()
            && state.pool_state.smm_overrides[i].is_none()
        {
            let monthly_charge_off =
                period_mortality(card.charge_off_rate.clamp(0.0, 1.0), 1.0 / 12.0);
            let monthly_payment = card.monthly_payment_rate.clamp(0.0, 1.0);
            let whole_months = request.months_per_period.floor().max(0.0) as u32;
            let frac_month = (request.months_per_period - f64::from(whole_months)).max(0.0);
            let total_accrual = state.pool_state.day_counts[i].year_fraction(
                request.prev_date,
                state.pool_state.maturities[i].min(request.accrual_end),
                DayCountContext::default(),
            )?;
            let per_month_accrual = if request.months_per_period > 0.0 {
                total_accrual / request.months_per_period
            } else {
                0.0
            };
            let is_revolving = card_base.is_none();
            let mut running_base = card_base.unwrap_or(balance);
            let mut running_investor = balance;
            let mut card_interest = 0.0_f64;
            let mut card_default = 0.0_f64;
            let mut card_principal = 0.0_f64;
            let mut final_revolving_principal = 0.0_f64;

            let step_card_month =
                |step_frac: f64,
                 running_base: &mut f64,
                 running_investor: &mut f64,
                 card_interest: &mut f64,
                 card_default: &mut f64,
                 card_principal: &mut f64,
                 final_revolving_principal: &mut f64| {
                    if *running_investor <= 0.0 || *running_base <= 0.0 || step_frac <= 0.0 {
                        return;
                    }
                    let m_co = period_mortality(monthly_charge_off, step_frac);
                    let m_pay = period_mortality(monthly_payment, step_frac);
                    let open = *running_base;
                    let fc = open
                        * card.portfolio_yield
                        * (per_month_accrual * step_frac)
                        * (1.0 - 0.5 * m_co);
                    let def = (open * m_co).min(*running_investor);
                    let prin_base = if is_revolving {
                        (open - def).max(0.0)
                    } else {
                        open
                    };
                    let prin = (prin_base * m_pay).min((*running_investor - def).max(0.0));
                    *card_interest += fc;
                    *card_default += def;
                    *card_principal += prin;
                    *final_revolving_principal = prin;
                    if is_revolving {
                        // Revolving period replenishes principal collections between
                        // monthly collection dates while charge-offs reduce par.
                        *running_base = (*running_base - def).max(0.0);
                        *running_investor = (*running_investor - def).max(0.0);
                    } else {
                        // Fixed-allocation amortization keeps level trust flow base
                        // while investor principal amortizes by default + principal.
                        *running_investor = (*running_investor - def - prin).max(0.0);
                    }
                };

            for _ in 0..whole_months {
                step_card_month(
                    1.0,
                    &mut running_base,
                    &mut running_investor,
                    &mut card_interest,
                    &mut card_default,
                    &mut card_principal,
                    &mut final_revolving_principal,
                );
            }
            if frac_month > 1e-12 {
                step_card_month(
                    frac_month,
                    &mut running_base,
                    &mut running_investor,
                    &mut card_interest,
                    &mut card_default,
                    &mut card_principal,
                    &mut final_revolving_principal,
                );
            }
            let fc_money = Money::from_model_value(card_interest, currency)?;
            if !fc_money.amount_decimal().is_zero() {
                totals.interest = totals.interest.checked_add(fc_money)?;
            }
            let asset_recovery_rate = state.pool_state.recovery_rates[i]
                .map(RecoveryFactor::Rate)
                .unwrap_or(request.rates.recovery_rate);
            let rec_money =
                asset_recovery_rate.proceeds(Money::from_model_value(card_default, currency)?)?;
            totals.book_default_and_recovery(card_default, rec_money)?;
            // During revolving on a multi-month distribution cadence, interim
            // monthly principal collections have already replenished within the
            // monthly loop; expose the final sub-month's principal to Step 3 so
            // recycling restores `running_investor` exactly without double-adding.
            let reported_principal = if is_revolving {
                final_revolving_principal
            } else {
                card_principal
            };
            let prin_money = Money::from_model_value(reported_principal, currency)?;
            if !prin_money.amount_decimal().is_zero() {
                totals.prepay = totals.prepay.checked_add(prin_money)?;
            }
            if request.accrual_end >= state.pool_state.maturities[i] {
                if running_investor > 0.0 {
                    let balloon = Money::from_model_value(running_investor, currency)?;
                    totals.scheduled = totals.scheduled.checked_add(balloon)?;
                }
                state.pool_state.balances[i] = 0.0;
            } else {
                let end_bal = if is_revolving {
                    (running_investor - final_revolving_principal).max(0.0)
                } else {
                    running_investor.max(0.0)
                };
                state.pool_state.balances[i] = end_bal;
            }
            continue;
        }

        let per_name_claim = per_name_outcome.map(|(mask, recoveries)| {
            let defaulted = mask[alive_idx];
            let recovery = recoveries[alive_idx];
            alive_idx += 1;
            (defaulted, recovery)
        });

        let period_mdr = if let Some(mdr) = state.pool_state.mdr_overrides[i] {
            period_mortality(mdr, request.months_per_period)
        } else if let Some((defaulted, _)) = per_name_claim {
            if defaulted { 1.0 } else { 0.0 }
        } else if let Some(rate) = lhp_period_rate {
            rate
        } else if let Some(mdr) = request.asset_rates.mdr(i) {
            period_mortality(mdr, request.months_per_period)
        } else {
            global_period_mdr
        };
        let period_mdr = match (request.card, state.pool_state.mdr_overrides[i]) {
            (Some(card), None) => period_mortality(
                card.charge_off_rate.clamp(0.0, 1.0),
                request.months_per_period / 12.0,
            ),
            _ => period_mdr,
        };
        let serviced_bop = state.pool_state.special_serviced[i];

        // 1. Interest -- computed first so matured assets still pay their final coupon
        let rate = if let Some(curve_idx) = state.pool_state.curve_indices[i] {
            collateral_asset_rate_for_period(
                resolved_curves[curve_idx].as_ref(),
                request.context,
                request.prev_date,
                period_helpers::CollateralCoupon::for_row(&state.pool_state, i)?,
                state.floating_rate_shift,
                state.valuation_date,
            )?
        } else {
            state.pool_state.rates[i]
        };
        let rate = state.pool_state.rate_floors[i].map_or(rate, |floor| rate.max(floor));
        let rate = request.card.map_or(rate, |card| card.portfolio_yield);

        let interest_end = state.pool_state.maturities[i].min(request.accrual_end);
        let day_count = state.pool_state.day_counts[i];
        let accrual_factor = match last_accrual {
            Some((cached_day_count, cached_end, cached_af))
                if cached_day_count == day_count && cached_end == interest_end =>
            {
                cached_af
            }
            _ => {
                let af = day_count.year_fraction(
                    request.prev_date,
                    interest_end,
                    DayCountContext::default(),
                )?;
                last_accrual = Some((day_count, interest_end, af));
                af
            }
        };

        let mut delinquent_bop = 0.0_f64;
        let mut performing_bop = balance;
        let delinquency_roll = request.delinquency.map(|model| {
            let buckets = &mut state.pool_state.delinquent[i];
            if buckets.len() != model.buckets() {
                buckets.resize(model.buckets(), 0.0);
            }
            delinquent_bop = super::delinquency::delinquent_balance(buckets);
            performing_bop = (balance - delinquent_bop).max(0.0);
            let mut performing = performing_bop;
            let months = request.months_per_period.round().max(1.0) as u32;
            let monthly_entry = model.entry_rate.unwrap_or_else(|| {
                period_mortality(period_mdr.clamp(0.0, 1.0), 1.0 / f64::from(months))
            });
            let outcome = super::delinquency::roll_period(
                buckets,
                &mut performing,
                monthly_entry,
                months,
                model,
            );
            (outcome, performing)
        });
        let attrition_frac = match &delinquency_roll {
            Some((outcome, _)) if performing_bop > 0.0 => {
                (outcome.entered / performing_bop).clamp(0.0, 1.0)
            }
            Some(_) => 0.0,
            None => period_mdr,
        };
        let default_accrual_haircut = 1.0 - 0.5 * attrition_frac.clamp(0.0, 1.0);
        let interest_base = card_base.unwrap_or(performing_bop);
        let interest = Money::from_model_value(
            interest_base * rate * accrual_factor * default_accrual_haircut,
            currency,
        )?;
        if !interest.amount_decimal().is_zero() {
            totals.interest = totals.interest.checked_add(interest)?;
        }

        // 2. Default on beginning-of-period balance
        let default_amt = match &delinquency_roll {
            Some((outcome, _)) => outcome.charged_off,
            None => (card_base.unwrap_or(balance) * period_mdr).min(balance),
        };
        let balance_after_default = balance - default_amt;
        let performing_after = match &delinquency_roll {
            Some((_, performing)) => performing.clamp(0.0, balance_after_default),
            None => balance_after_default,
        };
        let asset_recovery_rate = state.pool_state.recovery_rates[i]
            .map(RecoveryFactor::Rate)
            .unwrap_or(match per_name_claim {
                Some((_, recovery)) => RecoveryFactor::Rate(recovery),
                None => request.rates.recovery_rate,
            });
        if default_amt > 0.0 {
            state.pool_state.special_serviced[i] = true;
        }
        let (recovery_amt, liquidation_fee) = totals.special_servicing.liquidation_split(
            asset_recovery_rate.proceeds(Money::from_model_value(default_amt, totals.currency)?)?,
        )?;
        totals.special_servicing_fees += liquidation_fee;
        let charged_share = match &delinquency_roll {
            Some((outcome, _)) => {
                let before = delinquent_bop + outcome.entered;
                if before > 0.0 {
                    (outcome.charged_off / before).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
            None => 0.0,
        };
        let recovery_amt = settle_charged_off_advances(
            &mut state.pool_state,
            i,
            charged_share,
            recovery_amt,
            totals.reimburse_from_collections,
            &mut totals.non_recoverable_advances,
        )?;
        totals.book_default_and_recovery(default_amt, recovery_amt)?;

        let delinquency = delinquency_roll.map(|(outcome, _)| DelinquencyStep {
            outcome,
            performing_bop,
            delinquent_bop,
            performing_after,
            charged_share,
        });

        if default_amt >= balance * (1.0 - 1e-10) {
            state.pool_state.defaulted[i] = true;
            state.pool_state.balances[i] = 0.0;
            if delinquency.is_some() {
                state.pool_state.delinquent[i]
                    .iter_mut()
                    .for_each(|bucket| *bucket = 0.0);
                state.pool_state.arrears_interest[i] = 0.0;
                state.pool_state.arrears_principal[i] = 0.0;
                state.pool_state.advances[i] = 0.0;
            }
            continue;
        }

        if request.accrual_end >= state.pool_state.maturities[i] {
            settle_matured_asset(
                state,
                i,
                balance_after_default,
                delinquency.is_some(),
                asset_recovery_rate,
                request.pay_date,
                &mut totals,
            )?;
            continue;
        }

        // 3. Scheduled principal on post-default survivor
        let period_smm = if let Some(smm) = state.pool_state.smm_overrides[i] {
            period_mortality(smm, request.months_per_period)
        } else if let Some(smm) = request.asset_rates.smm(i) {
            period_mortality(smm, request.months_per_period)
        } else {
            global_period_smm
        };
        let period_smm = request.card.map_or(period_smm, |card| {
            period_mortality(
                card.monthly_payment_rate.clamp(0.0, 1.0),
                request.months_per_period,
            )
        });
        let scheduled_principal = scheduled_principal_for_asset(
            state,
            i,
            ScheduledPrincipalCtx {
                rate,
                balance,
                performing_after,
                attrition_frac,
                period_smm,
                prev_date: request.prev_date,
                accrual_end: request.accrual_end,
                months_per_period: request.months_per_period,
                half_minor_unit: totals.half_minor_unit,
                delinquency_model: request.delinquency,
                delinquency: delinquency.as_ref(),
            },
        )?;

        let (open_cached, after_scheduled_cached) = if scheduled_principal != 0.0 {
            let open = Money::from_model_value(balance_after_default, currency)?;
            let after_scheduled =
                Money::from_model_value(balance_after_default - scheduled_principal, currency)?;
            totals.scheduled = totals
                .scheduled
                .checked_add(open.checked_sum_exact([after_scheduled.checked_neg()])?)?;
            (Some(open), Some(after_scheduled))
        } else {
            (None, None)
        };

        let cured_arrears_principal =
            if let (Some(model), Some(dlq)) = (request.delinquency, delinquency.as_ref()) {
                settle_delinquency_arrears_and_advances(
                    &mut state.pool_state,
                    i,
                    ArrearsAdvanceCtx {
                        model,
                        dlq,
                        rate,
                        accrual_factor,
                        scheduled_principal,
                    },
                    &mut totals,
                )?
            } else {
                0.0
            };

        // 4. Prepayment on post-scheduled remainder
        let balance_after_sched = performing_after - scheduled_principal;
        let locked_out = state.pool_state.prepayment_penalty[i]
            .as_ref()
            .is_some_and(|penalty| penalty.locks_out(request.pay_date));
        let prepay_amt = if locked_out {
            0.0
        } else {
            (card_base.unwrap_or(balance_after_sched) * period_smm).min(balance_after_sched)
        };
        let balance_after_prepay = balance_after_default - scheduled_principal - prepay_amt;
        if prepay_amt != 0.0 {
            let after_scheduled = match after_scheduled_cached {
                Some(m) => m,
                None => match open_cached {
                    Some(m) if scheduled_principal == 0.0 => m,
                    _ => Money::from_model_value(
                        balance_after_default - scheduled_principal,
                        currency,
                    )?,
                },
            };
            let after_prepay = Money::from_model_value(balance_after_prepay, currency)?;
            totals.prepay = totals
                .prepay
                .checked_add(after_scheduled.checked_sum_exact([after_prepay.checked_neg()])?)?;
        }
        if prepay_amt > 0.0
            && let Some(penalty) = &state.pool_state.prepayment_penalty[i]
            && penalty.active_on(request.pay_date, state.pool_state.maturities[i])
        {
            let curve = match penalty.discount_curve_id() {
                Some(id) => Some(request.context.get_discount(id.as_str())?),
                None => None,
            };
            let premium = penalty.premium(
                prepay_amt,
                rate,
                request.pay_date,
                state.pool_state.maturities[i],
                curve.as_deref(),
            )?;
            if premium > 0.0 {
                totals.interest = totals
                    .interest
                    .checked_add(Money::from_model_value(premium, currency)?)?;
            }
        }
        if serviced_bop && totals.special_servicing.workout > 0.0 {
            let scheduled_collected = match (open_cached, after_scheduled_cached) {
                (Some(open), Some(after)) => {
                    open.checked_sum_exact([after.checked_neg()])?.amount()
                }
                _ => scheduled_principal,
            };
            let collected = interest.amount() + scheduled_collected + prepay_amt;
            let fee = collected.max(0.0) * totals.special_servicing.workout.clamp(0.0, 1.0);
            let from_interest = fee.min(interest.amount().max(0.0));
            let rem = fee - from_interest;
            let from_scheduled = rem.min(scheduled_collected.max(0.0));
            let from_prepay = (rem - from_scheduled).min(prepay_amt.max(0.0));
            totals.interest = totals
                .interest
                .checked_sub(Money::from_model_value(from_interest, currency)?)?;
            totals.scheduled = totals
                .scheduled
                .checked_sub(Money::from_model_value(from_scheduled, currency)?)?;
            totals.prepay = totals
                .prepay
                .checked_sub(Money::from_model_value(from_prepay, currency)?)?;
            totals.special_servicing_fees += fee;
        }

        let modified_carve_out = match (request.delinquency, delinquency.as_ref()) {
            (Some(model), Some(dlq)) => {
                // Already-modified cohorts (`-MOD`) do not recursively spawn
                // nested `-MOD-MOD` cohorts each period (prevents 2^T blowup).
                if let Some(spec) = model.modification
                    && dlq.outcome.modified > 0.0
                    && !state.pool.assets[i].id.as_str().ends_with("-MOD")
                {
                    let carved = dlq.outcome.modified.min(balance_after_prepay.max(0.0));
                    if carved > 0.0 {
                        let mod_id = format!("{}-MOD", state.pool.assets[i].id);
                        if let Some(existing_idx) = state
                            .pool
                            .assets
                            .iter()
                            .position(|a| a.id.as_str() == mod_id)
                        {
                            state.pool_state.balances[existing_idx] += carved;
                            state.pool_state.defaulted[existing_idx] = false;
                            state.pool_state.level_payments[existing_idx] = None;
                        } else {
                            let mut mod_asset = state.pool.assets[i].clone();
                            mod_asset.id = mod_id.into();
                            mod_asset.balance = Money::from_model_value(carved, currency)?;
                            mod_asset.delinquency_buckets = None;
                            mod_asset.arrears_interest = None;
                            mod_asset.arrears_principal = None;
                            mod_asset.advances = None;
                            mod_asset.contractual_payment = None;
                            if let Some(spread) = mod_asset.spread_bp.as_mut() {
                                *spread -= spec.rate_reduction_bp;
                            } else {
                                mod_asset.rate = (mod_asset.rate
                                    - spec.rate_reduction_bp / BASIS_POINTS_PER_UNIT)
                                    .max(0.0);
                            }
                            if spec.term_extension_months > 0 {
                                let ext = super::period_helpers::months_i32(
                                    spec.term_extension_months,
                                    "modification term_extension_months",
                                )?;
                                mod_asset.maturity = mod_asset.maturity.add_months(ext)?;
                                if let Some(term) = mod_asset.amortization_term_months.as_mut() {
                                    *term = term.saturating_add(spec.term_extension_months);
                                }
                            }
                            let rate_floor = state.pool_state.rate_floors[i];
                            state.pool_state.push_asset(&mod_asset, rate_floor);
                            state.pool.to_mut().assets.push(mod_asset);
                        }
                    }
                    carved
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let new_balance = balance_after_prepay - cured_arrears_principal - modified_carve_out;
        state.pool_state.balances[i] = new_balance.max(0.0);
    }

    // Non-recoverable advances come off the top of the period's collections:
    // interest first, then scheduled principal, then prepayments. Any
    // remaining shortfall is tracked explicitly as `unpaid_advance_residual`.
    let mut unpaid_advance_residual = 0.0_f64;
    if totals.non_recoverable_advances > 0.0 {
        let mut owed = totals.non_recoverable_advances;
        for total in [
            &mut totals.interest,
            &mut totals.scheduled,
            &mut totals.prepay,
        ] {
            let take = owed.min(total.amount().max(0.0));
            *total = total.checked_sub(Money::from_model_value(take, currency)?)?;
            owed -= take;
        }
        unpaid_advance_residual = owed.max(0.0);
    }

    totals.into_pool_flows(unpaid_advance_residual)
}
