//! Quote-convention parity tests for NDF Fx01 via the shared
//! `GenericFx01Calculator`.
//!
//! For CNY 10m at 7.25 CNY per USD with 91 days to settlement, the
//! foreign leg discounted on the Hagan-West curve gives the same USD
//! sensitivity per 1% appreciation in either quotation convention.

use crate::NdfQuoteConvention;
use crate::ndf::Ndf;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use std::sync::Arc;
use time::Month;

fn curves(as_of: Date) -> MarketContext {
    let usd_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (0.5, 0.9753), (1.0, 0.9512)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd curve");
    let cny_curve = DiscountCurve::builder("CNY-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (0.5, 0.9876), (1.0, 0.9753)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("cny curve");
    MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(cny_curve)
        .expect("insert market curve")
}

fn market_with_quote(as_of: Date, from: Currency, to: Currency, rate: f64) -> MarketContext {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(from, to, rate)])
        .expect("valid rate");
    curves(as_of).insert_fx(FxMatrix::new(provider, None))
}

fn fx01_of(ndf: &Ndf, market: &MarketContext, as_of: Date) -> f64 {
    ndf.price_with_metrics(market, as_of, &[MetricId::Fx01], Default::default())
        .expect("NDF price and spot risk")
        .metric(MetricId::Fx01)
        .expect("FX01")
}

const FX01_USD: f64 = 13_707.624_509_975_405;

