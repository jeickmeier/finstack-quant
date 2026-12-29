//! Market standard validation tests for IR Futures.
//!
//! These tests validate that the implementation follows market conventions
//! and produces results consistent with standard methodologies.

use super::utils::*;
use finstack_quant_core::dates::DayCount;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_core::metrics::MetricId;
use time::macros::date;

#[test]
fn test_pnl_attribution_rate_move() {
    let (as_of, start, end) = standard_dates();

    // Initial market at 5%
    let market_5pct = build_standard_market(as_of, 0.05);

    // Market moves to 6%
    let market_6pct = build_standard_market(as_of, 0.06);

    let future = create_custom_future("PNL_TEST", 1.0, start, start, end, 97.50, Position::Long);

    let pv_5pct = future.value(&market_5pct, as_of).unwrap().amount();
    let pv_6pct = future.value(&market_6pct, as_of).unwrap().amount();

    // Long position should lose when rates increase (prices fall)
    assert!(
        pv_6pct < pv_5pct,
        "Long should lose when rates rise: {} vs {}",
        pv_6pct,
        pv_5pct
    );

    // Flat continuous ACT/360 forwards over 92 days, converted offline
    // to simple rates at 5% and 6%. All P&Ls are USD per listed contract.
    assert!((pv_5pct - (-6_330.202_349_658_478)).abs() < 1e-8);
    assert!((pv_6pct - (-8_865.590_037_853_295)).abs() < 1e-8);
    let result = future
        .price_with_metrics(
            &market_5pct,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();

    // Analytical parallel sensitivity per basis point, to the cent.
    assert!(
        (dv01 - (-25.321_494_060_046_827)).abs() < 0.01,
        "DV01 {dv01}"
    );
}

#[test]
fn test_dv01_and_neighboring_rate_quotes() {
    let (as_of, start, end) = standard_dates();
    let base_rate = 0.05;

    let market_base = build_standard_market(as_of, base_rate);
    let future = create_standard_future(start, end);
    let pv_base = future.value(&market_base, as_of).unwrap().amount();

    // Published DV01
    let result = future
        .price_with_metrics(
            &market_base,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01_analytical = *result.get_measures().get("dv01").unwrap();

    // Offline ACT/360 values for the two adjacent binary representations
    // of 5.01%. The 5% DV01 is in USD/bp, compared within one cent.
    assert!((dv01_analytical - (-25.321_494_060_046_827)).abs() < 0.01);
    assert!((pv_base - (-6_330.202_349_658_478)).abs() < 1e-8);
    for rate in [0.050_100_000_000_000_006, 0.0501] {
        let market = build_standard_market(as_of, rate);
        let pv = future.value(&market, as_of).unwrap().amount();
        assert!((pv - (-6_355.524_167_273_714)).abs() < 1e-8);
    }
}

#[test]
fn test_eurodollar_convention() {
    let (as_of, start, end) = standard_dates();
    let market = build_standard_market(as_of, 0.05);

    // Eurodollar specs
    let ed_specs = create_eurodollar_specs();
    let mut future = create_standard_future(start, end);
    future.contract_specs = ed_specs;

    // Should price reasonably
    let pv = future.value(&market, as_of).unwrap();
    assert!(pv.amount().is_finite());

    // Eurodollar quote convention: USD 2,500 per point, 0.0025-point tick.
    assert_eq!(future.terms.multiplier, 2_500.0);
    assert_eq!(future.contract_specs.tick_size, 0.0025);
}

#[test]
fn test_convexity_increases_with_maturity() {
    let as_of = date!(2024 - 01 - 01);

    // Short dated (1 month forward)
    let short_start = date!(2024 - 02 - 01);
    let short_end = date!(2024 - 05 - 01);

    // Long dated (2 years forward)
    let long_start = date!(2026 - 01 - 01);
    let long_end = date!(2026 - 04 - 01);

    let market = build_standard_market(as_of, 0.05).insert_surface(
        finstack_quant_valuations_test_support::volatility::flat_vol_surface_with_quote_type(
            "USD-LIBOR-NORMAL",
            &[0.01, 3.0],
            &[0.01, 0.10],
            0.01,
            finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
            None,
        ),
    );

    let short_future = create_custom_future(
        "SHORT",
        1.0,
        short_start,
        short_start,
        short_end,
        95.0,
        Position::Long,
    );
    let long_future = create_custom_future(
        "LONG",
        1.0,
        long_start,
        long_start,
        long_end,
        95.0,
        Position::Long,
    );

    // Request the registered convexity metric with a 100bp normal quote.
    // Offline zero-mean-reversion HW adjustment, ACT/360 model times to
    // days 31/121 and 731/821 respectively. Decimal rate and USD per contract.
    for (mut future, expected_adjustment, expected_pv) in [
        (
            short_future,
            1.447_145_061_728_395_1e-6,
            -78.813_326_899_869_2,
        ),
        (
            long_future,
            0.000_231_539_737_654_321,
            -136.336_475_048_004_5,
        ),
    ] {
        future.contract_specs.convexity_adjustment = None;
        future.vol_surface_id = Some("USD-LIBOR-NORMAL".into());
        let result = future
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::ConvexityAdjustment],
                Default::default(),
            )
            .unwrap();
        let adjustment = result
            .metric(MetricId::ConvexityAdjustment)
            .expect("convexity");
        assert!(
            (adjustment - expected_adjustment).abs() < 1e-12,
            "adjustment {adjustment}"
        );
        assert!(
            (result.value.amount() - expected_pv).abs() < 1e-8,
            "PV {:?}",
            result.value
        );
    }
}

