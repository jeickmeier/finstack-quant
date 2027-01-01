//! OAS of bonds whose call or put can be exercised on the valuation date.
//!
//! A right that lives only today leaves a plain bond once it is not used. A
//! two-year annual bond quoted at 100 then yields its coupon, so with a flat
//! continuous rate `r` its OAS is `ln(1 + coupon) - r`, whatever its hazard
//! curve says.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    ModelConfig, ShortRateTreeModel,
};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{ModelKey, PricingError};
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

/// Monday; the coupon dates fall on weekdays one and two 365-day years later.
const AS_OF: Date = date!(2025 - 06 - 02);
const MATURITY: Date = date!(2027 - 06 - 02);
/// ln(1.08) - 0.05.
const OAS_AT_PAR: f64 = 0.026_961_041_136_128_4;

fn right(end: Date) -> CallPut {
    CallPut {
        start: AS_OF,
        end,
        price_pct_of_par: 100.0,
        make_whole: None,
    }
}

fn bond(rights: CallPutSchedule, model_config: ModelConfig) -> Bond {
    let mut bond = Bond::builder()
        .id("LIVE-OPTION".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(AS_OF)
        .maturity(MATURITY)
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::annual(), DayCount::Thirty360).expect("coupon"),
        )
        .quote_compounding(Compounding::Continuous)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(None)
        .call_put_opt(Some(rights))
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .expect("bond fixture");
    bond.instrument_pricing_overrides.model_config = model_config;
    if bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps
        .is_none()
    {
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    }
    bond
}

fn market() -> MarketContext {
    let hazard = HazardCurve::builder("HAZ")
        .base_date(AS_OF)
        .recovery_rate(0.0)
        .knots([(5.0, 0.02)])
        .day_count(DayCount::Act365F)
        .build()
        .expect("hazard curve");
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.05, DayCount::Act365F))
        .expect("discount curve")
        .insert(hazard)
        .expect("hazard curve")
}

fn oas(bond: &Bond, quote: f64, model: ModelKey) -> Result<f64, PricingError> {
    let mut quoted = bond.clone();
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(quote);
    quoted
        .price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::Oas],
            PricingOptions::default().with_model(model),
        )
        .map(|result| result.get_measures()["oas"])
}

fn price_at(bond: &Bond, oas: f64, model: ModelKey) -> f64 {
    let mut pinned = bond.clone();
    pinned.instrument_pricing_overrides.market_quotes.quoted_oas = Some(oas);
    pinned
        .price_with_metrics(
            &market(),
            AS_OF,
            &[],
            PricingOptions::default().with_model(model),
        )
        .expect("price")
        .value
        .amount()
        / 10_000.0
}

fn hull_white(sigma: f64) -> ModelConfig {
    ModelConfig {
        tree_model: Some(ShortRateTreeModel::HullWhite),
        hw1f_sigma: Some(sigma),
        hw1f_mean_reversion: Some(0.03),
        ..Default::default()
    }
}

