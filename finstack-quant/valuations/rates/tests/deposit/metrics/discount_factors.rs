//! Discount factor metric tests (DfStart, DfEnd, DfEndFromQuote).

use crate::deposit::common::*;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_df_end_matches_curve() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base).maturity(date(2025, 7, 1)).build();

    // Execute
    let df_end_metric = compute_metric(&dep, &ctx, base, MetricId::DfEnd);
    let disc = ctx.get_discount("USD-OIS").unwrap();
    let df_end_curve = disc
        .df_on_date(dep.effective_end_date().unwrap())
        .expect("try_df_on_date should succeed");

    // Validate
    assert!((df_end_metric - df_end_curve).abs() < DF_TOLERANCE);
}

#[test]
fn test_df_end_less_than_df_start() {
    // Setup - for positive rates, DF should decrease over time
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base)
        .start_date(date(2025, 1, 1))
        .maturity(date(2025, 7, 1))
        .build();

    // Execute
    let result = compute_metrics(&dep, &ctx, base, &[MetricId::DfStart, MetricId::DfEnd]);

    // Validate
    assert!(result.get_measures()[&MetricId::DfEnd] < result.get_measures()[&MetricId::DfStart]);
}

#[test]
fn test_df_at_base_date_is_one() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base).start_date(base).build();

    // Execute
    let df_start = compute_metric(&dep, &ctx, base, MetricId::DfStart);
    let curve_df = ctx
        .get_discount("USD-OIS")
        .unwrap()
        .df_on_date(dep.effective_start_date().unwrap())
        .expect("start date discount factor");
    assert!((df_start - curve_df).abs() < DF_TOLERANCE);

    // Validate - DF at base date should be 1.0
    assert!((df_start - 1.0).abs() < DF_TOLERANCE);
}

#[test]
fn test_df_end_from_quote_consistency() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.03)
        .build();

    // Execute
    let result = compute_metrics(
        &dep,
        &ctx,
        base,
        &[MetricId::DfStart, MetricId::Yf, MetricId::DfEndFromQuote],
    );

    let df_s = result.get_measures()[&MetricId::DfStart];
    let yf = result.get_measures()[&MetricId::Yf];
    let df_e_from_quote = result.get_measures()[&MetricId::DfEndFromQuote];

    // Offline simple-quote conversion at 3%, 181 ACT/360 days.
    assert_eq!(df_s, 1.0);
    assert!((yf - 0.502_777_777_777_777_8).abs() < RATE_TOLERANCE);
    assert!((df_e_from_quote - 0.985_140_793_038_338_3).abs() < DF_TOLERANCE);
}

#[test]
fn test_df_end_from_quote_with_zero_rate() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.0)
        .build();

    // Execute
    let result = compute_metrics(
        &dep,
        &ctx,
        base,
        &[MetricId::DfStart, MetricId::DfEndFromQuote],
    );

    // Validate - with zero rate, DFs should be equal
    assert!(
        (result.get_measures()[&MetricId::DfStart]
            - result.get_measures()[&MetricId::DfEndFromQuote])
            .abs()
            < DF_TOLERANCE
    );
}

#[test]
fn test_df_end_from_quote_with_high_rate() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.10) // 10% rate
        .build();

    // Execute
    let result = compute_metrics(
        &dep,
        &ctx,
        base,
        &[MetricId::DfStart, MetricId::Yf, MetricId::DfEndFromQuote],
    );

    let df_s = result.get_measures()[&MetricId::DfStart];
    let yf = result.get_measures()[&MetricId::Yf];
    let df_e = result.get_measures()[&MetricId::DfEndFromQuote];

    // Offline simple-quote conversion at 10%, 181 ACT/360 days.
    assert_eq!(df_s, 1.0);
    assert!((yf - 0.502_777_777_777_777_8).abs() < RATE_TOLERANCE);
    assert!((df_e - 0.952_129_066_384_554_3).abs() < DF_TOLERANCE);
}

#[test]
fn test_longer_maturity_gives_lower_df() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep_short = DepositBuilder::new(base).maturity(date(2025, 4, 1)).build();

    let dep_long = DepositBuilder::new(base).maturity(date(2026, 1, 1)).build();

    // Execute
    let df_short = compute_metric(&dep_short, &ctx, base, MetricId::DfEnd);
    let df_long = compute_metric(&dep_long, &ctx, base, MetricId::DfEnd);

    // Validate - longer maturity should have lower DF
    assert!(df_long < df_short);
}

#[test]
fn test_df_with_steep_curve() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_steep_curve(base, "USD-OIS");
    let dep = DepositBuilder::new(base).maturity(date(2026, 1, 1)).build();

    // Execute
    let df_end = compute_metric(&dep, &ctx, base, MetricId::DfEnd);

    // Validate - steep curve should give low DF
    assert!(df_end < 0.95);
}

#[test]
fn test_df_end_from_quote_rejects_after_effective_start() {
    let start = date(2025, 1, 1);
    let as_of = date(2025, 1, 15);
    let ctx = ctx_with_standard_disc(as_of, "USD-OIS");
    let dep = DepositBuilder::new(start)
        .start_date(start)
        .maturity(date(2025, 7, 1))
        .fixed_rate(0.03)
        .build();

    let err = dep
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::DfEndFromQuote],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("DfEndFromQuote must reject as_of > effective_start");
    assert!(
        err.to_string().contains("effective_start"),
        "unexpected error: {err}"
    );
}
