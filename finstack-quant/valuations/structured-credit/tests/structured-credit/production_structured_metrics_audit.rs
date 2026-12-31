//! Independent accrued-interest, quote, yield and effective-assumption checks.
//!
//! Reference values were computed offline with 42-digit decimal arithmetic.
//! The USD 100m bullet pays 6% Act/360 on unadjusted quarters from Jan 1,
//! 2024 to Jan 1, 2034. Cash settles NYSE modified following. The 3% flat
//! continuous Act/365F curve determines the model quotes and its equivalent
//! quarterly Act/360 yield. Spreads compound quarterly, the CLO profile's
//! quote basis: the program adds them to each payment's quarterly zero rate. Spread
//! durations use a one-basis-point widening from the spread implied by each
//! dirty quote.

use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::{context::MarketContext, term_structures::DiscountCurve};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_structured_credit::structured_credit::{
    StructuredCredit, tranche_metrics,
};
use time::macros::date;

const MODEL_YIELD: f64 = 0.029_698_750_364_178;

fn deal_and_market() -> (StructuredCredit, MarketContext) {
    let mut deal = StructuredCredit::example().expect("example");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", deal.closing_date, 0.03, DayCount::Act365F)
                .expect("discount curve"),
        )
        .expect("insert market curve");
    (deal, market)
}

#[test]
fn production_structured_metrics_seasoned_accrued_uses_opening_balance() {
    let (deal, market) = deal_and_market();
    let as_of = date!(2024 - 02 - 15);
    let result = deal
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Accrued],
            PricingOptions::default(),
        )
        .expect("metrics");
    assert!((result.get_measures()["accrued"] - 750_000.0).abs() < 1e-6);
}

#[test]
fn production_structured_metrics_unrequested_yield_matches_quarterly_act360() {
    let (deal, market) = deal_and_market();
    let result = tranche_metrics(
        &deal,
        deal.tranches.tranches[0].id.as_str(),
        &market,
        deal.closing_date,
        None,
        &[],
    )
    .expect("tranche result");
    let ytm = result.ytm.expect("a performing note carries a yield");
    let dirty = result.dirty_price_pct.expect("positive current face");
    assert!((dirty - 126.445_031_903_344).abs() < 1e-9, "{dirty}");
    assert!((ytm - MODEL_YIELD).abs() < 1e-7, "{ytm}");
}

#[test]
fn production_structured_metrics_rates_match_effective_model() {
    let (mut deal, market) = deal_and_market();
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.36).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.07).expect("valid model");
    let result = deal
        .price_with_metrics(
            &market,
            deal.closing_date,
            &[MetricId::CPR, MetricId::CDR],
            PricingOptions::default(),
        )
        .expect("metrics");
    assert!((result.get_measures()["cpr"] - 0.36).abs() < 1e-12);
    assert!((result.get_measures()["cdr"] - 0.07).abs() < 1e-12);
}

#[test]
fn production_structured_metrics_spread_duration_uses_quoted_value() {
    let (deal, market) = deal_and_market();
    let metrics = tranche_metrics(
        &deal,
        deal.tranches.tranches[0].id.as_str(),
        &market,
        deal.closing_date,
        Some(75.0),
        &[],
    )
    .expect("quoted metrics");
    assert!(
        (metrics.cs01 + 52_068.599_889_190).abs() < 1e-6,
        "{}",
        metrics.cs01
    );
    assert!(
        (metrics.spread_duration - 6.942_479_985_225).abs() < 1e-10,
        "{}",
        metrics.spread_duration
    );
}

#[test]
fn production_structured_metrics_clean_quote_adds_accrued_once() {
    let (mut deal, market) = deal_and_market();
    let as_of = date!(2024 - 02 - 15);
    deal.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(99.25);
    // At 45 days of accrual the clean quote of 99.25 settles at par.
    let result = deal
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            PricingOptions::default(),
        )
        .expect("canonical clean quote accepted");
    assert!(
        (result.get_measures()["z_spread"] - 0.031_704_942_744_898).abs() < 1e-9,
        "registry={}",
        result.get_measures()["z_spread"]
    );
}

