//! `recovery01` on hazard-priced bonds and loans.
//!
//! The par spreads are held, the recovery is bumped and the hazard curve is
//! re-bootstrapped, as the CDS metric does. Hazard rates rise with recovery
//! (`h ≈ S / (1 − R)`), which offsets most of the gain from recovering more.
//! A curve with no quotes to hold is an error; the fixed-income crate's own
//! tests cover that.
//!
//! The USD-per-recovery-point references protect the rebootstrap convention.
//! They were evaluated offline from separate vanilla PV runs at fixed
//! 250 bp quotes (2c9163ca83). They exercise risk independently of the
//! recovery01 calculator but do not independently validate the PV model.
//! Keep the original absolute tolerances for calibration roundoff.

use crate::instruments::test_support::credit::{
    CalibratedHazardSpec, calibrated_hazard_curve_from_spec, pricing_options,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

fn bond() -> Bond {
    bond_with_coupon(0.05)
}

fn bond_with_coupon(coupon: f64) -> Bond {
    let mut bond = {
    let __issue = AS_OF;
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(coupon).expect("rate");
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
            .id("RECOVERY-RECAL".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("money"))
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
    .expect("bond");
    bond.settlement_convention = Some(
        finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    bond
}

fn discount_only() -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(AS_OF)
                .knots([(0.0, 1.0), (5.0, 0.86), (10.0, 0.74)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
}

/// 250bp flat par spreads, wide enough for the recovery effect to show.
fn hazard_at(recovery_rate: f64) -> HazardCurve {
    calibrated_hazard_curve_from_spec(CalibratedHazardSpec {
        source_market: &discount_only(),
        base_date: AS_OF,
        curve_id: "USD-CREDIT",
        entity: "USD-CREDIT-ENTITY",
        discount_curve_id: "USD-OIS",
        pillars: &[
            (date!(2026 - 01 - 01), 250.0),
            (date!(2028 - 01 - 01), 250.0),
            (date!(2030 - 01 - 01), 250.0),
            (date!(2035 - 01 - 01), 250.0),
        ],
        recovery_rate,
        cds_valuation_convention: None,
        quote_doc_clause: finstack_quant_valuations::market::conventions::ids::CdsDocClause::IsdaNa,
        doc_clause: None,
    })
    .expect("calibration")
}

#[test]
fn recovery01_is_the_central_difference_across_recalibrated_curves() {
    let bond = bond();
    // 41% / 39% recovery endpoint PVs: 973266.0872912281 / 973250.7045270376.
    let expected = 7.691_382_095_275_912;

    let market = discount_only()
        .insert(hazard_at(0.40))
        .expect("insert market curve");
    let recalibrated = bond
        .price_with_metrics(&market, AS_OF, &[MetricId::Recovery01], pricing_options())
        .expect("recovery01")
        .get_measures()["recovery01"];
    assert!(
        (recalibrated - expected).abs() < 1e-8,
        "{recalibrated} vs {expected}"
    );

    assert!(recalibrated > 0.0, "{recalibrated}");
}

#[test]
fn a_recipe_with_no_recalibration_provider_is_an_error_not_a_frozen_bump() {
    let market = discount_only()
        .insert(hazard_at(0.40))
        .expect("insert market curve");
    let error = bond()
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::Recovery01],
            PricingOptions::default(),
        )
        .expect_err("no provider")
        .to_string();
    assert!(error.contains("re-bootstrap failed"), "{error}");
}

#[test]
fn a_premium_bond_loses_when_recovery_rises_at_fixed_spreads() {
    let market = discount_only()
        .insert(hazard_at(0.40))
        .expect("insert market curve");
    let recovery01 = bond_with_coupon(0.12)
        .price_with_metrics(&market, AS_OF, &[MetricId::Recovery01], pricing_options())
        .expect("recovery01")
        .get_measures()["recovery01"];
    assert!(recovery01 < 0.0, "{recovery01}");
}

fn recovery01(instrument: &dyn Instrument, market: &MarketContext) -> f64 {
    instrument
        .price_with_metrics(market, AS_OF, &[MetricId::Recovery01], pricing_options())
        .expect("recovery01")
        .get_measures()["recovery01"]
}

fn market_at(recovery: f64) -> MarketContext {
    discount_only()
        .insert(hazard_at(recovery))
        .expect("insert market curve")
}

#[test]
fn recovery_at_zero_takes_the_one_sided_difference() {
    let bond = bond();
    // 1% / 0% recovery endpoint PVs: 973083.7885801025 / 973081.2243905237.
    let got = recovery01(&bond, &market_at(0.0));
    assert!((got - 2.564_189_578_755_758_7).abs() < 1e-6, "{got}");
}

#[test]
fn a_quoted_bond_keeps_a_recovery01() {
    let mut bond = bond();
    bond.instrument_pricing_overrides =
        finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
            .with_quoted_clean_price_pct(95.0);
    let got = recovery01(&bond, &market_at(0.40));
    assert!(
        got.is_finite() && got.abs() > 1e-6,
        "the quote must not pin it to zero: {got}"
    );
}

#[test]
fn term_loan_recovery01_is_the_central_difference_across_recalibrated_curves() {
    let mut loan =
        finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::example()
            .expect("loan");
    loan.issue_date = AS_OF;
    loan.maturity = date!(2030 - 01 - 01);
    loan.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    loan.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    loan.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    loan.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.0);
    loan.instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    // 41% / 39% recovery endpoint PVs on daily valuation-origin grid (Rec 08).
    let expected = -429.551_616_027_019_9;
    let got = recovery01(&loan, &market_at(0.40));
    assert!((got - expected).abs() < 1e-6, "{got} vs {expected}");
    assert!(got.abs() > 1e-6, "{got}");
}

#[test]
fn revolver_moves_its_own_recovery_and_the_curve_together() {
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
    };
    let facility = RevolvingCredit::builder()
        .id("RECOVERY-RECAL-RCF".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("money"))
        .drawn(Money::new(4_000_000.0, Currency::USD).expect("money"))
        .issue_date(AS_OF)
        .maturity(date!(2030 - 01 - 01))
        .rate(finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
        .frequency(finstack_quant_core::dates::Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(Some("USD-CREDIT".into()))
        .recovery_rate(0.40)
        .leq(0.5)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("revolver");
    // Both recoveries move under exact piecewise exponential recovery (Rec 10/11).
    let expected = 592.232_496_149_605_1;
    let got = recovery01(&facility, &market_at(0.40));
    assert!((got - expected).abs() < 1e-6, "{got} vs {expected}");
    assert!(got.abs() > 1e-6, "{got}");
}
