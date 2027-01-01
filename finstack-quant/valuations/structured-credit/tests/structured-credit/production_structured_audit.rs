//! Independent input-contract regressions for the structured-credit audit.

use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, RepLine, StandardDealParams, StructuredCredit,
};
use time::macros::date;

fn market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (20.0, 0.548_811_636_094_026_4)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
}

#[test]
fn production_structured_constructor_rejects_date_overflow() {
    let base = StructuredCredit::example().expect("example");
    for deal_type in [DealType::Abs, DealType::Clo, DealType::Cmbs, DealType::Rmbs] {
        let deal = StructuredCredit::new_standard(
            deal_type,
            StandardDealParams {
                id: "BOUNDARY".into(),
                pool: AssetPool {
                    deal_type,
                    ..base.pool.clone()
                },
                tranches: base.tranches.clone(),
                closing_date: Date::MAX,
                maturity: Date::MAX,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        );
        assert!(deal.is_err());
    }
}

#[test]
fn production_structured_constructor_uses_closing_date() {
    let base = StructuredCredit::example().expect("example");
    let closing = date!(2026 - 09 - 09);
    for (id, deal_type, expected) in [
        ("ABS", DealType::Abs, date!(2026 - 10 - 09)),
        ("CLO", DealType::Clo, date!(2026 - 12 - 09)),
        ("CMBS", DealType::Cmbs, date!(2026 - 10 - 09)),
        ("RMBS", DealType::Rmbs, date!(2026 - 10 - 09)),
    ] {
        let deal = StructuredCredit::new_standard(
            deal_type,
            StandardDealParams {
                id: id.into(),
                pool: AssetPool {
                    deal_type,
                    ..base.pool.clone()
                },
                tranches: base.tranches.clone(),
                closing_date: closing,
                maturity: base.maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: Some("nyse".into()),
            },
        )
        .expect("valid structured-credit dates");
        assert_eq!(deal.first_payment_date, expected);
        deal.value(&market(closing), closing)
            .expect("price at closing");
    }
}

#[test]
fn production_structured_representative_line_matches_asset_cashflows() {
    let mut deal = StructuredCredit::example().expect("example");
    assert_eq!(deal.first_payment_date, date!(2024 - 04 - 01));
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    let as_of = deal.closing_date;
    let market = market(as_of);
    // USD 100m bullet with quarterly 6% ACT/360 coupons, discounted
    // at 3% continuous ACT/365F on NYSE dates through January 2034.
    let asset_pv = deal.value(&market, as_of).expect("asset deal");
    assert!((asset_pv.amount() - 126_445_031.903_344_06).abs() < 1e-6);
    let asset = deal.pool.assets.remove(0);
    deal.pool.rep_lines = Some(vec![RepLine::new(
        "REP",
        asset.balance,
        asset.rate,
        asset.maturity,
        DayCount::Act360,
        asset.asset_type.clone(),
    )]);
    assert_eq!(
        deal.pool.total_balance().expect("representative balance"),
        finstack_quant_core::money::Money::from((
            100_000_000_i64,
            finstack_quant_core::currency::Currency::USD
        ))
    );
    let actual = deal.value(&market, as_of).expect("representative deal");
    assert!((actual.amount() - 126_445_031.903_344_06).abs() < 1e-6);
    deal.pool.assets.push(asset);
    assert!(
        deal.value(&market, as_of).is_err(),
        "duplicate collateral representations must fail"
    );
}

#[test]
fn production_structured_line_preserves_rates_recovery_and_seasoning() {
    let mut deal = StructuredCredit::example().expect("example");
    let as_of = deal.closing_date;
    let asset = deal.pool.assets.remove(0);
    let mut line = RepLine::new(
        "REP",
        asset.balance,
        asset.rate,
        asset.maturity,
        asset.day_count,
        asset.asset_type,
    );
    line.seasoning_months = 12;
    // Annual survival equivalents of 1% SMM and 2% MDR.
    line.cpr = Some(0.113_615_128_283_870_71);
    line.cdr = Some(0.215_283_276_265_199_97);
    line.recovery_rate = Some(0.8);
    deal.pool.rep_lines = Some(vec![line]);
    let pool = deal.pool.normalized(as_of).expect("normalized line");
    let asset = &pool.assets[0];
    assert!((asset.smm_override.expect("monthly prepayment") - 0.01).abs() < 1e-14);
    assert!((asset.mdr_override.expect("monthly default") - 0.02).abs() < 1e-14);
    assert_eq!(asset.recovery_rate, Some(0.8));
    assert_eq!(asset.origination_date, Some(date!(2023 - 01 - 01)));

    // Independent quarterly Decimal roll-forward, with the 80% recovery
    // proceeds available twelve months after each NYSE payment date.
    let market = market(as_of);
    let representative = deal
        .value(&market, as_of)
        .expect("representative collateral");
    assert!((representative.amount() - 96_063_350.244_285_17).abs() < 1e-6);
    let canonical = StructuredCredit { pool, ..deal }
        .value(&market, as_of)
        .expect("canonical asset");
    assert!((canonical.amount() - 96_063_350.244_285_17).abs() < 1e-6);
}

#[test]
fn production_structured_zero_vol_stochastic_matches_deterministic_with_constant_rates() {
    use finstack_quant_valuations_core::results::structured_credit::StructuredCreditPricingMode;
    let mut deal = StructuredCredit::example().expect("example");
    deal.stochastic_seed = Some(42);
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.1).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.7, 9).expect("valid model");
    let as_of = deal.closing_date;
    let market = market(as_of);
    let deterministic = deal.value(&market, as_of).expect("deterministic");
    let stochastic = deal
        .price_stochastic_with_mode(
            &market,
            as_of,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: false,
            },
            None,
        )
        .expect("zero-vol stochastic");
    assert_eq!(
        stochastic.pricing_mode,
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: 2,
            antithetic: false,
        }
    );
    assert_eq!(
        stochastic.num_paths, 2,
        "two independent unpaired estimators"
    );
    assert_eq!(
        stochastic.pv_std_error, 0.0,
        "identical zero-volatility paths have zero sampling uncertainty"
    );
    // Independent quarterly ACT/360 ledger at 10% CPR, 5% CDR and
    // 70% recovery with a nine-month lag, discounted at 3% ACT/365F.
    assert!((deterministic.amount() - 109_291_290.784_535_02).abs() < 1e-6);
    assert!((stochastic.npv.amount() - 109_291_290.784_535_02).abs() < 1e-6);
}

