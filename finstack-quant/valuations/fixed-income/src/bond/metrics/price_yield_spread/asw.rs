//! Asset-swap spread calculators and helpers (VALUATIONS-BONDS-13 & Decision #2 A1/B1/C1).
//!
//! Both structures are priced from the bond buyer's side on bullet and amortizing
//! bonds (PIK bonds are refused):
//! - **Par ASW (`asw_par`)**: upfront `N_0 - P`, floating notional `N_{i-1}`,
//!   no swap principal exchanges: `F_amort + s · Ann_amort = C_pv + (N_0 - P)`.
//! - **Market (proceeds) ASW (`asw_market`)**: zero upfront, floating notional
//!   `(P / N_0) · N_{i-1}`, pro-rata principal exchanges `(1 - P / N_0) · A_i`:
//!   `(P / N_0)(F_amort + s · Ann_amort) = C_pv + (1 - P / N_0) · A_pv`.

use crate::bond::Bond;
use crate::bond::CashflowSpec;
use crate::bond::pricing::quote_conversions::{
    AswSwapLegSpec, build_asset_swap_terms, build_asset_swap_terms_with_spec, require_asw_principal,
};
use crate::bond::pricing::settlement::QuoteDateContext;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use rust_decimal::prelude::ToPrimitive;

/// Buyer-side Par Asset Swap spread calculator (`asw_par`).
///
/// Buyer pays upfront `N_0 - P`, keeps all contractual principal repayments,
/// and receives floating coupons on the contractual outstanding notional
/// `N_{i-1}`:
/// ```text
/// F_amort + s · Ann_amort = C_pv + (N_0 - P)
/// ```
/// Supports bullet and amortizing bonds; refuses PIK bonds (Decision #2 A1/C1).
#[derive(Debug, Clone, Default)]
pub(crate) struct AssetSwapParCalculator;

/// Buyer-side Market (Proceeds) Asset Swap spread calculator (`asw_market`).
///
/// Zero upfront, floating notional `(P / N_0) · N_{i-1}`, and pro-rata
/// principal exchanges `(1 - P / N_0) · A_i` on every contractual repayment
/// date:
/// ```text
/// (P / N_0)(F_amort + s · Ann_amort) = C_pv + (1 - P / N_0) · A_pv
/// ```
/// Supports bullet and amortizing bonds; refuses PIK bonds (Decision #2 B1/C1).
#[derive(Debug, Clone, Default)]
pub(crate) struct AssetSwapMarketCalculator;

fn build_terms_for_forward(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    forward_curve_id: &str,
    float_spread_bp: f64,
    fixed_leg_day_count: Option<DayCount>,
) -> finstack_quant_core::Result<(
    QuoteDateContext,
    crate::bond::pricing::quote_conversions::AssetSwapTerms,
)> {
    let quote_ctx = QuoteDateContext::new(bond, market, as_of)?;
    let _ = require_asw_principal(bond, market, as_of, quote_ctx.quote_date)?;
    let fwd = market.get_forward(forward_curve_id)?;
    let terms = build_asset_swap_terms(
        bond,
        market,
        quote_ctx.quote_date,
        as_of,
        Some((fwd.as_ref(), float_spread_bp, fixed_leg_day_count)),
        None,
        None,
    )?;
    Ok((quote_ctx, terms))
}

/// Compute buyer-side Par ASW at par price (`P = N_0`) using an explicit
/// forward curve.
///
/// Supports bullet and amortizing bonds (Decision #2 A1); refuses PIK bonds
/// (C1) and non-positive settlement face.
///
/// # Arguments
///
/// * `bond` - Bond whose entitled fixed coupons and principal repayments define
///   the asset swap.
/// * `market` - Market context providing the bond's discount curve and the
///   named forward curve.
/// * `as_of` - Valuation date used to derive settlement and select entitled
///   cashflows.
/// * `forward_curve_id` - Market-context identifier of the floating-leg forward
///   curve.
/// * `float_spread_bp` - Floating-leg contractual spread in basis points,
///   added to projected forward coupons.
/// * `fixed_leg_day_count` - Retained for signature compatibility; bond coupon
///   cash PV uses actual contractual amounts.
///
/// # Errors
///
/// Returns a validation error when the bond pays in kind, has non-positive
/// settlement face, or fails principal/residual checks, and propagates
/// missing-market failures.
pub fn asw_par_with_forward(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    forward_curve_id: &str,
    float_spread_bp: f64,
    fixed_leg_day_count: Option<DayCount>,
) -> finstack_quant_core::Result<f64> {
    let (_, terms) = build_terms_for_forward(
        bond,
        market,
        as_of,
        forward_curve_id,
        float_spread_bp,
        fixed_leg_day_count,
    )?;
    terms.par_spread(terms.settlement_face)
}

