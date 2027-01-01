//! Bond type tests (construction, cashflows, floating, amortization).

use super::super::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use rust_decimal::Decimal;
use time::Month;

#[test]
fn test_bond_with_custom_cashflows() {
    // Setup dates
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("Valid test date");

    // Build a custom cashflow schedule with step-up coupons
    let schedule_params =
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions");

    let step1_date = Date::from_calendar_date(2026, Month::January, 15).expect("Valid test date");

    let custom_schedule = CashFlowSchedule::builder()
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
        .step_up_cf(finstack_quant_cashflows::builder::StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: Decimal::new(3, 2),
            step_schedule: vec![(step1_date, Decimal::new(5, 2))],
            schedule: schedule_params,
        })
        .expect("valid step up cf")
        .build(None, None)
        .expect("CashFlowSchedule builder should succeed with valid test data");

    // Create bond from custom cashflows
    let bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = custom_schedule.clone();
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
        let __overrides = match Some(98.5) {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        crate::bond::Bond::builder()
            .id("CUSTOM_STEPUP_BOND".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(__spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)
            .custom_cashflows_opt(Some(__schedule))
            .build()
    })
}
    .expect("Bond::from_cashflows should succeed with valid test data");

    // Verify bond properties
    assert_eq!(bond.id.as_str(), "CUSTOM_STEPUP_BOND");
    assert_eq!(bond.discount_curve_id.as_str(), "USD-OIS");
    assert_eq!(
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct,
        Some(98.5)
    );
    assert_eq!(bond.issue_date, issue);
    assert_eq!(bond.maturity, maturity);
    assert!(bond.custom_cashflows.is_some());

    // Create curves for pricing
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (3.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");
    let curves = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Build schedule and verify it uses custom cashflows
    let flows = bond
        .get_settlements(&curves, issue, issue, true)
        .expect("Schedule building should succeed in test");
    assert!(!flows.is_empty());

    // The signed schedule preserves all flows except pure PIK
    let expected_flow_count = custom_schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() != finstack_quant_core::cashflow::CFKind::Pik)
        .count();
    assert_eq!(flows.len(), expected_flow_count);
}

#[test]
fn test_bond_builder_with_custom_cashflows() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");

    // Build custom cashflow with PIK toggle
    let custom_schedule = CashFlowSchedule::builder()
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
            coupon_type: CouponType::split(Decimal::try_from(0.5).expect("valid"))
                .expect("cash share"),
            rate: Decimal::try_from(0.06).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::quarterly(),

                    day_count: DayCount::Thirty360,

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
        .expect("CashFlowSchedule builder should succeed with valid test data");

    // Use builder pattern (default cashflow_spec since custom_cashflows overrides)
    let bond = Bond::builder()
        .id("PIK_TOGGLE_BOND".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(
                0.0,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid zero coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .custom_cashflows_opt(Some(custom_schedule))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0),
        )
        .attributes(Attributes::new())
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    assert_eq!(bond.id.as_str(), "PIK_TOGGLE_BOND");
    assert_eq!(bond.discount_curve_id.as_str(), "USD-OIS");
    assert_eq!(
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct,
        Some(99.0)
    );
    assert!(bond.custom_cashflows.is_some());
    assert_eq!(bond.notional.currency(), Currency::USD);
}

