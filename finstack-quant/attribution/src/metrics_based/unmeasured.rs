//! Declared market moves that no supplied sensitivity measures.

use super::context::MetricsContext;
use super::note_warning;
use super::shifts::{measure_inflation_curve_shift_bp, measure_scalar_native_amount_diff};
use crate::PnlAttribution;
use crate::pnl_support::{measured_unless_missing, rate_forwards, uniform_vol_surface_shift};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::PriceCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::metrics::MetricId;

/// Relative price difference below which two forward prices are the same.
const PRICE_TOLERANCE: f64 = 1e-9;

/// Name every declared source that moved without a sensitivity to pair it
/// with, and mark the result invalid when there is one.
///
/// Such a move stays in the residual, so the decomposition is incomplete.
/// Rate and credit curves report their own missing sensitivities. A position
/// that is worth nothing at both dates and paid nothing has no P&L to explain.
pub(super) fn apply(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    result_invalid: &mut bool,
) -> Result<()> {
    if [
        attribution.pv_t0,
        attribution.pv_t1,
        Some(attribution.total_pnl),
    ]
    .iter()
    .flatten()
    .all(|value| value.amount() == 0.0)
    {
        return Ok(());
    }
    let mut moves = volatility_moves(inputs)?;
    moves.extend(scalar_moves(inputs)?);
    moves.extend(fx_moves(inputs)?);
    moves.extend(inflation_moves(inputs)?);
    moves.extend(correlation_moves(inputs));
    for source in moves {
        *result_invalid = true;
        note_warning(
            attribution,
            format!(
                "{source} moved but no supplied metric measures the move; its P&L is in \
                 residual and the attribution is flagged invalid. Use parallel or waterfall \
                 attribution to explain it."
            ),
            inputs.instrument.id(),
            "unmeasured",
        );
    }
    Ok(())
}

/// Whether `id` stores volatility as quotes that a parallel vega can be paired
/// with: a grid or a scalar, not a SABR cube, an FX delta surface or a
/// volatility-index curve.
pub(super) fn has_vol_quotes(market: &MarketContext, id: &CurveId) -> bool {
    market.get_surface(id.as_str()).is_ok() || market.get_price(id.as_str()).is_ok()
}

fn volatility_moves(inputs: &MetricsContext<'_>) -> Result<Vec<String>> {
    let (opening, closing) = (inputs.market_t0, inputs.market_t1);
    if inputs
        .instrument
        .expiry()
        .is_some_and(|expiry| expiry <= inputs.as_of_t1)
    {
        return Ok(Vec::new());
    }
    let has_vega = measured(inputs, MetricId::Vega);
    let mut moves = Vec::new();
    for id in inputs.market_deps.unique_vol_surface_ids() {
        let name = id.as_str();
        let moved = if opening.get_surface(name).is_ok() {
            !has_vega && !matches!(uniform_vol_surface_shift(name, opening, closing), Ok(0.0))
        } else if opening.get_price(name).is_ok() {
            !has_vega && measure_scalar_native_amount_diff(name, opening, closing)? != 0.0
        } else if let (Ok(before), Ok(after)) =
            (opening.get_vol_cube(name), closing.get_vol_cube(name))
        {
            before.params() != after.params()
                || before.forwards() != after.forwards()
                || before.expiries() != after.expiries()
                || before.tenors() != after.tenors()
        } else if let (Ok(before), Ok(after)) = (
            opening.get_fx_delta_vol_surface(name),
            closing.get_fx_delta_vol_surface(name),
        ) {
            before.expiries() != after.expiries()
                || before.atm_vols() != after.atm_vols()
                || before.rr_25d() != after.rr_25d()
                || before.bf_25d() != after.bf_25d()
                || before.rr_10d() != after.rr_10d()
                || before.bf_10d() != after.bf_10d()
        } else if let (Ok(before), Ok(after)) = (
            inputs.market_t0_rolled.get_vol_index_curve(name),
            closing.get_vol_index_curve(name),
        ) {
            parallel_price_move(&before, &after) != Some(0.0)
        } else {
            false
        };
        if moved {
            moves.push(format!("Volatility source '{id}'"));
        }
    }
    Ok(moves)
}

