//! Economic factor isolation and coupon-window carry regressions.
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, attribute_pnl, attribute_pnl_metrics_based,
    default_waterfall_order,
};
use finstack_quant_core::{
    config::FinstackConfig,
    currency::Currency,
    dates::{DayCount, StubKind, Tenor, TenorUnit},
    market_data::{
        context::MarketContext,
        scalars::{InflationIndex, MarketScalar},
        term_structures::{DiscountCurve, InflationCurve},
    },
    money::Money,
    types::Rate,
};
use finstack_quant_valuations::{
    instruments::Instrument, instruments::PricingOptions,
    instruments::fixed_income::inflation_linked_bond::InflationLinkedBond, metrics::MetricId,
};
use std::sync::Arc;
use time::macros::date;

fn discount(as_of: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([0.0_f64, 0.5, 1.0, 2.0, 5.0, 10.0].map(|t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(0.04, t)
                    .expect("valid continuous zero quote"),
            )
        }))
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

pub(super) fn cpi_index(latest: f64) -> InflationIndex {
    let mut observations = Vec::new();
    for year in 2023..=2025 {
        for month in 1..=12 {
            let date = finstack_quant_core::dates::Date::from_calendar_date(
                year,
                time::Month::try_from(month).unwrap(),
                1,
            )
            .unwrap();
            if date > date!(2025 - 05 - 01) {
                continue;
            }
            let value = if date >= date!(2025 - 04 - 01) {
                latest
            } else {
                100.0
            };
            observations.push((date, value));
        }
    }
    InflationIndex::new(
        "US-CPI",
        observations
            .into_iter()
            .map(|(reference_month, value)| {
                finstack_quant_core::market_data::scalars::InflationObservation {
                    reference_month,
                    value,
                    available_on: date!(2025 - 07 - 14),
                }
            })
            .collect(),
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        date!(2025 - 07 - 14),
    )
    .unwrap()
}