#[test]
fn test_portfolio_hedging_scenario() {
    let (as_of, start, end) = standard_dates();
    let market = build_standard_market(as_of, 0.05);

    // Long 10 contracts
    let long_10 = create_custom_future("LONG_10", 10.0, start, start, end, 97.50, Position::Long);

    // Short 10 contracts (hedge)
    let short_10 =
        create_custom_future("SHORT_10", 10.0, start, start, end, 97.50, Position::Short);

    let pv_long = long_10.value(&market, as_of).unwrap().amount();
    let pv_short = short_10.value(&market, as_of).unwrap().amount();
    // Ten contracts on each side. Independent ACT/360 settlement values.
    assert!((pv_long - (-63_302.023_496_584_78)).abs() < 5e-7);
    assert!((pv_short - 63_302.023_496_584_78).abs() < 5e-7);
}

#[test]
fn test_rate_scenario_parallel_shift() {
    let (as_of, start, end) = standard_dates();

    let rates = vec![0.01, 0.03, 0.05, 0.07, 0.10];
    let future = create_standard_future(start, end);

    let mut pvs = Vec::new();
    for rate in &rates {
        let market = build_standard_market(as_of, *rate);
        let pv = future.value(&market, as_of).unwrap().amount();
        pvs.push(pv);
    }

    // PV should decrease monotonically as rates increase (for long position with fixed quote)
    for i in 0..pvs.len() - 1 {
        assert!(
            pvs[i] > pvs[i + 1],
            "PV should decrease as rates increase: rate {} => PV {}, rate {} => PV {}",
            rates[i],
            pvs[i],
            rates[i + 1],
            pvs[i + 1]
        );
    }
}

#[test]
fn test_day_count_impact() {
    let (as_of, start, end) = standard_dates();
    let market = build_standard_market(as_of, 0.05);

    // Same continuous ACT/360 curve, 92-day growth independently
    // annualized on each quoted basis. Compare USD to numerical precision.
    let mut pvs = Vec::new();
    for (day_count, expected_pv) in [
        (DayCount::Act360, -6_330.202_349_658_478),
        (DayCount::Act365F, -6_504.927_382_292_607),
    ] {
        let mut future = create_standard_future(start, end);
        future.day_count = day_count;
        let pv = future.value(&market, as_of).unwrap().amount();
        assert!(
            (pv - expected_pv).abs() < 1e-8,
            "{day_count:?}: PV={pv}, expected={expected_pv}"
        );
        pvs.push(pv);
    }

    // The same growth annualizes to a higher ACT/365F rate and lower futures
    // price. P&L still uses the listed price-point multiplier without another
    // accrual factor or discount factor.
    assert!(pvs[1] < pvs[0]);
}

#[test]
fn test_theta_time_decay() {
    let (as_of, start, end) = standard_dates();
    let market = build_standard_market(as_of, 0.05);

    let future = create_standard_future(start, end);

    // Get theta and PV at T
    let result = future
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta = *result.get_measures().get("theta").unwrap();
    // The quoted term future has zero convexity and no discounting.
    // Its fixed forward window is unchanged by a one-day valuation roll.
    assert!(theta.abs() < 1e-8, "Theta {theta} USD/day");
}
