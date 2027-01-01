//! G-spread: the bond's yield over the par yield of a named government curve.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::StubKind;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use time::macros::date;

fn flat_curve(id: &str, zero_rate: f64) -> DiscountCurve {
    DiscountCurve::flat(
        id,
        date!(2025 - 01 - 01),
        zero_rate,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("flat curve")
}

/// Five-year 5% semi-annual 30/360 bullet, settling on the valuation date.
fn bullet() -> Bond {
    let mut bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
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
                .id("G-SPREAD-BULLET".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("money"))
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
    .expect("bond");
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond
}

/// Callable at 101 from 2027, quoted above the call so the worst exit is a call.
fn quoted_callable() -> Bond {
    let mut bond = bullet();
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2027 - 01 - 01),
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(106.0);
    bond
}

fn metrics(bond: &Bond, market: &MarketContext, ids: &[MetricId]) -> Vec<f64> {
    let result = bond
        .price_with_metrics(
            market,
            date!(2025 - 01 - 01),
            ids,
            PricingOptions::default(),
        )
        .expect("metrics");
    ids.iter()
        .map(|id| result.get_measures()[id.as_str()])
        .collect()
}

fn named(mut bond: Bond, curve_id: &str) -> Bond {
    bond.instrument_pricing_overrides
        .model_config
        .government_curve_id = Some(curve_id.into());
    bond
}

#[test]
fn g_spread_on_the_swap_curve_is_i_spread_bit_for_bit() {
    // VALUATIONS-BONDS-12 §5: G-spread computes sovereign par yield directly
    // on the named government curve without swap calibration quotes, while
    // I-spread rejects single-curve discount-factor proxy unless an explicit
    // forward curve or bounded swap calibration quotes are supplied.
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                date!(2025 - 01 - 01),
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd");
    for mut bond in [bullet(), quoted_callable()] {
        let g_only = metrics(
            &named(bond.clone(), "USD-OIS"),
            &market,
            &[MetricId::GSpread],
        )[0];
        assert!(g_only.is_finite());
        assert!(
            bond.price_with_metrics(
                &market,
                date!(2025 - 01 - 01),
                &[MetricId::ISpread],
                PricingOptions::default()
            )
            .is_err(),
            "I-spread without swap calibration quotes or forward curve must be rejected"
        );
        bond.instrument_pricing_overrides
            .model_config
            .asw_forward_curve_id = Some("USD-SOFR-3M".into());
        bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
        let values = metrics(
            &named(bond, "USD-OIS"),
            &market,
            &[MetricId::GSpread, MetricId::ISpread],
        );
        assert!((values[0] - values[1]).abs() < 1e-3, "{values:?}");
    }
}

#[test]
fn the_callable_case_is_measured_to_the_workout_date() {
    // Pins that the bit-for-bit case above runs on the workout branch: at 106
    // the yield to the 2027 call at 101 is the worst, so the par rate is the
    // two-year one.
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve");
    let callable = metrics(
        &named(quoted_callable(), "USD-OIS"),
        &market,
        &[MetricId::GSpread, MetricId::Ytm, MetricId::Ytw],
    );
    assert!(callable[2] < callable[1], "worst exit is the call");
    // Four semiannual coupons through the January 2027 call. The January
    // 2026 payment rolls one day. The 4% continuous curve implies 4.03993261%
    // per annum for the government swap to the contractual workout date.
    assert!(
        (callable[2] - 0.024004506034512697).abs() < 1e-12,
        "{callable:?}"
    );
    assert!(
        (callable[0] - (-0.016394820046964156)).abs() < 1e-12,
        "{callable:?}"
    );
}

#[test]
fn a_curve_50bp_lower_widens_the_spread_by_its_par_rate_difference() {
    // Government curves flat 4% vs flat 3.5%, continuous Act/365F.
    // Five-year semi-annual 30/360 par rates are 4.042099% and 3.532447%, so
    // the spread widens by 50.9652bp: the compounding basis takes it above 50.
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve")
        .insert(flat_curve("UST", 0.035))
        .expect("insert market curve");
    let mut bond_low = named(bullet(), "UST");
    bond_low.instrument_pricing_overrides =
        bond_low.instrument_pricing_overrides.with_quoted_ytm(0.05);
    let mut bond_high = named(bullet(), "USD-OIS");
    bond_high.instrument_pricing_overrides =
        bond_high.instrument_pricing_overrides.with_quoted_ytm(0.05);
    let g_low = metrics(&bond_low, &market, &[MetricId::GSpread])[0];
    let g_high = metrics(&bond_high, &market, &[MetricId::GSpread])[0];
    assert!(
        (g_low - 0.014675531778536803).abs() < 1e-12,
        "g_low={g_low}"
    );
    assert!(
        (g_high - 0.009579012051496437).abs() < 1e-12,
        "g_high={g_high}"
    );
}

