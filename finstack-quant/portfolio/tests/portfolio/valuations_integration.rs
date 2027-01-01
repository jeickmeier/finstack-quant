//! Integration tests for portfolio ↔ valuations public API.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use std::sync::Arc;
use time::macros::date;

#[test]
fn bond_position_from_json_spec_matches_typed_pricing() {
    let as_of = base_date();
    let market = market_with_usd();
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2029 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id("BOND_JSON".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
            .discount_curve_id("USD".into())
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
    .expect("bond");

    let pv_typed = bond.value(&market, as_of).expect("typed pv").amount();

    let spec_bond = InstrumentJson::Bond(bond);
    let pos = Position::from_spec(finstack_quant_portfolio::position::PositionSpec {
        position_id: "P1".into(),
        entity_id: "E1".into(),
        instrument_id: "BOND_JSON".into(),
        instrument_spec: Some(spec_bond),
        quantity: 1.0,
        unit: PositionUnit::Units,
        book_id: None,
        attributes: Default::default(),
        meta: Default::default(),
    })
    .expect("position from spec");

    let portfolio = Portfolio::builder("PF")
        .base_currency(finstack_quant_core::currency::Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E1"))
        .position(pos)
        .build()
        .expect("portfolio");

    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &Default::default(),
    )
    .expect("value portfolio");

    let pv_portfolio = valuation
        .get_position_value("P1")
        .expect("position pv")
        .value_native
        .amount();

    assert!(
        (pv_typed - pv_portfolio).abs() < 1e-6,
        "JSON spec position should match typed bond PV: typed={pv_typed}, portfolio={pv_portfolio}"
    );
}

#[test]
fn portfolio_valuation_does_not_claim_unapplied_rounding() {
    let as_of = base_date();
    let market = market_with_usd();
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2029 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            .id("BOND_CONFIG".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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
            .discount_curve_id("USD".into())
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
    .expect("bond");
    let position = Position::new(
        "P_CONFIG",
        "E_CONFIG",
        "BOND_CONFIG",
        Arc::new(bond),
        1.0,
        PositionUnit::Units,
    )
    .expect("position");
    let portfolio = Portfolio::builder("PF_CONFIG")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E_CONFIG"))
        .position(position)
        .build()
        .expect("portfolio");
    let mut config = FinstackConfig::default();
    config = config
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");

    let valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .expect("value portfolio");
    let result = valuation
        .get_position_value("P_CONFIG")
        .and_then(|value| value.valuation_result.as_ref())
        .expect("position valuation result");

    assert!(
        result.meta.get_rounding_applied().is_none(),
        "requested rounding alone does not establish application"
    );
}

#[test]
fn long_and_short_positions_scale_the_complete_funded_credit_claim() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let issue = date!(2025 - 04 - 02);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD")
                .base_date(issue)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("discount")
        .insert(
            HazardCurve::builder("ISSUER")
                .base_date(issue)
                .day_count(DayCount::Act365F)
                .knots([(1.0, 0.22314355131420976)])
                .recovery_rate(0.4)
                .build()
                .expect("hazard"),
        )
        .expect("hazard");
    let mut bond = Bond::zero_coupon(
        "CREDIT",
        Money::from((100_i64, Currency::USD)),
        issue,
        date!(2026 - 04 - 02),
        Compounding::Continuous,
        "USD",
    )
    .expect("bond");
    bond.credit_curve_id = Some("ISSUER".into());
    let bond = Arc::new(bond);
    let portfolio = Portfolio::builder("SIGNED")
        .base_currency(Currency::USD)
        .as_of(issue)
        .entity(Entity::new("E"))
        .position(
            Position::new(
                "LONG",
                "E",
                "CREDIT",
                Arc::<Bond>::clone(&bond),
                1.0,
                PositionUnit::Units,
            )
            .expect("long"),
        )
        .position(
            Position::new("SHORT", "E", "CREDIT", bond, -1.0, PositionUnit::Units).expect("short"),
        )
        .build()
        .expect("portfolio");
    let result = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &FinstackConfig::default(),
        &Default::default(),
    )
    .expect("portfolio PV");
    for (id, expected) in [("LONG", 88.0), ("SHORT", -88.0)] {
        assert!(
            (result
                .get_position_value(id)
                .expect("position")
                .value_native
                .amount()
                - expected)
                .abs()
                < 1e-7
        );
    }
}
