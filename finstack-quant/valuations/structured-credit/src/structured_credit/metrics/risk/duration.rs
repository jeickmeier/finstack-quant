//! Frozen-strip nominal periodic yield risk calculators for structured credit
//! (Record 21 item 1).
//!
//! All yield risk metrics operate on the entitled buyer cashflow strip with an
//! explicit nominal periodic yield `y`, positive integer frequency `m`, and
//! day-count convention. Discount-curve bumps are never used for yield risk.
//!
//! With `b = 1 + y / m` and `PV_i = CF_i · exp(-m · t_i · ln(1 + y/m))`:
//! - Dirty PV: `P = Σ PV_i` (entitled settlement cash contributes at `t = 0`)
//! - Macaulay duration: `Σ (t_i · PV_i) / P`
//! - Modified duration: `Σ ((t_i / b) · PV_i) / P`
//! - Unscaled convexity: `Σ (((t_i / b)² + t_i / (m · b²)) · PV_i) / P`
//! - Yield DV01: `-0.0001 · Σ ((t_i / b) · PV_i)`

use crate::structured_credit::metrics::metric_deal;
use crate::structured_credit::metrics::quote::SettlementQuote;
use crate::structured_credit::metrics::risk::ytm::{
    YieldSolveConfig, explicit_note_frequency, solve_yield,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use serde::{Deserialize, Serialize};

/// Frozen-strip yield risk moments at an explicit nominal periodic yield `y`
/// and integer compounding frequency `m` (Record 21 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YieldRiskMetrics {
    /// Dirty present value at yield `y` (native currency units, strictly positive).
    pub dirty_pv: f64,
    /// Macaulay duration in years: `Σ(t_i · PV_i) / dirty_pv`.
    pub macaulay_duration: f64,
    /// Modified duration in years: `Σ((t_i / (1 + y/m)) · PV_i) / dirty_pv`.
    pub modified_duration: f64,
    /// Unscaled convexity in years²: `Σ(((t_i / b)² + t_i / (m · b²)) · PV_i) / dirty_pv`.
    pub convexity: f64,
    /// Signed currency price sensitivity per +1 bp yield move:
    /// `-0.0001 · Σ((t_i / b) · PV_i)`.
    pub yield_dv01: f64,
}

/// Compute frozen-strip Macaulay duration, modified duration, unscaled
/// convexity, and yield DV01 at an explicit nominal periodic yield `y`,
/// compounding frequency `m`, and day-count convention.
///
/// Entitled same-day settlement cash (`date == settlement`) contributes at
/// `t = 0` with discount factor `1.0`. Flows strictly before `settlement` are
/// ignored.
///
/// # Arguments
///
/// * `cashflows` - Entitled dated cashflows in one currency.
/// * `settlement` - Settlement date and origin for elapsed time `t`.
/// * `yield_rate` - Annual decimal nominal periodic yield `y > -frequency`.
/// * `frequency` - Positive integer compounding periods per year (`m`).
/// * `day_count` - Day-count convention for settlement-relative time `t`.
///
/// # Errors
///
/// Returns `Error::Validation` when `frequency == 0`, `1 + yield_rate / m <= 0`,
/// any flow is non-finite, or the resulting dirty present value is not positive.
pub fn calculate_yield_risk(
    cashflows: &[(Date, Money)],
    settlement: Date,
    yield_rate: f64,
    frequency: u32,
    day_count: DayCount,
) -> Result<YieldRiskMetrics> {
    if frequency == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "yield risk requires a positive integer compounding frequency".into(),
        ));
    }
    let m = f64::from(frequency);
    let ratio = yield_rate / m;
    let base = 1.0 + ratio;
    if !yield_rate.is_finite() || !base.is_finite() || base <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "yield risk requires finite yield with 1 + y/m > 0, got y={yield_rate}, m={frequency}"
        )));
    }
    let log_base = ratio.ln_1p();

    let mut pv_acc = NeumaierAccumulator::new();
    let mut mac_acc = NeumaierAccumulator::new();
    let mut mod_acc = NeumaierAccumulator::new();
    let mut conv_acc = NeumaierAccumulator::new();

    for &(date, amount) in cashflows {
        if date < settlement {
            continue;
        }
        let amt = amount.amount();
        if !amt.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "yield risk cashflows must be finite".into(),
            ));
        }
        let t = if date == settlement {
            0.0
        } else {
            day_count.year_fraction(settlement, date, DayCountContext::default())?
        };
        let df = if t <= 0.0 {
            1.0
        } else {
            (-m * t * log_base).exp()
        };
        if !df.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "yield risk discount factor overflowed".into(),
            ));
        }
        let pv = amt * df;
        pv_acc.add(pv)?;
        if t > 0.0 {
            let t_over_b = t / base;
            mac_acc.add(t * pv)?;
            mod_acc.add(t_over_b * pv)?;
            conv_acc.add((t_over_b * t_over_b + t / (m * base * base)) * pv)?;
        }
    }

    let dirty_pv = pv_acc.get_total()?;
    if !dirty_pv.is_finite() || dirty_pv <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "yield risk requires strictly positive dirty PV, got {dirty_pv}"
        )));
    }
    let mac_sum = mac_acc.get_total()?;
    let mod_sum = mod_acc.get_total()?;
    let conv_sum = conv_acc.get_total()?;

    Ok(YieldRiskMetrics {
        dirty_pv,
        macaulay_duration: mac_sum / dirty_pv,
        modified_duration: mod_sum / dirty_pv,
        convexity: conv_sum / dirty_pv,
        yield_dv01: -ONE_BASIS_POINT * mod_sum,
    })
}

