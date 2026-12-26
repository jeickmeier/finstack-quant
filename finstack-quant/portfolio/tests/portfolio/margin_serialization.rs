//! Margin serialization tests for portfolio.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;

use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::{
    CsaSpec, ImCollateralResult, ImMethodology, ImParameters, NettingSetId, OtcMarginSpec,
    SimmCreditSector, SimmRiskClass, SimmSensitivities,
};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::margin::{NettingSetMargin, PortfolioMarginResult, portfolio_margin};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::{DUMMY_ENTITY_ID, Entity, PositionId};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};
use finstack_quant_valuations::pricer::InstrumentType;
use rust_decimal::Decimal;
use time::macros::date;

fn roundtrip_json<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string(value).expect("serialization should succeed");
    serde_json::from_str(&json).expect("deserialization should succeed")
}

fn assert_roundtrip_value<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let restored = roundtrip_json(value);
    assert_eq!(
        serde_json::to_value(value).expect("value serialization should succeed"),
        serde_json::to_value(&restored).expect("value reserialization should succeed")
    );
}

/// Assemble a USD portfolio result from base-currency netting-set margins the
/// way `margin::portfolio_margin` does.
fn portfolio_result(
    as_of: finstack_quant_core::dates::Date,
    margins: impl IntoIterator<Item = NettingSetMargin>,
) -> PortfolioMarginResult {
    let margins: Vec<NettingSetMargin> = margins.into_iter().collect();
    let total_initial_margin = Money::zero(Currency::USD)
        .checked_sum(margins.iter().map(|m| m.initial_margin))
        .expect("exact IM sum");
    let total_variation_margin = Money::zero(Currency::USD)
        .checked_sum(margins.iter().map(|m| m.variation_margin))
        .expect("exact VM sum");
    let total_margin = Money::zero(Currency::USD)
        .checked_sum(margins.iter().map(|m| m.total_margin))
        .expect("exact total sum");
    let total_positions = margins.iter().map(|m| m.position_count).sum();
    let by_netting_set = margins
        .into_iter()
        .map(|margin| (margin.netting_set_id.clone(), margin))
        .collect();
    PortfolioMarginResult {
        as_of,
        base_currency: Currency::USD,
        total_initial_margin,
        total_variation_margin,
        total_margin,
        by_netting_set,
        by_csa: BTreeMap::new(),
        total_required_im_collateral: Money::zero(Currency::USD),
        total_im_transfer: Money::zero(Currency::USD),
        total_segregated_im: Money::zero(Currency::USD),
        total_positions,
        positions_without_margin: 0,
        degraded_positions: Vec::new(),
        notes: Vec::new(),
    }
}

fn sample_simm_sensitivities() -> SimmSensitivities {
    let mut sensitivities = SimmSensitivities::new(Currency::USD);
    sensitivities
        .ir_delta
        .insert((Currency::USD, "5Y".to_string()), 12_500.0);
    sensitivities
        .ir_delta
        .insert((Currency::EUR, "2Y".to_string()), -2_500.0);
    sensitivities
        .ir_vega
        .insert((Currency::USD, "10Y".to_string()), 3_250.0);
    sensitivities
        .credit_non_qualifying_delta
        .insert(("RMBS_INDEX".to_string(), "3Y".to_string()), -1_100.0);
    sensitivities.equity_delta.insert("AAPL".to_string(), 800.0);
    sensitivities.equity_vega.insert("AAPL".to_string(), 125.0);
    sensitivities.fx_delta.insert(Currency::JPY, 2_200.0);
    sensitivities
        .fx_vega
        .insert((Currency::EUR, Currency::USD), 410.0);
    sensitivities
        .commodity_delta
        .insert("EuropeanPowerAndCarbon".to_string(), -95.0);
    // The three vega buckets the portfolio wire previously dropped on round-trip.
    sensitivities
        .commodity_vega
        .insert("EuropeanPowerAndCarbon".to_string(), 42.0);
    sensitivities
        .credit_non_qualifying_vega
        .insert(("RMBS_INDEX".to_string(), "3Y".to_string()), 61.0);
    sensitivities.credit_qualifying_vega.insert(
        (
            SimmCreditSector::Financial,
            "BANK_A".to_string(),
            "5Y".to_string(),
        ),
        77.0,
    );
    sensitivities.add_curvature(finstack_quant_margin::types::SimmCurvatureSensitivity {
        risk_class: SimmRiskClass::InterestRate,
        bucket: "USD".into(),
        factor: "OIS".into(),
        risk_tenor: Some("5Y".into()),
        expiry_tenor: "1Y".into(),
        volatility_weighted_vega: -75.0,
    });
    sensitivities.credit_qualifying_delta.insert(
        (
            SimmCreditSector::Financial,
            "BANK_A".to_string(),
            "5Y".to_string(),
        ),
        725.0,
    );
    sensitivities
}

