use crate::BondConvention;
use crate::bond::{Bond, BondSettlementConvention, CashflowSpec, pricing::settlement};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MetricPricingOverrides, ScenarioPricingOverrides,
};
use finstack_quant_valuations_core::pricer::InstrumentType;
use rust_decimal::Decimal;
use time::macros::date;

/// Build an observed benchmark series for a USD bond test market.
///
/// # Arguments
///
/// * `index_id` - Contractual index identifier used by the coupon.
/// * `observations` - Fixing dates and annual decimal rates published on those dates.
pub(super) fn usd_fixings(
    index_id: &str,
    observations: &[(finstack_quant_core::dates::Date, f64)],
) -> finstack_quant_core::market_data::scalars::ScalarTimeSeries {
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    ScalarTimeSeries::new(
        fixing_series_id(index_id),
        observations.to_vec(),
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("valid USD fixing observations")
}

#[test]
fn test_bond_builder_minimal() {
    let bond = Bond::builder()
        .id("BOND_MIN".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build();

    assert!(bond.is_ok());
    let bond = bond.expect("should succeed");
    assert_eq!(bond.id.as_str(), "BOND_MIN");
    assert_eq!(bond.notional.amount(), 1000.0);
    assert_eq!(bond.discount_curve_id.as_str(), "USD-OIS");
}

#[test]
fn test_bond_fixed_factory() {
    let bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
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
            crate::bond::Bond::builder()
                .id("BOND_FIXED".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-TREASURY".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters");

    assert_eq!(bond.id.as_str(), "BOND_FIXED");
    assert_eq!(bond.cashflow_spec.frequency(), Tenor::semi_annual());
    assert_eq!(bond.cashflow_spec.day_count(), DayCount::Thirty360);
    assert_eq!(bond.discount_curve_id.as_str(), "USD-TREASURY");
    assert!(matches!(
        &bond.cashflow_spec,
        CashflowSpec::Fixed(spec)
            if spec.schedule.get_stub() == finstack_quant_core::dates::StubKind::ShortFront
    ));
}

#[test]
fn fixed_constructor_preserves_every_stub_policy() {
    for stub in [
        StubKind::None,
        StubKind::ShortFront,
        StubKind::ShortBack,
        StubKind::LongFront,
        StubKind::LongBack,
    ] {
        let issue = if stub == StubKind::None {
            date!(2025 - 01 - 15)
        } else {
            date!(2025 - 03 - 01)
        };
        let bond = {
    let __issue = issue;
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub,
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
        crate::bond::Bond::builder()
            .id((format!("BOND-{stub}")).into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("fixed bond");
        assert!(matches!(
            &bond.cashflow_spec,
            CashflowSpec::Fixed(spec) if spec.schedule.get_stub() == stub
        ));
    }
}

#[test]
fn test_bond_with_convention_us_treasury() {
    let bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2035 - 01 - 01);
        let __conv: crate::BondConvention = BondConvention::UsTreasury;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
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
                .id("UST-10Y".into())
                .notional(Money::from((1000_i64, Currency::USD)))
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
                .discount_curve_id("USD-TREASURY".into())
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
    .expect("Bond::with_convention should succeed for US Treasury");

    assert_eq!(bond.id.as_str(), "UST-10Y");
    assert_eq!(
        bond.cashflow_spec.frequency(),
        BondConvention::UsTreasury.frequency()
    );
    assert_eq!(
        bond.cashflow_spec.day_count(),
        BondConvention::UsTreasury.day_count()
    );
    assert_eq!(
        bond.settlement_days(),
        Some(BondConvention::UsTreasury.settlement_days())
    );
    assert_eq!(
        bond.ex_coupon_days(),
        BondConvention::UsTreasury.ex_coupon_days()
    );
    assert!(matches!(
        &bond.cashflow_spec,
        CashflowSpec::Fixed(spec)
            if spec.schedule.get_stub() == finstack_quant_core::dates::StubKind::ShortFront
    ));
}

#[test]
fn treasury_coupons_follow_the_dated_security_roll() {
    use finstack_quant_core::market_data::context::MarketContext;

    // 91282CMP3's offering specifies the last calendar day of February and August.
    // https://treasurydirect.gov/instit/annceresult/press/preanre/2025/A_20250220_4.pdf
    for (issue, maturity, accrual_end, payment) in [
        (
            date!(2025 - 02 - 28),
            date!(2027 - 02 - 28),
            date!(2025 - 08 - 31),
            date!(2025 - 09 - 02),
        ),
        (
            date!(2025 - 02 - 15),
            date!(2027 - 02 - 15),
            date!(2025 - 08 - 15),
            date!(2025 - 08 - 15),
        ),
    ] {
        let bond = {
            let __issue = issue;
            let __maturity = maturity;
            let __conv: crate::BondConvention = BondConvention::UsTreasury;
            let __rate: finstack_quant_core::types::Rate =
                finstack_quant_core::types::Rate::from_decimal(0.04125).expect("valid coupon");
            finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(
                |__dec_rate| {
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
                            grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue)
                                == __issue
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
                        .id("UST".into())
                        .notional(Money::from((100_000_000_i64, Currency::USD)))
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
                        .discount_curve_id("USD-TREASURY".into())
                        .settlement_convention(crate::bond::BondSettlementConvention {
                            settlement_days: __conv.settlement_days(),
                            settlement_calendar_id: match __conv {
                                crate::BondConvention::UsTreasury
                                | crate::BondConvention::UsAgency => Some("ficc_gsd".into()),
                                _ => __conv
                                    .calendar_id()
                                    .map(Into::into)
                                    .or_else(|| Some("weekends_only".into())),
                            },
                            ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                            ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                            ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                        })
                        .build()
                },
            )
        }
        .expect("valid Treasury");
        let schedule = bond
            .full_cashflow_schedule(&MarketContext::new(), bond.issue_date)
            .expect("schedule");
        let first = schedule.coupons().next().expect("first coupon");
        assert_eq!(
            first.get_accrual().as_ref().expect("accrual").get_end(),
            accrual_end
        );
        assert_eq!(first.get_date(), payment);
        assert_eq!(
            first.get_amount(),
            Money::from((2_062_500_i64, Currency::USD))
        );
    }
}

#[test]
fn test_bond_with_convention_uk_gilt() {
    let bond = {
        let __issue = date!(2025 - 01 - 01);
        let __maturity = date!(2035 - 01 - 01);
        let __conv: crate::BondConvention = BondConvention::UkGilt;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.025).expect("valid rate fixture");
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
                .id("GILT-10Y".into())
                .notional(Money::from((1000_i64, Currency::GBP)))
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
                .discount_curve_id("GBP-GILTS".into())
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
    .expect("Bond::with_convention should succeed for UK Gilt");

    assert_eq!(
        bond.cashflow_spec.frequency(),
        BondConvention::UkGilt.frequency()
    );
    assert_eq!(
        bond.cashflow_spec.day_count(),
        BondConvention::UkGilt.day_count()
    );
    assert_eq!(
        bond.settlement_days(),
        Some(BondConvention::UkGilt.settlement_days())
    );
    assert_eq!(
        bond.ex_coupon_days(),
        BondConvention::UkGilt.ex_coupon_days()
    );
}

#[test]
fn test_bond_with_convention_sets_end_of_month() {
    let bond = {
        let __issue = date!(2025 - 01 - 31);
        let __maturity = date!(2030 - 01 - 31);
        let __conv: crate::BondConvention = BondConvention::UsTreasury;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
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
                .id("EOM-UST".into())
                .notional(Money::from((1000_i64, Currency::USD)))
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
                .discount_curve_id("USD-TREASURY".into())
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
    .expect("Bond::with_convention should succeed for EOM bond");

    if let CashflowSpec::Fixed(spec) = &bond.cashflow_spec {
        assert!(
            spec.schedule.get_grid() == finstack_quant_core::dates::GridMode::EndOfMonth,
            "EOM bonds should enable EOM roll"
        );
    } else {
        panic!("Expected fixed cashflow spec");
    }
}

#[test]
fn test_bond_with_pricing_overrides() {
    let overrides = InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5);

    let bond = Bond::builder()
        .id("BOND_OVERRIDE".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(overrides)
        .metric_pricing_overrides(MetricPricingOverrides::default().with_ytm_bump_bp(1.0))
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct,
        Some(98.5)
    );
    assert_eq!(
        bond.metric_pricing_overrides.bump_config.ytm_bump_bp,
        Some(1.0)
    );
}

#[test]
fn bond_rejects_the_term_loan_call_rate_rule() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::CallRateModel;
    let mut bond = Bond::example().expect("example bond");
    bond.validate().expect("valid example");
    bond.instrument_pricing_overrides.model_config.call_rate = Some(CallRateModel {
        base_rate: 0.22,
        premium_scale_points: 0.5,
        discount_halving_points: 1.25,
        maturity_refinanced_share: 0.9,
    });
    let error = bond.validate().expect_err("loan-only rule").to_string();
    assert!(error.contains("call_rate"), "{error}");
}

#[test]
fn test_bond_with_settlement_convention() {
    use crate::bond::BondSettlementConvention;

    let bond = Bond::builder()
        .id("BOND_SETTLE".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .settlement_convention_opt(Some(BondSettlementConvention {
            settlement_days: 2,
            ex_coupon_days: 7,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        }))
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(bond.settlement_days(), Some(2));
    assert_eq!(bond.ex_coupon_days(), Some(7));
}

#[test]
fn test_bond_with_attributes() {
    let mut attrs = Attributes::new();
    attrs
        .meta
        .insert("sector".to_string(), "corporate".to_string());
    attrs.meta.insert("rating".to_string(), "AA".to_string());

    let bond = Bond::builder()
        .id("BOND_ATTRS".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(attrs)
        .build()
        .expect("should succeed");

    assert_eq!(
        bond.attributes.meta.get("sector"),
        Some(&"corporate".to_string())
    );
    assert_eq!(bond.attributes.meta.get("rating"), Some(&"AA".to_string()));
}

#[test]
fn test_bond_zero_coupon() {
    let bond = Bond::builder()
        .id("ZERO_COUPON".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    // Zero coupon bond
    if let CashflowSpec::Fixed(spec) = &bond.cashflow_spec {
        assert_eq!(spec.rate, Decimal::ZERO);
    } else {
        panic!("Expected Fixed cashflow spec");
    }
}

#[test]
fn test_bond_high_frequency() {
    let bond = Bond::builder()
        .id("MONTHLY".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2027 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::monthly(), DayCount::Act360)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::MONTHLY)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(bond.cashflow_spec.frequency(), Tenor::monthly());
}

#[test]
fn test_bond_with_calendar() {
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};

    let spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::ModifiedFollowing,

                calendar_id: Some("ficc_gsd".into()),

                stub: StubKind::None,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let bond = Bond::builder()
        .id("BOND_CAL".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(CashflowSpec::Fixed(spec))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    if let CashflowSpec::Fixed(s) = &bond.cashflow_spec {
        assert_eq!(
            s.schedule.get_calendar_id().map(|id| id.as_str()),
            Some("ficc_gsd")
        );
        assert_eq!(
            s.schedule.get_business_day_convention(),
            BusinessDayConvention::ModifiedFollowing
        );
    } else {
        panic!("Expected Fixed cashflow spec");
    }
}

#[test]
fn test_bond_stub_conventions() {
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};

    // Short front stub
    let spec_short = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::ShortFront,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let bond_short_front = Bond::builder()
        .id("STUB_SHORT_FRONT".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 15))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(CashflowSpec::Fixed(spec_short))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    if let CashflowSpec::Fixed(s) = &bond_short_front.cashflow_spec {
        assert_eq!(s.schedule.get_stub(), StubKind::ShortFront);
    }

    // Long back stub
    let spec_long = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: Decimal::try_from(0.05).expect("valid"),
        schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: Some("weekends_only".into()),

                stub: StubKind::LongBack,

                grid: finstack_quant_core::dates::GridMode::Natural,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
            },
        )
        .expect("valid schedule conventions"),
    };

    let bond_long_back = Bond::builder()
        .id("STUB_LONG_BACK".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 02 - 15))
        .cashflow_spec(CashflowSpec::Fixed(spec_long))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    if let CashflowSpec::Fixed(s) = &bond_long_back.cashflow_spec {
        assert_eq!(s.schedule.get_stub(), StubKind::LongBack);
    }
}

