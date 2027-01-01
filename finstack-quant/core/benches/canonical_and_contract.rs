//! Benchmarks for canonical JSON serialization, content hashing, JSON contract checking/parsing, IDs, rates, and wire enum codecs.
//!
//! Market payloads hold 2, 16 or 128 discount curves of 40 knots. Each selected
//! case builds its input before timing.

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_core::contract::{LoadLimits, check_json_limits, parse_json_value};
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContextState, VolatilityClock,
};
use finstack_quant_core::market_data::context::MarketContextState;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_core::wire::{serde_label, serde_parse};
use std::fmt::Write as _;
use std::hint::black_box;
use std::str::FromStr;

#[path = "support/curves.rs"]
mod curves;
#[path = "support/market_state.rs"]
mod market_state;
use market_state::{base_date, build_market_state};

/// Name, discount curves and scalar prices of each market payload.
const MARKETS: [(&str, usize, usize); 3] = [
    ("small_market_2_curves", 2, 1),
    ("medium_market_16_curves", 16, 4),
    ("large_market_128_curves", 128, 16),
];

fn small_clock() -> VolatilityClock {
    VolatilityClock::new(
        base_date(),
        DayCount::Act365F,
        DayCountContextState::default(),
    )
    .expect("valid clock")
}

fn bench_canonical_bytes(c: &mut Criterion) {
    let mut group = c.benchmark_group("canonical_bytes");

    group.bench_function("small_struct", |b| {
        let clock = small_clock();
        b.iter(|| black_box(to_canonical_bytes(black_box(&clock)).expect("canonical small")));
    });

    for (name, n_curves, n_prices) in MARKETS {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            let bytes = to_canonical_bytes(&state).expect("canonical state");
            let roundtrip: MarketContextState =
                serde_json::from_slice(&bytes).expect("roundtrip state");
            assert_eq!(roundtrip.curves.len(), n_curves);
            assert_eq!(roundtrip.prices.len(), n_prices);
            drop((bytes, roundtrip));
            b.iter(|| black_box(to_canonical_bytes(black_box(&state)).expect("canonical state")));
        });
    }

    group.finish();
}

fn bench_canonical_content_hash(c: &mut Criterion) {
    let mut group = c.benchmark_group("canonical_content_hash");

    group.bench_function("small_struct", |b| {
        let clock = small_clock();
        b.iter(|| black_box(content_hash(black_box(&clock)).expect("hash small")));
    });

    for (name, n_curves, n_prices) in MARKETS {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            b.iter(|| black_box(content_hash(black_box(&state)).expect("hash state")));
        });
    }

    group.finish();
}

fn bench_contract_json_limits(c: &mut Criterion) {
    let mut group = c.benchmark_group("contract_json_limits");

    for (name, n_curves, n_prices) in MARKETS {
        group.bench_function(name, |b| {
            let state = build_market_state(n_curves, n_prices);
            let bytes = to_canonical_bytes(&state).expect("canonical bytes");
            let limits = LoadLimits::default();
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

    for (name, n_curves, n_prices) in MARKETS {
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
        b.iter(|| black_box(black_box(&map).get(black_box(&target)).copied()));
    });

    group.finish();
}

fn bench_rate_from_str(c: &mut Criterion) {
    let mut group = c.benchmark_group("rate_from_str");

    for (name, input) in [
        ("percent_5_25", "5.25%"),
        ("bp_25", "25bp"),
        ("decimal_0_05", "0.05"),
    ] {
        group.bench_function(name, |b| {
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
        b.iter(|| {
            buf.clear();
            write!(&mut buf, "{}", black_box(dc)).expect("dc display");
            black_box(buf.as_str());
        });
    });

    group.bench_function("daycount_from_str", |b| {
        b.iter(|| black_box(DayCount::from_str(black_box("30e_360_isda")).expect("dc parse")));
    });

    group.bench_function("bdc_display_buf", |b| {
        let bdc = BusinessDayConvention::ModifiedFollowing;
        let mut buf = String::with_capacity(32);
        b.iter(|| {
            buf.clear();
            write!(&mut buf, "{}", black_box(bdc)).expect("bdc display");
            black_box(buf.as_str());
        });
    });

    group.bench_function("bdc_from_str", |b| {
        b.iter(|| {
            black_box(
                BusinessDayConvention::from_str(black_box("modified_following"))
                    .expect("bdc parse"),
            )
        });
    });

    group.bench_function("serde_label_daycount", |b| {
        let dc = DayCount::ActActIsma;
        b.iter(|| black_box(serde_label(black_box(&dc)).expect("serde_label")));
    });

    group.bench_function("serde_parse_daycount", |b| {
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