#[test]
fn simm_sensitivities_serialize_deterministically_across_insertion_orders() {
    let mut first = sample_simm_sensitivities();
    first.credit_qualifying_delta.insert(
        (
            SimmCreditSector::Sovereign,
            "UST".to_string(),
            "10Y".to_string(),
        ),
        350.0,
    );

    let mut second = first.clone();
    second.ir_delta.clear();
    second
        .ir_delta
        .insert((Currency::EUR, "2Y".to_string()), -2_500.0);
    second
        .ir_delta
        .insert((Currency::USD, "5Y".to_string()), 12_500.0);
    second.credit_qualifying_delta.clear();
    second.credit_qualifying_delta.insert(
        (
            SimmCreditSector::Sovereign,
            "UST".to_string(),
            "10Y".to_string(),
        ),
        350.0,
    );
    second.credit_qualifying_delta.insert(
        (
            SimmCreditSector::Financial,
            "BANK_A".to_string(),
            "5Y".to_string(),
        ),
        725.0,
    );

    let make_margin = |sensitivities| {
        NettingSetMargin::new(
            NettingSetId::bilateral("BANK_A", "CSA_01"),
            date!(2025 - 01 - 15),
            Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
            Money::new(150_000.0, Currency::USD).expect("valid money fixture"),
            4,
            ImMethodology::Simm,
        )
        .expect("valid new fixture")
        .with_simm_breakdown(sensitivities, Default::default())
    };

    let first_json = serde_json::to_vec(&make_margin(first)).expect("first order serializes");
    let second_json = serde_json::to_vec(&make_margin(second)).expect("second order serializes");
    assert_eq!(first_json, second_json);
}

#[test]
fn im_breakdown_serializes_in_sorted_order_across_reversed_insertions() {
    let make_margin = |reverse: bool| {
        let mut entries = [
            ("InterestRate", 875_000.0),
            ("CreditQualifying", 125_000.0),
            ("Equity", 50_000.0),
        ];
        if reverse {
            entries.reverse();
        }
        let mut breakdown = BTreeMap::new();
        for (name, amount) in entries {
            breakdown.insert(
                name.to_string(),
                Money::new(amount, Currency::USD).expect("valid money fixture"),
            );
        }
        NettingSetMargin::new(
            NettingSetId::bilateral("BANK_A", "CSA_01"),
            date!(2025 - 01 - 15),
            Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
            Money::new(150_000.0, Currency::USD).expect("valid money fixture"),
            4,
            ImMethodology::Simm,
        )
        .expect("valid new fixture")
        .with_simm_breakdown(sample_simm_sensitivities(), breakdown)
    };

    let first_json = serde_json::to_vec(&make_margin(false)).expect("first order serializes");
    let second_json = serde_json::to_vec(&make_margin(true)).expect("reverse order serializes");
    assert_eq!(first_json, second_json);
    let text = String::from_utf8(first_json).expect("margin JSON is UTF-8");
    let breakdown = text
        .split_once("\"im_breakdown\":")
        .expect("IM breakdown exists")
        .1;
    let credit = breakdown
        .find("CreditQualifying")
        .expect("credit entry exists");
    let equity = breakdown.find("Equity").expect("equity entry exists");
    let rates = breakdown.find("InterestRate").expect("rates entry exists");
    assert!(credit < equity && equity < rates);
    let restored: NettingSetMargin =
        serde_json::from_str(&text).expect("sorted IM breakdown deserializes");
    assert_eq!(restored.im_breakdown.len(), 3);
    assert_eq!(
        restored.im_breakdown["CreditQualifying"],
        Money::new(125_000.0, Currency::USD).expect("valid money fixture")
    );
}

#[test]
fn simm_margin_with_scalar_credit_qualifying_delta_is_rejected() {
    // The old `(label, tenor, value)` CQ shape must fail closed because sector
    // assignment is mandatory for ISDA SIMM bucket aggregation.
    let err = serde_json::from_str::<NettingSetMargin>(include_str!(
        "../data/simm_margin_without_bucketed_credit.json"
    ))
    .expect_err("the scalar credit-qualifying shape must be rejected");
    assert!(
        err.to_string().contains("unknown variant `CDX.NA.IG`"),
        "the reference label must be rejected in the required sector slot, got: {err}"
    );
}

