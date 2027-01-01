//! Low-path MC calibration loop with common random numbers.

use super::MertonMcRun;
use super::engine::MERTON_CALIBRATION_STREAM_OFFSET;
use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::{
    clean_price_from_japanese_simple_yield, price_from_ytm, price_from_ytw, price_from_z_spread,
};
use crate::bond::pricing::settlement::QuoteDateContext;
use crate::{
    BondQuoteInput, CalibrationParameter, MertonMcCalibrationSpec, MertonMcConfig, PikMode,
    PikSchedule,
};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{InputError, Result};
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};

/// Output from MC calibration.
#[derive(Debug, Clone)]
pub struct MertonMcCalibrationOutput {
    /// Merton model with the calibrated parameter.
    pub calibrated_merton: MertonModel,
    /// PV at `as_of` implied by the market quote (target).
    pub target_pv: f64,
    /// PV residual: model PV at the solved parameter minus `target_pv`.
    pub residual_pv: f64,
    /// Number of bisection iterations used.
    pub iterations: usize,
    /// Value of the calibrated parameter (barrier or asset vol).
    pub solved_parameter: f64,
}

/// Create a cash-equivalent bond for calibration without rewriting historical
/// PIK capitalization.
///
/// # Arguments
///
/// * `bond` - Source bond to clone. Fixed and step-up coupons whose future
///   schedule contains no already-capitalized historical PIK flows on or
///   before `as_of` are converted to cash coupons on the clone; the caller's
///   bond is never mutated and floating coupon specifications are rejected.
/// * `market` - Market context used to inspect historical coupon flows.
/// * `as_of` - Valuation date separating historical from future coupons.
pub(super) fn cash_equivalent_bond(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
) -> Result<Bond> {
    if bond.cashflow_spec.floating_rate_spec().is_some() {
        return Err(finstack_quant_core::Error::Validation(
            "Merton MC calibration supports fixed and step-up coupons only".to_string(),
        ));
    }
    if !matches!(
        bond.cashflow_spec.coupon_type(),
        finstack_quant_cashflows::builder::CouponType::Cash
    ) {
        let schedule = bond.full_cashflow_schedule(market, as_of)?;
        if schedule.get_flows().iter().any(|flow| {
            flow.get_date() <= as_of
                && flow.get_kind() == finstack_quant_core::cashflow::CFKind::Pik
        }) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC cash-equivalent calibration cannot rewrite historical PIK \
                 capitalization on or before {as_of} for bond '{}'",
                bond.id.as_str()
            )));
        }
    }
    let mut b = bond.clone();
    b.cashflow_spec.make_cash_pay();
    Ok(b)
}

fn with_parameter(
    base: &MertonModel,
    parameter: CalibrationParameter,
    x: f64,
) -> Result<MertonModel> {
    let barrier_type: MertonBarrierType = *base.barrier_type();
    let dynamics: AssetDynamics = *base.dynamics();
    let (asset_value, mut asset_vol, mut debt_barrier) =
        (base.asset_value(), base.asset_vol(), base.debt_barrier());

    match parameter {
        CalibrationParameter::DebtBarrier => debt_barrier = x,
        CalibrationParameter::AssetVol => asset_vol = x,
    }

    MertonModel::new(
        asset_value,
        asset_vol,
        debt_barrier,
        base.risk_free_rate(),
        base.payout_rate(),
        barrier_type,
        dynamics,
    )
}

/// Resolve the settlement date and financed buyer target `F * Q` for
/// candidate-dependent structural calibration `J(θ) - F * Q = 0`
/// (VALUATIONS-BONDS-09 §3).
pub(super) fn financed_settlement_target(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    target: &BondQuoteInput,
) -> Result<(Date, f64)> {
    let quote_ctx = QuoteDateContext::new(bond, market, as_of)?;
    let quote_date = quote_ctx.quote_date;

    let dirty_quote_currency = match *target {
        BondQuoteInput::CleanPricePct(clean_pct) => quote_ctx.dirty_from_clean_pct(clean_pct)?,
        BondQuoteInput::DirtyPriceCurrency(dirty_currency) => dirty_currency,
        BondQuoteInput::JapaneseSimpleYield(simple_yield) => quote_ctx.dirty_from_clean_pct(
            clean_price_from_japanese_simple_yield(bond, quote_date, simple_yield)?,
        )?,
        BondQuoteInput::Ytm(ytm) => {
            let flows = quote_ctx.entitled_flows(bond, market, as_of)?;
            price_from_ytm(bond, &flows, quote_date, ytm)?
        }
        BondQuoteInput::Ytw(ytw) => price_from_ytw(bond, market, as_of, ytw)?,
        // `price_from_z_spread` derives the settlement origin internally,
        // so it takes the valuation `as_of` (not the pre-computed quote_date).
        BondQuoteInput::ZSpread(z) => price_from_z_spread(bond, market, as_of, z)?,
        BondQuoteInput::DiscountMargin(_)
        | BondQuoteInput::Oas(_)
        | BondQuoteInput::AswPar(_)
        | BondQuoteInput::AswMarket(_)
        | BondQuoteInput::ISpread(_) => {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC calibration accepts price, yield and z-spread quotes only".to_string(),
            ));
        }
    };

    let f_fin = crate::bond::pricing::settlement::financing_df(bond, market, as_of, quote_date)?;
    let financed_target = f_fin * dirty_quote_currency;
    if !financed_target.is_finite() || financed_target <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Merton MC calibration financed settlement target F*Q must be finite and positive, got {financed_target}"
        )));
    }
    Ok((quote_date, financed_target))
}