#[test]
fn test_bond_with_cashflows_method() {
    let issue = Date::from_calendar_date(2025, Month::March, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::March, 1).expect("Valid test date");

    // Create a traditional bond first (builder)
    let mut bond = Bond::builder()
        .id(InstrumentId::new("REGULAR_BOND"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.04, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .call_put_opt(None)
        .custom_cashflows_opt(None)
        .attributes(Attributes::new())
        .settlement_convention_opt(None)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    // Build a custom schedule separately
    let custom_schedule = CashFlowSchedule::builder()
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
            rate: Decimal::try_from(0.055).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    // Different from default spec
                    frequency: Tenor::quarterly(),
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
        .expect("CashFlowSchedule builder should succeed with valid test data");

    // Apply custom cashflows
    bond.custom_cashflows = Some(custom_schedule);

    assert!(bond.custom_cashflows.is_some());
    // The original cashflow_spec is preserved but custom_cashflows takes precedence
}

#[test]
fn test_custom_cashflows_override_regular_generation() {
    let issue = Date::from_calendar_date(2025, Month::June, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2026, Month::June, 1).expect("Valid test date");

    // Create bond with regular specs (builder)
    let regular_bond = Bond::builder()
        .id(InstrumentId::new("TEST"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.03, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .call_put_opt(None)
        .custom_cashflows_opt(None)
        .attributes(Attributes::new())
        .settlement_convention_opt(None)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    // Same bond with custom cashflows
    let custom_schedule = CashFlowSchedule::builder()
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
                    // Different rate
                    frequency: Tenor::semi_annual(),
                    // Different frequency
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
        .expect("CashFlowSchedule builder should succeed with valid test data");

    let mut custom_bond = regular_bond.clone();
    custom_bond.custom_cashflows = Some(custom_schedule);

    // Create curves
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.98)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");
    let curves = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Build schedules
    let regular_flows = regular_bond
        .get_settlements(&curves, issue, issue, true)
        .expect("Schedule building should succeed in test");
    let custom_flows = custom_bond
        .get_settlements(&curves, issue, issue, true)
        .expect("Schedule building should succeed in test");

    // Should have different number of flows due to different frequency
    assert_ne!(regular_flows.len(), custom_flows.len());

    // Custom bond should have semi-annual flows (more flows)
    assert!(custom_flows.len() > regular_flows.len());
}

#[test]
fn test_bond_floating_value() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(issue - time::Duration::days(10))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.993750081252576),
            (0.25, 0.987500648991988),
            (0.375, 0.98125218685104),
            (0.5, 0.975005175298418),
            (0.625, 0.968760091583874),
            (0.75, 0.962517409684391),
            (0.875, 0.956277600251324),
            (1.0, 0.950041130558528),
            (1.125, 0.943808464451487),
            (1.25, 0.93758006229743),
            (1.375, 0.931356380936457),
            (1.5, 0.925137873633673),
            (1.625, 0.918924990032329),
            (1.75, 0.912718176107991),
            (1.875, 0.906517874123716),
            (2.0, 0.900324522586266),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(crate::bond::tests::usd_fixings(
            "USD-SOFR-3M",
            &[(time::macros::date!(2024 - 12 - 30), 0.05)],
        ));

    let bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-TEST".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .unwrap();

    // Price should be finite and positive under positive forwards
    let pv = bond
        .value(&ctx, issue)
        .expect("Bond valuation should succeed in test");
    assert!(pv.amount().is_finite());
}

#[test]
fn test_bond_frn_ex_coupon_accrual_negative_in_window() {
    use finstack_quant_core::cashflow::CFKind;
    use time::Duration;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve builder should succeed in test");
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(issue - time::Duration::days(10))
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.993750081252576),
            (0.25, 0.987500648991988),
            (0.375, 0.98125218685104),
            (0.5, 0.975005175298418),
            (0.625, 0.968760091583874),
            (0.75, 0.962517409684391),
            (0.875, 0.956277600251324),
            (1.0, 0.950041130558528),
            (1.125, 0.943808464451487),
            (1.25, 0.93758006229743),
            (1.375, 0.931356380936457),
            (1.5, 0.925137873633673),
            (1.625, 0.918924990032329),
            (1.75, 0.912718176107991),
            (1.875, 0.906517874123716),
            (2.0, 0.900324522586266),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("ForwardCurve builder should succeed in test");
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(crate::bond::tests::usd_fixings(
            "USD-SOFR-3M",
            &[(time::macros::date!(2024 - 12 - 30), 0.05)],
        ));

    let mut bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-EX-COUPON".into(),
            notional,
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 150.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .unwrap();
    bond.settlement_convention = Some(BondSettlementConvention {
        ex_coupon_days: 5,
        ..Default::default()
    });

    // Use the full schedule to locate the first coupon end date
    let full_schedule = bond
        .full_cashflow_schedule(&ctx, issue)
        .expect("Full schedule retrieval should succeed in test");
    let first_coupon_date = full_schedule
        .get_flows()
        .iter()
        .filter(|cf| {
            matches!(
                cf.get_kind(),
                CFKind::Fixed | CFKind::Floating | CFKind::Stub
            )
        })
        .map(|cf| cf.get_date())
        .filter(|d| *d > issue)
        .min()
        .expect("FRN should have at least one coupon date in test");

    let record_date = first_coupon_date - Duration::days(5);
    let day_before_record = record_date - Duration::days(1);

    // Settlement before the record date retains the coupon.
    let schedule_before = bond
        .full_cashflow_schedule(&ctx, issue)
        .expect("Full schedule should build");
    let ai_before = finstack_quant_cashflows::accrual::accrued_interest(
        &schedule_before,
        day_before_record,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule_before).expect("entitlement"),
    )
    .expect("Accrued interest calculation should succeed before the record date")
    .amount();
    assert!(
        ai_before > 0.0,
        "Accrued interest should be positive before the record date"
    );

    // On and after the record date, the buyer forgoes the upcoming coupon
    // and accrued interest is the negative rebate of the remaining stub.
    let ai_record = finstack_quant_cashflows::accrual::accrued_interest(
        &full_schedule,
        record_date,
        bond.notional.currency(),
        &bond.first_ex_dates(&full_schedule).expect("entitlement"),
    )
    .expect("Accrued interest calculation should succeed on the record date")
    .amount();
    assert!(
        ai_record < 0.0,
        "Settlement on the record date enters the ex-coupon window, got {ai_record}"
    );

    let schedule_ex = bond
        .full_cashflow_schedule(&ctx, issue)
        .expect("Full schedule should build");
    let ai_ex = finstack_quant_cashflows::accrual::accrued_interest(
        &schedule_ex,
        record_date + Duration::days(1),
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule_ex).unwrap(),
    )
    .expect("Accrued interest calculation should succeed inside the ex-coupon window")
    .amount();
    assert!(
        ai_ex < 0.0,
        "Accrued interest in ex-coupon window should be negative, got {}",
        ai_ex
    );
}

