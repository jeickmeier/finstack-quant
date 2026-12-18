//! FRA bucketed DV01 metric tests.
//!
//! Bucketed DV01 decomposes total DV01 into risk contributions by
//! tenor bucket (e.g., 3M, 6M, 1Y). For FRAs, risk is concentrated
//! in the forward tenor bucket.

use crate::fra::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
// USD per bp for a receive-fixed, at-par 91-day ACT/360 deposit
// settled in advance on day 91. A 5% continuous discount curve prices
// the payment. Analytic sensitivity is within 1e-6 of central bumps.
const DV01_1M: f64 = -24.960_305_229_336_43;

#[test]
fn test_bucketed_dv01_standard_fra() {
    let market = standard_market();
    let fra = create_standard_fra();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::BucketedDv01, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert!((result.measures["bucketed_dv01"] - DV01_1M).abs() < 1e-6);
    assert!((result.measures["dv01"] - DV01_1M).abs() < 1e-6);
    for label in finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS {
        for curve in ["USD_OIS", "USD_LIBOR_3M"] {
            let key = format!("bucketed_dv01::{curve}::{label}");
            assert!(result.measures[key.as_str()].is_finite(), "{key}");
        }
    }
}

#[test]
fn test_bucketed_dv01_scales_with_notional() {
    let market = standard_market();

    let fra_1m = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::USD)
        .build();
    let fra_10m = TestFraBuilder::new()
        .notional(10_000_000.0, Currency::USD)
        .build();

    let result_1m = fra_1m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let bdv01_1m = *result_1m.measures.get("bucketed_dv01").unwrap();

    let result_10m = fra_10m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let bdv01_10m = *result_10m.measures.get("bucketed_dv01").unwrap();

    assert!((bdv01_1m - DV01_1M).abs() < 1e-6);
    assert!((bdv01_10m - (-249.603_052_293_364_3)).abs() < 1e-5);
}
