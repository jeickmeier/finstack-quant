#[path = "../../../../tests/bond/hazard_fixtures.rs"]
mod hazard_fixtures;
use super::*;
use crate::bond::pricing::discount;
use crate::bond::pricing::tree::{TreePricer, bond_tree_settings};
use crate::bond::{BondSettlementConvention, CallPut, CallPutSchedule, CashflowSpec};
use crate::rates_credit::CreditFactor;
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{dates::Date, money::Money};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_core::results::ValuationDetails;
use hazard_fixtures::{build_flat_discount, build_flat_hazard, build_test_bond};
use time::Month;

fn build_pik_bond(issue: Date, maturity: Date) -> Bond {
    let mut spec = CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
        .expect("finite test coupon");
    if let CashflowSpec::Fixed(ref mut inner) = spec {
        inner.coupon_type = CouponType::Pik;
    }
    Bond::builder()
        .id("TEST_PIK_BOND_HAZARD".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(spec)
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .settlement_convention(crate::bond::BondSettlementConvention { settlement_days: 0, settlement_calendar_id: Some("weekends_only".into()), ..Default::default() })
        .build()
        .expect("PIK bond builder should succeed in hazard engine test")
}

#[test]
fn hazard_zero_matches_discounting_for_plain_bond() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let bond = build_test_bond(issue, maturity);
    let disc = build_flat_discount(issue);
    let hazard_zero = build_flat_hazard("USD-CREDIT", issue, 0.0, 0.4);

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard_zero)
        .expect("insert market curve");

    let pv_rf =
        discount::price_with_oas(&bond, &market, issue, 0.0).expect("RF price should succeed");
    let pv_haz = price(&bond, &market, issue).expect("Hazard price should succeed");

    let diff = (pv_rf - pv_haz.amount()).abs();
    assert!(
        diff < 1e-6,
        "Hazard price with zero intensity should match risk-free price; diff={}",
        diff
    );
}

/// Same-day cashflow handling must be consistent across the discount and
/// hazard engines. The unified convention **excludes** cashflows dated
/// exactly on `as_of` (settlement convention, strict `d > as_of`),
/// matching the tree and YTM engines. With a zero hazard intensity the
/// two engines must agree to floating-point precision even when a coupon
/// lands exactly on the valuation date.
#[test]
fn hazard_zero_matches_discounting_with_cashflow_on_as_of() {
    // Issue one year before `as_of` with an annual coupon, so a coupon
    // falls exactly on `as_of`.
    let issue = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let bond = Bond::builder()
        .id("TEST_BOND_HAZARD_ONDATE".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .settlement_convention(crate::bond::BondSettlementConvention { settlement_days: 0, settlement_calendar_id: Some("weekends_only".into()), ..Default::default() })
        .build()
        .expect("Bond builder should succeed");

    let disc = build_flat_discount(issue);
    let hazard_zero = build_flat_hazard("USD-CREDIT", issue, 0.0, 0.4);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard_zero)
        .expect("insert market curve");

    // The unified settlement convention excludes the on-`as_of` coupon
    // from buyer flows.
    let flows = bond
        .pricing_dated_cashflows(&market, as_of)
        .expect("cashflows");
    assert!(
        flows.iter().all(|(d, _)| *d > as_of),
        "settlement convention: cashflows dated on as_of must be excluded"
    );

    let pv_rf =
        discount::price_with_oas(&bond, &market, as_of, 0.0).expect("RF price should succeed");
    let pv_haz = price(&bond, &market, as_of).expect("Hazard price should succeed");

    let diff = (pv_rf - pv_haz.amount()).abs();
    assert!(
        diff < 1e-6,
        "zero-hazard price must match the discounting engine when a coupon \
         lands on as_of; pv_rf={}, pv_haz={}, diff={}",
        pv_rf,
        pv_haz.amount(),
        diff
    );
}

#[test]
fn hazard_pricing_requires_hazard_curve() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let mut bond = build_test_bond(issue, maturity);
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve");

    let err = price(&bond, &market, issue)
        .expect_err("hazard pricing should reject missing hazard curve");

    assert!(
        err.to_string().contains("USD-CREDIT"),
        "unexpected error: {err}"
    );
}

