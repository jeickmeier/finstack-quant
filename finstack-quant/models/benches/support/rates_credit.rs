//! Curves, targets and settings of the two-factor rates and credit lattice.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditCalibrationTargets, RatesCreditConfig,
};
use time::Month;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid benchmark date")
}

/// Ten knots on a zero curve rising from 3.2% to 4.95% over 15 years.
pub(crate) fn benchmark_discount_curve() -> DiscountCurve {
    let zero_rates = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0, 15.0]
        .map(|t: f64| (t, 0.050 - 0.018 * (-t / 4.0).exp()));
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        base_date(),
        &zero_rates,
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("valid benchmark discount curve")
}

/// Ten annual hazard rates rising from 2.1% to 3.4%.
fn benchmark_hazard_curve() -> HazardCurve {
    HazardCurve::builder("CORP-HAZ")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots((1..=10).map(|year| {
            let t = f64::from(year);
            (t, 0.035 - 0.018 * (-t / 4.0).exp())
        }))
        .build()
        .expect("valid benchmark hazard curve")
}

/// Targets on `steps` equal intervals over five years.
pub(crate) fn rates_credit_targets(steps: usize) -> RatesCreditCalibrationTargets {
    let discount = benchmark_discount_curve();
    let hazard = benchmark_hazard_curve();
    // The calibration accepts only these exact coordinates of an even grid.
    let times: Vec<f64> = (0..=steps)
        .map(|i| 5.0 * (i as f64 / steps as f64))
        .collect();
    RatesCreditCalibrationTargets {
        discount_factors: times
            .iter()
            .map(|&t| discount.df(t).expect("discount factor"))
            .collect(),
        integrated_hazards: times
            .windows(2)
            .map(|pair| {
                hazard
                    .integrated_hazard(pair[0], pair[1])
                    .expect("interval hazard")
            })
            .collect(),
        times,
        recovery_rate: hazard.recovery_rate(),
    }
}

pub(crate) fn rates_credit_config(steps: usize) -> RatesCreditConfig {
    RatesCreditConfig {
        steps,
        rate_vol: 0.012,
        hazard_vol: 0.015,
        correlation: Some(0.30),
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.05,
        ..RatesCreditConfig::default()
    }
}