/// Market scalars and price curves. Delta measures the first declared scalar,
/// and with it any price curve that moved by the same amount at every date.
fn scalar_moves(inputs: &MetricsContext<'_>) -> Result<Vec<String>> {
    let deps = &inputs.market_deps;
    let has_delta = measured(inputs, MetricId::Delta);
    let volatilities = deps.unique_vol_surface_ids();
    let mut delta_move = None;
    let mut moves = Vec::new();
    for (position, id) in deps.market_scalar_ids.iter().enumerate() {
        let Some(movement) = measured_unless_missing(measure_scalar_native_amount_diff(
            id,
            inputs.market_t0,
            inputs.market_t1,
        ))?
        else {
            continue;
        };
        if has_delta && position == 0 {
            delta_move = Some(movement);
        } else if movement != 0.0 && !volatilities.iter().any(|vol| vol.as_str() == id) {
            moves.push(format!("Market scalar '{id}'"));
        }
    }
    let rate_curves: Vec<_> = rate_forwards(deps, inputs.market_t0).collect();
    for id in &deps.curves.forward_curves {
        if rate_curves.contains(&id) {
            continue;
        }
        let (Ok(before), Ok(after)) = (
            inputs.market_t0_rolled.get_price_curve(id.as_str()),
            inputs.market_t1.get_price_curve(id.as_str()),
        ) else {
            continue;
        };
        let explained = parallel_price_move(&before, &after).is_some_and(|movement| {
            movement == 0.0
                || delta_move.is_some_and(|spot| {
                    after
                        .prices()
                        .iter()
                        .all(|price| (spot - movement).abs() <= PRICE_TOLERANCE * price.abs())
                })
        });
        if !explained {
            moves.push(format!("Price curve '{id}'"));
        }
    }
    Ok(moves)
}

/// The FX pairs, measured by `Fx01` or by the Delta of an FX option.
fn fx_moves(inputs: &MetricsContext<'_>) -> Result<Vec<String>> {
    let deps = &inputs.market_deps;
    if measured(inputs, MetricId::Fx01)
        || (measured(inputs, MetricId::Delta) && deps.market_scalar_ids.is_empty())
    {
        return Ok(Vec::new());
    }
    let mut pairs: Vec<_> = deps
        .fx_pairs
        .iter()
        .map(|pair| (pair.base, pair.quote))
        .collect();
    if let Some(exposure) = inputs.instrument.fx_exposure()
        && !pairs.contains(&exposure)
    {
        pairs.push(exposure);
    }
    let mut moves = Vec::new();
    for (base, quote) in pairs {
        if inputs
            .fx_quote_move(base, quote)?
            .is_some_and(|movement| movement.diff != 0.0)
        {
            moves.push(format!("FX rate {base}/{quote}"));
        }
    }
    Ok(moves)
}

fn inflation_moves(inputs: &MetricsContext<'_>) -> Result<Vec<String>> {
    if measured(inputs, MetricId::Inflation01) {
        return Ok(Vec::new());
    }
    let mut moves = Vec::new();
    for id in &inputs.market_deps.curves.inflation_curves {
        if measured_unless_missing(measure_inflation_curve_shift_bp(
            id.as_str(),
            inputs.market_t0,
            inputs.market_t1,
        ))?
        .is_some_and(|shift| shift != 0.0)
        {
            moves.push(format!("Inflation curve '{id}'"));
        }
    }
    Ok(moves)
}

/// Base correlation of the declared credit indices. No metric of this method
/// measures it.
fn correlation_moves(inputs: &MetricsContext<'_>) -> Vec<String> {
    inputs
        .market_deps
        .credit_index_ids
        .iter()
        .filter(|id| {
            let (Ok(before), Ok(after)) = (
                inputs.market_t0.get_credit_index(id.as_str()),
                inputs.market_t1.get_credit_index(id.as_str()),
            ) else {
                return false;
            };
            let (before, after) = (
                before.base_correlation_curve(),
                after.base_correlation_curve(),
            );
            before.detachment_points() != after.detachment_points()
                || before.correlations() != after.correlations()
        })
        .map(|id| format!("Base correlation of credit index '{id}'"))
        .collect()
}

fn measured(inputs: &MetricsContext<'_>, metric: MetricId) -> bool {
    inputs.val_t0.get_measures().contains_key(metric.as_str())
}

/// The one amount every forward price moved by, or `None` when the dates moved
/// apart or cannot be compared.
fn parallel_price_move(opening: &PriceCurve, closing: &PriceCurve) -> Option<f64> {
    let mut parallel = None;
    for &time in opening.knots().iter().chain(closing.knots()) {
        let after = closing.price(time).ok()?;
        let mut movement = after - opening.price(time).ok()?;
        if movement.abs() <= PRICE_TOLERANCE * after.abs() {
            movement = 0.0;
        }
        let first = *parallel.get_or_insert(movement);
        if (first - movement).abs() > PRICE_TOLERANCE * after.abs() {
            return None;
        }
    }
    parallel
}
