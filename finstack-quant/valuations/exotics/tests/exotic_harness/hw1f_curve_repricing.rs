//! End-to-end discount-curve replay through the rate exotic Monte Carlo driver.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, Hw1fMcConfig, Hw1fMcPricer};
use std::sync::Arc;
use time::Month;

#[derive(Clone, Default)]
struct UnitBond(f64);
impl Payoff for UnitBond {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        self.0 = 1.0 / state.get_key(StateKey::BankAccount).expect("event bank");
        Ok(())
    }
    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.0, currency)
    }
    fn reset(&mut self) {
        self.0 = 0.0;
    }
}

#[test]
fn fitted_bank_reprices_sloped_curve_for_each_interpolator() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let pillars = [
        (0.0, 1.0),
        (0.25, (-0.0075_f64).exp()),
        (0.75, (-0.0325_f64).exp()),
        (1.0, (-0.04_f64).exp()),
        (3.0, (-0.135_f64).exp()),
    ];
    for style in [
        InterpStyle::LogLinear,
        InterpStyle::Linear,
        InterpStyle::MonotoneConvex,
    ] {
        let curve = Arc::new(
            DiscountCurve::builder("SLOPED")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(style)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .knots(pillars)
                .build()
                .expect("curve"),
        );
        for sigma in [0.0, 0.02] {
            for &(time, df) in &pillars[1..] {
                let pricer = Hw1fMcPricer {
                    model: FittedHullWhite::new(
                        HullWhiteParams::constant(0.1, sigma).unwrap(),
                        Arc::<DiscountCurve>::clone(&curve),
                        as_of,
                    )
                    .unwrap(),
                    config: Hw1fMcConfig {
                        num_paths: if sigma == 0.0 { 2 } else { 2048 },
                        antithetic: true,
                        seed: 42,
                        ..Default::default()
                    },
                    terminal_time: time,
                    sampling_times: Vec::new(),
                    event_times: vec![time],
                    currency: Currency::USD,
                };
                let estimate = pricer.price(UnitBond::default, None).unwrap().estimate;
                assert!(
                    (estimate.mean.amount() - df).abs()
                        < 5.0 * estimate.stderr.expect("standard error") + 1e-11,
                    "{style:?} t={time} sigma={sigma} mean={} market={df} se={}",
                    estimate.mean.amount(),
                    estimate.stderr.expect("standard error")
                );
            }
        }
    }
}

#[test]
fn rebased_act360_curve_matches_cash_date_for_coarse_and_fine_paths() {
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_models::rates::clock::model_time;
    let base = time::macros::date!(2024 - 01 - 01);
    let as_of = time::macros::date!(2024 - 07 - 01);
    let dates = [
        time::macros::date!(2025 - 01 - 15),
        time::macros::date!(2027 - 01 - 01),
        time::macros::date!(2029 - 01 - 01),
        time::macros::date!(2034 - 01 - 01),
    ];
    let knots: Vec<_> = (0..=48)
        .map(|i| {
            let t = i as f64 * 0.25;
            let zero = 0.02 + 0.03 * (1.0 - (-0.5 * t).exp());
            (t, (-zero * t).exp())
        })
        .collect();
    let curve = Arc::new(
        DiscountCurve::builder("SLOPED")
            .base_date(base)
            .day_count(DayCount::Act360)
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots(knots)
            .build()
            .unwrap(),
    );
    for min_steps_between_events in [1, 160] {
        let mut event_times = Vec::new();
        for &date in &dates {
            event_times.push(model_time(as_of, date));
            let pricer = Hw1fMcPricer {
                model: FittedHullWhite::new(
                    HullWhiteParams::constant(0.15, 0.01).unwrap(),
                    Arc::<DiscountCurve>::clone(&curve),
                    as_of,
                )
                .unwrap(),
                config: Hw1fMcConfig {
                    num_paths: 2048,
                    seed: 4242,
                    antithetic: true,
                    ..Default::default()
                },
                terminal_time: model_time(as_of, date),
                sampling_times: (1..min_steps_between_events)
                    .map(|i| {
                        model_time(as_of, date) * f64::from(i) / f64::from(min_steps_between_events)
                    })
                    .collect(),
                event_times: event_times.clone(),
                currency: Currency::USD,
            };
            let expected = curve.df_between_dates(as_of, date).unwrap();
            let est = pricer.price(UnitBond::default, None).unwrap().estimate;
            assert!(
                (est.mean.amount() - expected).abs()
                    < 5.0 * est.stderr.expect("standard error") + 1e-11,
                "as_of={as_of} cash={date} grid={min_steps_between_events} mean={} target={expected} se={}",
                est.mean.amount(),
                est.stderr.expect("standard error")
            );
        }
    }
}
