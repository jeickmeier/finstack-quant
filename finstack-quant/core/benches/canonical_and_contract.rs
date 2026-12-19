//! Checked benchmarks for canonical JSON serialization, content hashing, JSON contract checking/parsing, IDs, rates, and wire enum codecs.
//!
//! Fixture construction and independent preflight checks (including fixed
//! SHA-256 verification and strict limit rejection checks) run inside each
//! selected Criterion case closure before timing.

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_core::contract::{LoadLimits, check_json_limits, parse_json_value};
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContextState, VolatilityClock,
};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_core::wire::{serde_label, serde_parse};
use std::fmt::Write as _;
use std::hint::black_box;
use std::str::FromStr;
use time::Month;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).expect("valid fixture date")
}

fn small_clock() -> VolatilityClock {
    VolatilityClock::new(
        base_date(),
        DayCount::Act365F,
        DayCountContextState::default(),
    )
    .expect("valid clock")
}

fn build_market_state(n_curves: usize, n_prices: usize) -> MarketContextState {
    let mut ctx = MarketContext::new();
    let grids: Vec<Vec<(f64, f64)>> =
        serde_json::from_str(include_str!("data/canonical_inputs.json")).expect("discount grids");
    assert_eq!(grids.len(), 20);
    for (c, knots) in grids.into_iter().cycle().take(n_curves).enumerate() {
        assert_eq!(knots.len(), 40);
        let curve = DiscountCurve::builder(format!("CURVE_{c:03}"))
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(knots)
            .build()
            .expect("valid curve");
        ctx.insert_mut(curve).expect("insert curve");
    }
    for p in 0..n_prices {
        ctx = ctx.insert_price(
            format!("SCALAR_{p:02}"),
            MarketScalar::unitless(100.0 + p as f64 * 1.25).expect("valid unitless scalar"),
        );
    }
    MarketContextState::try_from(&ctx).expect("state snapshot")
}

// Independent Python compact sorted JSON, schema v1 and SHA-256 in the c1 domain.
fn market_control(n_curves: usize) -> (usize, &'static str) {
    match n_curves {
        16 => (
            19366,
            "sha256:26f79fc320ed394cce7a163fd3b38c18b8a6f3875d6e74afd2db04b1eb72bbd4",
        ),
        128 => (
            153164,
            "sha256:9036cd39442555b2d87124e22ef219abec668bd2d0ca539d3c129928191cb422",
        ),
        _ => panic!("unknown market workload"),
    }
}

fn bench_canonical_bytes(c: &mut Criterion) {
    let mut group = c.benchmark_group("canonical_bytes");

    group.bench_function("small_struct", |b| {
        let clock = small_clock();
        let bytes = to_canonical_bytes(&clock).expect("canonical small");
        let bytes2 = to_canonical_bytes(&clock).expect("canonical small repeat");
        assert_eq!(bytes, bytes2);
        assert_eq!(bytes, br#"{"context":{"bus_basis":null,"calendar_id":null,"coupon_period":null,"end_is_termination_date":null,"frequency":null},"day_count":"act_365f","reference_date":"2025-01-15"}"#);
        let parsed: VolatilityClock = serde_json::from_slice(&bytes).expect("roundtrip clock");
        assert_eq!(parsed.get_reference_date(), clock.get_reference_date());
        drop((bytes, bytes2));
        b.iter(|| black_box(to_canonical_bytes(black_box(&clock)).expect("canonical small")));
    });

    for (name, n_curves, n_prices, min_bytes) in [
        ("medium_market_16_curves", 16usize, 4usize, 10_000usize),
        ("large_market_128_curves", 128, 16, 100_000),
    ] {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            let bytes = to_canonical_bytes(&state).expect("canonical state");
            let bytes2 = to_canonical_bytes(&state).expect("canonical state repeat");
            assert_eq!(bytes, bytes2);
            assert_eq!(bytes.len(), market_control(n_curves).0);
            assert!(
                bytes.len() > min_bytes,
                "{name}: expected > {min_bytes} bytes, got {}",
                bytes.len()
            );
            let roundtrip: MarketContextState =
                serde_json::from_slice(&bytes).expect("roundtrip state");
            assert_eq!(roundtrip.curves.len(), n_curves);
            assert_eq!(roundtrip.prices.len(), n_prices);
            drop((bytes, bytes2, roundtrip));
            b.iter(|| black_box(to_canonical_bytes(black_box(&state)).expect("canonical state")));
        });
    }

    group.finish();
}