#[test]
fn test_netting_set_margin_json_roundtrip() {
    let margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", "CSA_01"),
        date!(2025 - 01 - 15),
        Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(150_000.0, Currency::USD).expect("valid money fixture"),
        4,
        ImMethodology::Simm,
    )
    .expect("valid new fixture")
    .with_simm_breakdown(
        sample_simm_sensitivities(),
        std::iter::once((
            "InterestRate".to_string(),
            Money::new(875_000.0, Currency::USD).expect("valid money fixture"),
        ))
        .collect(),
    );

    assert_roundtrip_value(&margin);

    let json = serde_json::to_value(&margin).expect("margin should serialize");
    assert_eq!(
        json["sensitivities"],
        serde_json::json!({
            "base_currency": "USD",
            "ir_delta": [["EUR", "2Y", -2_500.0], ["USD", "5Y", 12_500.0]],
            "ir_vega": [["USD", "10Y", 3_250.0]],
            "credit_qualifying_delta": [["financial", "BANK_A", "5Y", 725.0]],
            "credit_qualifying_vega": [["financial", "BANK_A", "5Y", 77.0]],
            "credit_non_qualifying_delta": [["RMBS_INDEX", "3Y", -1_100.0]],
            "credit_non_qualifying_vega": [["RMBS_INDEX", "3Y", 61.0]],
            "equity_delta": [["AAPL", 800.0]],
            "equity_vega": [["AAPL", 125.0]],
            "fx_delta": [["JPY", 2_200.0]],
            "fx_vega": [["EUR", "USD", 410.0]],
            "commodity_delta": [["EuropeanPowerAndCarbon", -95.0]],
            "commodity_vega": [["EuropeanPowerAndCarbon", 42.0]],
            "curvature": [{"risk_class": "interest_rate", "bucket": "USD", "factor": "OIS", "risk_tenor": "5Y", "expiry_tenor": "1Y", "volatility_weighted_vega": -75.0}],
        }),
        "portfolio results must use the canonical margin sensitivity tuples"
    );
    let canonical = sample_simm_sensitivities()
        .to_json()
        .expect("standalone SIMM sensitivities serialize");
    assert_eq!(
        json["sensitivities"],
        serde_json::from_str::<serde_json::Value>(&canonical).expect("canonical JSON is valid")
    );
}

#[test]
fn test_portfolio_margin_result_json_roundtrip() {
    let usd_margin = NettingSetMargin::new(
        NettingSetId::cleared("LCH"),
        date!(2025 - 01 - 15),
        Money::new(900_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        5,
        ImMethodology::ClearingHouse,
    )
    .expect("valid new fixture");
    let eur_margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_B", "CSA_EUR"),
        date!(2025 - 01 - 15),
        Money::new(825_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(55_000.0, Currency::USD).expect("valid money fixture"),
        3,
        ImMethodology::Simm,
    )
    .expect("valid new fixture")
    .with_simm_breakdown(sample_simm_sensitivities(), Default::default());

    let result = PortfolioMarginResult {
        positions_without_margin: 2,
        degraded_positions: vec![(PositionId::new("POS_9"), "missing VM source".into())],
        ..portfolio_result(date!(2025 - 01 - 15), [usd_margin, eur_margin])
    };

    assert_roundtrip_value(&result);

    let json = serde_json::to_value(&result).expect("portfolio margin result should serialize");
    assert!(json.get("netting_sets").is_some());
    assert!(json.get("by_netting_set").is_none());
    assert!(json["netting_sets"].is_array());
    assert!(json["degraded_positions"].is_array());
}

#[test]
fn minor17_netting_set_deserialize_rejects_inconsistent_total() {
    let margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", "CSA_01"),
        date!(2025 - 01 - 15),
        Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(150_000.0, Currency::USD).expect("valid money fixture"),
        4,
        ImMethodology::Simm,
    )
    .expect("valid new fixture");
    let mut json = serde_json::to_value(&margin).expect("margin should serialize");
    json["total_margin"] =
        serde_json::to_value(Money::new(1.0, Currency::USD).expect("valid money fixture"))
            .expect("money should serialize");

    let err = serde_json::from_value::<NettingSetMargin>(json)
        .expect_err("inconsistent netting-set total must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("netting-set total_margin")
            && msg.contains("does not equal initial_margin + max(variation_margin, 0)")
            && !msg.contains("minor 17"),
        "unexpected error: {msg}"
    );
}

