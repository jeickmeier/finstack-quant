//! Bond tests: floating CFKind, serde, and step-up coupon bonds.

use super::super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use rust_decimal::Decimal;
use time::Month;

#[test]
fn test_bond_dated_cashflows_include_floating_cfkind() {
    use finstack_quant_cashflows::CashflowProvider;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2026, Month::July, 1).expect("Valid test date");

    let frn = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-CFKIND-TEST".into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 200.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.90)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(issue - time::Duration::days(10))
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.99499304554498),
            (0.25, 0.98997248912722),
            (0.375, 0.984938790613548),
            (0.5, 0.979892409077625),
            (0.625, 0.974833802732431),
            (0.75, 0.969763428863262),
            (0.875, 0.964681743761261),
            (1.0, 0.959589202657473),
            (1.125, 0.954486259657466),
            (1.25, 0.949373367676503),
            (1.375, 0.944250978375297),
            (1.5, 0.939119542096347),
            (1.625, 0.933979507800882),
            (1.75, 0.928831323006405),
            (1.875, 0.923675433724863),
            (2.0, 0.918512284401457),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(crate::bond::tests::usd_fixings(
            "USD-SOFR-3M",
            &[(time::macros::date!(2024 - 12 - 30), 0.04)],
        ));

    // Build simplified schedule
    let flows = frn
        .get_settlements(&market, issue, issue, true)
        .expect("Schedule building should succeed in test");

    // Should have multiple flows (quarterly coupons + redemption)
    // Approximately 6 quarters over 18 months
    assert!(
        flows.len() >= 5,
        "FRN should have multiple quarterly flows, got {}",
        flows.len()
    );

    // Signed schedule includes both positive (coupons, redemption) and negative (initial notional) flows
    let has_positive = flows.iter().any(|(_, m)| m.amount() > 0.0);
    let has_negative = flows.iter().any(|(_, m)| m.amount() < 0.0);
    assert!(
        has_positive,
        "Signed FRN schedule has positive flows (coupons, redemption)"
    );
    assert!(
        has_negative,
        "Signed FRN schedule has negative flows (initial notional)"
    );

    // Verify flows are sorted by date
    for i in 1..flows.len() {
        assert!(
            flows[i].0 >= flows[i - 1].0,
            "Flows should be sorted by date"
        );
    }
}

