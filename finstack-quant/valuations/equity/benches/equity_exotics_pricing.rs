//! Equity path-dependent Monte Carlo pricing benchmarks (autocallable and cliquet).

#![allow(clippy::unwrap_used)]

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::payoff::autocallable::FinalPayoffType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_equity::autocallable::{AutocallRow, Autocallable};
use finstack_quant_valuations_equity::cliquet_option::CliquetOption;
use std::hint::black_box;
use time::Month;

#[path = "../../benches/support/equity_mc.rs"]
mod equity_mc;
use equity_mc::{as_of, assert_usd_value, create_mc_market, fixture_fields};
#[path = "../../benches/support/record.rs"]
mod record;
#[path = "../../benches/support/mod.rs"]
mod support;

fn autocallable_note(mc_paths: usize) -> Autocallable {
    let observation_dates = vec![
        Date::from_calendar_date(2025, Month::April, 1).unwrap(),
        Date::from_calendar_date(2025, Month::July, 1).unwrap(),
        Date::from_calendar_date(2025, Month::October, 1).unwrap(),
        Date::from_calendar_date(2026, Month::January, 1).unwrap(),
    ];
    Autocallable {
        id: "AUTO-BENCH".into(),
        underlying_ticker: "SPOT".into(),

        expiry: *observation_dates.last().unwrap(),
        observations: observation_dates
            .into_iter()
            .map(|date| AutocallRow {
                date,
                payment_date: Some(date),
                call: Some(1.),
                coupon: Some((0.7, 0.02)),
                coupon_status: None,
            })
            .collect(),
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        day_count: DayCount::Act365F,
        discount_curve_id: CurveId::new("USD-OIS"),
        spot_id: "SPOT".into(),
        vol_surface_id: CurveId::new("SPOT_VOL"),
        div_yield_id: Some(PriceId::new("SPOT_DIV")),
        principal_status: None,
        strike_setting_date: None,
        initial_level: Some(100.),
        past_fixings: vec![],
        instrument_pricing_overrides: InstrumentPricingOverrides::default().with_mc_paths(mc_paths),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

fn bench_autocallable_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("autocallable_mc");
    let as_of = as_of();
    let paths = 2_500_u64;
    group.throughput(Throughput::Elements(paths));
    group.bench_with_input(BenchmarkId::from_parameter(paths), &paths, |b, &paths| {
        let market = create_mc_market(as_of);
        let note = autocallable_note(paths as usize);
        assert_eq!(note.default_model(), ModelKey::MonteCarloGBM);
        assert_eq!(
            note.instrument_pricing_overrides.model_config.mc_paths,
            Some(paths as usize)
        );
        support::bench(
            b,
            || {
                note.value(black_box(&market), black_box(as_of))
                    .expect("autocallable Monte Carlo price")
            },
            |value| {
                assert_usd_value(value);
                record::capture(&format!("autocallable_mc/{paths}"), || {
                    serde_json::json!({
                        "fixture": fixture_fields(&note, &market, as_of, ModelKey::MonteCarloGBM),
                        "output": {"value": value, "standard_error": null, "diagnostic_status": "Instrument::value returns PV only"},
                    })
                });
            },
        );
    });
    group.finish();
}

fn make_cliquet(as_of: Date, n_resets: usize) -> CliquetOption {
    let reset_dates: Vec<Date> = (1..=n_resets)
        .map(|i| {
            let days = (365 * i / n_resets) as i64;
            as_of + time::Duration::days(days)
        })
        .collect();
    let expiry = *reset_dates.last().unwrap();

    CliquetOption::builder()
        .payoff_type(
            finstack_quant_models::monte_carlo::payoff::cliquet::CliquetPayoffType::Additive,
        )
        .strike_setting_date_opt(Some(as_of))
        .id(InstrumentId::new("CLIQ-BENCH"))
        .underlying_ticker("SPOT".to_string())
        .reset_dates(reset_dates)
        .expiry(expiry)
        .local_cap(0.05)
        .local_floor(0.0)
        .global_cap(0.20)
        .global_floor(0.0)
        .notional(Money::new(100_000.0, Currency::USD).expect("valid money fixture"))
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPOT".into())
        .vol_surface_id(CurveId::new("SPOT_VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPOT_DIV")))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn bench_cliquet_option_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("cliquet_option_mc");
    let as_of = as_of();
    let n_resets = 12;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{n_resets}resets")),
        &n_resets,
        |b, &n_resets| {
            let market = create_mc_market(as_of);
            let option = make_cliquet(as_of, n_resets);
            assert_eq!(option.default_model(), ModelKey::MonteCarloGBM);
            assert_eq!(option.reset_dates.len(), n_resets);
            support::bench(
                b,
                || {
                    option
                        .value(black_box(&market), black_box(as_of))
                        .expect("cliquet Monte Carlo price")
                },
                |value| {
                    assert_usd_value(value);
                    record::capture(&format!("cliquet_option_mc/{n_resets}resets"), || {
                        serde_json::json!({
                            "fixture": fixture_fields(&option, &market, as_of, ModelKey::MonteCarloGBM),
                            "output": {"value": value, "standard_error": null, "diagnostic_status": "Instrument::value returns PV only"},
                        })
                    });
                },
            );
        },
    );
    group.finish();
}

criterion_group!(benches, bench_autocallable_mc, bench_cliquet_option_mc);
criterion_main!(benches);