#[test]
fn minor17_portfolio_margin_deserialize_rejects_inconsistent_totals() {
    let margin = NettingSetMargin::new(
        NettingSetId::cleared("LCH"),
        date!(2025 - 01 - 15),
        Money::new(900_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        5,
        ImMethodology::ClearingHouse,
    )
    .expect("valid new fixture");
    let result = portfolio_result(date!(2025 - 01 - 15), [margin]);
    let mut json = serde_json::to_value(&result).expect("result should serialize");
    json["total_margin"] =
        serde_json::to_value(Money::new(1.0, Currency::USD).expect("valid money fixture"))
            .expect("money should serialize");

    let err = serde_json::from_value::<PortfolioMarginResult>(json)
        .expect_err("inconsistent portfolio totals must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("portfolio margin totals do not equal netting-set sums")
            && !msg.contains("minor 17"),
        "unexpected error: {msg}"
    );
}

/// Every sensitivity bucket must survive portfolio serialization, including
/// the credit and commodity vegas previously lost by the duplicate wire type.
/// Compare domain values because serializing both sides can hide dropped fields.
#[test]
fn portfolio_wire_round_trip_preserves_all_sensitivity_buckets() {
    let original = sample_simm_sensitivities();
    assert!(
        !original.credit_qualifying_vega.is_empty()
            && !original.credit_non_qualifying_vega.is_empty()
            && !original.commodity_vega.is_empty(),
        "fixture must actually carry the buckets under test"
    );

    let margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", "CSA_01"),
        date!(2025 - 01 - 15),
        Money::new(1_250_000.0, Currency::USD).expect("valid money fixture"),
        Money::new(150_000.0, Currency::USD).expect("valid money fixture"),
        4,
        ImMethodology::Simm,
    )
    .expect("valid new fixture")
    .with_simm_breakdown(original.clone(), BTreeMap::new());

    let text = serde_json::to_string(&margin).expect("netting set serializes");
    let restored: NettingSetMargin = serde_json::from_str(&text).expect("netting set deserializes");
    let restored = restored
        .sensitivities
        .expect("sensitivities survive the round-trip");

    assert_eq!(restored, original, "every SIMM sensitivity must survive");
}

#[test]
fn margin_constructor_rejects_mixed_currencies() {
    assert!(
        NettingSetMargin::new(
            NettingSetId::cleared("LCH"),
            date!(2025 - 01 - 15),
            Money::new(10.0, Currency::USD).expect("money"),
            Money::new(5.0, Currency::EUR).expect("money"),
            1,
            ImMethodology::ClearingHouse
        )
        .is_err()
    );
}

#[test]
fn portfolio_margin_rejects_duplicate_netting_ids_before_collection() {
    let margin = NettingSetMargin::new(
        NettingSetId::cleared("LCH"),
        date!(2025 - 01 - 15),
        Money::new(10.0, Currency::USD).expect("money"),
        Money::new(5.0, Currency::USD).expect("money"),
        1,
        ImMethodology::ClearingHouse,
    )
    .expect("margin");
    let result = portfolio_result(date!(2025 - 01 - 15), [margin]);
    let mut json = serde_json::to_value(result).expect("serialize");
    let duplicate = json["netting_sets"][0].clone();
    json["netting_sets"]
        .as_array_mut()
        .expect("array")
        .push(duplicate);
    assert!(
        serde_json::from_value::<PortfolioMarginResult>(json)
            .expect_err("duplicate")
            .to_string()
            .contains("duplicate netting-set")
    );
}

#[test]
fn margin_wire_enforces_exact_decimal_totals_and_detects_sub_ulp_tampering() {
    let im = Money::from_decimal_str("10000000000000000", Currency::USD).expect("exact im");
    let vm = Money::from_decimal_str("0.01", Currency::USD).expect("exact vm");
    let margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", "CSA_01"),
        date!(2025 - 01 - 15),
        im,
        vm,
        1,
        ImMethodology::Simm,
    )
    .expect("exact margin");
    assert_eq!(
        margin.total_margin,
        Money::from_decimal_str("10000000000000000.01", Currency::USD).expect("exact total")
    );
    assert_roundtrip_value(&margin);

    let result = portfolio_result(date!(2025 - 01 - 15), [margin.clone()]);
    assert_roundtrip_value(&result);

    // Tamper by 1 cent at 1e16 (invisible in f64 ULP comparison, caught in exact Decimal).
    let tampered = serde_json::to_value(im).expect("serialize tampered");
    let mut ns_json = serde_json::to_value(&margin).expect("serialize ns");
    ns_json["total_margin"] = tampered.clone();
    let ns_err = serde_json::from_value::<NettingSetMargin>(ns_json)
        .expect_err("1-cent tamper at 1e16 must be rejected on NettingSetMargin");
    assert!(
        ns_err.to_string().contains("netting-set total_margin"),
        "unexpected error: {ns_err}"
    );

    let mut portfolio_json = serde_json::to_value(&result).expect("serialize portfolio");
    portfolio_json["total_margin"] = tampered;
    let portfolio_err = serde_json::from_value::<PortfolioMarginResult>(portfolio_json)
        .expect_err("1-cent tamper at 1e16 must be rejected on PortfolioMarginResult");
    assert!(
        portfolio_err
            .to_string()
            .contains("portfolio margin totals do not equal netting-set sums"),
        "unexpected error: {portfolio_err}"
    );
}