#[test]
fn no_government_curve_is_an_error_and_never_the_discount_curve() {
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve");
    let error = bullet()
        .price_with_metrics(
            &market,
            date!(2025 - 01 - 01),
            &[MetricId::GSpread],
            PricingOptions::default(),
        )
        .expect_err("no curve named");
    assert!(error.to_string().contains("government_curve_id"), "{error}");
}

#[test]
fn a_named_curve_missing_from_the_market_is_not_found() {
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve");
    let error = named(bullet(), "UST")
        .price_with_metrics(
            &market,
            date!(2025 - 01 - 01),
            &[MetricId::GSpread],
            PricingOptions::default(),
        )
        .expect_err("curve missing");
    assert!(error.to_string().contains("UST"), "{error}");
    assert!(
        error.to_string().to_lowercase().contains("not found"),
        "{error}"
    );
}

#[test]
fn naming_a_government_curve_moves_no_price_or_parallel_dv01() {
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve")
        .insert(flat_curve("UST", 0.035))
        .expect("insert market curve");
    let plain = metrics(&bullet(), &market, &[MetricId::Dv01, MetricId::Ytm]);
    let with_curve = metrics(
        &named(bullet(), "UST"),
        &market,
        &[MetricId::Dv01, MetricId::Ytm],
    );
    assert_eq!(plain, with_curve);
    let as_of = date!(2025 - 01 - 01);
    assert_eq!(
        bullet().value(&market, as_of).expect("pv"),
        named(bullet(), "UST").value(&market, as_of).expect("pv")
    );
}

#[test]
fn government_curve_id_is_strict_serde_and_omitted_when_unset() {
    let json = serde_json::to_value(bullet()).expect("json");
    assert!(json.to_string().find("government_curve_id").is_none());

    let with_curve = serde_json::to_value(named(bullet(), "UST")).expect("json");
    let back: Bond = serde_json::from_value(with_curve).expect("round trip");
    assert_eq!(
        back.instrument_pricing_overrides
            .model_config
            .government_curve_id
            .as_ref()
            .map(|id| id.as_str()),
        Some("UST")
    );

    let mut typo = serde_json::to_value(named(bullet(), "UST")).expect("json");
    typo["instrument_pricing_overrides"]["model_config"]["government_curve"] = "UST".into();
    assert!(serde_json::from_value::<Bond>(typo).is_err());
}

/// A call on the quote date below the price makes `ytw` negative infinity. Its
/// horizon is the quote date, so no par rate exists: both spreads are the same
/// error, never a non-finite value.
#[test]
fn a_workout_on_the_quote_date_is_the_same_error_as_i_spread() {
    let as_of = date!(2025 - 01 - 01);
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve");
    let mut bond = named(bullet(), "USD-OIS");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: as_of,
            end: as_of,
            price_pct_of_par: 99.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_quoted_clean_price_pct(100.0);
    let error = |id: MetricId| {
        bond.price_with_metrics(&market, as_of, &[id], PricingOptions::default())
            .expect_err("no par rate to the quote date")
            .to_string()
    };
    let (g, i) = (error(MetricId::GSpread), error(MetricId::ISpread));
    let ytw = error(MetricId::Ytw);
    assert!(
        ytw.contains("ytw") && ytw.contains("must be finite"),
        "{ytw}"
    );
    assert!(
        g.contains("strictly after quote_date") || g.contains("Invalid date range"),
        "{g}"
    );
    assert!(
        i.contains("strictly after quote_date") || i.contains("Invalid date range"),
        "{i}"
    );
}

/// A government benchmark belongs to the spread quote. Direct rate risk
/// shocks the bond's active pricing curves and requires only those curves.
#[test]
fn a_named_curve_is_a_dependency_with_no_dv01_of_its_own() {
    let as_of = date!(2025 - 01 - 01);
    let market = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve")
        .insert(flat_curve("UST", 0.035))
        .expect("insert market curve");
    let bond = named(bullet(), "UST");
    assert!(
        bond.market_dependencies()
            .expect("dependencies")
            .curves
            .discount_curves
            .iter()
            .any(|id| id.as_str() == "UST")
    );
    let bucketed = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            PricingOptions::default(),
        )
        .expect("bucketed dv01");
    assert!(
        bucketed
            .get_measures()
            .keys()
            .all(|key| !key.as_str().contains("UST"))
    );

    let without_curve = MarketContext::new()
        .insert(flat_curve("USD-OIS", 0.04))
        .expect("insert market curve");
    assert_eq!(
        metrics(&bond, &without_curve, &[MetricId::Dv01]),
        metrics(&bullet(), &without_curve, &[MetricId::Dv01]),
    );
}
