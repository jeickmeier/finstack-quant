//! Par rate metric tests.

use crate::deposit::common::*;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_par_rate_makes_pv_zero() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base).maturity(date(2025, 7, 1)).build();

    // Execute - compute par rate
    let par_rate = compute_metric(&dep, &ctx, base, MetricId::ParRate);
    assert!(
        par_rate > 0.0,
        "Expected a positive six-month par rate, got {par_rate}"
    );

    // Execute - price with par rate
    let dep_par = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .fixed_rate(par_rate)
        .build();

    // Par rate zeroes the *trade* NPV (pricing view, includes the T+0 initial
    // exchange via `npv_raw`). Holder-view `value` excludes flows on `as_of`
    // and is ≈ +notional regardless of the quote rate.
    let npv = dep_par.npv_raw(&ctx, base).unwrap();

    // Validate - trade NPV should be essentially zero for deposit at par rate
    // Market standard: < $0.01 on $1M notional (< 0.001bp numerical precision)
    assert!(
        npv.abs() < 0.01,
        "trade NPV at par rate should be < $0.01, got: {npv}",
    );

    // Holder-view position value at par for a T+0 deposit: the start-date
    // outflow is excluded, so value = (1 + par·yf)·notional·DF(end)
    // = notional·DF(start) = notional exactly (DF(0)=1). Pins the
    // pricing-view vs holder-view split for NPV cutoff.
    use finstack_quant_valuations_core::instruments::Instrument;
    let value = dep_par.base_value(&ctx, base).unwrap();
    assert!(
        (value.amount() - 1_000_000.0).abs() < 0.01,
        "holder-view value of a par T+0 deposit should be ≈ +notional, got: {}",
        value.amount(),
    );
}

#[test]
fn test_par_rate_formula_consistency() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");
    let dep = DepositBuilder::new(base).maturity(date(2025, 7, 1)).build();

    // Execute
    let result = compute_metrics(
        &dep,
        &ctx,
        base,
        &[
            MetricId::DfStart,
            MetricId::DfEnd,
            MetricId::Yf,
            MetricId::ParRate,
        ],
    );

    let df_s = result.get_measures()[&MetricId::DfStart];
    let df_e = result.get_measures()[&MetricId::DfEnd];
    let yf = result.get_measures()[&MetricId::Yf];
    let par = result.get_measures()[&MetricId::ParRate];

    // Hagan-West first-segment integral at day 181 ACT/365F.
    // Offline conversion to a simple ACT/360 quote in decimal units.
    assert_eq!(df_s, 1.0);
    assert!((df_e - 0.990_070_244_728_651_7).abs() < DF_TOLERANCE);
    assert!((yf - 0.502_777_777_777_777_8).abs() < RATE_TOLERANCE);
    assert!((par - 0.019_947_866_926_742_608).abs() < RATE_TOLERANCE);
}

#[test]
fn test_par_rate_increases_with_maturity() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep_short = DepositBuilder::new(base).maturity(date(2025, 4, 1)).build();

    let dep_long = DepositBuilder::new(base).maturity(date(2026, 1, 1)).build();

    // Execute
    let par_short = compute_metric(&dep_short, &ctx, base, MetricId::ParRate);
    let par_long = compute_metric(&dep_long, &ctx, base, MetricId::ParRate);

    // Validate - for normal curve, longer maturity has higher par rate
    assert!(par_long > par_short);

    let steep = ctx_with_steep_curve(base, "USD-OIS");
    let par_steep = compute_metric(&dep_long, &steep, base, MetricId::ParRate);
    assert!(
        par_steep > par_long,
        "Steeper curve should increase the one-year par rate"
    );
}

#[test]
fn test_par_rate_different_day_counts() {
    // Setup
    let base = date(2025, 1, 1);
    let ctx = ctx_with_standard_disc(base, "USD-OIS");

    let dep_360 = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .build();

    let dep_365 = DepositBuilder::new(base)
        .maturity(date(2025, 7, 1))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build();

    // Execute
    let par_360 = compute_metric(&dep_360, &ctx, base, MetricId::ParRate);
    let par_365 = compute_metric(&dep_365, &ctx, base, MetricId::ParRate);

    // Validate - different day counts give different par rates
    assert_ne!(par_360, par_365);
}