#[test]
fn straight_hazard_leaf_rejects_embedded_options() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    let mut callable = build_test_bond(issue, maturity);
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: Date::from_calendar_date(2027, Month::January, 1).expect("valid call date"),
            end: Date::from_calendar_date(2027, Month::January, 1).expect("valid call date"),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
        .expect("insert market curve");

    let err = price_raw(&callable, &market, issue)
        .expect_err("straight hazard leaf must reject embedded options");
    assert!(
        err.to_string().contains("straight-bond leaf"),
        "unexpected error: {err}"
    );
}

#[test]
fn stochastic_quoted_oas_surfaces_reproducibility_diagnostics() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    let mut bond = build_test_bond(issue, maturity);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: Date::from_calendar_date(2025, Month::July, 1).expect("valid call date"),
            end: Date::from_calendar_date(2025, Month::July, 1).expect("valid call date"),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(32);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("hazard_test".to_string());
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(4);
    bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.0025);
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
        .expect("insert market curve");

    let result = crate::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &bond,
            ModelKey::RatesCredit,
            &market,
            issue,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("stochastic quoted-OAS hazard price");

    assert!(result.value.amount().is_finite());
    let expected_direct = TreePricer::rates_credit(bond_tree_settings(&bond), CreditFactor::Spread)
        .price_at_oas(&bond, &market, issue, 25.0)
        .expect("direct as-of quoted-OAS value");
    assert!(
        (result.value.amount() - expected_direct).abs() < 1.0e-10,
        "quoted OAS must price on the as-of tree kernel rather than a settlement-date carry"
    );
    let expected_amount = bond
        .value_raw(&market, issue)
        .expect("canonical quoted-OAS value");
    assert!((result.value.amount() - expected_amount).abs() < 1.0e-10);
    assert_eq!(result.get_metric("mc_num_paths"), Some(32.0));
    assert_eq!(result.get_metric("mc_num_simulated_paths"), Some(64.0));
    let Some(ValuationDetails::MonteCarlo(details)) = result.details else {
        panic!("quoted OAS remains a stochastic model run with diagnostics");
    };
    assert_eq!(details.training_paths, 32);
    assert_eq!(details.training_simulated_paths, 64);
    assert_eq!(details.make_whole_training_paths, 0);
    assert_eq!(details.make_whole_training_simulated_paths, 0);
    assert_eq!(details.estimator_paths, 32);
    assert_eq!(details.simulated_paths, 64);
    assert!(details.standard_error.is_some_and(f64::is_finite));

    let mut clean_price = bond;
    clean_price
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas = None;
    clean_price
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    // VALUATIONS-BONDS-02 §5: RatesCredit rejects T+2 deterministic carry bridge.
    let err = crate::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &clean_price,
            ModelKey::RatesCredit,
            &market,
            issue,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("T+2 quoted clean-price must be rejected on RatesCredit");
    assert!(
        err.to_string()
            .contains("contingent settlement quote bridge")
    );

    // At T+0 (`quote_date == as_of`), no contingent bridge is needed.
    clean_price.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    let clean_result = crate::FIXED_INCOME
        .pricers()
        .price_with_metrics(
            &clean_price,
            ModelKey::RatesCredit,
            &market,
            issue,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("T+0 quoted clean-price rates-credit value");
    assert!(clean_result.details.is_none());
}

#[test]
fn higher_hazard_produces_lower_price() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let bond = build_test_bond(issue, maturity);
    let hazard_low = build_flat_hazard("USD-CREDIT", issue, 0.01, 0.4);
    let hazard_high = build_flat_hazard("USD-CREDIT", issue, 0.05, 0.4);

    let market_low = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(hazard_low)
        .expect("insert market curve");
    let market_high = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(hazard_high)
        .expect("insert market curve");

    let pv_low = price(&bond, &market_low, issue).expect("Low hazard price succeeds");
    let pv_high = price(&bond, &market_high, issue).expect("High hazard price succeeds");

    assert!(
        pv_high.amount() < pv_low.amount(),
        "Price with higher hazard should be lower (pv_high={}, pv_low={})",
        pv_high.amount(),
        pv_low.amount()
    );
}