#[test]
fn portfolio_margin_wire_roundtrips_fractional_csa_transfer() {
    let params = ImParameters {
        methodology: ImMethodology::Simm,
        threshold: Money::zero(Currency::USD),
        mta: Money::zero(Currency::USD),
        mpor_days: 10,
        segregated: true,
    };
    let gross = Money::from_decimal_str("100000.30", Currency::USD).expect("gross");
    let current = Money::from_decimal_str("0.10", Currency::USD).expect("current");
    let account = params
        .apply_collateral_terms(gross, current)
        .expect("apply collateral terms");

    let mut margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", "CSA_FRAC"),
        date!(2025 - 01 - 15),
        gross,
        Money::zero(Currency::USD),
        1,
        ImMethodology::Simm,
    )
    .expect("margin");
    margin.csa_id = Some("CSA_FRAC".to_string());

    let mut by_csa = BTreeMap::new();
    by_csa.insert("CSA_FRAC".to_string(), account.clone());
    let mut result = portfolio_result(date!(2025 - 01 - 15), [margin]);
    result.total_required_im_collateral = account.required_collateral;
    result.total_im_transfer = account.transfer;
    result.total_segregated_im = account.required_collateral;
    result.by_csa = by_csa;

    assert_roundtrip_value(&result);
}

fn usd_irs_margin_market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("USD-OIS"))
        .expect("insert discount")
        .insert(
            ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act360).expect("USD-SOFR-3M"),
        )
        .expect("insert forward")
}

/// Thin forwarding wrapper around a real `InterestRateSwap` that assigns an
/// explicit `NettingSetId` so two distinct netting sets can share one CSA.
#[derive(Clone)]
struct NettingSetSwap {
    inner: InterestRateSwap,
    netting_set: NettingSetId,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    NettingSetSwap,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for NettingSetSwap {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.inner.includes_valuation_date_cashflows()
    }

    fn id(&self) -> &str {
        self.inner.id.as_str()
    }

    fn key(&self) -> InstrumentType {
        self.inner.key()
    }

    fn expiry(&self) -> Option<Date> {
        self.inner.expiry()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        self.inner.attributes()
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        self.inner.attributes_mut()
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.inner.base_value(market, as_of)
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        self.inner.market_dependencies()
    }

    fn as_marginable(&self) -> Option<&dyn Marginable> {
        Some(self)
    }
}

impl Marginable for NettingSetSwap {
    fn id(&self) -> &str {
        self.inner.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.inner.margin_spec()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        Some(self.netting_set.clone())
    }

    fn simm_sensitivities(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<SimmSensitivities> {
        self.inner.simm_sensitivities(market, as_of)
    }

    fn mtm_for_vm(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.inner.mtm_for_vm(market, as_of)
    }

    fn regulatory_notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.inner.regulatory_notional()
    }
}

fn single_csa_portfolio_result(csa_id: &str, account: ImCollateralResult) -> PortfolioMarginResult {
    let as_of = date!(2025 - 01 - 15);
    let mut margin = NettingSetMargin::new(
        NettingSetId::bilateral("BANK_A", csa_id),
        as_of,
        account.gross_initial_margin,
        Money::zero(Currency::USD),
        1,
        ImMethodology::Simm,
    )
    .expect("margin");
    margin.csa_id = Some(csa_id.to_string());

    let mut by_csa = BTreeMap::new();
    by_csa.insert(csa_id.to_string(), account.clone());
    let mut result = portfolio_result(as_of, [margin]);
    result.total_required_im_collateral = account.required_collateral;
    result.total_im_transfer = account.transfer;
    result.total_segregated_im = if account.segregated {
        account.required_collateral
    } else {
        Money::zero(Currency::USD)
    };
    result.by_csa = by_csa;
    result
}

