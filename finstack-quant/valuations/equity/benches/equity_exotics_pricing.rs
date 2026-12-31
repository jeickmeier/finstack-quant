//! Equity path-dependent Monte Carlo pricing benchmarks (autocallable and cliquet).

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
use time::macros::date;

#[path = "../../benches/support/equity_mc.rs"]
mod equity_mc;
use equity_mc::{as_of, create_mc_market};
#[path = "../../benches/support/mod.rs"]
mod support;

fn autocallable_note(mc_paths: usize) -> Autocallable {
    let observation_dates = vec![
        date!(2025 - 04 - 01),
        date!(2025 - 07 - 01),
        date!(2025 - 10 - 01),
        date!(2026 - 01 - 01),
    ];
    Autocallable {
        id: "AUTO-BENCH".into(),
        underlying_ticker: "SPOT".into(),
        payment_dates: observation_dates.clone(),
        expiry: date!(2026 - 01 - 01),
        observation_dates,
        autocall_barriers: vec![1.0; n],
        coupons: vec![0.02; n],
        coupon_barriers: vec![0.70; n],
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
    let mut group = c.benchmark_group("autocallable_mc_10_knots");
    let as_of = as_of();
    let paths = 2_500_u64;
    group.throughput(Throughput::Elements(paths));
    group.bench_with_input(BenchmarkId::from_parameter(paths), &paths, |b, &paths| {
        let market = create_mc_market(as_of);
        let note = autocallable_note(paths as usize);
        assert_eq!(note.default_model(), ModelKey::MonteCarloGBM);
        support::bench(
            b,
            || {
                note.value(black_box(&market), black_box(as_of))
                    .expect("autocallable Monte Carlo price")
            },
            |value| assert!(value.amount().is_finite()),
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

    CliquetOption::builder()
        .payoff_type(
            finstack_quant_models::monte_carlo::payoff::cliquet::CliquetPayoffType::Additive,
        )
        .strike_setting_date_opt(Some(as_of))
        .id(InstrumentId::new("CLIQ-BENCH"))
        .underlying_ticker("SPOT".to_string())
        .reset_dates(reset_dates)
        .expiry(as_of + time::Duration::days(365))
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
        .expect("cliquet option")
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
            support::bench(
                b,
                || {
                    option
                        .value(black_box(&market), black_box(as_of))
                        .expect("cliquet Monte Carlo price")
                },
                |value| assert!(value.amount().is_finite()),
            );
        },
    );
    group.finish();
}

criterion_group!(benches, bench_autocallable_mc, bench_cliquet_option_mc);
criterion_main!(benches);