#[test]
fn higher_recovery_increases_price() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let bond = build_test_bond(issue, maturity);
    let hazard_low_recovery = build_flat_hazard("USD-CREDIT", issue, 0.03, 0.0);
    let hazard_high_recovery = build_flat_hazard("USD-CREDIT", issue, 0.03, 1.0);

    let market_low_r = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(hazard_low_recovery)
        .expect("insert market curve");
    let market_high_r = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(hazard_high_recovery)
        .expect("insert market curve");

    let pv_low_r = price(&bond, &market_low_r, issue).expect("Low recovery hazard price succeeds");
    let pv_high_r =
        price(&bond, &market_high_r, issue).expect("High recovery hazard price succeeds");

    assert!(
        pv_high_r.amount() > pv_low_r.amount(),
        "Price with higher recovery should be higher (pv_high={}, pv_low={})",
        pv_high_r.amount(),
        pv_low_r.amount()
    );
}

#[test]
fn quote_engine_works_for_bond_with_hazard_curve() {
    use crate::BondQuoteInput;
    use crate::bond::pricing::quote_conversions::compute_quotes;
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let mut bond = build_test_bond(issue, maturity);
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4))
        .expect("insert market curve");

    // Use a simple clean price quote; the quote engine should handle bonds
    // with hazard curves present in the MarketContext without error.
    let quotes = compute_quotes(
        &bond,
        &market,
        issue,
        BondQuoteInput::CleanPricePct(99.5),
        finstack_quant_valuations_core::instruments::PricingOptions::default()
            .with_model(ModelKey::HazardRate),
    )
    .expect("Quote engine should work for bonds with hazard curves");

    assert!(
        (quotes.clean_price_pct - 99.5).abs() < 1e-9,
        "Clean price pct should reflect the input quote"
    );
    // Basic sanity: core yield/spread metrics should be populated.
    assert!(quotes.ytm.is_some(), "YTM should be computed");
    assert!(
        quotes.z_spread.is_some(),
        "Z-spread should be computed for quoted bond"
    );
}

#[test]
fn hazard_zero_matches_discounting_for_pik_bond() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let bond = build_pik_bond(issue, maturity);
    let disc = build_flat_discount(issue);
    let hazard_zero = build_flat_hazard("USD-CREDIT", issue, 0.0, 0.4);

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard_zero)
        .expect("insert market curve");

    let pv_rf =
        discount::price_with_oas(&bond, &market, issue, 0.0).expect("RF price should succeed");
    let pv_haz = price(&bond, &market, issue).expect("Hazard price should succeed");

    let diff = (pv_rf - pv_haz.amount()).abs();
    assert!(
        diff < 1e-6,
        "PIK hazard price with zero intensity should match risk-free price; \
         pv_rf={}, pv_haz={}, diff={}",
        pv_rf,
        pv_haz.amount(),
        diff
    );
}

#[test]
fn pik_recovery_uses_accreted_notional() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let cash_bond = build_test_bond(issue, maturity);
    let pik_bond = build_pik_bond(issue, maturity);

    let lambda = 0.05;
    let recovery = 0.4;
    let market = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, lambda, recovery))
        .expect("insert market curve");

    let pv_cash = price(&cash_bond, &market, issue).expect("Cash bond price succeeds");
    let pv_pik = price(&pik_bond, &market, issue).expect("PIK bond price succeeds");

    // With zero recovery, isolate the alive-leg difference.
    let market_no_rec = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, lambda, 0.0))
        .expect("insert market curve");

    let pv_cash_norec =
        price(&cash_bond, &market_no_rec, issue).expect("Cash bond no-recovery price");
    let pv_pik_norec = price(&pik_bond, &market_no_rec, issue).expect("PIK bond no-recovery price");

    assert!(pv_cash.amount() > pv_cash_norec.amount());
    assert!(pv_pik.amount() > pv_pik_norec.amount());
    // Compare the daily recovery legs themselves. Once the first coupon
    // capitalizes, the PIK balance has a strictly larger recovery base.
    let recoveries = |bond: &Bond| {
        let mut rows = std::collections::BTreeMap::new();
        price_with_components(bond, &market, issue, 0.0, |date, _, _, value| {
            rows.insert(date, value);
            Ok(())
        })
        .unwrap();
        rows
    };
    let cash = recoveries(&cash_bond);
    let pik = recoveries(&pik_bond);
    let first_coupon = time::macros::date!(2025 - 07 - 01);
    assert_eq!(cash[&first_coupon], pik[&first_coupon]);
    assert!(pik[&maturity] > cash[&maturity]);
}