fn bench_canonical_content_hash(c: &mut Criterion) {
    let mut group = c.benchmark_group("canonical_content_hash");

    group.bench_function("small_struct", |b| {
        let clock = small_clock();
        let hash = content_hash(&clock).expect("hash small");
        assert_eq!(hash.len(), 71);
        assert!(hash.starts_with("sha256:"));
        assert!(hash[7..].bytes().all(|ch| ch.is_ascii_hexdigit()));
        assert_eq!(
            hash,
            "sha256:e09170d9772f8778a8d09afd2a9e51a672e6707d4fae2490be0afcbc9b94de45"
        );
        drop(hash);
        b.iter(|| black_box(content_hash(black_box(&clock)).expect("hash small")));
    });

    for (name, n_curves, n_prices) in [
        ("medium_market_16_curves", 16usize, 4usize),
        ("large_market_128_curves", 128, 16),
    ] {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            let hash = content_hash(&state).expect("hash state");
            let bytes = to_canonical_bytes(&state).expect("canonical bytes");
            assert_eq!(hash.len(), 71);
            let (size, expected) = market_control(n_curves);
            assert_eq!(bytes.len(), size);
            assert_eq!(hash, expected);
            drop((hash, bytes));
            b.iter(|| black_box(content_hash(black_box(&state)).expect("hash state")));
        });
    }

    group.finish();
}

fn bench_contract_json_limits(c: &mut Criterion) {
    let mut group = c.benchmark_group("contract_json_limits");

    for (name, n_curves, n_prices) in [
        ("medium_market_16_curves", 16usize, 4usize),
        ("large_market_128_curves", 128, 16),
    ] {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            let bytes = to_canonical_bytes(&state).expect("canonical bytes");
            let limits = LoadLimits::default();
            check_json_limits(&bytes, &limits).expect("limits pass");
            let tight = limits.with_max_bytes(market_control(n_curves).0 - 1);
            assert!(
                check_json_limits(&bytes, &tight).is_err(),
                "tight byte limit must reject"
            );
            b.iter(|| {
                check_json_limits(black_box(bytes.as_slice()), black_box(&limits))
                    .expect("limits pass");
                black_box(());
            });
        });
    }

    group.finish();
}

fn bench_contract_parse_json_value(c: &mut Criterion) {
    let mut group = c.benchmark_group("contract_parse_json_value");

    for (name, n_curves, n_prices) in [
        ("medium_market_16_curves", 16usize, 4usize),
        ("large_market_128_curves", 128, 16),
    ] {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            let bytes = to_canonical_bytes(&state).expect("canonical bytes");
            let limits = LoadLimits::default();
            let val = parse_json_value(&bytes, &limits).expect("parse_json_value");
            let obj = val.as_object().expect("JSON object");
            assert_eq!(
                obj.get("curves")
                    .and_then(serde_json::Value::as_array)
                    .map(Vec::len),
                Some(n_curves)
            );
            assert!(obj.contains_key("schema_version"));
            drop(val);
            b.iter(|| {
                black_box(
                    parse_json_value(black_box(bytes.as_slice()), black_box(&limits))
                        .expect("parse_json_value"),
                )
            });
        });
    }

    group.finish();
}