#[test]
fn published_cpi_move_must_be_inflation_pnl() {
    let as_of = date!(2025 - 07 - 14);
    let market = |cpi| {
        MarketContext::new()
            .insert(discount(as_of))
            .expect("insert market curve")
            .insert_inflation_index(cpi_index(cpi))
    };
    let mut bond = InflationLinkedBond::example().expect("example");
    bond.maturity = date!(2025 - 07 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let m0 = market(100.0);
    let m1 = market(101.0);
    let config = FinstackConfig::default();
    for (method, full_cross) in repricing_methods()
        .into_iter()
        .chain([(AttributionMethod::Taylor(Default::default()), false)])
    {
        let request = AttributionRequest {
            full_cross_attribution: full_cross,
            ..AttributionRequest::new(&instrument, &m0, &m1, as_of, as_of, &config)
        };
        let a = attribute_pnl(&method, &request).unwrap();
        // One percent on USD 1,012,500 discounted one day at 4%.
        assert!((a.total_pnl.amount() - 10_123.890471756).abs() < 1e-6);
        assert!(
            (a.inflation_curves_pnl.amount() - 10_123.890471756).abs() < 0.01,
            "{method:?}: pure CPI P&L must be inflation P&L"
        );
        assert!(a.market_scalars_pnl.amount().abs() < 0.01);
        assert!(a.residual.amount().abs() < 0.01);
        assert!(!a.result_invalid);
    }
}

#[test]
fn taylor_buckets_projected_inflation_curve_move_into_inflation_pnl() {
    use finstack_quant_core::market_data::scalars::InflationExpectedRelease;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    let as_of = date!(2025 - 07 - 14);
    let index = cpi_index(100.0)
        .with_expected_releases(vec![
            InflationExpectedRelease {
                reference_month: date!(2025 - 10 - 01),
                expected_release: date!(2025 - 11 - 14),
                known_on: as_of,
            },
            InflationExpectedRelease {
                reference_month: date!(2025 - 11 - 01),
                expected_release: date!(2025 - 12 - 15),
                known_on: as_of,
            },
        ])
        .unwrap();
    let floor_vol = VolSurface::builder("US-CPI-FLOOR")
        .expiries(&[0.25, 1.0])
        .secondary_values(&[0.9, 1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.02, 0.02])
        .row(&[0.02, 0.02])
        .build()
        .unwrap();
    let market = |level| {
        let forecast = InflationCurve::builder("US-CPI")
            .series(
                finstack_quant_core::market_data::scalars::InflationSeries::new(
                    "US-CPI-U",
                    "fixture=100",
                    false,
                    finstack_quant_core::currency::Currency::USD,
                    "first",
                ),
            )
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .knots([(0.0, 100.0), (0.125, level), (1.0, level)])
            .build()
            .unwrap();
        MarketContext::new()
            .insert(discount(as_of))
            .unwrap()
            .insert_inflation_index(index.clone())
            .insert_surface(floor_vol.clone())
            .insert(forecast)
            .unwrap()
    };
    let mut tips = InflationLinkedBond::example().unwrap();
    tips.maturity = date!(2026 - 01 - 15);
    tips.floor_vol_surface_id = Some("US-CPI-FLOOR".into());
    let instrument: Arc<dyn Instrument> = Arc::new(tips);
    let result = attribute_pnl(
        &AttributionMethod::Taylor(Default::default()),
        &AttributionRequest::new(
            &instrument,
            &market(100.0),
            &market(101.0),
            as_of,
            as_of,
            &FinstackConfig::default(),
        ),
    )
    .unwrap();
    // July coupon is already fixed. Both October and November CPI
    // forecasts move by 1%, adding USD 10,125 before the principal
    // floor. QuantLib 1.43 Black puts at strike 1, 2% vol and 154 days
    // to the final Dec 15 release are 0.0051826387244 and 0.0016658129845.
    // Discount the Jan 15 protected payments at 4% for 185 ACT/365F days.
    assert!((result.total_pnl.amount() - 6_475.54927658).abs() < 1e-6);
    assert!((result.inflation_curves_pnl.amount() - 6_475.54927658).abs() < 1e-6);
    assert!(result.market_scalars_pnl.amount().abs() < 1e-6);
    assert!(result.residual.amount().abs() < 1e-6);
    assert!(!result.result_invalid);
}

#[test]
fn carry_horizon_scaling_must_not_scale_ex_coupon_price_drop() {
    let t0 = date!(2025 - 07 - 14);
    let t1 = date!(2025 - 07 - 18);
    let mut bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("COUPON".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    bond.metric_pricing_overrides.theta_period = Some(Tenor::new(2, TenorUnit::Days).unwrap());
    let instrument: Arc<dyn Instrument> = Arc::new(bond.clone());
    let market = MarketContext::new()
        .insert(discount(t0))
        .expect("insert market curve");
    let metrics = [
        MetricId::CarryTotal,
        MetricId::CouponIncome,
        MetricId::PullToPar,
        MetricId::RollDown,
        MetricId::FundingCost,
        MetricId::CarryPeriodDays,
    ];
    let v0 = instrument
        .price_with_metrics(&market, t0, &metrics, PricingOptions::default())
        .unwrap();
    let v1 = instrument
        .price_with_metrics(&market, t1, &[], PricingOptions::default())
        .unwrap();
    assert!(v0.get_measures()[MetricId::CouponIncome.as_str()] > 24_000.0);
    assert!(v0.get_measures()[MetricId::PullToPar.as_str()] < -24_000.0);
    let error =
        attribute_pnl_metrics_based(&instrument, &market, &market, &v0, &v1, t0, t1).unwrap_err();
    assert!(error.to_string().contains("matching carry_period_days"));

    bond.metric_pricing_overrides.theta_period = Some(Tenor::new(4, TenorUnit::Days).unwrap());
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let v0 = instrument
        .price_with_metrics(&market, t0, &metrics, PricingOptions::default())
        .unwrap();
    let a = attribute_pnl_metrics_based(&instrument, &market, &market, &v0, &v1, t0, t1).unwrap();
    // US settlement dates, USD 25k coupon every January and July.
    // Flat 4% ACT/365F gives opening USD 1,063,739.735175 and closing
    // USD 1,039,197.913733 plus the July 15 coupon.
    assert!((a.total_pnl.amount() - 458.17855787).abs() < 0.01);
    assert!((a.carry.amount() - 458.17855787).abs() < 0.01);
    assert!(a.residual.amount().abs() < 0.01);
    assert!(!a.result_invalid);
}

#[test]
fn scalar_convertible_vol_must_be_volatility_pnl() {
    // Same independent CRR ledger as convertible_attribution. Here the
    // first two marks differ only by the 25% to 26% scalar vol change.
    use super::convertible_attribution::{convertible_with_credit, market, t0};
    let instrument = convertible_with_credit();
    let as_of = t0();
    let m0 = market(150.0);
    let m1 = market(150.0).insert_price("AAPL-VOL", MarketScalar::unitless(0.26).unwrap());
    let config = FinstackConfig::default();
    for (method, full_cross) in repricing_methods().into_iter().chain([(
        AttributionMethod::Taylor(finstack_quant_attribution::TaylorAttributionConfig::default()),
        false,
    )]) {
        let request = AttributionRequest {
            full_cross_attribution: full_cross,
            ..AttributionRequest::new(&instrument, &m0, &m1, as_of, as_of, &config)
        };
        let a = attribute_pnl(&method, &request).unwrap();
        assert!((a.total_pnl.amount() - 3.14153922845).abs() < 1e-8);
        assert!(
            (a.vol_pnl.amount() - 3.14153922845).abs() < 0.01,
            "{method:?} {:?}",
            a.vol_pnl
        );
        assert!(a.market_scalars_pnl.amount().abs() < 0.01);
        assert!(a.residual.amount().abs() < 0.01);
        assert!(!a.result_invalid);
    }

    let both = m1.insert_price("AAPL", MarketScalar::unitless(51.0).unwrap());
    // 50/51 USD spot × 25/26% volatility. Daily CRR marks are 1045.73752242,
    // 1048.87906164, 1047.87961448 and 1051.16221669 respectively.
    let [parallel, full, vol_first, spot_first] = repricing_methods();
    for ((method, full_cross), expected_vol, expected_spot, interaction) in [
        (parallel, 3.28260220880, 2.28315504570, -0.14106298035),
        (full, 3.28260220880, 2.28315504570, -0.14106298035),
        (vol_first, 3.14153922845, 2.28315504570, 0.0),
        (spot_first, 3.28260220880, 2.14209206535, 0.0),
    ] {
        let request = AttributionRequest {
            full_cross_attribution: full_cross,
            ..AttributionRequest::new(&instrument, &m0, &both, as_of, as_of, &config)
        };
        let a = attribute_pnl(&method, &request).unwrap();
        assert!((a.total_pnl.amount() - 5.42469427415).abs() < 1e-8);
        assert!(
            (a.cross_factor_pnl.amount() - interaction).abs() < 1e-8,
            "{method:?} {:?}",
            a.cross_factor_pnl
        );
        assert!((a.vol_pnl.amount() - expected_vol).abs() < 0.01);
        assert!((a.market_scalars_pnl.amount() - expected_spot).abs() < 0.01);
        assert!(a.residual.amount().abs() < 0.01);
        assert!(!a.result_invalid);
    }
}

fn repricing_methods() -> [(AttributionMethod, bool); 4] {
    let mut scalars_first = default_waterfall_order();
    let scalars = scalars_first.pop().unwrap();
    scalars_first.insert(1, scalars);
    [
        (AttributionMethod::Parallel, false),
        (AttributionMethod::Parallel, true),
        (
            AttributionMethod::Waterfall(default_waterfall_order()),
            false,
        ),
        (AttributionMethod::Waterfall(scalars_first), false),
    ]
}