#[test]
fn pik_higher_hazard_produces_lower_price() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid test date");

    let bond = build_pik_bond(issue, maturity);

    let market_low = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.01, 0.4))
        .expect("insert market curve");
    let market_high = MarketContext::new()
        .insert(build_flat_discount(issue))
        .expect("insert market curve")
        .insert(build_flat_hazard("USD-CREDIT", issue, 0.05, 0.4))
        .expect("insert market curve");

    let pv_low = price(&bond, &market_low, issue).expect("Low hazard price succeeds");
    let pv_high = price(&bond, &market_high, issue).expect("High hazard price succeeds");

    assert!(
        pv_high.amount() < pv_low.amount(),
        "PIK price with higher hazard should be lower (pv_high={}, pv_low={})",
        pv_high.amount(),
        pv_low.amount()
    );
}

#[test]
fn local_intensity_preserves_small_default_mass_and_zero_terminal_survival() {
    let issue = time::macros::date!(2025 - 04 - 02);
    let maturity = time::macros::date!(2026 - 04 - 02);
    let bond = build_test_bond(issue, maturity);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    // FRACTIONAL recovery of USD 400k, first ACT/365F day and one-year PV.
    // Exact integrated exponential default mass for hazards 2^-54 and 1000.
    for (hazard, first_recovery, expected_pv) in [
        (5.551115123125783e-17, 6.083413833562502e-14, 1_050_000.0),
        (1000.0, 374_164.784_070_902_04, 400_000.0),
    ] {
        let market = MarketContext::new()
            .insert(discount.clone())
            .unwrap()
            .insert(build_flat_hazard("USD-CREDIT", issue, hazard, 0.4))
            .unwrap();
        let mut recoveries = Vec::new();
        let pv = price_with_components(&bond, &market, issue, 0.0, |_, _, _, value| {
            recoveries.push(value);
            Ok(())
        })
        .unwrap();
        assert_eq!(recoveries.len(), 366);
        assert!((recoveries[1] - first_recovery).abs() <= 1e-12 * first_recovery);
        assert!((pv - expected_pv).abs() <= 1e-12 * expected_pv);
    }
}

#[test]
fn remote_origin_survival_underflow_still_prices_the_living_claim() {
    let issue = Date::from_calendar_date(2020, Month::January, 1).expect("valid date");
    let as_of = Date::from_calendar_date(2100, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2110, Month::January, 1).expect("valid date");

    let bond = build_test_bond(issue, maturity);
    // Need a discount curve that extends past `as_of` so PV anchoring
    // works at a far-future as_of.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (100.0, 0.01)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve builder should succeed");
    // lambda = 10/year, FlatForward extrapolation. S(80y) = exp(-800) = 0.
    let hazard = build_flat_hazard("USD-CREDIT", issue, 10.0, 0.4);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let value = price(&bond, &market, as_of).expect("locally conditioned price");
    assert!(value.amount() > 0.0);
}

#[test]
fn spread_pair_grid_retains_the_recovery_fraction_before_local_integration() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("valid date");
    let bond = build_test_bond(issue, maturity);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("discount curve");
    let zero_recovery_hazard = build_flat_hazard("USD-CREDIT", issue, 0.02, 0.0);
    let positive_recovery_hazard = build_flat_hazard("USD-CREDIT", issue, 0.02, 0.4);
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(zero_recovery_hazard.clone())
        .expect("insert hazard");
    let prepared = PreparedHazardBond::prepare(&bond, &market, issue).expect("prepare");
    let disc_grid = prepared
        .get_discount_grid(market.get_discount("USD-OIS").expect("disc"))
        .expect("disc grid");
    let zero_haz_grid = prepared
        .get_hazard_grid(Arc::new(zero_recovery_hazard))
        .expect("zero hazard grid");
    let zero_pair = prepared.build_spread_pair_grid(&disc_grid, &zero_haz_grid);
    assert_eq!(zero_pair.recovery_rate, 0.0);

    let pos_haz_grid = prepared
        .get_hazard_grid(Arc::new(positive_recovery_hazard))
        .expect("pos hazard grid");
    let pos_pair = prepared.build_spread_pair_grid(&disc_grid, &pos_haz_grid);
    assert_eq!(pos_pair.recovery_rate, 0.4);
}
