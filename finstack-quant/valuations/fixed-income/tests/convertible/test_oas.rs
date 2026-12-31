//! A convertible's OAS is one constant spread on its cash claims, over the
//! risk-free curve, whatever pricing model and credit curve it is used with.

use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec, ScheduleParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{ModelKey, PricingError};
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_valuations_fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use rust_decimal::Decimal;
use time::macros::date;

const AS_OF: Date = date!(2026 - 04 - 30);
const MODELS: [ModelKey; 2] = [ModelKey::Tree, ModelKey::TsiveriotisFernandes];

/// Three years, USD 1,000,000, convertible at any time into 10,000 shares.
fn bond(coupon: Decimal, tree_steps: usize) -> ConvertibleBond {
    let mut bond = ConvertibleBond {
        id: "CB-OAS".to_string().into(),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        issue_date: AS_OF,
        maturity: date!(2029 - 04 - 30),
        settlement_days: None,
        quote_compounding: Compounding::Continuous,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        recovery_rate: None,
        conversion: ConversionSpec {
            ratio: Some(10_000.0),
            price: None,
            policy: ConversionPolicy::Voluntary,
            anti_dilution: AntiDilutionPolicy::None,
            dividend_adjustment: DividendAdjustment::None,
            dilution_events: Vec::new(),
        },
        spot_id: "EQUITY".into(),
        vol_surface_id: "EQUITY-VOL".into(),
        div_yield_id: Some("EQUITY-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec: CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: coupon,
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        }),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(tree_steps);
    bond
}

fn with_credit(mut bond: ConvertibleBond, recovery: f64) -> ConvertibleBond {
    bond.credit_curve_id = Some("ISSUER".into());
    bond.recovery_rate = Some(recovery);
    bond
}

/// 4% rates, 30% volatility, a 3% dividend yield and a flat issuer hazard rate.
fn market(spot: f64, hazard: f64) -> MarketContext {
    let scalar = |value| MarketScalar::unitless(value).expect("scalar");
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.04, DayCount::Act365F))
        .and_then(|market| {
            market.insert(HazardCurve::flat(
                "ISSUER",
                AS_OF,
                hazard,
                0.4,
                DayCount::Act365F,
            )?)
        })
        .expect("curves")
        .insert_price("EQUITY", scalar(spot))
        .insert_price("EQUITY-VOL", scalar(0.3))
        .insert_price("EQUITY-DIVYIELD", scalar(0.03))
}

fn oas(
    bond: &ConvertibleBond,
    quote: f64,
    model: ModelKey,
    market: &MarketContext,
) -> Result<f64, PricingError> {
    let mut quoted = bond.clone();
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(quote);
    quoted
        .price_with_metrics(
            market,
            AS_OF,
            &[MetricId::Oas],
            PricingOptions::default().with_model(model),
        )
        .map(|result| result.get_measures()["oas"])
}

/// The quotes are those of an independent two-component lattice at 35,072 steps
/// with a 2% spread on the cash part, from the generator of the
/// `usd_convertible_tf` golden cases. At 1,096 steps the price is within 1e-4 of
/// it, which is worth less than 1.5 bp of spread.
#[test]
fn a_quote_has_one_oas_whatever_the_model_and_credit_curve() {
    let bond = bond(Decimal::ZERO, 1096);
    for (spot, quote) in [(100.0, 107.406_222_867_618), (40.0, 84.183_068_178_242)] {
        let without_credit =
            oas(&bond, quote, ModelKey::Tree, &market(spot, 0.02)).expect("OAS without a curve");
        assert!(
            (without_credit - 0.02).abs() < 1.5e-4,
            "{spot}: {without_credit}"
        );
        for (hazard, recovery) in [(0.001, 0.0), (0.08, 0.4)] {
            for model in MODELS {
                let risky = with_credit(bond.clone(), recovery);
                let solved = oas(&risky, quote, model, &market(spot, hazard)).expect("OAS");
                assert_eq!(solved, without_credit, "{spot}, {hazard}, {model:?}");
            }
        }
    }
}

/// With continuous compounding, same-day settlement and flat ACT/365F
/// hazard, the TF cash spread is the OAS: 5% hazard and 40% recovery give 3%.
#[test]
fn a_tsiveriotis_fernandes_price_has_its_credit_spread_as_oas() {
    let mut bond = with_credit(bond(Decimal::new(4, 2), 200), 0.4);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 04 - 30),
            end: date!(2029 - 04 - 30),
            price_pct_of_par: 102.0,
            make_whole: None,
        }],
        ..Default::default()
    });
    for spot in [40.0, 90.0] {
        let market = market(spot, 0.05);
        let model = ModelKey::TsiveriotisFernandes;
        let price = bond
            .price_with_metrics(
                &market,
                AS_OF,
                &[],
                PricingOptions::default().with_model(model),
            )
            .expect("price")
            .value
            .amount();
        let solved = oas(&bond, price / 10_000.0, model, &market).expect("OAS");
        assert!((solved - 0.03).abs() < 1e-8, "{spot}: {solved}");
    }
}

/// Shares worth a cent leave a zero-coupon bond. Quoted at 85 for settlement on
/// Monday 4 May, 1,092 days before maturity, its OAS is
/// `-ln(0.85) * 365 / 1092 - 4%`.
#[test]
fn the_spread_runs_from_settlement() {
    let mut bond = bond(Decimal::ZERO, 200);
    bond.settlement_days = Some(2);
    let solved = oas(&bond, 85.0, ModelKey::Tree, &market(0.01, 0.02)).expect("OAS");
    assert!((solved - 0.014_321_803_357_773).abs() < 1e-8, "{solved}");
}

/// The spread adds to the 4% rate on the bond's own compounding. The same bond
/// at 85 has a semiannual OAS of `2 * (0.85^(-365/2184) - exp(0.02))`.
#[test]
fn the_spread_has_the_compounding_of_the_bond() {
    let mut bond = bond(Decimal::ZERO, 200);
    bond.settlement_days = Some(2);
    bond.quote_compounding = Compounding::SEMI_ANNUAL;
    let market = market(0.01, 0.02);
    let solved = oas(&bond, 85.0, ModelKey::Tree, &market).expect("OAS");
    assert!((solved - 0.014_663_562_481_376).abs() < 1e-8, "{solved}");

    bond.instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(Compounding::Continuous);
    let solved = oas(&bond, 85.0, ModelKey::Tree, &market).expect("OAS");
    assert!((solved - 0.014_321_803_357_773).abs() < 1e-8, "{solved}");
}

#[test]
fn a_quote_below_the_shares_has_no_oas() {
    let error = oas(
        &bond(Decimal::ZERO, 200),
        240.0,
        ModelKey::Tree,
        &market(250.0, 0.02),
    )
    .expect_err("the shares alone are worth 250")
    .to_string();
    assert!(error.contains("value of the shares"), "{error}");
}