#[test]
fn production_waterfall_credit_enhancement_uses_current_collateral_and_cash() {
    use finstack_quant_core::{currency::Currency, money::Money};
    let mut deal = StructuredCredit::example().expect("example");
    deal.tranches.tranches[0].current_balance =
        Money::new(80_000_000.0, Currency::USD).expect("notes");
    deal.pool.reserve_account = Money::new(20_000_000.0, Currency::USD).expect("reserve");
    let as_of = deal.closing_date;
    let result = deal
        .price_with_metrics(
            &market(as_of),
            as_of,
            &[MetricId::AbsCreditEnhancement],
            Default::default(),
        )
        .expect("price with current balances and funded reserve");
    let actual = result.get_measures()[MetricId::AbsCreditEnhancement.as_str()];
    // 100 collateral + 20 reserve supports 80 senior notes: 40 / 120 enhancement.
    assert!((actual - 33.333_333_333_333_336).abs() < 1e-12, "{actual}");
}

/// Public pricing must discount the actual simulated distributions, including
/// lagged recoveries, rather than preserve a retired implementation's price.
#[test]
fn production_structured_credit_model_matches_dated_distributions() {
    let mut deal = StructuredCredit::example().expect("example");
    deal.stochastic_seed = Some(42);
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.23).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.12).expect("valid model");
    deal.credit_model.recovery_spec =
        finstack_quant_cashflows::builder::RecoveryModelSpec::constant(0.71, 9)
            .expect("valid recovery");

    assert!(deal.credit_model.stochastic_prepay_spec.is_none());
    assert!(deal.credit_model.stochastic_default_spec.is_none());
    let as_of = deal.closing_date;
    let value = deal.value(&market(as_of), as_of).expect("value");
    // Independent USD ledger for the 6% par-preserving CLO note. Surviving
    // prepayments and 71% recoveries after nine months pay senior interest
    // shortfalls before principal. Losses hit at the terminal sweep.
    // NYSE following payments, Act/360 coupons and a 3% continuous
    // Act/365F discount curve. Allow only cashflow summation noise.
    let expected = 99_737_997.857_577_55;
    assert!(
        (value.amount() - expected).abs() < 1e-6,
        "{} vs {expected}",
        value.amount()
    );
}