/// The bullet's Z-spread and OAS at a clean price of 95 on a sloped curve, with
/// no rate or credit simulation. Both follow the deal's quote compounding, and
/// the OAS override moves the OAS alone. An independent program pays the 40
/// coupons on the same dates, adds the spread to the zero rate of each payment
/// on its own compounding and bisects.
#[test]
fn production_structured_metrics_spreads_use_the_deal_quote_compounding() {
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations_structured_credit::structured_credit::{OasConfig, tranche_oas};

    let (mut deal, _) = deal_and_market();
    let as_of = deal.closing_date;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.96), (12.0, 0.56)])
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("sloped curve"),
        )
        .expect("insert market curve");
    let config = OasConfig {
        stochastic_rates: false,
        stochastic_credit: false,
        ..Default::default()
    };
    let tranche_id = deal.tranches.tranches[0].id.as_str().to_owned();
    assert_eq!(deal.quote_compounding, Compounding::QUARTERLY);
    const SEMI_ANNUAL: f64 = 0.022_366_842_831_689;
    const CONTINUOUS: f64 = 0.021_746_564_447_564;
    const QUARTERLY: f64 = 0.022_054_511_174_146;
    for (quote, oas_override, z_spread, oas) in [
        (Compounding::SEMI_ANNUAL, None, SEMI_ANNUAL, SEMI_ANNUAL),
        (Compounding::QUARTERLY, None, QUARTERLY, QUARTERLY),
        (Compounding::Continuous, None, CONTINUOUS, CONTINUOUS),
        (
            Compounding::SEMI_ANNUAL,
            Some(Compounding::Continuous),
            SEMI_ANNUAL,
            CONTINUOUS,
        ),
    ] {
        deal.quote_compounding = quote;
        deal.instrument_pricing_overrides
            .model_config
            .oas_quote_compounding = oas_override;
        let summary = tranche_metrics(&deal, &tranche_id, &market, as_of, Some(95.0), &[])
            .expect("tranche metrics");
        assert!(
            (summary.z_spread_bp / 1e4 - z_spread).abs() <= 1e-9,
            "{quote:?}: {}",
            summary.z_spread_bp
        );
        let result =
            tranche_oas(&deal, &tranche_id, &market, as_of, 95.0, &config).expect("tranche OAS");
        assert!(
            (result.oas - oas).abs() <= 1e-7,
            "{quote:?} {oas_override:?}: {}",
            result.oas
        );
        assert!((result.model_price - 95.0).abs() < 1e-4);
    }
}

#[test]
fn production_structured_metrics_settlement_crosses_coupon_once() {
    use finstack_quant_valuations_structured_credit::structured_credit::{OasConfig, tranche_oas};
    let (mut deal, market) = deal_and_market();
    let as_of = date!(2024 - 02 - 15);
    let settlement = date!(2024 - 05 - 15);
    deal.quote_settlement_date = Some(settlement);
    let tranche_id = deal.tranches.tranches[0].id.as_str();
    // May 15 excludes the April coupon and includes 44 days of accrued interest.
    let dirty = 126_333_703.341_271_24;
    let accrued = 733_333.333_333_333_4;
    let clean = 125.600_370_007_938;
    let metrics =
        tranche_metrics(&deal, tranche_id, &market, as_of, Some(clean), &[]).expect("summary");
    assert!(metrics.z_spread_bp.abs() < 1e-6, "{}", metrics.z_spread_bp);
    assert!((metrics.target_price_pct.expect("positive current face") - clean).abs() < 1e-10);
    assert!((metrics.cs01 + 95_366.685_535_621).abs() < 1e-6);
    assert!((metrics.spread_duration - 7.548_792_049_419).abs() < 1e-10);
    let result =
        tranche_metrics(&deal, tranche_id, &market, as_of, None, &[]).expect("mandatory metrics");
    assert!((result.accrued - accrued).abs() < 1e-6);
    let ytm = result.ytm.expect("a performing note carries a yield");
    assert!((ytm - MODEL_YIELD).abs() < 1e-7, "{ytm}");
    let dirty_pct = result.dirty_price_pct.expect("positive current face");
    assert!(
        (dirty_pct - 126.333_703_341_271).abs() < 1e-9,
        "{dirty_pct}"
    );
    assert!((result.clean_price_pct.expect("positive current face") - clean).abs() < 1e-9);
    let oas = tranche_oas(
        &deal,
        tranche_id,
        &market,
        as_of,
        clean,
        &OasConfig {
            stochastic_rates: false,
            stochastic_credit: false,
            ..Default::default()
        },
    )
    .expect("deterministic OAS");
    assert!(oas.oas.abs() < 1e-8, "{}", oas.oas);
    assert!((oas.model_price - clean).abs() < 1e-8);
    deal.instrument_pricing_overrides
        .market_quotes
        .quoted_dirty_price_currency = Some(dirty);
    let quoted = deal
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread, MetricId::Accrued],
            PricingOptions::default(),
        )
        .expect("dirty target");
    assert!(quoted.get_measures()["z_spread"].abs() < 1e-8);
    assert!((quoted.get_measures()["accrued"] - accrued).abs() < 1e-6);
}