/// Stage stream offset and optional buyer settlement cutoff for `J(θ)`
/// evaluation (VALUATIONS-BONDS-09 §3 & §5).
#[derive(Debug, Clone, Copy)]
pub(super) struct CashBuyerStage {
    pub(super) stream_offset: u64,
    pub(super) buyer_quote_date: Option<Date>,
}

pub(super) fn mc_cash_buyer_result(
    bond_cash: &Bond,
    as_of: Date,
    discount_rate: f64,
    base_config: &MertonMcConfig,
    run: &MertonMcRun,
    merton: MertonModel,
    stage: CashBuyerStage,
) -> Result<super::MertonMcResult> {
    let cash_schedule = PikSchedule::Stepped(vec![(0.0, PikMode::Cash)]);

    let mut cfg = base_config.clone();
    cfg.merton = merton;
    cfg.pik_schedule = cash_schedule;
    cfg.benchmark_pik_schedule = None;
    cfg.calibration = None;

    bond_cash.price_merton_mc_with_stage(
        &cfg,
        run,
        discount_rate,
        as_of,
        stage.stream_offset,
        stage.buyer_quote_date,
    )
}

pub(super) fn mc_cash_buyer_pv(
    bond_cash: &Bond,
    as_of: Date,
    discount_rate: f64,
    base_config: &MertonMcConfig,
    run: &MertonMcRun,
    merton: MertonModel,
    stage: CashBuyerStage,
) -> Result<f64> {
    let result = mc_cash_buyer_result(
        bond_cash,
        as_of,
        discount_rate,
        base_config,
        run,
        merton,
        stage,
    )?;
    Ok(result.dirty_price_pct / 100.0 * bond_cash.notional.amount())
}

