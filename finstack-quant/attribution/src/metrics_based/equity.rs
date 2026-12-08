use super::context::MetricsContext;
use super::shifts::measure_scalar_native_amount_diff;
use super::{push_first_order_step, push_second_order_step};
use crate::pnl_support::FactorWorking;
use crate::{MoveUnit, PnlAttribution};
use finstack_quant_valuations::metrics::MetricId;

pub(super) fn apply_spot(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    non_finite_detected: &mut bool,
) {
    // 6. Market scalars: spot price Delta/Gamma attribution
    //
    // METRIC DEFINITION (see MetricId::Delta / MetricId::Gamma):
    // - Delta: dPV/dS — currency per UNIT of underlying move
    // - Gamma: d²PV/dS² — currency per (unit underlying)²
    // - Formula: PnL = Delta × ΔS + ½ × Gamma × (ΔS)², with ΔS the ABSOLUTE
    //   spot move. Multiplying by a percentage shift would mis-scale the P&L
    //   by 100/S₀ (resp. (100/S₀)²), exact only when S₀ = 100.
    //
    // Uses market_scalar_ids from MarketDependencies to identify underlying spot prices.
    let market_scalar_ids = &inputs.market_deps.market_scalar_ids;
    let delta_opt = inputs.val_t0.measures.get(MetricId::Delta.as_str());
    let gamma_opt = inputs.val_t0.measures.get(MetricId::Gamma.as_str());

    if let Some(&delta) = delta_opt {
        debug_assert!(
            delta.is_finite(),
            "Delta metric must be finite for P&L attribution, got {delta}"
        );

        let primary_shift = market_scalar_ids.first().and_then(|spot_id| {
            measure_scalar_native_amount_diff(spot_id, inputs.market_t0, inputs.market_t1).ok()
        });

        if let Some(spot_shift) = primary_shift {
            let mut total_spot_pnl = delta * spot_shift;
            push_first_order_step(
                attribution,
                "Spot",
                FactorWorking::Scalar {
                    unit: MoveUnit::PriceUnit,
                    sensitivity: delta,
                    market_move: spot_shift,
                },
                total_spot_pnl,
            );

            // Second-order: Gamma applied to the same primary spot move.
            if let Some(&gamma) = gamma_opt {
                debug_assert!(
                    gamma.is_finite(),
                    "Gamma metric must be finite for P&L attribution, got {gamma}"
                );
                let gamma_pnl = 0.5 * gamma * spot_shift * spot_shift;
                total_spot_pnl += gamma_pnl;
                push_second_order_step(
                    attribution,
                    "SpotGamma",
                    MoveUnit::PriceUnit,
                    spot_shift,
                    gamma_pnl,
                );
            }

            attribution.market_scalars_pnl = inputs.money(
                total_spot_pnl,
                "market scalars (delta/gamma) P&L",
                attribution,
                non_finite_detected,
            );
            if market_scalar_ids.len() > 1 {
                attribution.meta.notes.push(format!(
                    "Spot Delta/Gamma attribution pairs aggregate sensitivity with the primary \
                     scalar '{}' only; the instrument declares {} scalars, so differential \
                     moves across scalars are approximated",
                    market_scalar_ids[0].as_str(),
                    market_scalar_ids.len()
                ));
            }
        } else if market_scalar_ids.is_empty() {
            apply_fx_spot_delta(inputs, attribution, delta, non_finite_detected);
        } else {
            *non_finite_detected = true;
            attribution.meta.notes.push(
                "Spot Delta/Gamma has no measurable declared primary spot; attribution flagged invalid".into()
            );
        }
    }
}

/// Delta of an instrument that declares no market scalar.
///
/// For an FX option the underlying is its FX pair: `Delta × ΔS + ½ Γ ΔS²`,
/// with `ΔS` the absolute move of the pair rate (quote per base), lands in
/// `fx_pnl` (where Parallel puts the same move). An instrument that also
/// reports `Fx01` has its FX move attributed there already. Without an FX pair
/// the Delta is a forward-rate delta (swaptions, caps/floors, IR future
/// options) whose move the rates factor attributes through DV01, so it is not
/// applied again.
fn apply_fx_spot_delta(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    delta: f64,
    non_finite_detected: &mut bool,
) {
    if inputs.val_t0.measures.contains_key(MetricId::Fx01.as_str()) {
        attribution
            .meta
            .notes
            .push("Delta not applied: the FX move is attributed through Fx01".into());
        return;
    }
    let Some(spot_shift) = inputs.shifts.fx_spot_diff else {
        attribution.meta.notes.push(
            "Delta not applied: no declared spot or FX pair; its forward-rate move is \
             attributed through DV01 in the rates factor"
                .into(),
        );
        return;
    };
    let mut total = delta * spot_shift;
    push_first_order_step(
        attribution,
        "Fx",
        FactorWorking::Scalar {
            unit: MoveUnit::PriceUnit,
            sensitivity: delta,
            market_move: spot_shift,
        },
        total,
    );
    if let Some(&gamma) = inputs.val_t0.measures.get(MetricId::Gamma.as_str()) {
        let gamma_pnl = 0.5 * gamma * spot_shift * spot_shift;
        total += gamma_pnl;
        push_second_order_step(
            attribution,
            "FxGamma",
            MoveUnit::PriceUnit,
            spot_shift,
            gamma_pnl,
        );
    }
    attribution.fx_pnl = inputs.money(
        total,
        "FX spot (delta/gamma) P&L",
        attribution,
        non_finite_detected,
    );
}