#[test]
fn a_quote_at_todays_strike_has_the_oas_of_the_bond_held() {
    let calls = CallPutSchedule {
        calls: vec![right(AS_OF)],
        ..Default::default()
    };
    let puts = CallPutSchedule {
        puts: vec![right(AS_OF)],
        ..Default::default()
    };
    let black_karasinski = ModelConfig {
        tree_model: Some(ShortRateTreeModel::BlackKarasinski),
        bk_sigma: Some(0.2),
        bk_mean_reversion: Some(0.03),
        ..Default::default()
    };
    for (name, rights) in [("call", calls), ("put", puts)] {
        for model_config in [hull_white(0.01), hull_white(0.0), black_karasinski.clone()] {
            let solved = oas(&bond(rights.clone(), model_config), 100.0, ModelKey::Tree)
                .expect("OAS at the strike");
            assert!((solved - OAS_AT_PAR).abs() < 1e-7, "{name}: {solved}");
        }
        // The hazard is 2% with no recovery. The simulated case has a small
        // hazard volatility, so its sampling error is far below the tolerance.
        for (hazard_sigma, tolerance) in [(0.0, 1e-9), (0.001, 2e-5)] {
            let mut risky = bond(
                rights.clone(),
                ModelConfig {
                    hw1f_sigma: Some(0.0),
                    hw1f_mean_reversion: Some(0.0),
                    hazard_sigma: Some(hazard_sigma),
                    hazard_mean_reversion: Some(0.0),
                    mc_paths: Some(500),
                    mc_antithetic: Some(true),
                    mc_seed_scenario: Some("oas_live_option".to_string()),
                    ..Default::default()
                },
            );
            risky.credit_curve_id = Some("HAZ".into());
            let solved = oas(&risky, 100.0, ModelKey::RatesCredit).expect("OAS at the strike");
            assert!(
                (solved - OAS_AT_PAR).abs() < tolerance,
                "{name}, hazard volatility {hazard_sigma}: {solved}"
            );
        }
    }
}

#[test]
fn a_quote_beyond_todays_strike_is_an_error_that_says_why() {
    let callable = CallPutSchedule {
        calls: vec![right(MATURITY)],
        ..Default::default()
    };
    let puttable = CallPutSchedule {
        puts: vec![right(MATURITY)],
        ..Default::default()
    };
    for (rights, quote) in [(callable, 100.25), (puttable, 99.75)] {
        let error = oas(&bond(rights, hull_white(0.01)), quote, ModelKey::Tree)
            .expect_err("the option would be exercised today")
            .to_string();
        assert!(error.contains("exercised today for 1000000.00"), "{error}");
    }
}

#[test]
fn oas_is_continuous_as_the_quote_reaches_a_standing_call_price() {
    let rights = CallPutSchedule {
        calls: vec![right(MATURITY)],
        ..Default::default()
    };
    let bond = bond(rights, hull_white(0.01));
    let [below, at] = [99.99, 100.0].map(|quote| oas(&bond, quote, ModelKey::Tree).expect("OAS"));
    assert!(at < below && below - at < 5e-4, "{below} then {at}");
    for (quote, solved) in [(99.99, below), (100.0, at)] {
        let repriced = price_at(&bond, solved, ModelKey::Tree);
        assert!((repriced - quote).abs() < 1e-6, "{quote}: {repriced}");
    }
}

#[test]
fn friction_reaches_quotes_above_the_call_price() {
    let rights = CallPutSchedule {
        calls: vec![right(MATURITY)],
        ..Default::default()
    };
    let bond = bond(
        rights,
        ModelConfig {
            call_friction_cents: Some(100.0),
            ..hull_white(0.01)
        },
    );
    let quote = 100.25;
    let solved = oas(&bond, quote, ModelKey::Tree).expect("OAS above the call price");
    let repriced = price_at(&bond, solved, ModelKey::Tree);
    assert!((repriced - quote).abs() < 1e-6, "{solved}: {repriced}");
}

/// At an OAS of zero the bond is worth about 105.6 if held, so the issuer calls
/// it today at 100 whatever small move follows.
#[test]
fn a_bond_called_today_at_its_quoted_oas_has_no_curve_risk() {
    let rights = CallPutSchedule {
        calls: vec![right(MATURITY)],
        ..Default::default()
    };
    let mut called = bond(
        rights,
        ModelConfig {
            hw1f_sigma: Some(0.0),
            hw1f_mean_reversion: Some(0.0),
            hazard_sigma: Some(0.0),
            hazard_mean_reversion: Some(0.0),
            ..Default::default()
        },
    );
    called.credit_curve_id = Some("HAZ".into());
    called.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.0);
    let result = called
        .price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::BucketedDv01],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("price");
    assert_eq!(result.value.amount(), 1_000_000.0);
    assert_eq!(result.get_measures()["bucketed_dv01"], 0.0);
}