#[test]
fn ndf_fx01_settlement_per_base() {
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("date");
    let fixing = Date::from_calendar_date(2024, Month::April, 13).expect("date");
    let maturity = Date::from_calendar_date(2024, Month::April, 15).expect("date");

    // SettlementPerBase: contract_rate and spot quoted as USD per CNY.
    let spb_spot = 0.137_931_034_482_758_62;
    let base_market = market_with_quote(as_of, Currency::CNY, Currency::USD, spb_spot);
    let ndf = Ndf::builder()
        .id(InstrumentId::new("USDCNY-NDF-SPB"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(fixing)
        .maturity(maturity)
        .notional(Money::from((10000000_i64, Currency::CNY)))
        .contract_rate(0.136_986_301_369_863)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id_opt(Some(CurveId::new("CNY-OIS")))
        .quote_convention(NdfQuoteConvention::SettlementPerBase)
        .attributes(Attributes::new())
        .build()
        .expect("ndf");

    let fx01 = fx01_of(&ndf, &base_market, as_of);
    assert!((fx01 - FX01_USD).abs() < 1e-6 * FX01_USD, "FX01 {fx01}");
}

#[test]
fn ndf_fx01_base_per_settlement() {
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("date");
    let fixing = Date::from_calendar_date(2024, Month::April, 13).expect("date");
    let maturity = Date::from_calendar_date(2024, Month::April, 15).expect("date");

    let bp_spot = 7.25_f64;
    let base_market = market_with_quote(as_of, Currency::USD, Currency::CNY, bp_spot);
    let ndf = Ndf::builder()
        .id(InstrumentId::new("USDCNY-NDF-BPS"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(fixing)
        .maturity(maturity)
        .notional(Money::from((10000000_i64, Currency::CNY)))
        .contract_rate(7.30)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id_opt(Some(CurveId::new("CNY-OIS")))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .attributes(Attributes::new())
        .build()
        .expect("ndf");

    let fx01 = fx01_of(&ndf, &base_market, as_of);
    assert!((fx01 - FX01_USD).abs() < 1e-6 * FX01_USD, "FX01 {fx01}");
    // A fixing recorded later does not settle the contract before its date.
    let mut recorded = ndf.clone();
    recorded.observed_fixing = Some(7.40);
    assert_eq!(fx01_of(&recorded, &base_market, as_of), fx01);
    let mut reciprocal = ndf.clone();
    reciprocal.quote_convention = NdfQuoteConvention::SettlementPerBase;
    reciprocal.contract_rate = 0.136_986_301_369_863;
    assert!((fx01_of(&reciprocal, &base_market, as_of) - fx01).abs() < 1e-8);
    assert!(
        (reciprocal
            .value(&base_market, as_of)
            .expect("reciprocal PV")
            .amount()
            - ndf.value(&base_market, as_of).expect("inverse PV").amount())
        .abs()
            < 1e-8
    );
}

/// Post-fixing NDFs are not sensitive to spot — Fx01 must be exactly 0.
#[test]
fn ndf_fx01_post_fixing_is_zero() {
    let as_of = Date::from_calendar_date(2024, Month::April, 14).expect("date");
    let fixing = Date::from_calendar_date(2024, Month::April, 13).expect("date");
    let maturity = Date::from_calendar_date(2024, Month::April, 15).expect("date");

    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::CNY, Currency::USD, 0.137_931_034_482_758_62)])
        .expect("spot quote");
    let market = MarketContext::new()
        .insert_fx(FxMatrix::new(provider, None))
        .insert(
            DiscountCurve::flat(
                "USD-OIS",
                as_of,
                0.05,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("discount curve"),
        )
        .expect("insert curve");

    let ndf = Ndf::builder()
        .id(InstrumentId::new("USDCNY-NDF-POST"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(fixing)
        .maturity(maturity)
        .notional(Money::from((10000000_i64, Currency::CNY)))
        .contract_rate(0.136_986_301_369_863)
        .observed_fixing_opt(Some(0.137_362_637_362_637_35))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id_opt(Some(CurveId::new("CNY-OIS")))
        .quote_convention(NdfQuoteConvention::SettlementPerBase)
        .attributes(Attributes::new())
        .build()
        .expect("ndf");

    // Offline cash settlement of CNY 10m at the observed fixing less the
    // contracted USD per CNY, discounted for one ACT/365F day at 5%.
    let pv = ndf.value(&market, as_of).expect("fixed and unpaid");
    assert!((pv.amount() - 3_762.844_434_294_755).abs() < 1e-8);
    let fx01 = fx01_of(&ndf, &market, as_of);
    assert_eq!(fx01, 0.0, "post-fixing NDF must have zero Fx01, got {fx01}");
}

#[test]
fn ndf_fx01_honors_information_date_for_quoted_override() {
    let as_of_before = Date::from_calendar_date(2024, Month::April, 12).expect("date");
    let fixing = Date::from_calendar_date(2024, Month::April, 13).expect("date");
    let maturity = Date::from_calendar_date(2024, Month::April, 15).expect("date");

    let ndf = Ndf::builder()
        .id(InstrumentId::new("USDCNY-INFO-CUT"))
        .base_currency(Currency::CNY)
        .settlement_currency(Currency::USD)
        .fixing_date(fixing)
        .maturity(maturity)
        .notional(Money::from((700_000_i64, Currency::CNY)))
        .contract_rate(7.25)
        .quoted_forward_opt(Some(7.0))
        .observed_fixing_opt(Some(7.10))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .quote_convention(NdfQuoteConvention::BasePerSettlement)
        .build()
        .expect("ndf");

    // Before fixing date with default information cut (known = as_of_before < fixing),
    // observed_fixing is not yet known so quoted_forward MUST be bumped by FX01.
    let market_pending = curves(as_of_before);
    let fx01_pending = fx01_of(&ndf, &market_pending, as_of_before);
    assert!(
        fx01_pending > 900.0,
        "pending fixing must bump quoted_forward, got {fx01_pending}"
    );

    // Before fixing date with fixings_known_through == fixing (known >= fixing),
    // observed_fixing IS already known under the information cut, so FX01 MUST be 0.
    let market_known = curves(as_of_before).with_fixings_known_through(fixing);
    let fx01_known = fx01_of(&ndf, &market_known, as_of_before);
    assert_eq!(
        fx01_known, 0.0,
        "known fixing under active info cut must yield zero FX01, got {fx01_known}"
    );
}
