//! Model-aware term-loan credit-spread sensitivity regressions.

use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::ModelKey;
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

fn credit_loan_and_market() -> (TermLoan, MarketContext) {
    let as_of = date!(2024 - 01 - 01);
    let mut loan = TermLoan::example().expect("term loan");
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
    let discount = flat_discount(
        "USD-OIS",
        as_of,
        0.04,
        finstack_quant_core::dates::DayCount::Act360,
    );
    let source = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        as_of,
        "USD-CREDIT",
        "USD-CREDIT-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration");
    (loan, source.insert(hazard).expect("insert market curve"))
}

#[test]
fn cs01_follows_the_selected_pricing_model() {
    let as_of = date!(2024 - 01 - 01);
    let (loan, market) = credit_loan_and_market();

    let tree = finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .price_with_metrics(
            &loan,
            ModelKey::Tree,
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("credit-tree metrics");
    let tree_cs01 = *tree.get_measures().get("cs01").expect("cs01");
    assert!(tree_cs01 < 0.0);
    assert!(tree.get_measures().contains_key("cs01::USD-CREDIT"));
    assert!(
        tree.get_measures()
            .keys()
            .any(|key| key.as_str().starts_with("bucketed_cs01::USD-CREDIT::"))
    );

    let discounting = finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .price_with_metrics(
            &loan,
            ModelKey::Discounting,
            &market,
            as_of,
            &[MetricId::Cs01],
            PricingOptions::default(),
        )
        .expect("discounting metrics");
    let zspread_cs01 = *discounting.get_measures().get("cs01").expect("cs01");
    assert!(zspread_cs01 < 0.0);
    assert!(
        (tree_cs01 - zspread_cs01).abs() > 1.0,
        "tree and discounting CS01 must be distinct model paths: tree={tree_cs01}, discounting={zspread_cs01}"
    );
}

#[test]
fn quoted_z_spread_cs01_matches_settlement_price_bumps() {
    let as_of = date!(2024 - 01 - 15);
    let mut loan = TermLoan::example().expect("term loan");
    let market = MarketContext::new()
        .insert(flat_discount(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act360,
        ))
        .expect("insert market curve");
    let spread = 0.05;
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(spread);
    let registry = STANDARD.pricers();
    let result = registry
        .price_with_metrics(
            &loan,
            ModelKey::Discounting,
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            PricingOptions::default(),
        )
        .expect("quoted spread metrics");

    // Offline ACT/360 schedule, 6% quarterly cash coupons, 2.5% remaining
    // principal amortization and modified-following payments. From 2024-01-17,
    // discount at 4% continuous plus 499/501 bp on a quarterly basis.
    // USD per bp, retaining the previous USD 1e-5 numerical tolerance.
    let expected = -3_022.453_475_169_153_5;
    let cs01 = result.get_measures()[&MetricId::Cs01];
    let bucketed = result.get_measures()[&MetricId::BucketedCs01];
    assert!((cs01 - expected).abs() < 1e-5, "{cs01} vs {expected}");
    assert!((bucketed - expected).abs() < 1e-5);
    assert!((bucketed - cs01).abs() < 1e-5);

    // Each flow is assigned by time from settlement. The last payment
    // exceeds five ACT/360 years and belongs in the seven-year bucket.
    for (tenor, amount) in [
        ("3m", -8.032_845_444),
        ("6m", -16.948_396_698),
        ("1y", -57.799_195_05),
        ("2y", -188.715_705_485),
        ("3y", -255.192_972_534),
        ("5y", -524.469_762_527),
        ("7y", -1_971.294_597_432),
        ("10y", 0.0),
        ("15y", 0.0),
        ("20y", 0.0),
        ("30y", 0.0),
    ] {
        let key = MetricId::composite(&MetricId::BucketedCs01, &[loan.id(), tenor]);
        let actual = result.get_measures()[&key];
        assert!(
            (actual - amount).abs() < 1e-5,
            "{key}: {actual} vs {amount}"
        );
    }
}

#[test]
fn quoted_clean_price_changes_term_loan_cs01() {
    let as_of = date!(2024 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act360,
        ))
        .expect("insert market curve");
    let registry = STANDARD.pricers();
    let mut sensitivities = Vec::with_capacity(3);
    for clean_price in [80.0, 99.0, 110.0] {
        let mut loan = TermLoan::example().expect("term loan");
        loan.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(clean_price);
        let result = registry
            .price_with_metrics(
                &loan,
                ModelKey::Discounting,
                &market,
                as_of,
                &[MetricId::Cs01],
                PricingOptions::default(),
            )
            .expect("clean quote CS01");
        sensitivities.push(result.get_measures().get("cs01").expect("CS01").abs());
    }
    assert!(sensitivities[0] < sensitivities[1]);
    assert!(sensitivities[1] < sensitivities[2]);
}

#[test]
fn impossible_clean_price_does_not_return_model_anchored_risk() {
    let as_of = date!(2024 - 01 - 15);
    let market = MarketContext::new()
        .insert(flat_discount(
            "USD-OIS",
            as_of,
            0.04,
            finstack_quant_core::dates::DayCount::Act360,
        ))
        .expect("insert market curve");
    let mut loan = TermLoan::example().expect("term loan");
    loan.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(-100.0);
    let registry = STANDARD.pricers();
    for metric in [MetricId::Dv01, MetricId::Cs01, MetricId::BucketedCs01] {
        registry
            .price_with_metrics(
                &loan,
                ModelKey::Discounting,
                &market,
                as_of,
                &[metric],
                PricingOptions::default(),
            )
            .expect_err("positive loan cashflows cannot reproduce a negative dirty quote");
    }
}