#[test]
fn test_bond_serde_allows_missing_issue_date_with_custom_cashflows() {
    use finstack_quant_cashflows::builder::{CashFlowSchedule, CouponType, FixedCouponSpec};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid");

    let schedule = CashFlowSchedule::builder()
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),

                    day_count: DayCount::Act365F,

                    business_day_convention: BusinessDayConvention::Following,

                    calendar_id: Some("weekends_only".into()),

                    stub: StubKind::None,

                    grid: finstack_quant_core::dates::GridMode::Natural,

                    payment_lag_days: 0,

                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .expect("schedule build");

    let bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = crate::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match Some(99.0) {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        crate::bond::Bond::builder()
            .id("SERDE-NO-ISSUE".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .expect("bond from cashflows");

    let mut value = serde_json::to_value(&bond).expect("serialize");
    let obj = value
        .as_object_mut()
        .expect("Bond should serialize to an object");
    obj.remove("issue_date");

    // VALUATIONS-BONDS-01 §1: `issue_date` is strictly required even with custom cashflows (no inference).
    let err = serde_json::from_value::<Bond>(value)
        .expect_err("missing issue_date must be rejected even with custom cashflows");
    assert!(
        err.to_string().contains("missing field `issue_date`"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_bond_serde_rejects_missing_issue_date_without_custom_cashflows() {
    let mut value =
        serde_json::to_value(Bond::example().expect("Bond example is valid")).expect("serialize");
    let obj = value
        .as_object_mut()
        .expect("Bond should serialize to an object");
    obj.remove("issue_date");
    let err = serde_json::from_value::<Bond>(value).expect_err("expected error");
    assert!(
        err.to_string().contains("missing field `issue_date`"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn test_bond_serde_rejects_missing_issue_date_even_with_clean_price() {
    let mut value =
        serde_json::to_value(Bond::example().expect("Bond example is valid")).expect("serialize");
    let obj = value
        .as_object_mut()
        .expect("Bond should serialize to an object");
    obj.remove("issue_date");
    obj.insert(
        "instrument_pricing_overrides".to_string(),
        serde_json::to_value(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0),
        )
        .expect("serialize pricing overrides"),
    );
    let err = serde_json::from_value::<Bond>(value).expect_err("expected error");
    assert!(
        err.to_string().contains("missing field `issue_date`"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn test_bond_custom_cashflows_serde_roundtrip() {
    use finstack_quant_cashflows::builder::{CashFlowSchedule, CouponType, FixedCouponSpec};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid");

    let schedule = CashFlowSchedule::builder()
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            issue,
            issue,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::try_from(0.06).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),

                    day_count: DayCount::Act365F,

                    business_day_convention: BusinessDayConvention::Following,

                    calendar_id: Some("weekends_only".into()),

                    stub: StubKind::None,

                    grid: finstack_quant_core::dates::GridMode::Natural,

                    payment_lag_days: 0,

                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .expect("schedule build");

    let flow_count = schedule.get_flows().len();
    let bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = crate::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            finstack_quant_core::dates::DayCount::Act365F,
        )?;
        let __overrides = match Some(98.0) {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        crate::bond::Bond::builder()
            .id("SERDE-RT".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::custom_with_conventions(__schedule, __spec.try_schedule().cloned().expect("schedule")))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)

            .build()
    })
}
    .expect("bond from cashflows");

    let json = serde_json::to_string(&bond).expect("serialize");
    let restored: Bond = serde_json::from_str(&json).expect("deserialize");

    assert!(restored.has_custom_cashflows());
    assert_eq!(
        restored
            .custom_schedule()
            .expect("should have custom cashflows")
            .get_flows()
            .len(),
        flow_count
    );
}

#[test]
fn test_bond_serde_roundtrip_preserves_funding_curve_id() {
    let mut value =
        serde_json::to_value(Bond::example().expect("Bond example is valid")).expect("serialize");
    let obj = value
        .as_object_mut()
        .expect("Bond should serialize to an object");
    obj.insert(
        "repo_curve_id".to_string(),
        serde_json::Value::String("USD-REPO".to_string()),
    );

    let restored: Bond = serde_json::from_value(value).expect("deserialize");
    assert_eq!(
        restored
            .repo_curve_id
            .as_ref()
            .expect("funding curve should deserialize")
            .as_str(),
        "USD-REPO"
    );
    assert_eq!(
        restored
            .repo_curve_id()
            .expect("bond should expose funding curve through Instrument")
            .as_str(),
        "USD-REPO"
    );
}

#[test]
fn bond_price_merton_mc_api() {
    use crate::MertonMcConfig;
    use finstack_quant_models::credit::MertonModel;

    let bond = {
        let __issue = time::macros::date!(2024 - 01 - 15);
        let __maturity = time::macros::date!(2034 - 01 - 15);
        let __conv: crate::BondConvention = crate::BondConvention::UsCorporate;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid test rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: __conv.frequency(),
                    day_count: __conv.day_count(),
                    business_day_convention: __conv.business_day_convention(),
                    calendar_id: Some(
                        __conv
                            .calendar_id()
                            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                            .into(),
                    ),
                    stub: __conv.stub_convention(),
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
            crate::bond::Bond::builder()
                .id("CORP-TEST".into())
                .notional(finstack_quant_core::money::Money::from((
                    1000000_i64,
                    finstack_quant_core::currency::Currency::USD,
                )))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: __conv.settlement_days(),
                    settlement_calendar_id: match __conv {
                        crate::BondConvention::UsTreasury | crate::BondConvention::UsAgency => {
                            Some("ficc_gsd".into())
                        }
                        _ => None,
                    },
                    ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                    ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                    ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                })
                .build()
        })
    }
    .expect("valid corporate bond");
    let mut bond = bond;
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(5_000);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".to_string());
    let merton = MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let config = MertonMcConfig::new(merton, 0.40, 12).expect("0.40 recovery should be valid");
    let result = bond
        .price_merton_mc(&config, 0.04, time::macros::date!(2024 - 01 - 15), None)
        .expect("ok");
    // Offline Merton terminal probability 0.1618396725 at the USNY payment
    // on 2034-01-17. The first 19 coupons are certain and default pays 40
    // in place of the final 102.50. Five standard errors for 5,000 antithetic
    // pairs at 0.13853 price points per standard error.
    assert_eq!(result.num_paths, 5_000);
    assert_eq!(result.num_simulated_paths, 10_000);
    assert!(
        (result.dirty_price_pct - 101.011_144_397_923_25).abs() < 0.693,
        "clean price per 100 was {}",
        result.dirty_price_pct
    );
}