/// Compute buyer-side Par ASW at an explicit whole-position dirty settlement
/// price using an explicit forward curve (VALUATIONS-BONDS-13 §2 & Decision #2 A1).
///
/// Unlike [`asw_par_with_forward`] (which evaluates at par `P = N_0`), this
/// accepts any positive dirty settlement price `P`, supporting both bullet and
/// amortizing bonds while refusing PIK bonds.
///
/// # Arguments
///
/// * `bond` - Bond whose entitled fixed coupons and principal repayments define
///   the asset swap.
/// * `market` - Market context providing the bond's discount curve and the
///   named forward curve.
/// * `as_of` - Valuation date used to derive settlement and select entitled
///   cashflows.
/// * `forward_curve_id` - Market-context identifier of the floating-leg forward
///   curve.
/// * `float_spread_bp` - Floating-leg contractual spread in basis points,
///   added to projected forward coupons.
/// * `dirty_price_currency` - Whole-position dirty settlement price in bond
///   currency; must be finite and strictly positive.
///
/// # Errors
///
/// Returns a validation error when the bond pays in kind, `dirty_price_currency`
/// is non-positive or non-finite, or principal/schedule checks fail.
pub fn asw_par_at_price_with_forward(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    forward_curve_id: &str,
    float_spread_bp: f64,
    dirty_price_currency: f64,
) -> finstack_quant_core::Result<f64> {
    let (_, terms) =
        build_terms_for_forward(bond, market, as_of, forward_curve_id, float_spread_bp, None)?;
    terms.par_spread(dirty_price_currency)
}

/// Compute buyer-side Par ASW using an explicit multi-curve [`AswSwapLegSpec`]
/// (distinct swap discount curve, floating-leg schedule, and forward projection)
/// at `dirty_price_currency` (VALUATIONS-BONDS-13 §2, §4–§5 & Decision #2 A1).
///
/// # Arguments
///
/// * `bond` - Bond whose entitled fixed coupons and principal repayments define
///   the asset swap.
/// * `market` - Market context containing the swap discount curve and any
///   configured forward projection curve or historical fixings.
/// * `as_of` - Valuation date used to derive settlement and select entitled
///   cashflows.
/// * `dirty_price_currency` - Whole-position dirty settlement price in bond
///   currency; must be finite and strictly positive.
/// * `spec` - Explicit swap discount curve and floating-leg schedule terms.
///
/// # Errors
///
/// Returns a validation error for PIK bonds, non-positive prices or face,
/// invalid floating schedules, or missing market curves.
pub fn asw_par_with_spec(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    dirty_price_currency: f64,
    spec: &AswSwapLegSpec,
) -> finstack_quant_core::Result<f64> {
    let quote_ctx = QuoteDateContext::new(bond, market, as_of)?;
    let _ = require_asw_principal(bond, market, as_of, quote_ctx.quote_date)?;
    let terms = build_asset_swap_terms_with_spec(
        bond,
        market,
        quote_ctx.quote_date,
        as_of,
        spec,
        None,
        None,
    )?;
    terms.par_spread(dirty_price_currency)
}

/// Compute buyer-side Market (Proceeds) ASW using an explicit multi-curve
/// [`AswSwapLegSpec`] at `dirty_price_currency`
/// (VALUATIONS-BONDS-13 §2, §4–§5 & Decision #2 B1).
///
/// # Arguments
///
/// * `bond` - Bond whose entitled fixed coupons and principal repayments define
///   the asset swap.
/// * `market` - Market context containing the swap discount curve and any
///   configured forward projection curve or historical fixings.
/// * `as_of` - Valuation date used to derive settlement and select entitled
///   cashflows.
/// * `dirty_price_currency` - Whole-position dirty settlement price in bond
///   currency; must be finite and strictly positive.
/// * `spec` - Explicit swap discount curve and floating-leg schedule terms.
///
/// # Errors
///
/// Returns a validation error for PIK bonds, non-positive prices or face,
/// invalid floating schedules, or missing market curves.
pub fn asw_market_with_spec(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    dirty_price_currency: f64,
    spec: &AswSwapLegSpec,
) -> finstack_quant_core::Result<f64> {
    let quote_ctx = QuoteDateContext::new(bond, market, as_of)?;
    let _ = require_asw_principal(bond, market, as_of, quote_ctx.quote_date)?;
    let terms = build_asset_swap_terms_with_spec(
        bond,
        market,
        quote_ctx.quote_date,
        as_of,
        spec,
        None,
        None,
    )?;
    terms.market_spread(dirty_price_currency)
}

