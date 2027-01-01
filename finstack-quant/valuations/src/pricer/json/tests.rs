use super::super::ModelKey;
use super::dispatch::*;
use crate::instruments::Instrument;
use crate::instruments::envelope::MAX_JSON_BYTES;
use crate::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use crate::metrics::MetricId;
use crate::results::ValuationResult;
use finstack_quant_core::Error;
use finstack_quant_core::contract::{DEFAULT_MAX_BYTES, LoadLimits};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::capture::{PathRequest, path_request};
use serde_json::{Map, Value, json};
use std::sync::Arc;

fn instrument_json_for_pricing(
    instrument_json: &str,
    metric_pricing_overrides: Option<&Map<String, Value>>,
) -> finstack_quant_core::Result<String> {
    validate_instrument_json(instrument_json, metric_pricing_overrides, None)
}
use crate::instruments::commodity::commodity_spot_option::CommoditySpotOption;
use crate::instruments::credit_derivatives::cds_option::CdsOption;
use crate::instruments::equity::equity_option::EquityOption;
use crate::instruments::equity::private_markets_fund::PrivateMarketsFund;
use crate::instruments::fixed_income::bond::Bond;
use crate::instruments::fixed_income::cmo::AgencyCmo;
use crate::instruments::fixed_income::convertible::ConvertibleBond;
use crate::instruments::fixed_income::revolving_credit::RevolvingCredit;
use crate::instruments::fixed_income::structured_credit::StructuredCredit;
use crate::instruments::fixed_income::term_loan::TermLoan;
use crate::instruments::fx::fx_option::FxOption;
use crate::instruments::rates::ir_future::InterestRateFuture;
use crate::instruments::rates::swaption::Swaption;
use crate::metrics::{MetricCalculator, MetricContext, MetricRegistry};
use crate::pricer::{InstrumentType, Pricer, PricerKey, PricerRegistry, PricingError, expect_inst};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use std::sync::atomic::{AtomicUsize, Ordering};

fn price_instrument_from_json(
    instrument_json: &str,
    market: &MarketContext,
    as_of: &str,
    model: &str,
    metrics: &[String],
    metric_pricing_overrides: Option<&Map<String, Value>>,
) -> finstack_quant_core::Result<ValuationResult> {
    let instrument =
        parse_boxed_instrument_from_json(instrument_json, metric_pricing_overrides, None)?;
    price_instrument(
        &instrument,
        market,
        as_of,
        model,
        metrics,
        crate::instruments::PricingOptions::default(),
    )
}

fn envelope_value(instrument: InstrumentJson) -> Value {
    serde_json::to_value(InstrumentEnvelope::new(instrument)).expect("serialize envelope")
}

fn envelope_json(instrument: InstrumentJson) -> String {
    serde_json::to_string(&InstrumentEnvelope::new(instrument)).expect("serialize envelope")
}