#[test]
fn test_bond_different_currencies() {
    let currencies = vec![
        (Currency::USD, "USD"),
        (Currency::EUR, "EUR"),
        (Currency::GBP, "GBP"),
        (Currency::JPY, "JPY"),
        (Currency::CHF, "CHF"),
    ];

    for (ccy, code) in currencies {
        let bond = Bond::builder()
            .id(format!("BOND_{}", code).into())
            .notional(Money::from((1000_i64, ccy)))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2030 - 01 - 01))
            .cashflow_spec(
                CashflowSpec::fixed(0.04, Tenor::annual(), DayCount::Act365F)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(CurveId::new(format!("{}-OIS", code)))
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .build()
            .expect("should succeed");

        assert_eq!(bond.notional.currency(), ccy);
    }
}

#[test]
fn test_bond_instrument_trait() {
    let bond = {
        let __issue = date!(2025 - 01 - 01);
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
            crate::bond::Bond::builder()
                .id("TRAIT_TEST".into())
                .notional(Money::from((1000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters");

    let inst: &dyn Instrument = &bond;
    assert_eq!(inst.id(), "TRAIT_TEST");
    assert_eq!(inst.key(), InstrumentType::Bond);
    assert!(inst.as_any().is::<Bond>());
}

#[test]
fn test_bond_clone_and_equality() {
    let bond1 = {
        let __issue = date!(2025 - 01 - 01);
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
            crate::bond::Bond::builder()
                .id("CLONE_TEST".into())
                .notional(Money::from((1000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters");

    let bond2 = bond1.clone();

    assert_eq!(bond1.id.as_str(), bond2.id.as_str());
    assert_eq!(bond1.notional.amount(), bond2.notional.amount());
    assert_eq!(bond1.maturity, bond2.maturity);
}

#[test]
fn test_bond_near_maturity() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2025 - 02 - 01); // 1 month

    let bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture");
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
            crate::bond::Bond::builder()
                .id("SHORT_TERM".into())
                .notional(Money::from((1000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters");

    assert!(bond.maturity > bond.issue_date);
    let days_to_maturity = (bond.maturity - bond.issue_date).whole_days();
    assert!(days_to_maturity < 365);
}

#[test]
fn test_bond_long_maturity() {
    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2055 - 01 - 01); // 30 years

    let bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.045).expect("valid rate fixture");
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
            crate::bond::Bond::builder()
                .id("LONG_TERM".into())
                .notional(Money::from((1000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters");

    let years_to_maturity = bond
        .cashflow_spec
        .day_count()
        .year_fraction(
            bond.issue_date,
            bond.maturity,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("year fraction");
    assert!(years_to_maturity >= 30.0);
}

#[test]
fn test_bond_premium_discount_par() {
    // Premium bond (price > 100)
    let premium = Bond::builder()
        .id("PREMIUM".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(105.0),
        )
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(
        premium
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct,
        Some(105.0)
    );

    // Discount bond (price < 100)
    let discount = Bond::builder()
        .id("DISCOUNT".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.03, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0),
        )
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(
        discount
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct,
        Some(95.0)
    );

    // Par bond (price = 100)
    let par = Bond::builder()
        .id("PAR".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0),
        )
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(
        par.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct,
        Some(100.0)
    );
}

#[test]
fn test_bond_builder_requires_issue_date() {
    let maturity = date!(2030 - 06 - 15);
    let error = Bond::builder()
        .id("NO_ISSUE".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect_err("issue_date is a required contractual input");
    assert!(
        error
            .to_string()
            .contains("missing required field 'issue_date'")
    );
}

#[test]
fn test_bond_builder_explicit_issue_date_takes_precedence() {
    let bond = Bond::builder()
        .id("EXPLICIT_ISSUE".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(date!(2024 - 03 - 01))
        .maturity(date!(2030 - 06 - 15))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("should succeed");

    assert_eq!(bond.issue_date, date!(2024 - 03 - 01));
}

// -- Price-from-quote override regression tests ------------------------------
//
// Verify that every price-driving field on `MarketQuoteOverrides` drives
// `Bond::base_value` through the precedence chain defined on the struct.
fn build_test_bond(overrides: InstrumentPricingOverrides) -> Bond {
    Bond::builder()
        .id("BOND_QUOTE".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .instrument_pricing_overrides(overrides)
        .settlement_convention(BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        })
        .attributes(Attributes::new())
        .build()
        .expect("bond should build")
}

fn flat_discount_market(rate: f64) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let tenors = [0.0_f64, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0];
    let knots: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, t)
                    .expect("continuous zero rate"),
            )
        })
        .collect();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 01))
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat curve");
    finstack_quant_core::market_data::context::MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

#[test]
fn bond_value_honors_quoted_clean_price_pct_override() {
    let overrides = InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5);
    let bond = build_test_bond(overrides);
    let market = flat_discount_market(0.03);
    let pv = bond.value(&market, date!(2025 - 01 - 01)).expect("value");
    // Clean price 98.5% of 1M notional, zero accrued at issue date.
    assert!((pv.amount() - 985_000.0).abs() < 1e-4);
}

#[test]
fn bond_value_honors_quoted_dirty_price_override() {
    let overrides =
        InstrumentPricingOverrides::default().with_quoted_dirty_price_currency(987_654.32);
    let bond = build_test_bond(overrides);
    let market = flat_discount_market(0.03);
    let pv = bond.value(&market, date!(2025 - 01 - 01)).expect("value");
    assert!((pv.amount() - 987_654.32).abs() < 1e-4);
}

#[test]
fn quoted_dirty_value_is_carried_back_to_as_of() {
    let dirty_at_quote = 987_654.32;
    let overrides =
        InstrumentPricingOverrides::default().with_quoted_dirty_price_currency(dirty_at_quote);
    let mut bond = build_test_bond(overrides);
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    let as_of = date!(2025 - 01 - 01);
    let market = flat_discount_market(0.03);
    let quote_date = settlement::settlement_date(&bond, as_of).expect("settlement date");
    let curve = market.get_discount("USD-OIS").expect("discount curve");
    let settlement_df = curve
        .as_ref()
        .df_between_dates(as_of, quote_date)
        .expect("settlement df");

    let pv = bond.value(&market, as_of).expect("value");
    assert_eq!(quote_date, date!(2025 - 01 - 03));
    assert!((settlement_df - 0.9998356299485935).abs() < 1e-14);
    assert!((pv.amount() - 987491.9792086497).abs() < 1e-8);
}

#[test]
fn bond_value_honors_quoted_ytm_override() {
    // A bond quoted at YTM = its coupon rate on a coupon date trades at par
    // (clean == 100, dirty == notional).
    let overrides = InstrumentPricingOverrides::default().with_quoted_ytm(0.05);
    let bond = build_test_bond(overrides);
    let market = flat_discount_market(0.03);
    let pv = bond.value(&market, date!(2025 - 01 - 01)).expect("value");
    // `price_from_ytm` uses Street convention with the bond's day-count,
    // which differs from exact discrete compounding by a few basis points
    // for semi-annual Act/365F bonds; allow up to 5 bp of notional.
    assert!(
        (pv.amount() - 1_000_000.0).abs() < 500.0,
        "expected ~par, got {}",
        pv.amount()
    );
}

#[test]
fn bond_value_honors_quoted_z_spread_override() {
    // A zero Z-spread over the same flat discount curve reproduces the
    // discount-engine PV (within f64 noise).
    let market = flat_discount_market(0.04);
    let base_pv = build_test_bond(InstrumentPricingOverrides::default())
        .value(&market, date!(2025 - 01 - 01))
        .expect("base");
    let zspread_pv =
        build_test_bond(InstrumentPricingOverrides::default().with_quoted_z_spread(0.0))
            .value(&market, date!(2025 - 01 - 01))
            .expect("zspread");
    assert!((base_pv.amount() - zspread_pv.amount()).abs() < 1.0);
}

#[test]
fn bond_value_applies_scenario_spread_shock_as_flat_z_spread() {
    let market = flat_discount_market(0.04);
    let as_of = date!(2025 - 01 - 01);

    let base_pv = build_test_bond(InstrumentPricingOverrides::default())
        .value(&market, as_of)
        .expect("base")
        .amount();
    let mut shocked_bond = build_test_bond(InstrumentPricingOverrides::default());
    shocked_bond.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_spread_shock_bp(100.0);
    let shocked_pv = shocked_bond
        .value(&market, as_of)
        .expect("shocked")
        .amount();
    // The shock must reprice identically to a quoted Z-spread of 100bp.
    let z_quoted_pv =
        build_test_bond(InstrumentPricingOverrides::default().with_quoted_z_spread(0.01))
            .value(&market, as_of)
            .expect("z quoted")
            .amount();

    assert!(
        shocked_pv < base_pv,
        "+100bp widening must lower PV: base {base_pv}, shocked {shocked_pv}"
    );
    assert!(
        (shocked_pv - z_quoted_pv).abs() < 1e-6,
        "spread shock must match quoted Z-spread repricing: {shocked_pv} vs {z_quoted_pv}"
    );
    let mut combined =
        build_test_bond(InstrumentPricingOverrides::default().with_quoted_z_spread(0.0050));
    combined.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_spread_shock_bp(50.0);
    let combined_pv = combined.value(&market, as_of).expect("combined").amount();
    assert!(
        (combined_pv - z_quoted_pv).abs() < 1e-6,
        "50bp quoted + 50bp shock must equal 100bp quoted, got {combined_pv} vs {z_quoted_pv}"
    );
}

#[test]
fn bond_scenario_spread_shock_rejects_price_pinning_quote() {
    let market = flat_discount_market(0.04);
    let mut bond =
        build_test_bond(InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5));
    bond.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_spread_shock_bp(50.0);
    let err = bond
        .value(&market, date!(2025 - 01 - 01))
        .expect_err("spread shock with a price-pinning quote must error, not silently no-op");
    assert!(err.to_string().contains("price-pinning"), "got: {err}");
    assert!(!bond.scenario_spread_shock_supported());
}

#[test]
fn bond_scenario_spread_shock_supported_reflects_configuration() {
    assert!(
        build_test_bond(InstrumentPricingOverrides::default()).scenario_spread_shock_supported()
    );
    assert!(
        build_test_bond(InstrumentPricingOverrides::default().with_quoted_z_spread(0.01))
            .scenario_spread_shock_supported(),
        "z-quoted bonds compose additively and remain supported"
    );
    assert!(
        !build_test_bond(InstrumentPricingOverrides::default().with_quoted_ytm(0.05))
            .scenario_spread_shock_supported(),
        "price-pinning quotes are unsupported"
    );
}

#[test]
fn market_quote_overrides_reject_mutually_exclusive_price_drivers() {
    let overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(98.5)
        .with_quoted_ytm(0.05);
    assert!(
        overrides.validate().is_err(),
        "validate must reject more than one price driver"
    );
}

#[test]
fn market_quote_overrides_accept_single_price_driver() {
    for overrides in [
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5),
        InstrumentPricingOverrides::default().with_quoted_dirty_price_currency(987_654.32),
        InstrumentPricingOverrides::default().with_quoted_ytm(0.05),
        InstrumentPricingOverrides::default().with_quoted_ytw(0.05),
        InstrumentPricingOverrides::default().with_quoted_z_spread(0.0125),
        InstrumentPricingOverrides::default().with_quoted_oas(0.0100),
        InstrumentPricingOverrides::default().with_quoted_discount_margin(0.008),
        InstrumentPricingOverrides::default().with_quoted_i_spread(0.004),
        InstrumentPricingOverrides::default().with_quoted_asw_market(0.005),
        InstrumentPricingOverrides::default().with_quoted_japanese_simple_yield(0.02),
    ] {
        assert!(overrides.validate().is_ok());
    }
}

#[test]
fn bond_value_applies_scenario_price_shock_exactly_once() {
    let market = flat_discount_market(0.04);
    let as_of = date!(2025 - 01 - 01);

    let baseline = build_test_bond(InstrumentPricingOverrides::default())
        .value(&market, as_of)
        .expect("baseline");
    let mut shocked_bond = build_test_bond(InstrumentPricingOverrides::default());
    shocked_bond.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
    let shocked = shocked_bond.value(&market, as_of).expect("shocked");

    // ACT/365F semiannual coupons discounted at 4% continuous, with
    // weekend payment rolls. The second quote includes a single 10% shock.
    assert!(
        (baseline.amount() - 1043067.2435264932).abs() < 1e-6,
        "{baseline:?}"
    );
    assert!(
        (shocked.amount() - 938760.5191738438).abs() < 1e-6,
        "{shocked:?}"
    );
}

#[test]
fn bond_value_matches_price_with_metrics_value() {
    // The contract between `Instrument::value` and `price_with_metrics` is that
    // the returned `value` field must match `value()` for identical overrides.
    let as_of = date!(2025 - 01 - 01);
    let market = flat_discount_market(0.04);

    for (overrides, scenario) in [
        (
            InstrumentPricingOverrides::default(),
            ScenarioPricingOverrides::default(),
        ),
        (
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.5),
            ScenarioPricingOverrides::default(),
        ),
        (
            InstrumentPricingOverrides::default(),
            ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10),
        ),
    ] {
        let mut bond = build_test_bond(overrides.clone());
        bond.scenario_pricing_overrides = scenario;
        let direct = bond.value(&market, as_of).expect("value").amount();
        let via_metrics = bond
            .price_with_metrics(
                &market,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("price_with_metrics")
            .value
            .amount();
        assert!(
            (direct - via_metrics).abs() < 1e-6,
            "value() {} should equal price_with_metrics().value {} for overrides {:?}",
            direct,
            via_metrics,
            overrides
        );
    }
}

#[test]
fn cds_quote_bp_rejects_legacy_quoted_spread_bp_json() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides;
    let json = r#"{"quoted_spread_bp": 150.0}"#;
    serde_json::from_str::<MarketQuoteOverrides>(json)
        .expect_err("legacy quoted_spread_bp must be rejected");
}
