//! Yield to maturity calculator tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use time::macros::date;

/// Par bond YTM should equal coupon rate
///
/// At par (price = 100), the yield to maturity equals the coupon rate.
/// Small deviations may occur due to compounding convention differences
/// between bond coupons (semi-annual) and curve (continuous).
#[test]
fn test_ytm_par_bond() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = {
        let __issue = as_of;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("YTM1".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .unwrap();
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::OptionFreeYtm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *result.get_measures().get("ytm").unwrap();
    assert_eq!(result.get_measures()["option_free_ytm"], ytm);

    // At par, YTM should equal coupon rate within 1bp.
    // Tiny residual (~0.1bp) allowed for irregular first coupon period (181/365 days ≠ 0.5yr).
    assert!(
        (ytm - 0.05).abs() < 1e-4,
        "Par bond YTM {:.6} should equal coupon rate 0.05 (within 1bp)",
        ytm
    );
}

/// A monthly 30/360 bond quoted at par yields its coupon under monthly compounding.
#[test]
fn test_ytm_monthly_par_bond_equals_coupon() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let as_of = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.35)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .unwrap();
    for maturity in [
        date!(2026 - 01 - 01),
        date!(2030 - 01 - 01),
        date!(2055 - 01 - 01),
    ] {
        let bond = finstack_quant_valuations_fixed_income::bond::Bond::builder()
            .id("MONTHLY".into())
            .notional(Money::new(1_000_000.0, Currency::USD).unwrap())
            .issue_date(as_of)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::monthly(), DayCount::Thirty360).unwrap(),
            )
            .quote_compounding(Compounding::MONTHLY)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(
                finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                    settlement_days: 0,
                    settlement_calendar_id: Some("weekends_only".into()),
                    ..Default::default()
                },
            )
            .instrument_pricing_overrides(
                InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0),
            )
            .build()
            .unwrap()
            .with_stub(finstack_quant_core::dates::StubKind::ShortFront)
            .unwrap();
        let result = bond
            .price_with_metrics(&market, as_of, &[MetricId::Ytm], Default::default())
            .unwrap();
        let ytm = result.get_measures()["ytm"];
        assert!((ytm - 0.05).abs() < 1e-8, "{maturity}: {ytm}");
    }
}

/// YTM should be well-defined and finite for a simple FRN, even though the
/// market-standard quote for FRNs is discount margin rather than YTM.
#[test]
fn test_ytm_floating_bond_is_finite_from_price() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Simple, smooth curves suitable for FRN pricing.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(date!(2024 - 12 - 30))
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.996237564514221),
            (0.25, 0.992450516593732),
            (0.375, 0.988639245094031),
            (0.5, 0.984804140218095),
            (0.625, 0.980945593450363),
            (0.75, 0.977063997490706),
            (0.875, 0.973159746188438),
            (1.0, 0.969233234476344),
            (1.125, 0.965284858304774),
            (1.25, 0.961315014575791),
            (1.375, 0.957324101077411),
            (1.5, 0.953312516417934),
            (1.625, 0.949280659960383),
            (1.75, 0.945228931757081),
            (1.875, 0.941157732484354),
            (2.0, 0.937067463377403),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert_series(super::sofr_3m_fixing(date!(2024 - 12 - 30), 0.03))
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let mut bond = finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
        finstack_quant_valuations_fixed_income::bond::FloatingBondParams {
            id: "YTM-FRN".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: as_of,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
    )
    .unwrap();

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *result.get_measures().get("ytm").unwrap();

    // Quarterly ACT/360 IRR of eight projected payments. The T+1
    // dirty quote includes one day of 4.5% interest.
    assert!((ytm - 0.04739635037471901).abs() < 1e-10, "{ytm}");
}

/// YTM should also be well-defined for simple amortizing structures, where it
/// is interpreted as the IRR of the full projected cashflow schedule.
#[test]
fn test_ytm_amortizing_bond_is_finite_from_price() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_fixed_income::bond::Bond;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // Simple downward-sloping discount curve.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (3.0, 0.94)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Amortizing schedule: step down principal once before final maturity.
    let step_date = date!(2026 - 01 - 01);
    let amort_spec = AmortizationSpec::StepRemaining {
        schedule: vec![
            (
                step_date,
                Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                maturity,
                Money::new(0.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
    };
    let base_spec = CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
        .expect("finite test coupon");
    let cashflow_spec = CashflowSpec::amortizing(base_spec, amort_spec);

    let mut bond = Bond::builder()
        .id("YTM-AMORT".into())
        .notional(notional)
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(cashflow_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("amortizing bond construction should succeed in test");

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ytm = *result.get_measures().get("ytm").unwrap();

    // The principal step is on a coupon date. Four full 30/360
    // periods at a clean quote of par give the contractual 5% yield.
    assert!((ytm - 0.05).abs() < 1e-10, "{ytm}");
}