#[test]
fn test_amortizing_bond_ex_coupon_accrual_negative_in_window() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::cashflow::CFKind;
    use time::Duration;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2028, Month::January, 1).expect("Valid test date");
    let notional = Money::from((1_000_000_i64, Currency::USD));

    // Amortizing bond with annual 5% coupon, 1/3 principal returned each year.
    // StepRemaining schedule specifies remaining balance AFTER each date.
    // After step1: 2/3 remaining (paid 1/3), after step2: 1/3 remaining (paid 2/3),
    // after maturity: 0 remaining (all paid).
    let step1 = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let step2 = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let amort_spec = AmortizationSpec::StepRemaining {
        schedule: vec![
            (
                step1,
                Money::new(666_666.666_666_666_6, Currency::USD).expect("valid money fixture"),
            ), // 2/3 remaining
            (
                step2,
                Money::new(333_333.333_333_333_3, Currency::USD).expect("valid money fixture"),
            ), // 1/3 remaining
            (maturity, Money::from((0_i64, Currency::USD))), // 0 remaining
        ],
    };
    let base_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    let cashflow_spec = CashflowSpec::amortizing(base_spec, amort_spec);

    let mut bond = Bond::builder()
        .id("AMORT-EX-COUPON".into())
        .notional(notional)
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(cashflow_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("Amortizing bond construction should succeed in test");

    bond.settlement_convention = Some(BondSettlementConvention {
        ex_coupon_days: 7,
        ..Default::default()
    });

    // Curves for pricing (levels are not important for accrual)
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (3.0, 0.9)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve builder should succeed in test");
    let ctx = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Use the full schedule to locate the first coupon end date
    let full_schedule = bond
        .full_cashflow_schedule(&ctx, bond.issue_date)
        .expect("Full schedule retrieval should succeed in test");
    let first_coupon_date = full_schedule
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Fixed | CFKind::Stub))
        .map(|cf| cf.get_date())
        .filter(|d| *d > issue)
        .min()
        .expect("Amortizing bond should have at least one coupon date in test");

    let record_date = first_coupon_date - Duration::days(7);
    let day_before_record = record_date - Duration::days(1);

    // Settlement before the record date retains the coupon.
    let schedule_before = bond
        .full_cashflow_schedule(&ctx, bond.issue_date)
        .expect("Full schedule should build");
    let ai_before = finstack_quant_cashflows::accrual::accrued_interest(
        &schedule_before,
        day_before_record,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule_before).expect("entitlement"),
    )
    .expect("Accrued interest calculation should succeed before the record date")
    .amount();
    assert!(
        ai_before > 0.0,
        "Accrued interest should be positive before the record date for amortizing bond"
    );

    // On and after the record date, the buyer forgoes the upcoming coupon
    // and accrued interest is the negative rebate of the remaining stub.
    let ai_record = finstack_quant_cashflows::accrual::accrued_interest(
        &full_schedule,
        record_date,
        bond.notional.currency(),
        &bond.first_ex_dates(&full_schedule).expect("entitlement"),
    )
    .expect("Accrued interest calculation should succeed on the record date")
    .amount();
    assert!(
        ai_record < 0.0,
        "Settlement on the record date enters the ex-coupon window for amortizing bond, got {ai_record}"
    );

    let schedule_ex = bond
        .full_cashflow_schedule(&ctx, bond.issue_date)
        .expect("Full schedule should build");
    let ai_ex = finstack_quant_cashflows::accrual::accrued_interest(
        &schedule_ex,
        record_date + Duration::days(1),
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule_ex).unwrap(),
    )
    .expect("Accrued interest calculation should succeed inside the ex-coupon window")
    .amount();
    assert!(
        ai_ex < 0.0,
        "Accrued interest in ex-coupon window should be negative for amortizing bond, got {}",
        ai_ex
    );
}