/// Calibrate a structural parameter to a market quote using the same MC engine.
///
/// Uses bisection with common random numbers (deterministic per-path RNG streams)
/// by reusing the same seed and simulation settings across iterations.
///
/// # Arguments
///
/// * `bond` - Bond whose cash-equivalent contractual flows are repriced
///   under each candidate Merton parameter.
/// * `market` - Valuation market context used to convert `spec.target` into
///   a currency present-value target.
/// * `as_of` - Valuation date at which both the market target and simulated
///   cash-bond present values are compared.
/// * `discount_rate` - Annual discount rate passed to the Merton Monte
///   Carlo cash-bond pricer for every bisection evaluation.
/// * `base_config` - Simulation settings and baseline Merton model; the
///   selected calibration parameter is varied on cloned configurations.
/// * `spec` - Target quote, parameter choice, bracket, tolerance, seed,
///   and low-path bisection controls for the calibration.
pub fn calibrate_parameter_to_market(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    discount_rate: f64,
    base_config: &MertonMcConfig,
    spec: &MertonMcCalibrationSpec,
) -> Result<MertonMcCalibrationOutput> {
    if bond.has_custom_cashflows() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Merton MC calibration does not support custom cashflow schedules (bond '{}')",
            bond.id.as_str()
        )));
    }
    if spec.low_paths < 2 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Merton MC calibration requires low_paths >= 2, got {}",
            spec.low_paths
        )));
    }
    if spec.max_iterations == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "Merton MC calibration requires max_iterations >= 1".to_string(),
        ));
    }
    if !spec.tolerance_pv.is_finite() || spec.tolerance_pv <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Merton MC calibration requires finite positive tolerance_pv, got {}",
            spec.tolerance_pv
        )));
    }
    let (mut lo, mut hi) = spec.bracket.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Merton MC calibration requires an explicit bracket (lo, hi)".to_string(),
        )
    })?;
    if !(lo.is_finite() && hi.is_finite() && lo > 0.0 && hi > lo) {
        return Err(finstack_quant_core::Error::Validation(
            "calibration bracket must be finite with 0 < lo < hi".to_string(),
        ));
    }

    let bond_cash = cash_equivalent_bond(bond, market, as_of)?;
    let (quote_date, target_pv) =
        financed_settlement_target(&bond_cash, market, as_of, &spec.target)?;
    let buyer_quote_date = (quote_date > as_of).then_some(quote_date);

    let base_merton = &base_config.merton;
    let asset_value = base_merton.asset_value();
    if asset_value <= 0.0 {
        return Err(InputError::NonPositiveValue.into());
    }

    // Low-path trial run using the reserved calibration stage stream offset
    // (`10_000_000`, VALUATIONS-BONDS-09 §5) so trial, validation (`20_000_000`),
    // and contractual pricing (`0`) streams are strictly disjoint.
    let full_run = MertonMcRun::resolve(&bond.id, &bond.instrument_pricing_overrides.model_config)?;
    let cal_seed = match spec.seed {
        Some(seed) if seed == full_run.seed => {
            return Err(finstack_quant_core::Error::Validation(
                "Merton MC calibration seed must be disjoint from the full pricing seed"
                    .to_string(),
            ));
        }
        Some(seed) => seed,
        None => full_run.seed,
    };
    let low_run = MertonMcRun {
        capture: None,
        num_paths: spec.low_paths,
        seed: cal_seed,
        antithetic: full_run.antithetic,
    };
    let trial_stage = CashBuyerStage {
        stream_offset: MERTON_CALIBRATION_STREAM_OFFSET,
        buyer_quote_date,
    };
    let eval = |x: f64| -> Result<f64> {
        let m = with_parameter(base_merton, spec.parameter, x)?;
        let pv = mc_cash_buyer_pv(
            &bond_cash,
            as_of,
            discount_rate,
            base_config,
            &low_run,
            m,
            trial_stage,
        )?;
        Ok(pv - target_pv)
    };

    let mut f_lo = eval(lo)?;
    let f_hi = eval(hi)?;
    if f_lo == 0.0 && f_hi == 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Merton MC calibration bracket endpoints both hit zero (lo={lo}, hi={hi}); \
             root is ambiguous"
        )));
    }
    if f_lo == 0.0 {
        let calibrated_merton = with_parameter(base_merton, spec.parameter, lo)?;
        let residual_pv = mc_cash_buyer_pv(
            &bond_cash,
            as_of,
            discount_rate,
            base_config,
            &low_run,
            calibrated_merton.clone(),
            trial_stage,
        )? - target_pv;
        if residual_pv.abs() > spec.tolerance_pv {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC calibration endpoint re-evaluation exceeded tolerance_pv ({}): residual_pv={residual_pv:.6e}",
                spec.tolerance_pv
            )));
        }
        return Ok(MertonMcCalibrationOutput {
            calibrated_merton,
            target_pv,
            residual_pv,
            iterations: 0,
            solved_parameter: lo,
        });
    }
    if f_hi == 0.0 {
        let calibrated_merton = with_parameter(base_merton, spec.parameter, hi)?;
        let residual_pv = mc_cash_buyer_pv(
            &bond_cash,
            as_of,
            discount_rate,
            base_config,
            &low_run,
            calibrated_merton.clone(),
            trial_stage,
        )? - target_pv;
        if residual_pv.abs() > spec.tolerance_pv {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC calibration endpoint re-evaluation exceeded tolerance_pv ({}): residual_pv={residual_pv:.6e}",
                spec.tolerance_pv
            )));
        }
        return Ok(MertonMcCalibrationOutput {
            calibrated_merton,
            target_pv,
            residual_pv,
            iterations: 0,
            solved_parameter: hi,
        });
    }

    if f_lo.signum() == f_hi.signum() {
        return Err(InputError::SolverConvergenceFailed {
            iterations: 0,
            residual: f_hi.abs().min(f_lo.abs()),
            last_x: hi,
            reason: format!(
                "Calibration bracket does not straddle root: f(lo)={f_lo:.6e}, f(hi)={f_hi:.6e}"
            ),
        }
        .into());
    }

    let mut iterations = 0usize;
    let mut mid = 0.5 * (lo + hi);
    let mut f_mid: f64 = 0.0;
    let mut converged = false;

    for i in 0..spec.max_iterations {
        iterations = i + 1;
        mid = 0.5 * (lo + hi);
        if mid.to_bits() == lo.to_bits() || mid.to_bits() == hi.to_bits() {
            return Err(InputError::SolverConvergenceFailed {
                iterations,
                residual: f_mid.abs(),
                last_x: mid,
                reason: format!(
                    "Merton MC calibration bracket collapsed without meeting tolerance_pv = {} \
                     (lo={lo}, hi={hi})",
                    spec.tolerance_pv
                ),
            }
            .into());
        }
        f_mid = eval(mid)?;

        if f_mid.abs() <= spec.tolerance_pv {
            converged = true;
            break;
        }

        if f_lo.signum() == f_mid.signum() {
            lo = mid;
            f_lo = f_mid;
        } else {
            hi = mid;
        }
    }

    if !converged {
        return Err(InputError::SolverConvergenceFailed {
            iterations,
            residual: f_mid.abs(),
            last_x: mid,
            reason: format!(
                "Merton MC calibration did not meet tolerance_pv = {} after {} \
                 iterations: residual_pv = {f_mid:.6e}",
                spec.tolerance_pv, iterations
            ),
        }
        .into());
    }

    let calibrated_merton = with_parameter(base_merton, spec.parameter, mid)?;
    Ok(MertonMcCalibrationOutput {
        calibrated_merton,
        target_pv,
        residual_pv: f_mid,
        iterations,
        solved_parameter: mid,
    })
}
