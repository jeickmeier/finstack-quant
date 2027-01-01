use super::types::{Ndf, NdfFixingSource};
use crate::NdfQuoteConvention;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use std::sync::Arc;
use time::Month;

#[test]
fn test_ndf_with_fixing_rate_rejects_non_positive() {
    let err = Ndf::example()
        .expect("example")
        .with_observed_fixing(0.0)
        .expect_err("zero rate should fail");
    assert!(err.to_string().contains("observed_fixing"));

    let err = Ndf::example()
        .expect("example")
        .with_observed_fixing(f64::NAN)
        .expect_err("NaN rate should fail");
    assert!(err.to_string().contains("observed_fixing"));
}

#[test]
fn test_ndf_serde_rejects_invalid_contract_rate() {
    let ndf = Ndf::example().expect("example");
    let mut json = serde_json::to_value(&ndf).expect("serialize");
    json["contract_rate"] = serde_json::json!(0.0);

    let err = serde_json::from_value::<Ndf>(json)
        .expect_err("invalid contract_rate should fail during deserialization");
    assert!(
        err.to_string().contains("contract_rate"),
        "error should mention contract_rate: {}",
        err
    );
}

#[test]
fn test_ndf_quote_convention_with_builder() {
    let ndf = Ndf::builder()
        .id(InstrumentId::new("TEST-NDF"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(0.138) // USD per CNY
        .quote_convention(NdfQuoteConvention::SettlementPerBase)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    assert_eq!(ndf.quote_convention, NdfQuoteConvention::SettlementPerBase);
}

#[test]
fn test_ndf_quote_convention_display_and_parse() {
    let bp = NdfQuoteConvention::BasePerSettlement;
    let spb = NdfQuoteConvention::SettlementPerBase;

    assert_eq!(bp.to_string(), "base_per_settlement");
    assert_eq!(spb.to_string(), "settlement_per_base");

    assert_eq!(
        "base_per_settlement"
            .parse::<NdfQuoteConvention>()
            .expect("valid convention"),
        NdfQuoteConvention::BasePerSettlement
    );
    assert_eq!(
        "settlement_per_base"
            .parse::<NdfQuoteConvention>()
            .expect("valid convention"),
        NdfQuoteConvention::SettlementPerBase
    );
    assert!("bp".parse::<NdfQuoteConvention>().is_err());
    assert!("spb".parse::<NdfQuoteConvention>().is_err());
}

#[test]
fn test_ndf_base_per_settlement_settlement_formula() {
    let mut ndf = Ndf::example().expect("example");
    ndf.contract_rate = 7.25;
    ndf.observed_fixing = Some(7.30);
    // Long 10m CNY loses USD value on the five-cent depreciation.
    let expected = -9_447.331_128_956_07;
    let settlement = ndf
        .settlement_amount(&MarketContext::new(), ndf.fixing_date)
        .expect("settlement");
    assert!((settlement - expected).abs() < 1e-8);
}

#[test]
fn test_ndf_short_position_reverses_settlement_sign() {
    let mut ndf = Ndf::example().expect("example");
    ndf.contract_rate = 7.25;
    ndf.observed_fixing = Some(7.30);
    ndf.position = finstack_quant_valuations_core::instruments::Position::Short;
    let expected = 9_447.331_128_956_07;
    let settlement = ndf
        .settlement_amount(&MarketContext::new(), ndf.fixing_date)
        .expect("settlement");
    assert!((settlement - expected).abs() < 1e-8);
}

#[test]
fn test_ndf_settlement_per_base_settlement_formula() {
    let mut ndf = Ndf::example().expect("example");
    ndf.quote_convention = NdfQuoteConvention::SettlementPerBase;
    ndf.contract_rate = 0.138;
    ndf.observed_fixing = Some(0.140);
    let settlement = ndf
        .settlement_amount(&MarketContext::new(), ndf.fixing_date)
        .expect("settlement");
    assert!((settlement - 20_000.0).abs() < 1e-8);
}

#[test]
fn ndf_adr_independent_benchmark_value_date_and_same_day_checks() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};

    // Independent numerical check #2 from ndf-fixing-settlement.md:
    // Cash FX 0.20 settlement/base, notional 1,000, strike 0.19;
    // base/settlement DF pairs: (.98,.99) at fixing, (.96,.98) at benchmark value date,
    // (.90,.95) at payment.
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let fixing = Date::from_calendar_date(2025, Month::March, 1).expect("date");
    let bench = Date::from_calendar_date(2025, Month::March, 5).expect("date");
    let payment = Date::from_calendar_date(2025, Month::April, 1).expect("date");
    let tf = DayCount::Act365F
        .year_fraction(as_of, fixing, Default::default())
        .expect("tf");
    let tb = DayCount::Act365F
        .year_fraction(as_of, bench, Default::default())
        .expect("tb");
    let tp = DayCount::Act365F
        .year_fraction(as_of, payment, Default::default())
        .expect("tp");

    let dom = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (tf, 0.99), (tb, 0.98), (tp, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("dom");
    let foreign = DiscountCurve::builder("BRL-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (tf, 0.98), (tb, 0.96), (tp, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("for");
    let market = MarketContext::new()
        .insert(dom)
        .expect("insert dom")
        .insert(foreign)
        .expect("insert for");

    let base_ndf = Ndf::builder()
        .id(InstrumentId::new("BRLUSD-BENCH"))
        .base_currency(Currency::BRL)
        .settlement_currency(Currency::USD)
        .fixing_date(fixing)
        .maturity(payment)
        .benchmark_value_date_opt(Some(bench))
        .notional(Money::from((1_000_i64, Currency::BRL)))
        .contract_rate(0.19)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id_opt(Some(CurveId::new("BRL-OIS")))
        .quote_convention(NdfQuoteConvention::SettlementPerBase)
        .quoted_spot_opt(Some(0.20))
        .build()
        .expect("ndf");

    let pv_bench = base_ndf.value(&market, as_of).expect("bench pv").amount();
    assert!(
        (pv_bench - 5.622_448_979_592).abs() < 1e-9,
        "pv_bench={pv_bench}"
    );

    let mut ndf_fix = base_ndf.clone();
    ndf_fix.benchmark_value_date = Some(fixing);
    let pv_fix = ndf_fix.value(&market, as_of).expect("fix pv").amount();
    assert!((pv_fix - 7.580_808_080_808).abs() < 1e-9, "pv_fix={pv_fix}");

    let mut ndf_pay = base_ndf.clone();
    ndf_pay.benchmark_value_date = None;
    let pv_pay = ndf_pay.value(&market, as_of).expect("pay pv").amount();
    assert!((pv_pay - (-0.50)).abs() < 1e-9, "pv_pay={pv_pay}");

    // Same-day settlement cut: clean close returns 0, Pending includes at factor 1.
    let mut fixed = base_ndf;
    fixed.observed_fixing = Some(0.25);
    assert_eq!(
        fixed
            .value(&MarketContext::new(), payment)
            .expect("clean close")
            .amount(),
        0.0
    );
    fixed.payment_status = Some(PaymentDisposition::Pending);
    let entitled = fixed
        .value(&MarketContext::new(), payment)
        .expect("entitled")
        .amount();
    assert!((entitled - 60.0).abs() < 1e-12, "entitled={entitled}");
}

#[test]
fn test_ndf_past_fixing_without_rate_errors() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Instrument;

    // Create a simple market context
    let as_of = Date::from_calendar_date(2025, Month::March, 14).expect("valid date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should build");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    // Create an NDF that's past fixing date but without observed_fixing
    let ndf = Ndf::builder()
        .id(InstrumentId::new("TEST-NDF"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(7.25)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    // value() should error because we're past fixing date without a fixing rate
    let result = ndf.value(&market, as_of);
    assert!(
        result.is_err(),
        "Should error when past fixing without rate"
    );
    let err_msg = result.expect_err("expected an error").to_string();
    assert!(
        err_msg.contains("past fixing date"),
        "Error should mention past fixing date: {}",
        err_msg
    );
}

#[test]
fn test_ndf_fixing_source_enum_display_and_parse() {
    // Test display
    assert_eq!(NdfFixingSource::Pboc.to_string(), "pboc");
    assert_eq!(NdfFixingSource::Cnhfix.to_string(), "cnhfix");
    assert_eq!(NdfFixingSource::Rbi.to_string(), "rbi");
    assert_eq!(NdfFixingSource::Kftc.to_string(), "kftc");
    assert_eq!(NdfFixingSource::Ptax.to_string(), "ptax");

    // Test parse
    assert_eq!(
        "pboc".parse::<NdfFixingSource>().expect("valid source"),
        NdfFixingSource::Pboc
    );
    assert_eq!(
        "cnhfix".parse::<NdfFixingSource>().expect("valid source"),
        NdfFixingSource::Cnhfix
    );
    // schema-rejection-test: retired upper-case values "PBOC", "CNHFIX", "PHP_BVAL", "OTHER".
    for retired in [
        "cnh_fix", "CNH_FIX", "PHPBVAL", "BVAL", "PDEX", "PBOC", "CNHFIX", "PHP_BVAL", "OTHER",
    ] {
        assert!(retired.parse::<NdfFixingSource>().is_err());
        assert!(serde_json::from_str::<NdfFixingSource>(&format!("\"{retired}\"")).is_err());
    }
    assert_eq!(
        "rbi".parse::<NdfFixingSource>().expect("valid source"),
        NdfFixingSource::Rbi
    );
}

#[test]
fn test_ndf_fixing_source_typical_currency() {
    assert_eq!(
        NdfFixingSource::Pboc.typical_currency(),
        Some(Currency::CNY)
    );
    // CNHFIX maps to CNY (offshore CNY uses same currency code in most systems)
    assert_eq!(
        NdfFixingSource::Cnhfix.typical_currency(),
        Some(Currency::CNY)
    );
    assert_eq!(NdfFixingSource::Rbi.typical_currency(), Some(Currency::INR));
    assert_eq!(
        NdfFixingSource::Kftc.typical_currency(),
        Some(Currency::KRW)
    );
    assert_eq!(
        NdfFixingSource::Ptax.typical_currency(),
        Some(Currency::BRL)
    );
    assert_eq!(NdfFixingSource::Other.typical_currency(), None);
}

#[test]
fn test_ndf_validate_fixing_source_valid() {
    let ndf = Ndf::builder()
        .id(InstrumentId::new("USDCNY"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(7.25)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .fixing_source_opt(Some(NdfFixingSource::Pboc))
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    // CNY with PBOC is valid
    assert!(ndf.validate_fixing_source().is_ok());
}

#[test]
fn test_ndf_validate_fixing_source_mismatch_errors() {
    let err = Ndf::builder()
        .id(InstrumentId::new("USDINR"))
        .base_currency(Currency::INR)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::INR)))
        .contract_rate(83.50)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .fixing_source_opt(Some(NdfFixingSource::Pboc)) // Wrong! PBOC is for CNY
        .attributes(Attributes::new())
        .build()
        .expect_err("builder should reject fixing source mismatch");

    let err_msg = err.to_string();
    assert!(
        err_msg.contains("CNY") && err_msg.contains("INR"),
        "Error should mention currency mismatch: {}",
        err_msg
    );
}

#[test]
fn test_ndf_invalid_contract_rate_errors() {
    let err = Ndf::builder()
        .id(InstrumentId::new("USDCNY"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(0.0)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .attributes(Attributes::new())
        .build()
        .expect_err("builder should reject invalid contract rate");
    assert!(
        err.to_string().contains("contract_rate"),
        "error should mention contract_rate: {err}"
    );
}

#[test]
fn test_ndf_invalid_fixing_rate_errors() {
    let err = Ndf::builder()
        .id(InstrumentId::new("USDCNY"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2025, Month::March, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::March, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(7.25)
        .observed_fixing_opt(Some(f64::INFINITY))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .attributes(Attributes::new())
        .build()
        .expect_err("builder should reject invalid fixing rate");
    assert!(
        err.to_string().contains("observed_fixing"),
        "error should mention observed_fixing: {err}"
    );
}

#[test]
fn test_cashflow_provider_emits_post_fixing_settlement_flow() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = Date::from_calendar_date(2025, Month::March, 14).expect("valid date");
    let maturity = Date::from_calendar_date(2025, Month::March, 15).expect("valid date");
    let fixing_date = Date::from_calendar_date(2025, Month::March, 13).expect("valid date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let ndf = Ndf::builder()
        .id(InstrumentId::new("USDCNY-FIXED-CF"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(fixing_date)
        .maturity(maturity)
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(7.25)
        .observed_fixing_opt(Some(7.30))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .attributes(Attributes::new())
        .build()
        .expect("should build");

    let flows = ndf
        .get_settlements(&market, as_of, as_of, true)
        .expect("post-fixing contractual settlement should build");

    assert_eq!(flows.len(), 1, "fixed NDF should emit one settlement flow");
    assert_eq!(flows[0].0, maturity);
    assert_eq!(flows[0].1.currency(), Currency::USD);
    let schedule = ndf.cashflow_schedule(&market, as_of).unwrap();
    let cash = &schedule.get_flows()[0];
    assert_eq!(cash.get_kind(), CFKind::DerivativeSettlement);
    assert!(cash.get_kind().is_cash_settlement());
    assert!(!cash.get_kind().is_principal_like());
    assert_eq!(cash.get_principal_delta(), None);
    assert_eq!(cash.get_balance_date(), None);
    assert_eq!(
        schedule.get_meta().representation,
        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
    );
    assert!(schedule.get_opening().is_none());
    assert!(schedule.outstanding_at_dates(&[maturity]).is_err());
    // CNY weakens: the long-CNY settlement loses 10m * (1/7.30 - 1/7.25) USD.
    assert!((flows[0].1.amount() + 9_447.331_128_956_07).abs() < 1e-8);
}

fn create_test_market(as_of: Date) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};

    let usd_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (0.5, 0.9753), (1.0, 0.9512)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should build");

    let fx_provider = {
        let p = Arc::new(SimpleFxProvider::new());
        p.set_quotes(&[(Currency::CNY, Currency::USD, 7.25)])
            .expect("valid rate");
        p
    };
    let fx_matrix = FxMatrix::new(fx_provider, None);

    MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert_fx(fx_matrix)
}

/// The `fixing_date > maturity` guard runs via `validate_invariants()` in
/// `Instrument::value()`. `Ndf::validate` rejects this at construction, so
/// we mutate the field directly to reach the valuation path.
#[test]
fn test_ndf_value_rejects_fixing_after_maturity() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid date");
    let market = create_test_market(as_of);

    let mut ndf = Ndf::builder()
        .id(InstrumentId::new("TEST"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(Date::from_calendar_date(2024, Month::April, 13).expect("valid date"))
        .maturity(Date::from_calendar_date(2024, Month::April, 15).expect("valid date"))
        .notional(Money::from((10_000_000_i64, Currency::CNY)))
        .contract_rate(7.25)
        .quoted_forward_opt(Some(7.25))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .build()
        .expect("valid");

    // Directly bypass the builder validation to create a malformed NDF.
    ndf.maturity = Date::from_calendar_date(2024, Month::April, 12).expect("valid date");

    let err = ndf
        .value(&market, as_of)
        .expect_err("fixing_date after maturity must error");
    let msg = err.to_string();
    assert!(
        msg.contains("fixing_date") && msg.contains("maturity"),
        "error should mention the fixing/maturity ordering: {msg}"
    );
}

#[test]
fn test_cashflow_schedule_is_tagged_projected() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve should build");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let schedule = Ndf::example()
        .expect("example")
        .cashflow_schedule(&market, as_of)
        .expect("ndf schedule");

    assert_eq!(
        schedule.get_meta().representation,
        finstack_quant_cashflows::builder::CashflowRepresentation::Projected
    );
    use finstack_quant_valuations_core::instruments::Instrument;

    let ndf = Ndf::example().expect("example");
    assert_eq!(ndf.fx_exposure(), Some((Currency::CNY, Currency::USD)));
}