#[test]
fn test_bond_frn_dated_cashflows_uses_builder() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");

    // Create FRN
    let frn = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-BUILDER-TEST".into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            forward_curve_id: "USD-SOFR".into(),
            spread_bp: 100.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .unwrap();

    // Create market with forward curve
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    let fwd_curve = ForwardCurve::builder("USD-SOFR")
        .base_date(issue - time::Duration::days(10))
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.996218106939305),
            (0.25, 0.992372984425763),
            (0.375, 0.98846547612484),
            (0.5, 0.984496437005408),
            (0.625, 0.980466733028608),
            (0.75, 0.976377240833651),
            (0.875, 0.972228847420751),
            (1.0, 0.968022449831306),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    // Get full schedule to verify it includes Floating CFKind
    let full_schedule = frn
        .full_cashflow_schedule(&market, frn.issue_date)
        .expect("Full schedule retrieval should succeed in test");
    let has_floating = full_schedule
        .get_flows()
        .iter()
        .any(|cf| matches!(cf.get_kind(), CFKind::Floating));
    assert!(
        has_floating,
        "Full schedule should include CFKind::Floating for FRN"
    );

    // The holder-view dated cashflow projection should flatten the canonical schedule.
    let flows = frn
        .get_settlements(&market, issue, issue, true)
        .expect("Schedule building should succeed in test");
    assert!(!flows.is_empty(), "FRN should have cashflows");

    // Verify flows include floating coupons (should be > just redemption)
    assert!(
        flows.len() > 1,
        "FRN should have coupon flows + redemption, got {} flows",
        flows.len()
    );
}