fn bench_id_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("id_ops");

    group.bench_function("curve_id_from_str", |b| {
        let id = CurveId::from("USD-SOFR-OIS-10Y");
        assert_eq!(id.as_str(), "USD-SOFR-OIS-10Y");
        drop(id);
        b.iter(|| black_box(CurveId::from(black_box("USD-SOFR-OIS-10Y"))));
    });

    group.bench_function("fxhashmap_lookup_by_str_64", |b| {
        let mut map: FxHashMap<CurveId, f64> = FxHashMap::default();
        for i in 0..64 {
            map.insert(
                CurveId::from(format!("CURVE_{i:03}")),
                0.01 + i as f64 * 0.001,
            );
        }
        let expected = 0.052000000000000005;
        assert_eq!(map.get("CURVE_042").copied(), Some(expected));
        b.iter(|| black_box(black_box(&map).get(black_box("CURVE_042")).copied()));
    });

    group.bench_function("fxhashmap_lookup_by_curve_id_64", |b| {
        let mut map: FxHashMap<CurveId, f64> = FxHashMap::default();
        for i in 0..64 {
            map.insert(
                CurveId::from(format!("CURVE_{i:03}")),
                0.01 + i as f64 * 0.001,
            );
        }
        let target = CurveId::from("CURVE_042");
        let expected = 0.052000000000000005;
        assert_eq!(map.get(&target).copied(), Some(expected));
        b.iter(|| black_box(black_box(&map).get(black_box(&target)).copied()));
    });

    group.finish();
}

fn bench_rate_from_str(c: &mut Criterion) {
    let mut group = c.benchmark_group("rate_from_str");

    for (name, input, expected) in [
        ("percent_5_25", "5.25%", 0.0525_f64),
        ("bp_25", "25bp", 0.0025_f64),
        ("decimal_0_05", "0.05", 0.05_f64),
    ] {
        group.bench_function(name, |b| {
            let parsed = Rate::from_str(input).expect("rate parse");
            assert!((parsed.as_decimal() - expected).abs() <= 1e-15);
            b.iter(|| black_box(Rate::from_str(black_box(input)).expect("rate parse")));
        });
    }

    group.finish();
}

fn bench_wire_enum_codec(c: &mut Criterion) {
    let mut group = c.benchmark_group("wire_enum_codec");

    group.bench_function("daycount_display_buf", |b| {
        let dc = DayCount::ThirtyE360Isda;
        let mut buf = String::with_capacity(32);
        write!(&mut buf, "{dc}").expect("dc display");
        assert_eq!(buf, "30e_360_isda");
        b.iter(|| {
            buf.clear();
            write!(&mut buf, "{}", black_box(dc)).expect("dc display");
            black_box(buf.as_str());
        });
    });

    group.bench_function("daycount_from_str", |b| {
        let parsed = DayCount::from_str("30e_360_isda").expect("dc parse");
        assert_eq!(parsed, DayCount::ThirtyE360Isda);
        b.iter(|| black_box(DayCount::from_str(black_box("30e_360_isda")).expect("dc parse")));
    });

    group.bench_function("bdc_display_buf", |b| {
        let bdc = BusinessDayConvention::ModifiedFollowing;
        let mut buf = String::with_capacity(32);
        write!(&mut buf, "{bdc}").expect("bdc display");
        assert_eq!(buf, "modified_following");
        b.iter(|| {
            buf.clear();
            write!(&mut buf, "{}", black_box(bdc)).expect("bdc display");
            black_box(buf.as_str());
        });
    });

    group.bench_function("bdc_from_str", |b| {
        let parsed = BusinessDayConvention::from_str("modified_following").expect("bdc parse");
        assert_eq!(parsed, BusinessDayConvention::ModifiedFollowing);
        b.iter(|| {
            black_box(
                BusinessDayConvention::from_str(black_box("modified_following"))
                    .expect("bdc parse"),
            )
        });
    });

    group.bench_function("serde_label_daycount", |b| {
        let dc = DayCount::ActActIsma;
        let label = serde_label(&dc).expect("serde_label");
        assert_eq!(label, "act_act_isma");
        drop(label);
        b.iter(|| black_box(serde_label(black_box(&dc)).expect("serde_label")));
    });

    group.bench_function("serde_parse_daycount", |b| {
        let parsed: DayCount = serde_parse("act_act_isma").expect("serde_parse");
        assert_eq!(parsed, DayCount::ActActIsma);
        b.iter(|| black_box(serde_parse::<DayCount>(black_box("act_act_isma")).expect("parse")));
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_canonical_bytes,
    bench_canonical_content_hash,
    bench_contract_json_limits,
    bench_contract_parse_json_value,
    bench_id_ops,
    bench_rate_from_str,
    bench_wire_enum_codec,
);
criterion_main!(benches);
