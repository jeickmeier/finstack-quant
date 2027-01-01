//! A bond's OAS is its whole spread over the risk-free curve, whatever model or
//! credit curve prices it.
//!
//! The bond pays 6% semiannually for three years and can be called at par, once,
//! on 16 December 2026. Every date is a business day and the curves are flat, so
//! an independent program prices it: the promised cash discounts at 4% plus the
//! OAS, which adds to the semiannual rate as the bond's own quotes do.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_core::results::{ValuationDetails, ValuationResult};
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

const AS_OF: Date = date!(2025 - 06 - 16);
const CALL: Date = date!(2026 - 12 - 16);

fn bond(callable: bool, model_config: ModelConfig) -> Bond {
    let mut bond = Bond::builder()
        .id("WHOLE-OAS".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(AS_OF)
        .maturity(date!(2028 - 06 - 16))
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Thirty360).expect("coupon"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(Some("HAZ".into()))
        .call_put_opt(callable.then(|| CallPutSchedule {
            calls: vec![CallPut {
                start: CALL,
                end: CALL,
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            ..Default::default()
        }))
        .attributes(Default::default())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond fixture");
    bond.instrument_pricing_overrides.model_config = model_config;
    bond
}

fn quoted_price(mut bond: Bond, clean_pct: f64) -> Bond {
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(clean_pct);
    bond
}

fn quoted_oas(mut bond: Bond, oas: f64) -> Bond {
    bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(oas);
    bond
}

fn market(hazard: f64, recovery: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.04, DayCount::Act365F))
        .and_then(|market| {
            market.insert(HazardCurve::flat(
                "HAZ",
                AS_OF,
                hazard,
                recovery,
                DayCount::Act365F,
            )?)
        })
        .expect("market")
}

fn price(
    bond: &Bond,
    model: ModelKey,
    market: &MarketContext,
    metrics: &[MetricId],
) -> ValuationResult {
    bond.price_with_metrics(
        market,
        AS_OF,
        metrics,
        PricingOptions::default().with_model(model),
    )
    .expect("price")
}

fn no_volatility() -> ModelConfig {
    ModelConfig {
        hw1f_sigma: Some(0.0),
        hw1f_mean_reversion: Some(0.0),
        hazard_sigma: Some(0.0),
        hazard_mean_reversion: Some(0.0),
        ..Default::default()
    }
}

/// Unset, the OAS takes the bond's semiannual compounding.
#[test]
fn a_price_has_one_oas_whatever_the_credit_curve() {
    let credit_curves = [(0.0001, 0.4), (0.05, 0.4), (0.08, 0.0)];
    let annual = Compounding::Periodic(std::num::NonZeroU32::MIN);
    for (compounding, quote, callable_oas, plain_oas) in [
        (None, 98.0, 0.027_012_126_531_371, 0.027_012_126_531_371),
        (None, 101.0, 0.012_525_399_503_836, 0.015_877_136_358_375),
        (
            Some(Compounding::Continuous),
            101.0,
            0.012_239_849_973_249,
            0.015_502_510_498_301,
        ),
        (
            Some(annual),
            101.0,
            0.012_817_650_766_367,
            0.016_260_896_653_337,
        ),
    ] {
        for (hazard, recovery) in credit_curves {
            let market = market(hazard, recovery);
            for (callable, model, expected) in [
                (true, ModelKey::RatesCredit, callable_oas),
                (false, ModelKey::RatesCredit, plain_oas),
                (false, ModelKey::HazardRate, plain_oas),
                (false, ModelKey::Discounting, plain_oas),
            ] {
                let mut config = if model == ModelKey::RatesCredit {
                    no_volatility()
                } else {
                    ModelConfig::default()
                };
                config.oas_quote_compounding = compounding;
                let bond = quoted_price(bond(callable, config), quote);
                let solved =
                    price(&bond, model, &market, &[MetricId::Oas]).get_measures()[&MetricId::Oas];
                assert!(
                    (solved - expected).abs() < 1e-9,
                    "{compounding:?}, {quote}, {hazard}, {model:?}, callable {callable}: {solved}"
                );
            }
        }
    }
}

/// The rate moves by 1% a year. The hazard rate moves by 2% and 40% of a loss is
/// recovered, so the spread moves by 1.2%. The values are those of an independent
/// daily two-factor lattice that adds the OAS to each node's semiannual rate; on
/// a continuous OAS it gives 965,544.6, against 965,545.0 in closed form.
#[test]
fn a_moving_spread_prices_the_call_at_the_whole_oas() {
    let market = market(0.05, 0.4);
    for (correlation, expected) in [(0.0, 967_464.057), (-0.4, 968_996.253)] {
        let bond = quoted_oas(
            bond(
                true,
                ModelConfig {
                    hw1f_sigma: Some(0.01),
                    hw1f_mean_reversion: Some(0.0),
                    hazard_sigma: Some(0.02),
                    hazard_mean_reversion: Some(0.0),
                    rate_credit_correlation: Some(correlation),
                    mc_paths: Some(20_000),
                    mc_antithetic: Some(true),
                    mc_seed_scenario: Some("oas_whole_spread".to_string()),
                    ..Default::default()
                },
            ),
            0.03,
        );
        let result = price(&bond, ModelKey::RatesCredit, &market, &[]);
        let Some(ValuationDetails::MonteCarlo(details)) = &result.details else {
            panic!("a moving rate and spread are simulated");
        };
        let standard_error = details.standard_error.expect("standard error");
        let actual = result.value.amount();
        assert!(standard_error < 150.0, "{standard_error}");
        assert!(
            (actual - expected).abs() < 3.0 * standard_error,
            "{correlation}: {actual} +/- {standard_error}"
        );
    }
}

/// Curve risk reprices on the default model, where 40% of par is paid at default
/// and loses less to a rate rise than the promised cash. Closed form at an 8%
/// default rate. Discounting the promised cash at the whole spread instead would
/// give -264.656246585.
#[test]
fn rate_risk_of_a_quoted_bond_keeps_its_default_losses() {
    let market = market(0.08, 0.4);
    for (model, config) in [
        (ModelKey::HazardRate, ModelConfig::default()),
        (ModelKey::RatesCredit, no_volatility()),
    ] {
        let by_price = quoted_price(bond(false, config), 95.0);
        let first = price(&by_price, model, &market, &[MetricId::Oas]);
        let mut by_oas = by_price.clone();
        by_oas
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = None;
        let by_oas = quoted_oas(by_oas, first.get_measures()[&MetricId::Oas]);
        for quoted in [&by_price, &by_oas] {
            let dv01 = price(quoted, model, &market, &[MetricId::BucketedDv01]).get_measures()
                [&MetricId::BucketedDv01];
            assert!((dv01 - -252.435_928_310).abs() < 1e-4, "{model:?}: {dv01}");
        }
    }
}

/// The promised cash at the quoted OAS is the whole price, so no row carries a
/// default chance and nothing is recovered.
#[test]
fn cashflows_at_a_quoted_oas_are_the_promised_cash() {
    let market = market(0.05, 0.4);
    let bond = quoted_oas(bond(false, ModelConfig::default()), 0.027_012_126_531_371);
    let export = instrument_cashflows(&bond, &market, "2025-06-16", ModelKey::HazardRate.as_str())
        .expect("cashflows");
    assert!(
        (export.total_pv - 980_000.0).abs() < 1e-4,
        "{}",
        export.total_pv
    );
    assert!(export.reconciles_with_base_value);
    assert_eq!(export.recovery_rate, None);
    assert!(export.recovery.is_empty());
    assert!(
        export
            .flows
            .iter()
            .all(|row| row.survival_probability.is_none())
    );
}