#[test]
fn test_bond_amortization_signed_schedule_preserves_all_flows() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::cashflow::CFKind;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");

    // Create amortizing bond using CashflowSpec::Amortizing
    let step1 = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let amort_spec = AmortizationSpec::StepRemaining {
        schedule: vec![
            (step1, Money::from((500_000_i64, Currency::USD))),
            (maturity, Money::from((0_i64, Currency::USD))),
        ],
    };
    let base_spec = CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
        .expect("finite test coupon");
    let cashflow_spec = CashflowSpec::amortizing(base_spec, amort_spec);

    let bond = Bond::builder()
        .id("AMORT-TEST".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(cashflow_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");

    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("CashFlowSchedule builder should succeed with valid test data");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Get full schedule to check internal representation
    let full_schedule = bond
        .full_cashflow_schedule(&market, bond.issue_date)
        .expect("Full schedule retrieval should succeed in test");

    // Find initial notional (should be negative - issuer receives)
    let initial_notional = full_schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_date() == issue && matches!(cf.get_kind(), CFKind::Notional));
    assert!(
        initial_notional.is_some(),
        "Full schedule should have initial notional"
    );
    assert!(
        initial_notional
            .expect("Initial notional should exist")
            .get_amount()
            .amount()
            < 0.0,
        "Initial notional should be negative (issuer receives)"
    );

    // Find amortization flows (should be positive in full schedule)
    let amort_flows: Vec<_> = full_schedule
        .get_flows()
        .iter()
        .filter(|cf| matches!(cf.get_kind(), CFKind::Amortization))
        .collect();
    assert!(!amort_flows.is_empty(), "Should have amortization flows");
    for cf in &amort_flows {
        assert!(
            cf.get_amount().amount() > 0.0,
            "Amortization in full schedule should be positive"
        );
    }

    // The signed schedule preserves all flows including negative notionals.
    let flows = bond
        .get_settlements(&market, issue, issue, true)
        .expect("Schedule building should succeed in test");

    // Initial draw should be present (negative notional)
    let has_negative_initial = flows.iter().any(|(d, m)| *d == issue && m.amount() < 0.0);
    assert!(
        has_negative_initial,
        "Signed schedule preserves the initial negative notional draw"
    );

    // Amortization should still appear as positive principal repayments
    let amort_in_schedule: Vec<_> = flows
        .iter()
        .filter(|(d, _)| *d == step1 || *d == maturity)
        .collect();
    let has_positive_amort = amort_in_schedule.iter().any(|(_, m)| m.amount() > 0.0);
    assert!(
        has_positive_amort,
        "Amortization in signed schedule should be positive (principal repayment)"
    );

    // Final redemption at maturity: the maturity date can include coupon,
    // amortization, and/or redemption flows with both positive and negative signs.
}