/// Resolve the nominal periodic yield and compute frozen-strip yield risk
/// metrics from the registry `MetricContext`.
pub(crate) fn context_yield_risk(context: &mut MetricContext) -> Result<YieldRiskMetrics> {
    let quote = SettlementQuote::from_context(context)?;
    let deal = metric_deal(context)?;
    let tranche = context
        .ext::<crate::structured_credit::TrancheCashflows>()
        .and_then(|flows| {
            deal.tranches
                .tranches
                .iter()
                .find(|t| t.id.as_str() == flows.tranche_id)
        })
        .or_else(|| (deal.tranches.tranches.len() == 1).then(|| &deal.tranches.tranches[0]))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "structured-credit yield duration/convexity requires an explicit tranche in scope"
                    .into(),
            )
        })?;
    let frequency = explicit_note_frequency(tranche)?;
    let config = YieldSolveConfig::standard(frequency, tranche.day_count)?;
    let entitled = quote.entitled_flows(deal, context.require_cashflows()?);
    let target = match quote.external_target(deal)? {
        Some(t) => t,
        None => {
            let curve = context
                .curves
                .get_discount(deal.discount_curve_id.as_str())?;
            quote.model_dirty_for_deal(deal, context.require_cashflows()?, curve.as_ref())?
        }
    };
    let y = solve_yield(&entitled, quote.settlement, target, &config)?;
    calculate_yield_risk(
        &entitled,
        quote.settlement,
        y,
        config.frequency,
        config.day_count,
    )
}

/// Calculates Macaulay duration for structured credit from the frozen buyer
/// strip's nominal periodic yield moments.
pub(crate) struct MacaulayDurationCalculator;

impl MetricCalculator for MacaulayDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        Ok(context_yield_risk(context)?.macaulay_duration)
    }
}

/// Calculates modified duration for structured credit from the frozen buyer
/// strip's nominal periodic yield moments.
pub(crate) struct ModifiedDurationCalculator;

impl MetricCalculator for ModifiedDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        Ok(context_yield_risk(context)?.modified_duration)
    }
}

/// Calculate tranche-specific modified duration in years from an entitled
/// cashflow strip at an explicit nominal periodic yield `y`, compounding
/// frequency `m`, and day-count convention.
///
/// # Arguments
///
/// * `cashflows` - Entitled dated cashflows in one currency.
/// * `settlement` - Settlement date and origin for elapsed time `t`.
/// * `yield_rate` - Annual decimal nominal periodic yield `y > -frequency`.
/// * `frequency` - Positive integer compounding periods per year (`m`).
/// * `day_count` - Day-count convention for settlement-relative time `t`.
///
/// # Errors
///
/// Returns `Error::Validation` when parameters are invalid or the dirty PV is
/// not positive.
pub fn calculate_tranche_duration(
    cashflows: &[(Date, Money)],
    settlement: Date,
    yield_rate: f64,
    frequency: u32,
    day_count: DayCount,
) -> Result<f64> {
    Ok(
        calculate_yield_risk(cashflows, settlement, yield_rate, frequency, day_count)?
            .modified_duration,
    )
}

#[cfg(test)]
mod yield_risk_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn yield_risk_moments_include_same_day_cash_and_reject_nonpositive_pv() {
        let settlement = date!(2025 - 01 - 01);
        let t1 = date!(2026 - 01 - 01);
        let flows = vec![
            (settlement, Money::from((5_i64, Currency::USD))),
            (t1, Money::from((105_i64, Currency::USD))),
        ];
        // Offline 50-digit Decimal reference for 5 on settlement + 105 at 1y
        // (Thirty360) at 10% semiannual nominal yield.
        let risk =
            calculate_yield_risk(&flows, settlement, 0.10, 2, DayCount::Thirty360).expect("risk");
        assert!((risk.dirty_pv - 100.238_095_238_095_24).abs() < 1e-12);
        assert!((risk.macaulay_duration - 0.950_118_764_845_605_7).abs() < 1e-12);
        assert!((risk.modified_duration - 0.904_875_014_138_672_1).abs() < 1e-12);
        assert!((risk.convexity - 1.292_678_591_626_674_4).abs() < 1e-12);
        assert!((risk.yield_dv01 - (-0.009_070_294_784_580_5)).abs() < 1e-12);

        let zero_flows = vec![(t1, Money::from((0_i64, Currency::USD)))];
        assert!(
            calculate_yield_risk(&zero_flows, settlement, 0.05, 2, DayCount::Thirty360).is_err()
        );
        assert!(calculate_yield_risk(&flows, settlement, -2.0, 2, DayCount::Thirty360).is_err());
        assert!(calculate_yield_risk(&flows, settlement, 0.05, 0, DayCount::Thirty360).is_err());
    }
}