fn bond_instrument_json() -> String {
    let bond = {
        let __issue =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("date");
        let __maturity =
            finstack_quant_core::dates::Date::from_calendar_date(2034, time::Month::January, 1)
                .expect("date");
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
            crate::instruments::fixed_income::bond::Bond::builder()
                .id("TEST-BOND".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::instruments::fixed_income::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    crate::instruments::fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond");
    envelope_json(InstrumentJson::Bond(bond))
}

fn market_context() -> MarketContext {
    let base = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
        .expect("date");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([(0.5, 0.99), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

struct FixedJsonBondPricer {
    calls: Arc<AtomicUsize>,
}

impl Pricer for FixedJsonBondPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        _market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
        let invocation = self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            path_request(),
            (invocation == 0).then(|| PathRequest::sample(2, u64::MAX)),
            "only the base pricer may observe the request"
        );
        Ok(ValuationResult::stamped(
            bond.id(),
            as_of,
            Money::from((321_i64, bond.notional.currency())),
        ))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let res = self.price_dyn(instrument, market, as_of)?;
        Ok((res.value.amount(), res.value.currency()))
    }
}

struct RepriceJsonMetric;

impl MetricCalculator for RepriceJsonMetric {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        context.reprice_raw(context.curves.as_ref(), context.as_of)
    }
}

#[test]
fn default_model_resolves_to_instrument_native_model() {
    let bond = {
        let __issue =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("date");
        let __maturity =
            finstack_quant_core::dates::Date::from_calendar_date(2034, time::Month::January, 1)
                .expect("date");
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
            crate::instruments::fixed_income::bond::Bond::builder()
                .id("TEST-BOND".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::instruments::fixed_income::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    crate::instruments::fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond");
    assert_eq!(
        resolve_model_key(&bond, "default").expect("model"),
        ModelKey::Discounting
    );

    let fx_option = FxOption::example().expect("fx option");
    assert_eq!(
        resolve_model_key(&fx_option, "default").expect("model"),
        ModelKey::Black76
    );

    let equity_option = EquityOption::example().expect("equity option");
    assert_eq!(
        resolve_model_key(&equity_option, "default").expect("model"),
        ModelKey::BlackScholes
    );
    let swaption = Swaption::example().expect("example");
    let commodity_spot_option = CommoditySpotOption::example().expect("example");
    for instrument in [
        &swaption as &dyn Instrument,
        &commodity_spot_option as &dyn Instrument,
    ] {
        assert_eq!(
            resolve_model_key(instrument, "default").expect("model"),
            ModelKey::Black76
        );
    }

    let mut normal_swaption = Swaption::example().expect("example");
    normal_swaption.vol_model = crate::instruments::rates::VolatilityModel::Normal;
    assert_eq!(
        resolve_model_key(&normal_swaption, "default").expect("model"),
        ModelKey::Normal
    );

    let convertible = ConvertibleBond::example().expect("convertible");
    assert_eq!(
        resolve_model_key(&convertible, "default").expect("model"),
        ModelKey::Tree
    );
}

fn equity_option_json_with_negative_vol_override() -> String {
    let option = EquityOption::example().expect("option");
    let mut json = envelope_value(InstrumentJson::EquityOption(option));
    json["instrument"]["spec"]["instrument_pricing_overrides"]["market_quotes"]["implied_volatility"] =
        Value::from(-0.20);
    serde_json::to_string(&json).expect("serialize")
}

fn equity_option_json_with_invalid_strike() -> String {
    let mut option = EquityOption::example().expect("option");
    option.strike = -100.0;
    envelope_json(InstrumentJson::EquityOption(option))
}

fn fx_spot_spec_value() -> Value {
    serde_json::json!({
        "id": "EURUSD-SPOT",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "settlement_date": "2025-01-17",
        "contract_rate": 1.18,
        "quoted_spot": 1.20,
        "notional": {"amount": "1000000", "currency": "EUR"},
        "attributes": {},
    })
}

#[test]
fn instrument_envelope_from_spec_wraps_bare_fx_spec() {
    let envelope =
        instrument_envelope_from_spec("fx_spot", fx_spot_spec_value()).expect("canonical fx spot");
    assert_eq!(envelope.instrument.type_tag(), "fx_spot");
    let parsed = serde_json::to_value(&envelope).expect("json");
    assert_eq!(
        parsed["schema"],
        crate::instruments::envelope::InstrumentSchema::CURRENT.as_str()
    );
    assert_eq!(parsed["instrument"]["type"], "fx_spot");
    assert_eq!(parsed["instrument"]["spec"]["id"], "EURUSD-SPOT");
}

#[test]
fn instrument_envelope_from_spec_rejects_tagged_payload() {
    let err = instrument_envelope_from_spec(
        "fx_forward",
        serde_json::json!({"type": "fx_spot", "spec": fx_spot_spec_value()}),
    )
    .expect_err("tagged payload should be rejected");
    assert!(
        err.to_string()
            .contains("constructor requires a bare spec object")
    );
}

#[test]
fn validate_instrument_json_rejects_other_envelope_type() {
    let fx_spot = serde_json::to_string(
        &instrument_envelope_from_spec("fx_spot", fx_spot_spec_value()).expect("canonical fx spot"),
    )
    .expect("json");
    let err = validate_instrument_json(&fx_spot, None, Some("fx_forward"))
        .expect_err("wrong envelope type should be rejected");
    assert!(
        err.to_string()
            .contains("expected instrument type `fx_forward`, got `fx_spot`")
    );
}

#[test]
fn parse_typed_instrument_json_returns_the_concrete_type() {
    let fx_spot = serde_json::to_string(
        &instrument_envelope_from_spec("fx_spot", fx_spot_spec_value()).expect("canonical fx spot"),
    )
    .expect("json");
    let spot: crate::instruments::fx::fx_spot::FxSpot =
        parse_typed_instrument_json(&fx_spot).expect("typed fx spot");
    assert_eq!(spot.id.as_str(), "EURUSD-SPOT");
    let err =
        parse_typed_instrument_json::<crate::instruments::fx::fx_forward::FxForward>(&fx_spot)
            .expect_err("wrong envelope type should be rejected");
    assert!(matches!(err, Error::Validation(_)));
    assert!(
        err.to_string()
            .contains("expected instrument type `fx_forward`, got `fx_spot`")
    );
}

#[test]
fn instrument_json_for_pricing_error_includes_instrument_id() {
    let json = bond_instrument_json();
    let err = instrument_json_for_pricing(&json, json!({"unrecognized_control": 1}).as_object())
        .expect_err("invalid metric_pricing_overrides must error");
    let msg = err.to_string();
    assert!(
        msg.contains("invalid metric_pricing_overrides JSON"),
        "expected metric_pricing_overrides error, got: {msg}"
    );
    assert!(
        msg.contains("[instrument=TEST-BOND]"),
        "expected instrument id suffix, got: {msg}"
    );
}

#[test]
fn instrument_json_for_pricing_error_without_id_when_json_unparseable() {
    // Instrument JSON itself is malformed, so id cannot be extracted; the
    // error message should still be useful but without an [instrument=...]
    // suffix.
    let err = instrument_json_for_pricing("{not-json", Some(&Map::new()))
        .expect_err("malformed instrument JSON must error");
    let msg = err.to_string();
    assert!(
        !msg.contains("[instrument="),
        "no id should be attached when JSON is unparseable, got: {msg}"
    );
}

#[test]
fn instrument_json_for_pricing_merges_metric_overrides() {
    let json = bond_instrument_json();
    let merged = instrument_json_for_pricing(
        &json,
        json!({
            "theta_period": {"count":1,"unit":"days"},
            "breakeven_config": {"target":"z_spread","mode":"linear"}
        })
        .as_object(),
    )
    .expect("merge");
    let parsed: Value = serde_json::from_str(&merged).expect("json");
    assert_eq!(
        parsed["instrument"]["spec"]["metric_pricing_overrides"]["theta_period"],
        serde_json::json!({"count": 1, "unit": "days"})
    );
    assert_eq!(
        parsed["instrument"]["spec"]["metric_pricing_overrides"]["breakeven_config"]["target"],
        "z_spread"
    );
}

#[test]
fn partial_metric_patch_preserves_absent_fields_and_nested_bumps() {
    let mut document: Value = serde_json::from_str(&bond_instrument_json()).expect("json");
    document["instrument"]["spec"]["metric_pricing_overrides"] = serde_json::json!({
        "theta_period": {"count": 1, "unit": "weeks"},
        "bump_config": {"rate_bump_bp": 2.0, "vol_bump_decimal": 0.02}
    });
    let json = document.to_string();
    for patch in [json!({}), json!({"theta_day_basis": "trading_252"})] {
        let merged = instrument_json_for_pricing(&json, patch.as_object()).expect("merge");
        let parsed: Value = serde_json::from_str(&merged).expect("json");
        let overrides = &parsed["instrument"]["spec"]["metric_pricing_overrides"];
        assert_eq!(
            overrides["theta_period"],
            document["instrument"]["spec"]["metric_pricing_overrides"]["theta_period"]
        );
        assert_eq!(
            overrides["bump_config"],
            document["instrument"]["spec"]["metric_pricing_overrides"]["bump_config"]
        );
    }

    let merged = instrument_json_for_pricing(
        &json,
        json!({"bump_config": {"rate_bump_bp":3.0}, "theta_period": null}).as_object(),
    )
    .expect("merge");
    let parsed: Value = serde_json::from_str(&merged).expect("json");
    let overrides = &parsed["instrument"]["spec"]["metric_pricing_overrides"];
    assert!(overrides["theta_period"].is_null());
    assert_eq!(overrides["bump_config"]["rate_bump_bp"], 3.0);
    assert_eq!(overrides["bump_config"]["vol_bump_decimal"], 0.02);
}

#[test]
fn composite_metric_pricing_overrides_merge_into_root() {
    let composite =
        crate::instruments::composite::CompositeInstrument::example().expect("composite example");
    let json = envelope_json(InstrumentJson::Composite(Box::new(composite)));
    let merged = instrument_json_for_pricing(
        &json,
        json!({"theta_period": {"count":1,"unit":"months"}}).as_object(),
    )
    .expect("merge");
    let envelope: crate::instruments::json_loader::InstrumentEnvelope =
        serde_json::from_str(&merged).expect("merged composite must still parse");
    let InstrumentJson::Composite(parsed) = envelope.instrument else {
        panic!("expected composite");
    };
    assert_eq!(
        parsed.metric_pricing_overrides.theta_period,
        Some(finstack_quant_core::dates::Tenor::monthly())
    );
}

#[test]
fn structured_credit_tranche_metric_overrides_merge_via_typed_path() {
    let mut tranche =
        crate::instruments::fixed_income::structured_credit::StructuredCreditTranche::example()
            .expect("structured credit tranche example");
    tranche
        .get_metric_pricing_overrides_mut()
        .expect("tranche metric overrides")
        .bump_config
        .vol_bump_decimal = Some(0.02);
    let json = envelope_json(InstrumentJson::StructuredCreditTranche(Box::new(tranche)));
    let patch =
        json!({"theta_period": {"count":1,"unit":"weeks"}, "bump_config": {"rate_bump_bp":3.0}});
    let patch = patch.as_object();

    let validated = validate_instrument_json(&json, patch, None).expect("validate tranche");
    let envelope: InstrumentEnvelope =
        serde_json::from_str(&validated).expect("parse validated tranche");
    let InstrumentJson::StructuredCreditTranche(parsed_tranche) = envelope.instrument else {
        panic!("expected structured credit tranche");
    };
    assert_eq!(
        parsed_tranche.deal().metric_pricing_overrides.theta_period,
        Some(finstack_quant_core::dates::Tenor::weekly())
    );
    assert_eq!(
        parsed_tranche
            .deal()
            .metric_pricing_overrides
            .bump_config
            .rate_bump_bp,
        Some(3.0)
    );
    assert_eq!(
        parsed_tranche
            .deal()
            .metric_pricing_overrides
            .bump_config
            .vol_bump_decimal,
        Some(0.02)
    );

    let boxed = parse_boxed_instrument_from_json(&json, patch, None).expect("parse boxed");
    let controls = boxed
        .as_instrument()
        .get_metric_pricing_overrides()
        .expect("tranche controls");
    assert_eq!(
        controls.theta_period,
        Some(finstack_quant_core::dates::Tenor::weekly())
    );
    assert_eq!(controls.bump_config.rate_bump_bp, Some(3.0));
    assert_eq!(controls.bump_config.vol_bump_decimal, Some(0.02));
}

#[test]
fn structured_credit_tranche_corrupt_wire_metric_overrides_repaired_by_patch() {
    let tranche =
        crate::instruments::fixed_income::structured_credit::StructuredCreditTranche::example()
            .expect("structured credit tranche example");
    let mut document = envelope_value(InstrumentJson::StructuredCreditTranche(Box::new(tranche)));
    document["instrument"]["spec"]["deal"]["metric_pricing_overrides"] = serde_json::json!({
        "theta_period": "invalid",
        "bump_config": {"vol_bump_decimal": 0.02}
    });
    let json = document.to_string();

    assert!(validate_instrument_json(&json, None, None).is_err());

    let patch = json!({"theta_period": {"count":1,"unit":"weeks"}});
    let patch = patch.as_object();
    let validated = validate_instrument_json(&json, patch, None)
        .expect("call-time patch should repair corrupt tranche deal metric overrides");
    let parsed: Value = serde_json::from_str(&validated).expect("canonical tranche json");
    assert_eq!(
        parsed["instrument"]["spec"]["deal"]["metric_pricing_overrides"]["theta_period"],
        serde_json::json!({"count": 1, "unit": "weeks"})
    );
    assert_eq!(
        parsed["instrument"]["spec"]["deal"]["metric_pricing_overrides"]["bump_config"]["vol_bump_decimal"],
        0.02
    );

    let boxed = parse_boxed_instrument_from_json(&json, patch, None)
        .expect("parse_boxed should repair corrupt tranche deal metric overrides");
    let controls = boxed
        .as_instrument()
        .get_metric_pricing_overrides()
        .expect("tranche controls");
    assert_eq!(
        controls.theta_period,
        Some(finstack_quant_core::dates::Tenor::weekly())
    );
    assert_eq!(controls.bump_config.vol_bump_decimal, Some(0.02));
}

#[test]
fn validate_instrument_json_rejects_invalid_pricing_overrides() {
    let err =
        validate_instrument_json(&equity_option_json_with_negative_vol_override(), None, None)
            .expect_err("negative implied volatility override must be rejected");
    assert!(
        err.to_string().contains("NegativeValue") || err.to_string().contains("negative"),
        "unexpected error: {err}"
    );
}

#[test]
fn parse_boxed_instrument_from_json_rejects_invalid_pricing_overrides() {
    let Err(err) = parse_boxed_instrument_from_json(
        &equity_option_json_with_negative_vol_override(),
        None,
        None,
    ) else {
        panic!("negative implied volatility override must be rejected")
    };
    assert!(
        err.to_string().contains("NegativeValue") || err.to_string().contains("negative"),
        "unexpected error: {err}"
    );
}

#[test]
fn validate_instrument_json_rejects_domain_invariants() {
    let err = validate_instrument_json(&equity_option_json_with_invalid_strike(), None, None)
        .expect_err("negative equity-option strike must be rejected");
    assert!(
        err.to_string().contains("strike") && err.to_string().contains("positive"),
        "unexpected error: {err}"
    );
}

#[test]
fn validate_instrument_json_rejects_credit_and_convertible_invariants() {
    let mut cds_option = CdsOption::example().expect("CDS option");
    cds_option.exercise_settlement_date = Some(cds_option.expiry - time::Duration::days(1));
    let json = envelope_json(InstrumentJson::CdsOption(cds_option));
    assert!(
        validate_instrument_json(&json, None, None)
            .expect_err("exercise settlement before expiry must fail")
            .to_string()
            .contains("on or after legal expiry")
    );

    let mut convertible = ConvertibleBond::example().expect("convertible");
    convertible.conversion.ratio = None;
    convertible.conversion.price = None;
    let json = envelope_json(InstrumentJson::ConvertibleBond(convertible));
    assert!(
        validate_instrument_json(&json, None, None)
            .expect_err("missing conversion terms must fail")
            .to_string()
            .contains("conversion.ratio")
    );
}

#[test]
fn validate_instrument_json_rejects_invalid_revolving_credit_path() {
    let mut facility = RevolvingCredit::example().expect("revolving credit");
    facility.draw_repay_spec =
        crate::instruments::fixed_income::revolving_credit::DrawRepaySpec::Deterministic(vec![
            crate::instruments::fixed_income::revolving_credit::DrawRepayEvent {
                date: facility.maturity + time::Duration::days(1),
                amount: Money::from((1_000_000_i64, Currency::USD)),
                is_draw: true,
            },
        ]);
    let json = envelope_json(InstrumentJson::RevolvingCredit(facility));
    assert!(
        validate_instrument_json(&json, None, None)
            .expect_err("post-maturity draw must fail")
            .to_string()
            .contains("maturity")
    );
}

#[test]
fn validate_instrument_json_rejects_rates_and_securitized_invariants() {
    let mut future = InterestRateFuture::example().expect("IR future");
    future.contract_specs.convexity_adjustment = None;
    future.vol_surface_id = None;
    let json = envelope_json(InstrumentJson::InterestRateFuture(future));
    assert!(
        validate_instrument_json(&json, None, None)
            .expect_err("missing convexity source must fail")
            .to_string()
            .contains("convexity_adjustment")
    );

    let mut cmo = AgencyCmo::example().expect("CMO");
    cmo.reference_tranche_id = "MISSING".to_string();
    let json = envelope_json(InstrumentJson::AgencyCmo(cmo));
    assert!(
        validate_instrument_json(&json, None, None)
            .expect_err("unknown reference tranche must fail")
            .to_string()
            .contains("reference tranche")
    );
}

#[test]
fn validate_instrument_json_rejects_invalid_term_loan_notional() {
    let mut loan = TermLoan::example().expect("term loan");
    loan.notional_limit = Money::from((-1_i64, Currency::USD));
    let json = envelope_json(InstrumentJson::TermLoan(loan));
    assert!(
        validate_instrument_json(&json, None, None)
            .expect_err("negative notional must fail")
            .to_string()
            .contains("notional_limit")
    );
}

#[test]
fn validate_instrument_json_rejects_non_conserving_waterfall() {
    let fund = PrivateMarketsFund::example().expect("fund");
    let mut json = envelope_value(InstrumentJson::PrivateMarketsFund(fund));
    json["instrument"]["spec"]["waterfall_spec"]["tranches"][3]["promote_tier"]["gp_share"] =
        Value::from(0.6);
    let json = serde_json::to_string(&json).expect("json");

    validate_instrument_json(&json, None, None)
        .expect_err("LP and GP shares above 100% must be rejected");
}

#[test]
fn validate_instrument_json_rejects_invalid_cleanup_call_threshold() {
    let mut deal = StructuredCredit::example().expect("example");
    deal.cleanup_call_decimal = Some(-0.5);
    let json = envelope_json(InstrumentJson::StructuredCredit(Box::new(deal)));

    let err = validate_instrument_json(&json, None, None)
        .expect_err("cleanup-call threshold outside (0, 1) must be rejected");
    assert!(err.to_string().contains("cleanup_call_decimal"));
}

#[test]
fn validate_instrument_json_accepts_versioned_envelope() {
    let bond = {
        let __issue =
            finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
                .expect("date");
        let __maturity =
            finstack_quant_core::dates::Date::from_calendar_date(2034, time::Month::January, 1)
                .expect("date");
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
            crate::instruments::fixed_income::bond::Bond::builder()
                .id("ENVELOPE-BOND".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::instruments::fixed_income::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    crate::instruments::fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond");
    let envelope = InstrumentEnvelope::new(InstrumentJson::Bond(bond));
    let json = serde_json::to_string(&envelope).expect("envelope json");

    let canonical = validate_instrument_json(&json, None, None).expect("valid envelope");
    let value: Value = serde_json::from_str(&canonical).expect("canonical json");
    assert_eq!(
        value["schema"],
        crate::instruments::envelope::InstrumentSchema::CURRENT.as_str()
    );
    assert_eq!(value["instrument"]["type"], "bond");
}

#[test]
fn validate_instrument_json_merges_overrides_before_validation() {
    let mut document: Value = serde_json::from_str(&bond_instrument_json()).expect("fixture");
    document["instrument"]["spec"]["metric_pricing_overrides"] =
        serde_json::json!({ "theta_period": "invalid" });
    let json = document.to_string();

    assert!(validate_instrument_json(&json, None, None).is_err());
    let prepared = validate_instrument_json(
        &json,
        json!({"theta_period": {"count":1,"unit":"weeks"}}).as_object(),
        Some("bond"),
    )
    .expect("merged before validation");
    let value: Value = serde_json::from_str(&prepared).expect("canonical");
    assert_eq!(
        value["instrument"]["spec"]["metric_pricing_overrides"]["theta_period"],
        serde_json::json!({"count": 1, "unit": "weeks"})
    );
    assert_eq!(
        validate_instrument_json(&prepared, None, None).expect("valid"),
        prepared
    );
    assert!(
        validate_instrument_json(&json, json!({"theta_period": "invalid"}).as_object(), None)
            .expect_err("bad options")
            .to_string()
            .contains("invalid metric_pricing_overrides JSON")
    );
}

#[test]
fn native_and_wire_preparation_merge_and_validate_identically() {
    let envelope =
        InstrumentEnvelope::decode_bytes(bond_instrument_json().as_bytes(), &LoadLimits::default())
            .expect("fixture");
    let InstrumentJson::Bond(mut bond) = envelope.instrument else {
        panic!("bond fixture")
    };
    bond.metric_pricing_overrides = serde_json::from_value(serde_json::json!({
        "theta_period": {"count": 1, "unit": "weeks"},
        "bump_config": {"rate_bump_bp": -2.0, "vol_bump_decimal": 0.02}
    }))
    .expect("stored controls");
    assert!(ParsedInstrument::from_instrument(Box::new(bond.clone()), None, None).is_err());
    let wire = envelope_json(InstrumentJson::Bond(bond.clone()));
    let patch = json!({"bump_config": {"rate_bump_bp":3.0}, "theta_period": null});
    let patch = patch.as_object();
    let native = ParsedInstrument::from_instrument(Box::new(bond), patch, None)
        .expect("repair before validation");
    let decoded =
        parse_boxed_instrument_from_json(&wire, patch, None).expect("same wire preparation");
    let native_controls = native
        .as_instrument()
        .get_metric_pricing_overrides()
        .expect("controls");
    let wire_controls = decoded
        .as_instrument()
        .get_metric_pricing_overrides()
        .expect("controls");
    assert_eq!(
        serde_json::to_value(native_controls).expect("serde"),
        serde_json::to_value(wire_controls).expect("serde")
    );
    assert_eq!(native_controls.bump_config.rate_bump_bp, Some(3.0));
    assert_eq!(native_controls.bump_config.vol_bump_decimal, Some(0.02));
    assert_eq!(native_controls.theta_period, None);
    let market = market_context();
    let as_of = "2025-01-01";
    let metrics = vec!["theta".to_owned(), "dv01".to_owned()];
    let native_result = price_instrument(
        &native,
        &market,
        as_of,
        "default",
        &metrics,
        Default::default(),
    )
    .expect("native price");
    let wire_result = price_instrument(
        &decoded,
        &market,
        as_of,
        "default",
        &metrics,
        Default::default(),
    )
    .expect("wire price");
    assert_eq!(native_result.value, wire_result.value);
    assert_eq!(native_result.get_measures(), wire_result.get_measures());
    assert!(
        native_result
            .get_measures()
            .contains_key("theta_period_days")
    );
}

#[test]
fn instrument_inventory_parses_envelopes_in_order_and_shares_error_text() {
    let json = bond_instrument_json();
    let inventory =
        parse_boxed_instruments_from_json(&format!("[{json},{json}]")).expect("inventory");
    assert_eq!(inventory.len(), 2);
    assert_eq!(inventory[0].id(), "TEST-BOND");
    assert!(
        parse_boxed_instruments_from_json("[]")
            .expect("empty inventory")
            .is_empty()
    );

    let bare: Value = serde_json::from_str::<Value>(&json).expect("json")["instrument"].clone();
    let single = parse_boxed_instrument_from_json(&bare.to_string(), None, None)
        .err()
        .expect("bare instrument must be rejected")
        .to_string();
    let many = parse_boxed_instruments_from_json(&format!("[{bare}]"))
        .err()
        .expect("bare instrument must be rejected")
        .to_string();
    assert!(
        single.contains("invalid instrument envelope JSON"),
        "{single}"
    );
    assert!(many.contains("invalid instrument envelope JSON"), "{many}");

    let oversized = format!("[{}]", " ".repeat(DEFAULT_MAX_BYTES));
    let error = parse_boxed_instruments_from_json(&oversized)
        .err()
        .expect("oversized inventory must be rejected")
        .to_string();
    assert!(error.contains("input exceeds limit: bytes"), "{error}");
}

#[test]
fn parse_instrument_from_json_accepts_envelope_and_enforces_size_cap() {
    let json = bond_instrument_json();
    assert!(matches!(
        parse_instrument_from_json(&json).expect("envelope payload"),
        InstrumentJson::Bond(_)
    ));

    let mut invalid: Value = serde_json::from_str(&json).expect("fixture");
    invalid["instrument"]["spec"]["retired_field"] = Value::Bool(false);
    let error = parse_instrument_from_json(&invalid.to_string()).expect_err("unknown field");
    assert!(error.to_string().contains("retired_field"), "{error}");
    let syntax = parse_instrument_from_json("{").expect_err("invalid JSON");
    assert!(syntax.to_string().contains("EOF"), "{syntax}");

    let oversized = " ".repeat(MAX_JSON_BYTES + 1);
    let error = parse_instrument_from_json(&oversized).expect_err("oversized payload fails");
    assert!(
        error.to_string().contains("input exceeds limit: bytes"),
        "{error}"
    );
}

#[test]
fn parse_boxed_instrument_from_json_rejects_domain_invariants() {
    let Err(err) =
        parse_boxed_instrument_from_json(&equity_option_json_with_invalid_strike(), None, None)
    else {
        panic!("negative equity-option strike must be rejected")
    };
    assert!(
        err.to_string().contains("strike") && err.to_string().contains("positive"),
        "unexpected error: {err}"
    );
}

#[test]
fn json_pricing_routes_validate_instrument_before_model_resolution() {
    let invalid = equity_option_json_with_invalid_strike();
    let market = MarketContext::new();

    let plain =
        price_instrument_from_json(&invalid, &market, "not-a-date", "not-a-model", &[], None)
            .expect_err("instrument validation must win");
    let with_metrics = price_instrument_from_json(
        &invalid,
        &market,
        "not-a-date",
        "not-a-model",
        &["not-a-metric".to_string()],
        None,
    )
    .expect_err("instrument validation must win");
    for error in [plain, with_metrics] {
        let message = error.to_string();
        assert!(
            message.contains("strike") && message.contains("positive"),
            "unexpected error ordering: {message}"
        );
    }
}

#[test]
fn price_instrument_from_json_prices_bond() {
    let result = price_instrument_from_json(
        &bond_instrument_json(),
        &market_context(),
        "2024-01-01",
        "discounting",
        &[],
        None,
    )
    .expect("price");
    assert_eq!(result.instrument_id, "TEST-BOND");
    assert!(result.capture.is_none());
    assert!(
        serde_json::to_value(&result)
            .expect("price JSON")
            .get("capture")
            .is_none()
    );
}

#[test]
fn tree_capture_is_request_local_and_survives_metrics_and_explain() {
    let mut fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/production_convertible.json"
    ))
    .expect("convertible fixture");
    fixture["instrument"]["instrument"]["spec"]["scenario_pricing_overrides"] =
        json!({"scenario_price_shock_decimal": -0.25});
    let market: MarketContext = serde_json::from_value(fixture["market"].clone()).expect("market");
    let date = fixture["as_of"].as_str().expect("date");
    let parsed = parse_boxed_instrument_from_json(&fixture["instrument"].to_string(), None, None)
        .expect("prepared convertible");
    let extras: PriceExtras = serde_json::from_value(json!({
        "capture": {"tree": {"levels": 2}},
        "explain": true
    }))
    .expect("tree request");
    let options = extras.into_pricing_options(Default::default());
    let metrics = ["delta".to_owned()];
    let captured = price_instrument(&parsed, &market, date, "default", &metrics, options.clone())
        .expect("capture and risk");
    let plain = price_instrument(
        &parsed,
        &market,
        date,
        "default",
        &metrics,
        Default::default(),
    )
    .expect("reuse prepared handle");
    assert_eq!(captured.value, plain.value);
    assert_eq!(captured.get_measures(), plain.get_measures());
    assert!(captured.explanation.is_some());
    assert!(plain.capture.is_none());
    let typed = parsed
        .as_instrument()
        .price_with_metrics(&market, captured.as_of, &[], options)
        .expect("typed valuation");
    let wire = serde_json::to_value(&captured).expect("serialize capture");
    let tree = &wire["capture"]["tree"];
    assert_eq!(tree["start_step"], 0);
    assert_eq!(tree["end_step"], 1);
    assert_eq!(tree["nodes"].as_array().expect("nodes").len(), 3);
    assert_eq!(wire["provenance"]["scenario_price_shock_decimal"], -0.25);
    let root = tree["root_value"].as_f64().expect("unshocked root");
    // Clean par plus 90 days of ACT/365F accrual, at zero rates. The
    // unshocked tree and the 25% shocked headline are distinct USD amounts.
    assert!((root - 1_012.328_767_123_287_7).abs() < 1e-9);
    assert!((captured.value.amount() - 759.246_575_342_465_8).abs() < 1e-9);
    assert_eq!(
        wire["capture"],
        serde_json::to_value(typed.capture).expect("typed capture")
    );
    let restored: ValuationResult = serde_json::from_value(wire).expect("restore capture");
    assert!(restored.capture.is_some());
}

#[test]
fn nested_scalar_prices_cannot_publish_to_an_ambient_capture() {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/production_convertible.json"
    ))
    .expect("convertible fixture");
    let market: MarketContext = serde_json::from_value(fixture["market"].clone()).expect("market");
    let date = fixture["as_of"].as_str().expect("date");
    let parsed = parse_boxed_instrument_from_json(&fixture["instrument"].to_string(), None, None)
        .expect("prepared convertible");
    let request = CaptureRequest {
        tree: Some(TreeWindow::default()),
        paths: None,
    };
    let (_, capture) = with_capture(Some(&request), || {
        let metrics = price_metric_values(
            &parsed,
            &market,
            date,
            "default",
            &["delta".to_owned()],
            Default::default(),
        )?;
        assert!(matches!(metrics[0], Ok(Some(_))));
        let greeks = standard_option_greeks(&parsed, &market, date, "default", Default::default())?;
        assert!(greeks.iter().any(|(name, _)| *name == "delta"));
        price_instrument(&parsed, &market, date, "default", &[], Default::default())
    })
    .expect("nested pricing");
    let capture = capture.expect("base observation");
    assert!(capture.error.is_none());
    assert_eq!(capture.tree.unwrap().model, "defaultable_equity");
}

#[test]
fn path_capture_uses_the_registered_model_and_prepared_pricing_overrides() {
    let extras: PriceExtras = serde_json::from_value(json!({
        "instrument_pricing_overrides": {"model_config": {
            "mc_paths": 64, "mc_seed_scenario": "capture-route"
        }},
        "capture": {"paths": {"mode": "sample", "count": 3, "seed": "7"}}
    }))
    .expect("request");
    let parsed = parse_boxed_instrument_from_json(
        include_str!("../../../tests/instruments/json_examples/autocallable.json"),
        None,
        extras.instrument_pricing_overrides.as_ref(),
    )
    .expect("autocallable");
    let market: MarketContext = serde_json::from_str(include_str!(
        "../../../tests/instruments/pricing-market.json"
    ))
    .expect("market");
    let price = |options| {
        price_instrument(
            &parsed,
            &market,
            "2023-12-28",
            "monte_carlo_gbm",
            &[],
            options,
        )
        .expect("registered GBM")
    };
    let plain = price(Default::default());
    let sampled = price(extras.into_pricing_options(Default::default()));
    assert_eq!(sampled.value, plain.value);
    assert_eq!(sampled.get_measures(), plain.get_measures());
    assert!(plain.capture.is_none());
    let restored: ValuationResult =
        serde_json::from_value(serde_json::to_value(sampled).expect("serialize price"))
            .expect("restore paths");
    let paths = restored.capture.expect("capture").paths.expect("sample");
    assert_eq!(paths.request, PathRequest::sample(3, 7));
    assert_eq!(paths.paths.len(), 3);
    assert_eq!(paths.num_paths_total, 128);
    assert!(paths.paths.iter().all(|path| !path.states.is_empty()));
}

#[test]
fn unavailable_capture_keeps_the_price_and_scalar_apis_reject_capture() {
    let parsed = parse_boxed_instrument_from_json(&bond_instrument_json(), None, None)
        .expect("prepared fixed bond");
    let market = market_context();
    let extras: PriceExtras =
        serde_json::from_value(json!({"capture": {"tree": {}}})).expect("tree defaults");
    let options = extras.into_pricing_options(Default::default());
    let date = "2024-01-01";
    let model = "discounting";
    let failed = price_instrument(&parsed, &market, date, model, &[], options.clone())
        .expect("available price");
    let plain = price_instrument(&parsed, &market, date, model, &[], Default::default())
        .expect("ordinary price");
    assert_eq!(failed.value, plain.value);
    let capture = failed.capture.expect("diagnostic about unavailable tree");
    assert!(capture.error.is_some());
    assert!(capture.tree.is_none() && capture.paths.is_none());
    let greek = standard_option_greeks(&parsed, &market, date, model, options.clone());
    assert!(matches!(greek, Err(Error::Validation(_))));
    let values = price_metric_values(&parsed, &market, date, model, &[], options);
    assert!(matches!(values, Err(Error::Validation(_))));
}

#[test]
fn json_pricing_preserves_custom_registry_for_base_and_metric_repricing() {
    let parsed = parse_boxed_instrument_from_json(&bond_instrument_json(), None, None)
        .expect("validated bond JSON");
    let calls = Arc::new(AtomicUsize::new(0));
    let mut pricers = PricerRegistry::new();
    pricers
        .register(FixedJsonBondPricer {
            calls: Arc::clone(&calls),
        })
        .expect("unique custom pricer");
    let metric_id = MetricId::custom("json_registry_reprice");
    let mut metrics = MetricRegistry::new();
    metrics
        .register_metric(
            metric_id.clone(),
            Arc::new(RepriceJsonMetric),
            &[InstrumentType::Bond],
        )
        .expect("unique custom metric");

    let options = crate::instruments::PricingOptions::default()
        .with_registry(Arc::new(pricers))
        .with_metric_registry(Arc::new(metrics));
    for capture in [
        json!({}),
        json!({"paths": {"mode": "sample", "count": 2}}),
        json!({"tree": {"levels": 0}}),
    ] {
        let extras: PriceExtras = serde_json::from_value(json!({"capture": capture}))
            .expect("well-formed but invalid request");
        let error = price_instrument(
            &parsed,
            &MarketContext::new(),
            "2024-01-01",
            "discounting",
            &[],
            extras.into_pricing_options(options.clone()),
        )
        .expect_err("reject invalid capture before pricing");
        assert!(matches!(error, Error::Validation(_)));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let extras: PriceExtras = serde_json::from_value(json!({
        "capture": {"paths": {"mode": "sample", "count": 2, "seed": "18446744073709551615"}}
    }))
    .expect("full width selection seed");
    let result = price_instrument(
        &parsed,
        &MarketContext::new(),
        "2024-01-01",
        "discounting",
        &[metric_id.to_string()],
        extras.into_pricing_options(options),
    )
    .expect("custom JSON registry must drive base and nested repricing");

    assert_eq!(result.value.amount(), 321.0);
    assert_eq!(result.get_measures().get(&metric_id), Some(&321.0));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "base PV and metric reprice must use the same custom registry"
    );
}

#[test]
fn price_instrument_from_json_accepts_metric_pricing_overrides() {
    let result = price_instrument_from_json(
        &bond_instrument_json(),
        &market_context(),
        "2024-01-01",
        "discounting",
        &["dirty_price".to_string()],
        json!({"theta_period": {"count":1,"unit":"days"}}).as_object(),
    )
    .expect("price");
    assert_eq!(result.instrument_id, "TEST-BOND");
}

#[test]
fn json_pricing_accepts_registered_custom_term_loan_metrics() {
    let loan = TermLoan::example().expect("term loan");
    let json = envelope_json(InstrumentJson::TermLoan(loan));
    let result = price_instrument_from_json(
        &json,
        &market_context(),
        "2024-01-01",
        "discounting",
        &["all_in_rate".to_string(), "yt2y".to_string()],
        None,
    )
    .expect("registered custom metrics must cross the JSON boundary");

    assert!(result.get_measures().contains_key("all_in_rate"));
    assert!(result.get_measures().contains_key("yt2y"));
}

#[test]
fn revolving_credit_custom_metrics_use_as_of_drawn_balance() {
    use finstack_quant_cashflows::builder::RateSpec;

    // `drawn` (10M of 50M) is the balance at the valuation date;
    // the example's 5M draw on 2024-03-01 lies in the future and must not
    // enter the as-of metrics.
    let mut facility = RevolvingCredit::example().expect("revolving credit");
    facility.rate = RateSpec::Fixed {
        rate: rust_decimal::Decimal::new(5, 2),
    };
    let json = envelope_json(InstrumentJson::RevolvingCredit(facility));
    let result = price_instrument_from_json(
        &json,
        &market_context(),
        "2024-02-01",
        "discounting",
        &[
            "utilization_rate".to_string(),
            "available_capacity".to_string(),
        ],
        None,
    )
    .expect("registered revolving-credit metrics must cross the JSON boundary");

    assert_eq!(result.get_metric("utilization_rate"), Some(0.20));
    assert_eq!(result.get_metric("available_capacity"), Some(40_000_000.0));
}

#[test]
fn price_instrument_from_json_rejects_unknown_metric_names() {
    let err = price_instrument_from_json(
        &bond_instrument_json(),
        &market_context(),
        "2024-01-01",
        "discounting",
        &["dvO1".to_string()],
        None,
    )
    .expect_err("JSON pricing boundary should parse requested metrics strictly");

    assert!(
        err.to_string().contains("dvO1") || err.to_string().contains("dvo1"),
        "unknown metric error should include the requested metric, got: {err}"
    );
}

#[test]
fn price_instrument_from_json_accepts_market_history_for_hvar() {
    let history = crate::metrics::risk::MarketHistory::new(
        finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
            .expect("date"),
        vec![
            crate::metrics::risk::MarketScenario::new(
                finstack_quant_core::dates::Date::from_calendar_date(
                    2023,
                    time::Month::December,
                    29,
                )
                .expect("date"),
                vec![crate::metrics::risk::RiskFactorShift {
                    factor: crate::metrics::risk::RiskFactorType::DiscountRate {
                        curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
                        tenor_years: 5.0,
                        grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                    },
                    shift: 0.0005,
                }],
            ),
            crate::metrics::risk::MarketScenario::new(
                finstack_quant_core::dates::Date::from_calendar_date(
                    2023,
                    time::Month::December,
                    28,
                )
                .expect("date"),
                vec![crate::metrics::risk::RiskFactorShift {
                    factor: crate::metrics::risk::RiskFactorType::DiscountRate {
                        curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
                        tenor_years: 10.0,
                        grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                    },
                    shift: -0.0003,
                }],
            ),
        ],
    );
    let mut overrides = Map::new();
    overrides.insert(
        "var_config".to_string(),
        serde_json::json!({
            "confidence_level": 0.95,
            "method": "full_revaluation"
        }),
    );
    let instrument =
        parse_boxed_instrument_from_json(&bond_instrument_json(), Some(&overrides), None)
            .expect("valid instrument");
    let result = price_instrument(
        &instrument,
        &market_context(),
        "2024-01-01",
        "discounting",
        &["hvar".to_string(), "expected_shortfall".to_string()],
        crate::instruments::PricingOptions::default().with_market_history(Arc::new(history)),
    )
    .expect("HVar should price when market history is supplied");

    assert!(result.get_measures().contains_key(MetricId::HVar.as_str()));
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::ExpectedShortfall.as_str())
    );
}

#[test]
fn price_instrument_returns_requested_present_metrics() {
    let json = bond_instrument_json();
    let result = price_instrument_from_json(
        &json,
        &market_context(),
        "2024-01-01",
        "discounting",
        &[
            "dirty_price".to_string(),
            "embedded_option_vega".to_string(),
        ],
        None,
    )
    .expect("metrics");
    let dirty_price = result
        .get_metric("dirty_price")
        .expect("requested metric is present");
    assert!(dirty_price.is_finite());
    assert_eq!(result.get_metric("embedded_option_vega"), Some(0.0));
}

#[test]
fn price_extras_from_json_rejects_duplicate_keys_in_override_patches() {
    let raw = r#"{
        "metric_pricing_overrides": {
            "bump_config": {"rate_bump_bp": 1.0, "rate_bump_bp": 5.0}
        }
    }"#;
    let err = PriceExtras::from_json(raw).expect_err("duplicate keys must be rejected");
    assert!(err.to_string().to_lowercase().contains("duplicate"));

    let valid =
        r#"{"explain": true, "metric_pricing_overrides": {"bump_config": {"rate_bump_bp": 2.0}}}"#;
    let parsed = PriceExtras::from_json(valid).expect("valid extras JSON");
    assert!(parsed.explain);
}