/// M2.11: the Merton MC engine assumes a constant notional with bullet
/// redemption; amortizing bonds must be rejected, not silently priced as
/// bullets off the base coupon spec.
#[test]
fn bond_price_merton_mc_rejects_amortizing() {
    use crate::MertonMcConfig;
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_models::credit::MertonModel;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let maturity = Date::from_calendar_date(2028, Month::January, 1).expect("valid");
    let step1 = Date::from_calendar_date(2026, Month::January, 1).expect("valid");

    let base = CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("spec");
    let amort = AmortizationSpec::StepRemaining {
        schedule: vec![
            (step1, Money::from((500000_i64, Currency::USD))),
            (maturity, Money::from((0_i64, Currency::USD))),
        ],
    };
    let bond = Bond::builder()
        .id("AMORT-MERTON".into())
        .notional(Money::from((1000000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::amortizing(base, amort))
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .build()
        .expect("bond builds");
    let mut bond = bond;
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("amort_merton".to_string());

    let merton = MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let config = MertonMcConfig::new(merton, 0.40, 12).expect("0.40 recovery should be valid");
    let err = bond
        .price_merton_mc(&config, 0.04, issue, None)
        .expect_err("amortizing bonds must be rejected by Merton MC");
    assert!(
        err.to_string().contains("amortizing"),
        "error should explain the amortization limitation, got: {err}"
    );
}

// Step-up coupon bond tests

/// Helper: build a step-up bond and return its full cashflow schedule.
fn build_step_up_bond_schedule(
    initial_rate: f64,
    step_schedule: Vec<(Date, f64)>,
    issue: Date,
    maturity: Date,
) -> (Bond, finstack_quant_cashflows::builder::CashFlowSchedule) {
    let bond = Bond::builder()
        .id("STEP-UP-TEST".into())
        .notional(Money::from((1000000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::step_up(
                initial_rate,
                step_schedule,
                Tenor::semi_annual(),
                DayCount::Thirty360,
            )
            .expect("finite test rate"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .build()
        .expect("Bond builder should succeed for step-up test");

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(issue)
                .knots([(0.0, 1.0), (5.0, 0.90)])
                .interp(InterpStyle::Linear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("DiscountCurve builder should succeed in test"),
        )
        .expect("insert market curve");

    let schedule = bond
        .full_cashflow_schedule(&market, bond.issue_date)
        .expect("full_cashflow_schedule should succeed for step-up bond");

    (bond, schedule)
}

#[test]
fn step_up_no_steps_equals_fixed_rate() {
    use finstack_quant_core::cashflow::CFKind;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");

    // Step-up with no steps = fixed rate at initial_rate
    let (_, step_sched) = build_step_up_bond_schedule(0.05, vec![], issue, maturity);

    // Build equivalent fixed-rate bond
    let fixed_bond = Bond::builder()
        .id("FIXED-EQUIV".into())
        .notional(Money::from((1000000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .build()
        .expect("Bond builder should succeed for fixed test");

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(issue)
                .knots([(0.0, 1.0), (5.0, 0.90)])
                .interp(InterpStyle::Linear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("DiscountCurve builder should succeed in test"),
        )
        .expect("insert market curve");

    let fixed_sched = fixed_bond
        .full_cashflow_schedule(&market, fixed_bond.issue_date)
        .expect("full_cashflow_schedule should succeed for fixed bond");

    // Compare coupon flows
    let step_coupons: Vec<_> = step_sched
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
        .collect();
    let fixed_coupons: Vec<_> = fixed_sched
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
        .collect();

    assert_eq!(
        step_coupons.len(),
        fixed_coupons.len(),
        "Step-up with no steps should produce same number of coupons as fixed"
    );

    for (s, f) in step_coupons.iter().zip(fixed_coupons.iter()) {
        assert_eq!(s.get_date(), f.get_date(), "Coupon dates should match");
        assert!(
            (s.get_amount().amount() - f.get_amount().amount()).abs() < 1e-6,
            "Coupon amounts should match: step={}, fixed={}",
            s.get_amount().amount(),
            f.get_amount().amount()
        );
        assert_eq!(s.get_rate(), f.get_rate(), "Coupon rates should match");
    }
}

#[test]
fn step_up_one_step_changes_rate() {
    use finstack_quant_core::cashflow::CFKind;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let step_date = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");

    // 3% for first year, then 5% for second year
    let (_, schedule) = build_step_up_bond_schedule(0.03, vec![(step_date, 0.05)], issue, maturity);

    let coupons: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
        .collect();

    // Semi-annual over 2 years = 4 coupon periods
    assert_eq!(
        coupons.len(),
        4,
        "Should have 4 semi-annual coupons over 2 years"
    );

    // First 2 coupons (before step_date) should have initial_rate = 3%
    for c in &coupons[..2] {
        assert_eq!(
            c.get_rate(),
            Some(0.03),
            "Pre-step coupon rate should be 3%, got {:?} on {}",
            c.get_rate(),
            c.get_date()
        );
    }

    // Last 2 coupons (on or after step_date) should have stepped rate = 5%
    for c in &coupons[2..] {
        assert_eq!(
            c.get_rate(),
            Some(0.05),
            "Post-step coupon rate should be 5%, got {:?} on {}",
            c.get_rate(),
            c.get_date()
        );
    }

    // Verify amounts are consistent with rates:
    // Notional = 1,000,000, 30/360 semi-annual, so each period is 0.5 years
    // 3% coupon: 1,000,000 * 0.03 * 0.5 = 15,000
    // 5% coupon: 1,000,000 * 0.05 * 0.5 = 25,000
    for c in &coupons[..2] {
        assert!(
            (c.get_amount().amount() - 15_000.0).abs() < 1.0,
            "3% coupon should be ~15000, got {}",
            c.get_amount().amount()
        );
    }
    for c in &coupons[2..] {
        assert!(
            (c.get_amount().amount() - 25_000.0).abs() < 1.0,
            "5% coupon should be ~25000, got {}",
            c.get_amount().amount()
        );
    }
}

#[test]
fn step_up_multiple_steps() {
    use finstack_quant_core::cashflow::CFKind;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2028, Month::January, 1).expect("Valid test date");
    let step1 = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let step2 = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");

    // 2% -> 4% after 1 year -> 6% after 2 years
    let (_, schedule) =
        build_step_up_bond_schedule(0.02, vec![(step1, 0.04), (step2, 0.06)], issue, maturity);

    let coupons: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
        .collect();

    // Semi-annual over 3 years = 6 coupon periods
    assert_eq!(
        coupons.len(),
        6,
        "Should have 6 semi-annual coupons over 3 years"
    );

    // Verify rates by period
    let expected_rates = [0.02, 0.02, 0.04, 0.04, 0.06, 0.06];
    for (i, (c, &expected_rate)) in coupons.iter().zip(expected_rates.iter()).enumerate() {
        assert_eq!(
            c.get_rate(),
            Some(expected_rate),
            "Period {} rate should be {}, got {:?}",
            i,
            expected_rate,
            c.get_rate()
        );
    }
}

#[test]
fn step_up_serde_roundtrip() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let step_date = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");

    let spec = CashflowSpec::step_up(
        0.03,
        vec![(step_date, 0.05)],
        Tenor::semi_annual(),
        DayCount::Thirty360,
    )
    .expect("finite test rate");

    let bond = Bond::builder()
        .id("SERDE-STEP-UP".into())
        .notional(Money::from((1000000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(spec)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .build()
        .expect("Bond builder should succeed");

    // Serialize to JSON
    let json = serde_json::to_string(&bond).expect("Serialization should succeed");

    // Verify it contains the canonical step_up tag.
    assert!(
        json.contains("step_up"),
        "Serialized JSON should contain step_up variant tag"
    );

    // Deserialize back
    let bond2: Bond = serde_json::from_str(&json).expect("Deserialization should succeed");

    // Verify roundtrip fidelity
    assert_eq!(bond.id.as_str(), bond2.id.as_str());
    assert_eq!(bond.issue_date, bond2.issue_date);
    assert_eq!(bond.maturity, bond2.maturity);
    assert_eq!(
        bond.cashflow_spec.frequency(),
        bond2.cashflow_spec.frequency()
    );
    assert_eq!(
        bond.cashflow_spec.day_count(),
        bond2.cashflow_spec.day_count()
    );

    // Verify the spec details survived roundtrip
    match (&bond.cashflow_spec, &bond2.cashflow_spec) {
        (CashflowSpec::StepUp(a), CashflowSpec::StepUp(b)) => {
            assert_eq!(a.initial_rate, b.initial_rate);
            assert_eq!(a.step_schedule.len(), b.step_schedule.len());
            for ((d1, r1), (d2, r2)) in a.step_schedule.iter().zip(b.step_schedule.iter()) {
                assert_eq!(d1, d2);
                assert_eq!(r1, r2);
            }
        }
        _ => panic!("Expected StepUp variant after roundtrip"),
    }
}

#[test]
fn step_up_frequency_and_day_count() {
    let _issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let step_date = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");

    let spec = CashflowSpec::step_up(
        0.03,
        vec![(step_date, 0.05)],
        Tenor::quarterly(),
        DayCount::Act360,
    )
    .expect("finite test rate");

    assert_eq!(spec.frequency(), Tenor::quarterly());
    assert_eq!(spec.day_count(), DayCount::Act360);
}

#[test]
fn bond_stepup_merton_mc_uses_stepped_coupon_rates() {
    use crate::MertonMcConfig;
    use finstack_quant_models::credit::MertonModel;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let step_date = Date::from_calendar_date(2026, Month::January, 1).expect("valid");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid");

    let const_bond = Bond::builder()
        .id("CONST-3PCT".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.03, Tenor::annual(), DayCount::Thirty360).expect("spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("const bond builds");

    let stepup_bond = Bond::builder()
        .id("STEPUP-3TO8PCT".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::step_up(
                0.03,
                vec![(step_date, 0.08)],
                Tenor::annual(),
                DayCount::Thirty360,
            )
            .expect("stepup spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("stepup bond builds");
    let mut const_bond = const_bond;
    let mut stepup_bond = stepup_bond;
    for b in [&mut const_bond, &mut stepup_bond] {
        b.instrument_pricing_overrides.model_config.mc_paths = Some(64);
        b.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
        b.instrument_pricing_overrides.model_config.mc_seed_scenario =
            Some("stepup_merton".to_string());
    }

    let merton = MertonModel::new(
        500.0,
        0.05,
        100.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let config = MertonMcConfig::new(merton, 0.40, 12).expect("valid recovery");
    let const_res = const_bond
        .price_merton_mc(&config, 0.04, issue, None)
        .expect("const merton mc");
    let step_res = stepup_bond
        .price_merton_mc(&config, 0.04, issue, None)
        .expect("stepup merton mc");
    // Offline ACT/365F discounting at 4% on QuantLib weekends-only payment
    // dates, including January 3, 2028. The stepped coupons per 100 are
    // 3, 8, 8, 8, 8. Terminal default probability is below 9e-59, so the
    // tolerance only needs to cover floating-point rounding.
    assert!(
        (const_res.dirty_price_pct - 95.188_073_285_331_44).abs() < 1e-9,
        "constant coupon price was {}",
        const_res.dirty_price_pct
    );
    assert!(
        (step_res.dirty_price_pct - 112.590_742_552_449_6).abs() < 1e-9,
        "step-up price was {}",
        step_res.dirty_price_pct
    );
}

#[test]
fn bond_serde_rejects_invalid_dates() {
    let mut val = serde_json::to_value(Bond::example().expect("example")).expect("serialize");
    val["maturity"] = val["issue_date"].clone();
    assert!(serde_json::from_value::<Bond>(val).is_err());
}
