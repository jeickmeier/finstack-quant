use super::context::{MetricsContext, can_measure};
use crate::pnl_support::factor_money_or_invalid;
use crate::{AttributionFactor as Factor, PnlAttribution};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::metrics::MetricId;
use indexmap::IndexMap;

const RATES_CREDIT: &str = "Rates×Credit";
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
        Factor::Fx => !deps.fx_pairs.is_empty(),
        _ => can_measure(deps, &factor),
    };
    let (first, second) = match label {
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

pub(super) fn apply(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    non_finite_detected: &mut bool,
) -> finstack_quant_core::Result<()> {
    // Cross-factor terms.
    //
    // The parallel attribution's pairs (see
    // [`crate::parallel::attribute_pnl_parallel`]
    // for the economic justification of the selection) that have a
    // cross-gamma metric: Rates×Credit, Spot×Vol, Spot×Credit, FX×Vol,
    // FX×Rates and Credit×Vol (the convertible pair). No instrument computes
    // a rates×vol cross-gamma, so that pair stays in the residual here. Each multiplies a
    // mixed second-partial (`CrossGamma_X_Y` metric) by the two observed
    // moves; the result enters `cross_factor_pnl` instead of either
    // factor's univariate P&L. Pairs not listed flow into the residual
    // bucket and may be material for books loaded on inflation /
    // structured / non-standard cross-effects — for those, prefer
    // parallel/waterfall attribution.
    //
    // UNIT CONTRACT for Spot cross-gamma metrics:
    // `CrossGammaSpotVol` and `CrossGammaSpotCredit` are produced by
    // `CrossFactorCalculator` using percentage-point–normalised finite
    // differences: the spot bump denominator is `spot_bump_decimal × 100`
    // (e.g. 1.0 for a 1 % bump) and the vol/credit denominator is
    // similarly in percentage-point units.  Therefore the attribution
    // below must multiply by `avg_spot_shift_pct` (percentage-point spot
    // move), `avg_vol_shift_abs` (vol points) and `avg_credit_shift_bp`
    // (basis points) — each matching its cross-gamma metric's convention.
    //
    // WARNING: Do NOT substitute `MetricId::Vanna` here as a fallback for
    // `CrossGammaSpotVol`.  `Vanna` is defined as ∂²V/(∂S_abs × ∂σ)
    // — per unit spot, per vol point — and differs from
    // `CrossGammaSpotVol` by a factor of S₀ / 100 (the spot axes differ:
    // per unit spot vs per 1 pct-pt spot move).  Using `Vanna` with
    // percentage-point moves would mis-scale the cross P&L by 100/S₀.
    //
    // TWIST LIMITATION: the rate/credit cross terms below multiply the
    // mixed second-partial by the *signed average* shifts
    // (`avg_rate_shift_bp`, `avg_credit_shift_bp`). For a twisted curve
    // those averages collapse toward zero, so the cross P&L is understated
    // — the same caveat the rates/credit convexity blocks already emit a
    // twist note for. Prefer parallel/waterfall attribution when curves are
    // twisted and cross-gamma materiality matters.
    let mut cross_by_pair = IndexMap::new();
    let currency = inputs.ccy;

    let pairs = [
        (
            MetricId::CrossGammaRatesCredit,
            RATES_CREDIT,
            inputs.shifts.avg_rate_shift_bp,
            inputs.shifts.avg_credit_shift_bp,
        ),
        (
            MetricId::CrossGammaSpotVol,
            SPOT_VOL,
            inputs.shifts.avg_spot_shift_pct,
            inputs.shifts.avg_vol_shift_abs,
        ),
        (
            MetricId::CrossGammaSpotCredit,
            SPOT_CREDIT,
            inputs.shifts.avg_spot_shift_pct,
            inputs.shifts.avg_credit_shift_bp,
        ),
        (
            MetricId::CrossGammaFxVol,
            FX_VOL,
            inputs.shifts.fx_shift_pct,
            inputs.shifts.avg_vol_shift_abs,
        ),
        (
            MetricId::CrossGammaFxRates,
            FX_RATES,
            inputs.shifts.fx_shift_pct,
            inputs.shifts.avg_rate_shift_bp,
        ),
        (
            MetricId::CrossGammaCreditVol,
            CREDIT_VOL,
            inputs.shifts.avg_credit_shift_bp,
            inputs.shifts.avg_vol_shift_abs,
        ),
    ];
    for (metric, label, first_move, second_move) in pairs {
        if let (Some(cross_gamma), Some(first_move), Some(second_move)) = (
            inputs.val_t0.get_measures().get(metric.as_str()).copied(),
            first_move,
            second_move,
        ) {
            add_cross_factor_term(
                &mut cross_by_pair,
                label,
                cross_gamma * first_move * second_move,
                currency,
                &mut attribution.meta.notes,
                non_finite_detected,
            );
        }
    }

    attribution.set_cross_factor_pairs(cross_by_pair)
}