/// Compute buyer-side Market (Proceeds) ASW using an explicit forward curve.
///
/// Uses the pro-rata amortizing proceeds formula (Decision #2 B1):
/// `(P / N_0)(F_amort + s · Ann_amort) = C_pv + (1 - P / N_0) · A_pv`.
/// `dirty_price_currency` is required: `None` returns
/// `InputError::NotFound { id: "dirty_price_currency" }`.
///
/// # Arguments
///
/// * `bond` - Bond whose entitled fixed coupons and principal repayments define
///   the asset swap.
/// * `market` - Market context providing the bond's discount curve and the
///   named forward curve.
/// * `as_of` - Valuation date used to derive settlement and select entitled
///   cashflows.
/// * `forward_curve_id` - Market-context identifier of the floating-leg forward
///   curve.
/// * `float_spread_bp` - Floating-leg contractual spread in basis points,
///   added to projected forward coupons.
/// * `dirty_price_currency` - Whole-position dirty settlement price in bond
///   currency. `None` returns `InputError::NotFound`.
/// * `fixed_leg_day_count` - Retained for signature compatibility; bond coupon
///   cash PV uses actual contractual amounts.
///
/// # Errors
///
/// Returns a validation error when the bond pays in kind, has non-positive
/// dirty price or settlement face, or fails principal/residual checks, and
/// propagates missing-market failures.
pub fn asw_market_with_forward(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    forward_curve_id: &str,
    float_spread_bp: f64,
    dirty_price_currency: Option<f64>,
    fixed_leg_day_count: Option<DayCount>,
) -> finstack_quant_core::Result<f64> {
    let Some(dirty) = dirty_price_currency else {
        return Err(finstack_quant_core::InputError::NotFound {
            id: "dirty_price_currency".to_string(),
        }
        .into());
    };
    let (_, terms) = build_terms_for_forward(
        bond,
        market,
        as_of,
        forward_curve_id,
        float_spread_bp,
        fixed_leg_day_count,
    )?;
    terms.market_spread(dirty)
}

fn prepare_metric_terms(
    context: &MetricContext,
    bond: &Bond,
    workout: Option<&crate::bond::pricing::quote_conversions::WorkoutPath>,
) -> finstack_quant_core::Result<(
    QuoteDateContext,
    crate::bond::pricing::quote_conversions::AssetSwapTerms,
)> {
    let quote_ctx = QuoteDateContext::new(bond, &context.curves, context.as_of)?;
    let _ = require_asw_principal(bond, &context.curves, context.as_of, quote_ctx.quote_date)?;

    let forward_override = if bond.custom_cashflows.is_some() {
        match &bond.cashflow_spec {
            CashflowSpec::Floating(spec) => {
                let fwd = context
                    .curves
                    .get_forward(spec.rate_spec.get_forward_curve_id()?.as_str())?;
                Some((fwd, spec.rate_spec.spread_bp.to_f64().unwrap_or_default()))
            }
            _ => {
                return Err(finstack_quant_core::InputError::NotFound {
                    id: "bond.cashflow_spec.floating".to_string(),
                }
                .into());
            }
        }
    } else {
        None
    };

    let workout_end = workout.and_then(|w| {
        let exit = w.flows.last().map(|(d, _)| *d)?;
        (exit < bond.maturity).then_some((exit, w.flows.as_slice()))
    });

    let terms = build_asset_swap_terms(
        bond,
        &context.curves,
        quote_ctx.quote_date,
        context.as_of,
        forward_override
            .as_ref()
            .map(|(fwd, spread_bp)| (fwd.as_ref(), *spread_bp, None)),
        None,
        workout_end,
    )?;
    Ok((quote_ctx, terms))
}

impl MetricCalculator for AssetSwapParCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        // VALUATIONS-BONDS-13 §3: do not implicitly select an automatic
        // lowest-yield workout path for ASW; price to scheduled maturity
        // unless an explicit fixed exit was elected.
        let bond: &Bond = context.instrument_as()?;
        let (quote_ctx, terms) = prepare_metric_terms(context, bond, None)?;
        let dirty_at_settlement = super::quote_date_dirty_target(bond, context, &quote_ctx)?;
        terms.par_spread(dirty_at_settlement)
    }
}

impl MetricCalculator for AssetSwapMarketCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        // VALUATIONS-BONDS-13 §3: do not implicitly select an automatic
        // lowest-yield workout path for ASW; price to scheduled maturity
        // unless an explicit fixed exit was elected.
        let bond: &Bond = context.instrument_as()?;
        let (quote_ctx, terms) = prepare_metric_terms(context, bond, None)?;
        let dirty_at_settlement = super::quote_date_dirty_target(bond, context, &quote_ctx)?;
        terms.market_spread(dirty_at_settlement)
    }
}
