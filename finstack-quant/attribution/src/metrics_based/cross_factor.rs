use super::context::{MetricsContext, can_measure};
use crate::pnl_support::factor_money_or_invalid;
use crate::{AttributionFactor as Factor, PnlAttribution};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::metrics::MetricId;
use indexmap::IndexMap;

const RATES_CREDIT: &str = "Rates×Credit";
const RATES_VOL: &str = "Rates×Vol";
const SPOT_VOL: &str = "Spot×Vol";
const SPOT_CREDIT: &str = "Spot×Credit";
const FX_VOL: &str = "FX×Vol";
const FX_RATES: &str = "FX×Rates";
const CREDIT_VOL: &str = "Credit×Vol";
const CROSS_FACTOR_TOLERANCE: f64 = 1e-12;

pub(crate) fn admits_pair(
    label: &str,
    amount: Money,
    deps: &finstack_quant_valuations::instruments::MarketDependencies,
) -> bool {
    // All registered FX cross-gammas use make_fx_bumper, which requires
    // declared pairs even where the instrument can provide FX delta alone.
    let active = |factor| match factor {
        Factor::Fx => deps.fx_pairs.len() == 1,
        Factor::MarketScalars => deps.market_scalar_ids.len() == 1,
        _ => can_measure(deps, &factor),
    };
    let (first, second) = match label {
        // The engine also accepts an explicit Rates×Vol request. A checked
        // scenario uses the default menu and has no explicit metric list.
        RATES_VOL
            if crate::default_attribution_metrics().contains(&MetricId::CrossGammaRatesVol) =>
        {
            (Factor::RatesCurves, Factor::Volatility)
        }
        RATES_CREDIT => (Factor::RatesCurves, Factor::CreditCurves),
        SPOT_VOL => (Factor::MarketScalars, Factor::Volatility),
        SPOT_CREDIT => (Factor::MarketScalars, Factor::CreditCurves),
        FX_VOL => (Factor::Fx, Factor::Volatility),
        FX_RATES => (Factor::Fx, Factor::RatesCurves),
        CREDIT_VOL => (Factor::CreditCurves, Factor::Volatility),
        _ => return false,
    };
    amount.amount().abs() >= CROSS_FACTOR_TOLERANCE && active(first) && active(second)
}

fn add_cross_factor_term(
    by_pair: &mut IndexMap<String, Money>,
    label: &str,
    pnl: f64,
    currency: finstack_quant_core::currency::Currency,
    notes: &mut Vec<String>,
    result_invalid: &mut bool,
) {
    if pnl.is_finite() && pnl.abs() < CROSS_FACTOR_TOLERANCE {
        return;
    }
    let money = factor_money_or_invalid(pnl, currency, label, notes, result_invalid);
    by_pair.insert(label.to_string(), money);
}

const PARALLEL_DIRECTION_TOL: f64 = 1e-6;

/// Verify that a family's measured shift reflects a uniform parallel move
/// matching the opening cross-gamma experiment's scalar direction (Rec 12 Cl. 8).
fn rate_direction_is_parallel(inputs: &MetricsContext<'_>) -> bool {
    if inputs.rates_curves.is_empty()
        || inputs.shifts.rate_curves_measured != inputs.rates_curves.len()
        || !inputs.shifts.rate_shift_is_parallel
    {
        return false;
    }
    let Some(avg) = inputs.shifts.avg_rate_shift_bp else {
        return false;
    };
    for buckets in inputs.rate_keyrates.values() {
        let scale = avg.abs().max(1.0);
        if buckets
            .iter()
            .any(|(_, _, movement)| (movement - avg).abs() > PARALLEL_DIRECTION_TOL * scale)
        {
            return false;
        }
    }
    true
}

fn credit_direction_is_parallel(inputs: &MetricsContext<'_>) -> bool {
    let expected = inputs.market_deps.curves.credit_curves.len();
    if expected == 0
        || inputs.shifts.credit_curves_measured != expected
        || !inputs.shifts.credit_shift_is_parallel
    {
        return false;
    }
    let Some(avg) = inputs.shifts.avg_credit_shift_bp else {
        return false;
    };
    for buckets in inputs.credit_keyrates.values() {
        let scale = avg.abs().max(1.0);
        if buckets
            .iter()
            .any(|bucket| (bucket.move_bp - avg).abs() > PARALLEL_DIRECTION_TOL * scale)
        {
            return false;
        }
    }
    true
}

fn vol_direction_is_parallel(inputs: &MetricsContext<'_>) -> bool {
    inputs.shifts.avg_vol_shift_abs.is_some() && inputs.shifts.vol_shift_is_parallel
}

fn fx_direction_matches_experiment(inputs: &MetricsContext<'_>) -> bool {
    inputs.shifts.fx_shift_pct.is_some() && inputs.market_deps.fx_pairs.len() <= 1
}

fn spot_direction_matches_experiment(inputs: &MetricsContext<'_>) -> bool {
    inputs.shifts.avg_spot_shift_pct.is_some() && inputs.market_deps.market_scalar_ids.len() <= 1
}