#[test]
fn production_structured_metrics_opening_balance_and_unadjusted_boundary() {
    let (mut deal, market) = deal_and_market();
    deal.first_payment_date = date!(2024 - 06 - 30); // Sunday; payment adjusts to Friday June 28.
    deal.tranches.tranches[0].current_balance =
        finstack_quant_core::money::Money::new(80_000_000.0, deal.pool.get_currency())
            .expect("balance");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.9).expect("valid model");
    let as_of = date!(2024 - 05 - 15);
    let details = (deal)
        .tranche_cashflows(deal.tranches.tranches[0].id.as_str(), &market, as_of)
        .expect("flows");
    let first = &details.accrual_periods[0];
    assert_eq!(first.start, deal.closing_date);
    assert_eq!(first.end, date!(2024 - 06 - 30));
    assert_eq!(first.payment_date, date!(2024 - 06 - 28));
    assert!((first.opening_balance.amount() - 80_000_000.0).abs() < 1e-8);
    assert!((first.accrued(as_of).expect("accrued") - 1_800_000.0).abs() < 1e-6);
    assert_eq!(first.accrued(first.payment_date).expect("paid coupon"), 0.0);
    let next = &details.accrual_periods[1];
    assert_eq!(next.start, date!(2024 - 06 - 30));
}

#[test]
fn production_structured_metrics_credit_model_risks_move_pv() {
    let (mut deal, market) = deal_and_market();
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.18).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.03).expect("valid model");
    deal.credit_model.recovery_spec =
        finstack_quant_cashflows::builder::RecoveryModelSpec::constant(
            0.55,
            deal.credit_model.recovery_spec.get_lag_months(),
        )
        .expect("valid recovery");
    let result = deal
        .price_with_metrics(
            &market,
            deal.closing_date,
            &[
                MetricId::Prepayment01,
                MetricId::Default01,
                MetricId::Recovery01,
            ],
            PricingOptions::default(),
        )
        .expect("credit-model risks");
    for metric in ["prepayment01", "default01", "recovery01"] {
        assert!(
            result.get_measures()[metric].abs() > 1e-3,
            "{metric} must move PV"
        );
    }
}

#[test]
fn production_structured_metrics_discount_margin_settles_clean_price_at_quote_date() {
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::{
        market_data::{scalars::ScalarTimeSeries, term_structures::ForwardCurve},
        types::CurveId,
    };
    use finstack_quant_valuations_structured_credit::structured_credit::tranche_discount_margin;
    use rust_decimal_macros::dec;
    let (mut deal, market) = deal_and_market();
    let as_of = date!(2024 - 02 - 15);
    let settlement = date!(2024 - 05 - 15);
    deal.quote_settlement_date = Some(settlement);
    deal.tranches.tranches[0].coupon = RateSpec::Floating(FloatingRateSpec {
        index_id: "SOFR-3M".into(),
        forward_curve_id: Some(CurveId::new("SOFR-3M")),
        spread_bp: dec!(100),
        gearing: dec!(1),
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    });
    let market = market
        .insert(
            ForwardCurve::flat("SOFR-3M", deal.closing_date, 0.05, DayCount::Act365F)
                .expect("forward"),
        )
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:SOFR-3M",
                vec![(date!(2024 - 01 - 02), 0.05)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixing"),
        );
    let id = deal.tranches.tranches[0].id.as_str();
    // SOFR 3M resets on the quarter start, with two business days to spot.
    // The 5% continuous projection curve gives a May 15 dirty value of
    // USD 126,012,667.583632 and accrued interest of USD 728,734.409880.
    let clean_pct = 125.283_933_173_752;
    let dm = tranche_discount_margin(&deal, id, &market, as_of, clean_pct).expect("DM");
    assert!(dm.abs() < 1e-10, "{dm}");
    assert!(tranche_discount_margin(&deal, id, &market, as_of, 0.0).is_err());
}

#[test]
fn production_structured_metrics_deferred_coupon_is_not_current_accrual() {
    let (mut deal, market) = deal_and_market();
    deal.tranches.tranches[0].deferred_interest =
        finstack_quant_core::money::Money::new(1_000_000.0, deal.pool.get_currency())
            .expect("deferred");
    let result = tranche_metrics(
        &deal,
        deal.tranches.tranches[0].id.as_str(),
        &market,
        date!(2024 - 02 - 15),
        None,
        &[],
    )
    .expect("metrics");
    assert!((result.accrued - 750_000.0).abs() < 1e-6);
    let matured = tranche_metrics(
        &deal,
        deal.tranches.tranches[0].id.as_str(),
        &market,
        deal.maturity + time::Duration::days(10),
        None,
        &[],
    )
    .expect("a matured note values at zero");
    assert!(
        matured.ytm.is_none(),
        "matured notes have no meaningful yield and must not fabricate one"
    );
    // Past legal final the projection retires the whole face (the realized
    // collateral and any write-down) on the last contractual boundary, before
    // settlement, so the buyer's face is zero and there is no per-100 quote.
    assert_eq!(matured.pv, 0.0);
    assert_eq!(matured.factor, 0.0);
    assert_eq!(matured.dirty_price_pct, None);
}