#[test]
fn test_amortizing_bond_pv_greater_than_bullet_for_same_yield() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2028, Month::January, 1).expect("Valid test date");

    let notional = Money::from((1_000_000_i64, Currency::USD));

    // Common discount curve: flat-ish, just needs to be decreasing
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94), (3.0, 0.91)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve builder should succeed in test");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Bullet bond: 3-year annual, 1% coupon, full principal at maturity
    let bullet_cashflow_spec =
        CashflowSpec::fixed(0.01, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    let bullet_bond = Bond::builder()
        .id("BULLET-TEST".into())
        .notional(notional)
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(bullet_cashflow_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("Bullet bond construction should succeed in test");

    // Amortizing bond with same coupon but 1/3 principal returned each year.
    // StepRemaining schedule specifies remaining balance AFTER each date.
    // After step1: 2/3 remaining (paid 1/3), after step2: 1/3 remaining (paid 2/3).
    let amort_step1 = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let amort_step2 = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");
    let amort_schedule = finstack_quant_cashflows::builder::AmortizationSpec::StepRemaining {
        schedule: vec![
            (
                amort_step1,
                Money::new(666_666.666_666_666_6, Currency::USD).expect("valid money fixture"), // 2/3 remaining
            ),
            (
                amort_step2,
                Money::new(333_333.333_333_333_3, Currency::USD).expect("valid money fixture"),
            ), // 1/3 remaining
            (maturity, Money::from((0_i64, Currency::USD))), // 0 remaining
        ],
    };
    let amort_base_spec =
        CashflowSpec::fixed(0.01, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    let amort_spec = CashflowSpec::amortizing(amort_base_spec, amort_schedule);
    let amort_bond = Bond::builder()
        .id("AMORT-TEST-PV".into())
        .notional(notional)
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(amort_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("Amortizing bond construction should succeed in test");

    let pv_bullet = bullet_bond
        .value(&market, issue)
        .expect("Bullet bond valuation should succeed in test")
        .amount();
    let pv_amort = amort_bond
        .value(&market, issue)
        .expect("Amortizing bond valuation should succeed in test")
        .amount();

    // With earlier principal repayments and a coupon below the curve's
    // effective yield, the amortizing bond should have a higher PV than
    // the bullet (principal is returned sooner and reinvested at higher
    // rates).
    assert!(
        pv_amort > pv_bullet,
        "Amortizing bond PV ({}) should be greater than bullet PV ({}) for the same yield curve",
        pv_amort,
        pv_bullet
    );
}

#[test]
fn bond_maturing_before_issue_is_rejected_by_validation() {
    // The builder rejects an inverted term at construction, but deserialization
    // does not go through the builder: neither serde nor JSON Schema relates one
    // date field to another. `validate_invariants` is what the JSON path relies
    // on, so it is exercised here against a struct in the state a decoded
    // payload can reach.
    let issue = Date::from_calendar_date(2024, Month::January, 15).expect("Valid test date");
    let maturity = Date::from_calendar_date(2034, Month::January, 15).expect("Valid test date");

    let mut bond = Bond::builder()
        .id(InstrumentId::new("INVERTED_TERM"))
        .notional(Money::from((1000000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(
                0.0,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid zero coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("builder succeeds for a normal term");

    bond.maturity = Date::from_calendar_date(2020, Month::January, 15).expect("Valid test date");

    let Err(error) = bond.validate_for_pricing() else {
        panic!("a bond maturing before issue must not validate");
    };
    let message = error.to_string();
    assert!(
        message.contains("2020-01-15") && message.contains("2024-01-15"),
        "the error names both dates: {message}"
    );
}

#[test]
fn bond_maturing_after_issue_validates() {
    let issue = Date::from_calendar_date(2024, Month::January, 15).expect("Valid test date");
    let maturity = Date::from_calendar_date(2034, Month::January, 15).expect("Valid test date");

    let bond = Bond::builder()
        .id(InstrumentId::new("NORMAL_TERM"))
        .notional(Money::from((1000000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(
                0.0,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid zero coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("builder succeeds");

    assert!(bond.validate_for_pricing().is_ok());
}

fn floating_test_dates() -> (Date, Date) {
    (
        Date::from_calendar_date(2025, Month::January, 15).expect("Valid test date"),
        Date::from_calendar_date(2030, Month::January, 15).expect("Valid test date"),
    )
}

#[test]
fn bond_floating_usd_uses_us_corporate_settlement() {
    let (issue, maturity) = floating_test_dates();
    let bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-USD".into(),
            notional: Money::from((1000000_i64, Currency::USD)),
            forward_curve_id: "USD-SOFR-3M".into(),
            spread_bp: 100.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .expect("USD FRN");
    assert_eq!(bond.settlement_days(), Some(1));
    let CashflowSpec::Floating(spec) = &bond.cashflow_spec else {
        panic!("expected floating spec");
    };
    assert_eq!(
        spec.schedule.get_calendar_id().map(|id| id.as_str()),
        Some("usny")
    );
    assert_eq!(
        spec.schedule.get_business_day_convention(),
        BusinessDayConvention::ModifiedFollowing
    );
}

#[test]
fn bond_floating_eur_uses_eur_corporate_settlement() {
    let (issue, maturity) = floating_test_dates();
    let bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-EUR".into(),
            notional: Money::from((1000000_i64, Currency::EUR)),
            forward_curve_id: "EUR-EURIBOR-3M".into(),
            spread_bp: 100.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "EUR-OIS".into(),
        },
        crate::BondConvention::EurCorporate,
    )
    .expect("EUR FRN");
    assert_eq!(bond.settlement_days(), Some(2));
    let CashflowSpec::Floating(spec) = &bond.cashflow_spec else {
        panic!("expected floating spec");
    };
    assert_eq!(
        spec.schedule.get_calendar_id().map(|id| id.as_str()),
        Some("target2")
    );
    assert_eq!(
        spec.schedule.get_business_day_convention(),
        BusinessDayConvention::ModifiedFollowing
    );
}

#[test]
fn bond_floating_gbp_uses_uk_gilt_t1_not_t2() {
    let (issue, maturity) = floating_test_dates();
    let bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-GBP".into(),
            notional: Money::from((1000000_i64, Currency::GBP)),
            forward_curve_id: "GBP-SONIA".into(),
            spread_bp: 100.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act365F,
            discount_curve_id: "GBP-SONIA".into(),
        },
        crate::BondConvention::UkGilt,
    )
    .expect("GBP FRN");
    assert_eq!(bond.settlement_days(), Some(1));
    let CashflowSpec::Floating(spec) = &bond.cashflow_spec else {
        panic!("expected floating spec");
    };
    assert_eq!(
        spec.schedule.get_business_day_convention(),
        BusinessDayConvention::Following
    );
}

#[test]
fn zero_lag_frn_keeps_sunday_accrual_and_observes_monday_term_sofr() {
    use time::macros::date;

    let issue = date!(2024 - 12 - 15);
    let fixing = date!(2024 - 12 - 16);
    let bond = Bond::builder()
        .id(InstrumentId::new("FRN-T0"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(date!(2025 - 03 - 15))
        .cashflow_spec(
            CashflowSpec::floating(
                "USD-SOFR-3M",
                200.0,
                Tenor::quarterly(),
                DayCount::Act360,
                Some(0),
            )
            .expect("zero lag term coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("FRN");
    let market = MarketContext::new().insert_series(crate::bond::tests::usd_fixings(
        "USD-SOFR-3M",
        &[(fixing, 0.04)],
    ));
    let schedule = bond
        .full_cashflow_schedule(&market, date!(2024 - 12 - 17))
        .expect("published observation without a forward curve");
    let coupon = schedule.coupons().next().expect("one term coupon");
    assert_eq!(coupon.get_reset_date(), Some(fixing));
    assert_eq!(
        coupon.get_accrual().as_ref().expect("accrual").get_start(),
        issue
    );
    assert_eq!(coupon.get_date(), date!(2025 - 03 - 17));
    // 90 ACT/360 days at 6% on USD 1m, including Sunday but excluding settlement lag.
    assert_eq!(
        coupon.get_amount(),
        Money::from((15_000_i64, Currency::USD))
    );
}

/// One month of published SOFR across the September 2024 rate cut, checked
/// against the New York Fed's own SOFR Index: 1.15863372 on 2024-09-16 and
/// 1.16337223 on 2024-10-16. One fixing (5.38%) would pay 4,483.33.
#[test]
fn bond_floating_overnight_index_compounds_the_published_daily_rates() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use time::macros::date;

    let (issue, maturity) = (date!(2024 - 09 - 16), date!(2024 - 10 - 16));
    let bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-SOFR".into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            forward_curve_id: "USD-SOFR".into(),
            spread_bp: 0.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::monthly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
        },
        crate::BondConvention::UsCorporate,
    )
    .expect("overnight FRN");
    let CashflowSpec::Floating(spec) = &bond.cashflow_spec else {
        panic!("expected floating spec");
    };
    assert_eq!(
        spec.rate_spec.compounding,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
    );
    assert_eq!(spec.rate_spec.overnight_basis, Some(DayCount::Act360));
    assert_eq!(spec.rate_spec.fixing_calendar_id.as_deref(), Some("sofr"));

    // SOFR did not publish on Columbus Day, 2024-10-14.
    let sofr = vec![
        (date!(2024 - 09 - 16), 0.0538),
        (date!(2024 - 09 - 17), 0.0538),
        (date!(2024 - 09 - 18), 0.0533),
        (date!(2024 - 09 - 19), 0.0482),
        (date!(2024 - 09 - 20), 0.0483),
        (date!(2024 - 09 - 23), 0.0483),
        (date!(2024 - 09 - 24), 0.0484),
        (date!(2024 - 09 - 25), 0.0484),
        (date!(2024 - 09 - 26), 0.0483),
        (date!(2024 - 09 - 27), 0.0484),
        (date!(2024 - 09 - 30), 0.0496),
        (date!(2024 - 10 - 01), 0.0505),
        (date!(2024 - 10 - 02), 0.0492),
        (date!(2024 - 10 - 03), 0.0485),
        (date!(2024 - 10 - 04), 0.0483),
        (date!(2024 - 10 - 07), 0.0483),
        (date!(2024 - 10 - 08), 0.0484),
        (date!(2024 - 10 - 09), 0.0483),
        (date!(2024 - 10 - 10), 0.0482),
        (date!(2024 - 10 - 11), 0.0481),
        (date!(2024 - 10 - 15), 0.0486),
    ];
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        sofr,
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("published fixings");
    // The last print, for 2024-10-15, was published on the maturity date.
    let as_of = date!(2024 - 10 - 17);
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", as_of, 0.048, DayCount::Act360).expect("curve"))
        .expect("market")
        .insert_series(fixings);
    let schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("observed schedule");
    let coupon = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("coupon");
    assert_eq!(coupon.get_date(), maturity);
    // The index is published to eight places, worth up to a cent here.
    assert!(
        (coupon.get_amount().amount() - 4_089.739_4).abs() < 0.01,
        "{coupon:?}"
    );
}

#[test]
fn bond_floating_overnight_terms_follow_the_index_registry() {
    let (issue, maturity) = floating_test_dates();
    let rate_spec = |currency, index: &str, day_count| {
        let bond = crate::bond::Bond::floating_with_convention(
            crate::bond::FloatingBondParams {
                id: "FRN-TERMS".into(),
                notional: Money::from((1_000_000_i64, currency)),
                forward_curve_id: index.into(),
                spread_bp: 100.into(),
                issue_date: issue,
                maturity,
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count,
                discount_curve_id: index.into(),
            },
            crate::BondConvention::UsCorporate,
        )
        .expect("FRN");
        match bond.cashflow_spec {
            CashflowSpec::Floating(spec) => spec.rate_spec,
            other => panic!("expected floating spec, got {other:?}"),
        }
    };
    let sonia = rate_spec(Currency::GBP, "GBP-SONIA", DayCount::Act365F);
    assert!(sonia.compounding.is_overnight());
    assert_eq!(sonia.overnight_basis, Some(DayCount::Act365F));

    let term = rate_spec(Currency::USD, "USD-SOFR-3M", DayCount::Act360);
    assert_eq!(
        term.compounding,
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple
    );
    assert_eq!(term.overnight_basis, None);
    assert_eq!(term.fixing_calendar_id, None);
}

/// The builder rejects an overnight index without an overnight method, so the
/// constructor must supply one for every overnight index in the registry.
#[test]
fn every_registered_overnight_index_builds_a_floating_schedule() {
    let (issue, maturity) = floating_test_dates();
    for (index, currency) in [
        ("USD-SOFR", Currency::USD),
        ("USD-SOFR-OIS", Currency::USD),
        ("USD-OIS", Currency::USD),
        ("USD-ISDA-OIS", Currency::USD),
        ("USD-FEDFUNDS", Currency::USD),
        ("GBP-SONIA", Currency::GBP),
        ("EUR-ESTR", Currency::EUR),
        ("JPY-TONA", Currency::JPY),
        ("CHF-SARON", Currency::CHF),
        ("CAD-CORRA", Currency::CAD),
    ] {
        let day_count = DayCount::Act360;
        let spec = CashflowSpec::floating(index, 0.0, Tenor::quarterly(), day_count, None)
            .expect("floating spec");
        let market = MarketContext::new()
            .insert(ForwardCurve::flat(index, issue, 0.03, day_count).expect("curve"))
            .expect("market");
        let schedule = spec
            .compile_plan(Money::from((1_000_000_i64, currency)), issue, maturity)
            .expect("overnight FRN plan")
            .project_as_of(&market, issue)
            .unwrap_or_else(|error| panic!("{index}: {error}"));
        assert_eq!(schedule.coupons().count(), 20, "{index}");
    }
}

#[test]
fn bond_floating_with_explicit_convention_accepts_non_usd_currency() {
    let (issue, maturity) = floating_test_dates();
    let bond = crate::bond::Bond::floating_with_convention(
        crate::bond::FloatingBondParams {
            id: "FRN-CHF".into(),
            notional: Money::from((1000000_i64, Currency::CHF)),
            forward_curve_id: "CHF-SARON".into(),
            spread_bp: 100.into(),
            issue_date: issue,
            maturity,
            frequency: Tenor::quarterly(),
            quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
            day_count: DayCount::Act360,
            discount_curve_id: "CHF-SARON".into(),
        },
        crate::BondConvention::EurCorporate,
    )
    .expect("explicit convention constructs CHF FRN without currency-default inference");
    assert_eq!(bond.notional.currency(), Currency::CHF);
    assert_eq!(bond.settlement_days(), Some(2));
}
