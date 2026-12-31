//! End-to-end discount-curve replay through the rate exotic Monte Carlo driver.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::principal_note;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, Hw1fMcConfig, Hw1fMcPricer};
use std::sync::Arc;
use time::Month;

#[test]
fn fitted_bank_reprices_sloped_curve_for_each_interpolator() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let pillars = [
        (0.0, 1.0),
        (0.25, 0.992_528_054_819_138_4),
        (0.75, 0.968_022_449_831_306),
        (1.0, 0.960_789_439_152_323_2),
        (3.0, 0.873_715_911_688_034_4),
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
            // Model times are the exact curve knots. The dates label the
            // principal payments for the production payoff.
            for (&(time, df), date) in pillars[1..].iter().zip([
                time::macros::date!(2025 - 04 - 01),
                time::macros::date!(2025 - 10 - 01),
                time::macros::date!(2026 - 01 - 01),
                time::macros::date!(2028 - 01 - 01),
            ]) {
                let pricer = Hw1fMcPricer {
                    model: FittedHullWhite::new(
                        HullWhiteParams::constant(0.1, sigma).unwrap(),
                        Arc::<DiscountCurve>::clone(&curve),
                        as_of,
                    )
                    .unwrap(),
                    config: Hw1fMcConfig {
                        antithetic: true,
                        seed: 42,
                        ..Default::default()
                    }
                    .sampling(),
                    terminal_time: time,
                    sampling_times: Vec::new(),
                    event_times: vec![time],
                    currency: Currency::USD,
                };
                let note = principal_note(1, date, 1.0, &[], 0.03);
                let estimate = pricer.price(|| note.clone(), None).unwrap().estimate;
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
    // Offline log-linear ACT/360 factors rebased to July 1, 2024.
    let dates = [
        (time::macros::date!(2025 - 01 - 15), 0.979_558_653_664_975_5),
        (time::macros::date!(2027 - 01 - 01), 0.887_998_049_044_478_5),
        (time::macros::date!(2029 - 01 - 01), 0.795_967_777_112_732_8),
        (time::macros::date!(2034 - 01 - 01), 0.611_438_063_519_138_9),
    ];
    // Quarterly zero rates start at 2% and approach 5% at decay 0.5.
    let knots = [
        (0.0, 1.0),
        (0.25, 0.9941359876016561),
        (0.5, 0.9867703037596833),
        (0.75, 0.9782050276182342),
        (1.0, 0.9686963502757735),
        (1.25, 0.9584597630777427),
        (1.5, 0.947675149148223),
        (1.75, 0.9364915838351072),
        (2.0, 0.9250317353888833),
        (2.25, 0.9133958164347394),
        (2.5, 0.9016650762490541),
        (2.75, 0.8899048488764917),
        (3.0, 0.8781671869052811),
        (3.25, 0.8664931184220003),
        (3.5, 0.8549145676305848),
        (3.75, 0.8434559795299704),
        (4.0, 0.832135687091328),
        (4.25, 0.8209670563805995),
        (4.5, 0.8099594415869751),
        (4.75, 0.7991189783023688),
        (5.0, 0.7884492398747436),
        (5.25, 0.7779517783599935),
        (5.5, 0.7676265685908464),
        (5.75, 0.7574723711936077),
        (6.0, 0.7474870280151326),
        (6.25, 0.7376677013581876),
        (6.5, 0.7280110666397132),
        (6.75, 0.7185134665558081),
        (7.0, 0.7091710335308743),
        (7.25, 0.6999797861184363),
        (7.5, 0.6909357040816371),
        (7.75, 0.6820347860886389),
        (8.0, 0.6732730932909777),
        (8.25, 0.6646467814927414),
        (8.5, 0.6561521241490645),
        (8.75, 0.6477855280398772),
        (9.0, 0.6395435431371119),
        (9.25, 0.6314228679104179),
        (9.5, 0.6234203510891444),
        (9.75, 0.6155329907095622),
        (10.0, 0.6077579311197416),
        (10.25, 0.6000924584849413),
        (10.5, 0.5925339952293577),
        (10.75, 0.5850800937618941),
        (11.0, 0.5777284297611234),
        (11.25, 0.5704767952351972),
        (11.5, 0.5633230915238998),
        (11.75, 0.5562653223705167),
        (12.0, 0.5493015871591402),
    ];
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
        for &(date, expected) in &dates {
            event_times.push(model_time(as_of, date));
            let pricer = Hw1fMcPricer {
                model: FittedHullWhite::new(
                    HullWhiteParams::constant(0.15, 0.01).unwrap(),
                    Arc::<DiscountCurve>::clone(&curve),
                    as_of,
                )
                .unwrap(),
                config: Hw1fMcConfig {
                    seed: 4242,
                    antithetic: true,
                    ..Default::default()
                }
                .sampling(),
                terminal_time: model_time(as_of, date),
                sampling_times: (1..min_steps_between_events)
                    .map(|i| {
                        model_time(as_of, date) * f64::from(i) / f64::from(min_steps_between_events)
                    })
                    .collect(),
                event_times: event_times.clone(),
                currency: Currency::USD,
            };
            let discount = curve.df_between_dates(as_of, date).unwrap();
            assert!((discount - expected).abs() < 1e-14);
            let note = principal_note(event_times.len(), date, 1.0, &[], 0.02);
            let est = pricer.price(|| note.clone(), None).unwrap().estimate;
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