#[test]
fn portfolio_margin_wire_roundtrips_institutional_im_and_rejects_transfer_tampering() {
    let as_of = date!(2023 - 12 - 20);
    let market = usd_irs_margin_market(as_of);

    let mut spec = OtcMarginSpec::usd_bilateral("USD-OIS").expect("USD bilateral spec");
    spec.csa.id = "CSA-INST".to_string();
    let params = spec.csa.im_params.as_mut().expect("IM params");
    params.threshold = Money::zero(Currency::USD);
    params.mta = Money::zero(Currency::USD);

    let mut swap = InterestRateSwap::example().expect("example IRS");
    swap.id = "IRS-INST".into();
    swap.margin_spec = Some(spec);

    let portfolio = Portfolio::builder("institutional-im")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(
            Position::new(
                "IRS-INST",
                DUMMY_ENTITY_ID,
                "IRS-INST",
                Arc::new(swap),
                500.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio");

    let mut current = FxHashMap::default();
    current.insert(
        "CSA-INST".to_string(),
        Money::from_decimal_str("10000000.07", Currency::USD).expect("current collateral"),
    );

    let result = portfolio_margin(&portfolio, &market, as_of, &current).expect("portfolio margin");
    let account = result.by_csa.get("CSA-INST").expect("CSA-INST account");
    let exact_diff = account
        .required_collateral
        .checked_sub(account.current_collateral)
        .expect("exact difference");
    let residual = account
        .transfer
        .checked_sub(exact_diff)
        .expect("transfer residual");
    assert!(
        residual.amount_decimal().abs() > Decimal::from_parts(1, 0, 0, false, 9),
        "institutional 500-lot swap should exercise f64 subtraction residual > 1e-9, got {}",
        residual.amount_decimal()
    );
    assert_roundtrip_value(&result);

    // Direct `apply_collateral_terms` round-trips across $10M, $100M, $1B, $1T, and $1e16+0.01.
    let zero_terms = ImParameters {
        methodology: ImMethodology::Simm,
        threshold: Money::zero(Currency::USD),
        mta: Money::zero(Currency::USD),
        mpor_days: 10,
        segregated: true,
    };
    for (gross_str, current_str) in [
        ("10000000.03", "0.21"),
        ("100000000.01", "0.02"),
        ("1000000000.01", "0.07"),
        ("1000000000000.01", "0.07"),
        ("10000000000000000.01", "0.01"),
    ] {
        let gross = Money::from_decimal_str(gross_str, Currency::USD).expect("gross");
        let existing = Money::from_decimal_str(current_str, Currency::USD).expect("current");
        let acct = zero_terms
            .apply_collateral_terms(gross, existing)
            .expect("apply collateral terms");
        let res = single_csa_portfolio_result("CSA-SCALE", acct);
        assert_roundtrip_value(&res);
    }

    // Overflow safety at Decimal::MAX must round-trip without arithmetic overflow.
    let max_money = Money::from_decimal(Decimal::MAX, Currency::USD);
    let max_res = single_csa_portfolio_result(
        "CSA-MAX",
        ImCollateralResult {
            gross_initial_margin: max_money,
            required_collateral: max_money,
            current_collateral: Money::zero(Currency::USD),
            transfer: max_money,
            segregated: true,
        },
    );
    assert_roundtrip_value(&max_res);

    // Tampering transfer by +$0.01 at $100M and $1B must be rejected.
    for (gross_str, tampered_str) in [
        ("100000000", "100000000.01"),
        ("1000000000", "1000000000.01"),
    ] {
        let gross = Money::from_decimal_str(gross_str, Currency::USD).expect("gross");
        let tampered_transfer =
            Money::from_decimal_str(tampered_str, Currency::USD).expect("tampered transfer");
        let valid = single_csa_portfolio_result(
            "CSA-TAMPER",
            ImCollateralResult {
                gross_initial_margin: gross,
                required_collateral: gross,
                current_collateral: Money::zero(Currency::USD),
                transfer: gross,
                segregated: true,
            },
        );
        let mut json = serde_json::to_value(&valid).expect("serialize");
        let tampered_val = serde_json::to_value(tampered_transfer).expect("serialize tampered");
        json["by_csa"]["CSA-TAMPER"]["transfer"] = tampered_val.clone();
        json["total_im_transfer"] = tampered_val;
        let err = serde_json::from_value::<PortfolioMarginResult>(json)
            .expect_err("+$0.01 transfer tamper must be rejected");
        assert!(
            err.to_string()
                .contains("Invalid IM collateral transfer or target"),
            "unexpected error for {gross_str}: {err}"
        );
    }

    // Wrong-sign transfer and nonzero transfer on zero difference (even at $1T) must be rejected.
    for (required_str, current_str, transfer_str) in [
        ("100", "50", "-50"),
        ("1000000000000", "1000000000000", "0.50"),
    ] {
        let required = Money::from_decimal_str(required_str, Currency::USD).expect("required");
        let existing = Money::from_decimal_str(current_str, Currency::USD).expect("current");
        let bad_transfer = Money::from_decimal_str(transfer_str, Currency::USD).expect("transfer");
        let valid = single_csa_portfolio_result(
            "CSA-SIGN",
            ImCollateralResult {
                gross_initial_margin: required,
                required_collateral: required,
                current_collateral: existing,
                transfer: Money::zero(Currency::USD),
                segregated: true,
            },
        );
        let mut json = serde_json::to_value(&valid).expect("serialize");
        let bad_val = serde_json::to_value(bad_transfer).expect("serialize bad transfer");
        json["by_csa"]["CSA-SIGN"]["transfer"] = bad_val.clone();
        json["total_im_transfer"] = bad_val;
        let err = serde_json::from_value::<PortfolioMarginResult>(json)
            .expect_err("wrong-sign or nonzero-on-zero-diff transfer must be rejected");
        assert!(
            err.to_string()
                .contains("Invalid IM collateral transfer or target"),
            "unexpected error for ({required_str}, {current_str}, {transfer_str}): {err}"
        );
    }
}

#[test]
fn portfolio_margin_wire_roundtrips_mpor_schedule_and_multi_ns_csa_and_rejects_required_tamper() {
    let as_of = date!(2023 - 12 - 20);
    let market = usd_irs_margin_market(as_of);

    // 1. Schedule MPOR rescaling (mpor_days = 20 and mpor_days = 11): exact Decimal gross_im
    //    rounds UP by <= 0.5 ULP in apply_collateral_terms when threshold == 0.
    let mut mpor_20_result = None;
    for mpor_days in [20_u32, 11_u32] {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("USD regulatory CSA");
        csa.id = format!("CSA-SCHED-{mpor_days}");
        let mut spec = OtcMarginSpec::bilateral_schedule(csa);
        let params = spec.csa.im_params.as_mut().expect("IM params");
        params.threshold = Money::zero(Currency::USD);
        params.mta = Money::zero(Currency::USD);
        params.mpor_days = mpor_days;

        let mut swap = InterestRateSwap::example().expect("example IRS");
        swap.id = format!("IRS-SCHED-{mpor_days}").into();
        swap.margin_spec = Some(spec);

        let portfolio = Portfolio::builder(format!("schedule-mpor-{mpor_days}"))
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new(DUMMY_ENTITY_ID))
            .position(
                Position::new(
                    format!("IRS-SCHED-{mpor_days}"),
                    DUMMY_ENTITY_ID,
                    format!("IRS-SCHED-{mpor_days}"),
                    Arc::new(swap),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("position"),
            )
            .build()
            .expect("portfolio");

        let result = portfolio_margin(&portfolio, &market, as_of, &FxHashMap::default())
            .expect("schedule portfolio margin");
        let csa_id = format!("CSA-SCHED-{mpor_days}");
        let account = result.by_csa.get(&csa_id).expect("schedule CSA account");
        assert!(
            account.required_collateral.amount_decimal()
                > account.gross_initial_margin.amount_decimal(),
            "mpor_days={mpor_days} must exercise <=0.5 ULP f64 round-up: gross={}, required={}",
            account.gross_initial_margin.amount_decimal(),
            account.required_collateral.amount_decimal()
        );
        assert_roundtrip_value(&result);
        if mpor_days == 20 {
            mpor_20_result = Some(result);
        }
    }

    // 2. Two real InterestRateSwap::example() netting sets (1.0 and 0.0007 lots) sharing one
    //    zero-threshold SIMM CSA whose exact Decimal sum rounds UP by <= 0.5 ULP in f64.
    let mut simm_spec = OtcMarginSpec::usd_bilateral("USD-OIS").expect("USD bilateral spec");
    simm_spec.csa.id = "CSA-SHARED-SIMM".to_string();
    let simm_params = simm_spec.csa.im_params.as_mut().expect("IM params");
    simm_params.threshold = Money::zero(Currency::USD);
    simm_params.mta = Money::zero(Currency::USD);

    let make_ns_swap = |id: &str, ns_label: &str| {
        let mut inner = InterestRateSwap::example().expect("example IRS");
        inner.id = id.into();
        inner.margin_spec = Some(simm_spec.clone());
        NettingSetSwap {
            inner,
            netting_set: NettingSetId::bilateral("BANK_A", ns_label),
        }
    };
    let multi_ns_portfolio = Portfolio::builder("multi-ns-shared-csa")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID))
        .position(
            Position::new(
                "SWAP-1",
                DUMMY_ENTITY_ID,
                "SWAP-1",
                Arc::new(make_ns_swap("SWAP-1", "NS-1")),
                1.0,
                PositionUnit::Units,
            )
            .expect("position 1"),
        )
        .position(
            Position::new(
                "SWAP-2",
                DUMMY_ENTITY_ID,
                "SWAP-2",
                Arc::new(make_ns_swap("SWAP-2", "NS-2")),
                0.0007,
                PositionUnit::Units,
            )
            .expect("position 2"),
        )
        .build()
        .expect("multi-ns portfolio");

    let multi_ns_result =
        portfolio_margin(&multi_ns_portfolio, &market, as_of, &FxHashMap::default())
            .expect("multi-ns portfolio margin");
    assert_eq!(multi_ns_result.by_netting_set.len(), 2);
    assert_eq!(multi_ns_result.by_csa.len(), 1);
    let shared_account = multi_ns_result
        .by_csa
        .get("CSA-SHARED-SIMM")
        .expect("shared SIMM CSA");
    assert!(
        shared_account.required_collateral.amount_decimal()
            > shared_account.gross_initial_margin.amount_decimal(),
        "multi-NS SIMM CSA must exercise <=0.5 ULP f64 round-up: gross={}, required={}",
        shared_account.gross_initial_margin.amount_decimal(),
        shared_account.required_collateral.amount_decimal()
    );
    assert_roundtrip_value(&multi_ns_result);

    // 3. Genuine tamper: required_collateral = gross_initial_margin + $0.01 must be rejected.
    let base_result = mpor_20_result.expect("mpor 20 result");
    let base_account = base_result
        .by_csa
        .get("CSA-SCHED-20")
        .expect("CSA-SCHED-20");
    let tampered_required = base_account
        .gross_initial_margin
        .checked_add(Money::from_decimal_str("0.01", Currency::USD).expect("one cent"))
        .expect("gross + 0.01");
    let mut json = serde_json::to_value(&base_result).expect("serialize");
    let tampered_val = serde_json::to_value(tampered_required).expect("serialize tampered");
    json["by_csa"]["CSA-SCHED-20"]["required_collateral"] = tampered_val.clone();
    json["by_csa"]["CSA-SCHED-20"]["transfer"] = tampered_val.clone();
    json["total_required_im_collateral"] = tampered_val.clone();
    json["total_im_transfer"] = tampered_val.clone();
    if base_account.segregated {
        json["total_segregated_im"] = tampered_val;
    }
    let err = serde_json::from_value::<PortfolioMarginResult>(json)
        .expect_err("required_collateral = gross + $0.01 tamper must be rejected");
    assert!(
        err.to_string()
            .contains("Invalid IM collateral transfer or target"),
        "unexpected error: {err}"
    );

    // 4. Sub-ULP tamper: required_collateral = 1e16 + $0.01 when gross = 1e16 (exact in f64)
    //    must also be rejected because Money::new(gross.amount(), USD) == 1e16 != 1e16 + 0.01.
    let exact_1e16 = Money::from_decimal_str("10000000000000000", Currency::USD).expect("1e16");
    let tampered_1e16 =
        Money::from_decimal_str("10000000000000000.01", Currency::USD).expect("1e16 + 0.01");
    let valid_1e16 = single_csa_portfolio_result(
        "CSA-SUBULP",
        ImCollateralResult {
            gross_initial_margin: exact_1e16,
            required_collateral: exact_1e16,
            current_collateral: Money::zero(Currency::USD),
            transfer: exact_1e16,
            segregated: true,
        },
    );
    let mut subulp_json = serde_json::to_value(&valid_1e16).expect("serialize");
    let tampered_1e16_val = serde_json::to_value(tampered_1e16).expect("serialize tampered");
    subulp_json["by_csa"]["CSA-SUBULP"]["required_collateral"] = tampered_1e16_val.clone();
    subulp_json["by_csa"]["CSA-SUBULP"]["transfer"] = tampered_1e16_val.clone();
    subulp_json["total_required_im_collateral"] = tampered_1e16_val.clone();
    subulp_json["total_im_transfer"] = tampered_1e16_val.clone();
    subulp_json["total_segregated_im"] = tampered_1e16_val;
    let subulp_err = serde_json::from_value::<PortfolioMarginResult>(subulp_json)
        .expect_err("sub-ULP required_collateral tamper at 1e16 must be rejected");
    assert!(
        subulp_err
            .to_string()
            .contains("Invalid IM collateral transfer or target"),
        "unexpected error: {subulp_err}"
    );
}