pub(super) fn apply(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    non_finite_detected: &mut bool,
) -> finstack_quant_core::Result<()> {
    // Cross-factor terms (Rec 12 Cl. 8).
    //
    // Supports all seven canonical mixed second-partial families:
    // Rates×Credit, Rates×Vol, Spot×Vol, Spot×Credit, FX×Vol, FX×Rates and
    // Credit×Vol. Each term is counted once as `cross_gamma * move_x * move_y`
    // only when both coordinates are verified to match the opening experiment's
    // parallel direction; twisted curves, partial coverage, or multi-pair FX
    // proxies leave the interaction unresolved in residual with an explicit note.
    //
    // UNIT CONTRACT for Spot cross-gamma metrics:
    // `CrossGammaSpotVol` and `CrossGammaSpotCredit` are normalized to
    // percentage-point spot moves (matching `avg_spot_shift_pct`), vol points
    // (`avg_vol_shift_abs`), and basis points (`avg_credit_shift_bp`). Never
    // substitute `MetricId::Vanna`, which differs by `S₀ / 100`.
    let mut cross_by_pair = IndexMap::new();
    let currency = inputs.ccy;

    let rate_ok = rate_direction_is_parallel(inputs);
    let credit_ok = credit_direction_is_parallel(inputs);
    let vol_ok = vol_direction_is_parallel(inputs);
    let fx_ok = fx_direction_matches_experiment(inputs);
    let spot_ok = spot_direction_matches_experiment(inputs);

    let pairs = [
        (
            MetricId::CrossGammaRatesCredit,
            RATES_CREDIT,
            inputs.shifts.avg_rate_shift_bp,
            rate_ok,
            inputs.shifts.avg_credit_shift_bp,
            credit_ok,
        ),
        (
            MetricId::CrossGammaRatesVol,
            RATES_VOL,
            inputs.shifts.avg_rate_shift_bp,
            rate_ok,
            inputs.shifts.avg_vol_shift_abs,
            vol_ok,
        ),
        (
            MetricId::CrossGammaSpotVol,
            SPOT_VOL,
            inputs.shifts.avg_spot_shift_pct,
            spot_ok,
            inputs.shifts.avg_vol_shift_abs,
            vol_ok,
        ),
        (
            MetricId::CrossGammaSpotCredit,
            SPOT_CREDIT,
            inputs.shifts.avg_spot_shift_pct,
            spot_ok,
            inputs.shifts.avg_credit_shift_bp,
            credit_ok,
        ),
        (
            MetricId::CrossGammaFxVol,
            FX_VOL,
            inputs.shifts.fx_shift_pct,
            fx_ok,
            inputs.shifts.avg_vol_shift_abs,
            vol_ok,
        ),
        (
            MetricId::CrossGammaFxRates,
            FX_RATES,
            inputs.shifts.fx_shift_pct,
            fx_ok,
            inputs.shifts.avg_rate_shift_bp,
            rate_ok,
        ),
        (
            MetricId::CrossGammaCreditVol,
            CREDIT_VOL,
            inputs.shifts.avg_credit_shift_bp,
            credit_ok,
            inputs.shifts.avg_vol_shift_abs,
            vol_ok,
        ),
    ];
    for (metric, label, first_move, first_ok, second_move, second_ok) in pairs {
        let Some(cross_gamma) = inputs.val_t0.get_measures().get(metric.as_str()).copied() else {
            continue;
        };
        match (first_move, first_ok, second_move, second_ok) {
            (Some(first_move), true, Some(second_move), true) => {
                add_cross_factor_term(
                    &mut cross_by_pair,
                    label,
                    cross_gamma * first_move * second_move,
                    currency,
                    &mut attribution.meta.notes,
                    non_finite_detected,
                );
            }
            (Some(_), false, _, _) | (_, _, Some(_), false) => {
                attribution.meta.notes.push(format!(
                    "{label} cross-gamma left in residual: observed market move did not match the uniform opening-experiment direction"
                ));
            }
            _ => {}
        }
    }

    attribution.set_cross_factor_pairs(cross_by_pair)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics_based::context::{MarketShifts, MetricsContext};
    use crate::metrics_based::shifts::{CreditKeyRateBucket, RateCurveFamily};
    use finstack_quant_core::FxHashMap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
    use finstack_quant_valuations::results::ValuationResult;
    use std::sync::Arc;
    use time::macros::date;

    fn base_attribution() -> PnlAttribution {
        PnlAttribution::new(
            Money::zero(Currency::USD),
            "TEST",
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 02),
            crate::AttributionMethod::MetricsBased,
        )
    }

    fn val_with_cross_gamma(cross_gamma: f64) -> ValuationResult {
        let mut res =
            ValuationResult::stamped("TEST", date!(2025 - 01 - 01), Money::zero(Currency::USD));
        res.set_measure(MetricId::CrossGammaRatesVol, cross_gamma)
            .expect("finite");
        res
    }

    #[test]
    fn cross_gamma_rates_vol_applies_on_parallel_shift_and_defers_on_twist() {
        let disc = CurveId::new("USD-OIS");
        let rates_curves = vec![(disc.clone(), RateCurveFamily::Discount)];
        let rates_curve_ids = vec![disc.clone()];
        let instrument: Arc<dyn Instrument> = Arc::new(
            finstack_quant_valuations::instruments::equity::equity_option::EquityOption::example()
                .expect("example equity option"),
        );
        let deps = MarketDependencies::new();
        let market = MarketContext::new();
        let val_t0 = val_with_cross_gamma(2.5);
        let mut rate_keyrates: FxHashMap<CurveId, Vec<(f64, f64, f64)>> = FxHashMap::default();
        let credit_keyrates: FxHashMap<CurveId, Vec<CreditKeyRateBucket>> = FxHashMap::default();

        // Parallel: both buckets move +10 bp, vol moves +0.02 -> 2.5 * 10 * 0.02 = 0.5.
        rate_keyrates.insert(disc.clone(), vec![(2.0, 2.0, 10.0), (10.0, 10.0, 10.0)]);
        let shifts = MarketShifts {
            avg_rate_shift_bp: Some(10.0),
            rate_curves_measured: 1,
            rate_shift_is_parallel: true,
            avg_credit_shift_bp: None,
            credit_curves_measured: 0,
            credit_shift_is_parallel: false,
            unmeasured_hazard_moved: false,
            avg_vol_shift_abs: Some(0.02),
            vol_shift_is_parallel: true,
            vol_shift_error: None,
            fx_shift_pct: None,
            fx_spot_diff: None,
            avg_spot_shift_pct: None,
        };
        let mut attr = base_attribution();
        let mut non_finite = false;
        let ctx = MetricsContext {
            instrument: &instrument,
            market_t0: &market,
            market_t0_rolled: market.clone(),
            market_t1: &market,
            val_t0: &val_t0,
            time_period_days: 1.0,
            as_of_t0: date!(2025 - 01 - 01),
            as_of_t1: date!(2025 - 01 - 02),
            ccy: Currency::USD,
            market_deps: deps,
            rates_curve_ids,
            rates_curves,
            rate_keyrates,
            credit_keyrates,
            shifts,
        };
        apply(&ctx, &mut attr, &mut non_finite).expect("checked cross-factor total");
        assert!(!non_finite);
        assert!((attr.cross_factor_pnl.amount() - 0.5).abs() < 1e-12);
        assert_eq!(
            attr.cross_factor_detail
                .as_ref()
                .and_then(|d| d.by_pair.get("Rates×Vol"))
                .map(Money::amount),
            Some(0.5)
        );

        // Twisted: buckets move +5 bp and +15 bp (avg +10 bp) -> left in residual with note.
        let mut twisted_keyrates: FxHashMap<CurveId, Vec<(f64, f64, f64)>> = FxHashMap::default();
        twisted_keyrates.insert(disc, vec![(2.0, 2.0, 5.0), (10.0, 10.0, 15.0)]);
        let mut twisted_attr = base_attribution();
        let twisted_ctx = MetricsContext {
            rate_keyrates: twisted_keyrates,
            ..ctx
        };
        apply(&twisted_ctx, &mut twisted_attr, &mut non_finite)
            .expect("checked cross-factor total");
        assert!(!non_finite);
        assert_eq!(twisted_attr.cross_factor_pnl.amount(), 0.0);
        assert!(twisted_attr.cross_factor_detail.is_none());
        assert!(
            twisted_attr
                .meta
                .notes
                .iter()
                .any(|n| n.contains("Rates×Vol") && n.contains("uniform opening-experiment"))
        );

        // Parallel-only menu (empty rate_keyrates) MUST NOT vacuously pass when
        // the curve twisted (`rate_shift_is_parallel = false`).
        let mut parallel_only_twisted_attr = base_attribution();
        let parallel_only_twisted_ctx = MetricsContext {
            rate_keyrates: FxHashMap::default(),
            shifts: MarketShifts {
                rate_shift_is_parallel: false,
                ..twisted_ctx.shifts
            },
            ..twisted_ctx
        };
        apply(
            &parallel_only_twisted_ctx,
            &mut parallel_only_twisted_attr,
            &mut non_finite,
        )
        .expect("checked cross-factor total");
        assert_eq!(parallel_only_twisted_attr.cross_factor_pnl.amount(), 0.0);
        assert!(parallel_only_twisted_attr.cross_factor_detail.is_none());

        // Single-point vol skew shift (`vol_shift_is_parallel = false`) MUST be
        // deferred to residual even when `avg_vol_shift_abs` is `Some(...)`.
        let mut skew_vol_attr = base_attribution();
        let skew_vol_ctx = MetricsContext {
            shifts: MarketShifts {
                rate_shift_is_parallel: true,
                vol_shift_is_parallel: false,
                ..parallel_only_twisted_ctx.shifts
            },
            ..parallel_only_twisted_ctx
        };
        apply(&skew_vol_ctx, &mut skew_vol_attr, &mut non_finite)
            .expect("checked cross-factor total");
        assert_eq!(skew_vol_attr.cross_factor_pnl.amount(), 0.0);
        assert!(skew_vol_attr.cross_factor_detail.is_none());
    }
}
