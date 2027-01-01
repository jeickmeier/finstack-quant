//! External QuantLib parity for vanilla bond, IRS, and FX-forward pricing.
//!
//! Loads `valuations/quantlib_parity/bond_5pct_10y_usd.json` (written by
//! `uv run python -m goldens.generators.quantlib.generate --family attribution --product all`) and asserts:
//!
//! - finstack `Bond::value()` matches QL `bond.NPV()` at T₀ and T₁ within $0.05
//!   on a $100 face (≈ 5 bp).
//! - finstack registered DV01 (parallel 1bp rate shifts) is
//!   within 2% of QL's DV01.
//!
//! Convention alignment: the fixture is generated with 30/360 BondBasis,
//! semi-annual, 2 settlement days — the defaults of finstack-quant's `Bond::fixed`
//! factory. No special builder calls are required on the Rust side.
//!
//! Companion attribution parity (carry + rates + residual via
//! `attribute_pnl_metrics_based`) lives in
//! `attribution.rs`; both tests
//! consume the same shared fixture so the underlying scenario stays in sync.

use serde::Deserialize;
use std::sync::Arc;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::{
    Compounding,
    interp::{ExtrapolationPolicy, InterpStyle},
};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fx::fx_forward::FxForward;
use finstack_quant_valuations::metrics::MetricId;

pub(super) fn load_fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let path = finstack_quant_goldens::data_path(&format!("valuations/quantlib_parity/{name}"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read fixture {path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse fixture {path:?}: {e}"))
}

pub(super) fn parse_iso_date(s: &str) -> Date {
    finstack_quant_core::dates::parse_iso_date(s).expect("ISO date")
}

/// Build a flat continuously-compounded discount curve at `rate`. Knot grid
/// spans 0..40y so the 10y bond is well within bounds.
fn flat_discount_curve(id: &str, base: Date, rate: f64) -> DiscountCurve {
    let pillars = [
        0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0, 40.0,
    ]
    .map(|t| (t, rate));
    DiscountCurve::from_zero_rates(
        id,
        base,
        &pillars,
        Compounding::Continuous,
        DayCount::Thirty360,
        InterpStyle::Linear,
        ExtrapolationPolicy::Extend,
    )
    .expect("flat discount curve construction")
}

#[derive(Debug, Deserialize)]
struct BondFixture {
    instrument: String,
    currency: String,
    spec: BondSpec,
    scenario: BondScenario,
    quantlib: BondQuantlib,
}

#[derive(Debug, Deserialize)]
struct BondSpec {
    issue_date: String,
    maturity_date: String,
    face_amount: f64,
    coupon_rate: f64,
}

#[derive(Debug, Deserialize)]
struct BondScenario {
    t0: String,
    t1: String,
    rate_t0: f64,
    rate_t1: f64,
}

#[derive(Debug, Deserialize)]
struct BondQuantlib {
    t0: BondQlSnapshot,
    t1: BondQlSnapshot,
}

#[derive(Debug, Deserialize)]
struct BondQlSnapshot {
    npv: f64,
    #[serde(default)]
    dv01: Option<f64>,
}

/// Tolerance on bond NPV (USD per $100 face) — generous enough to absorb
/// minor flat-curve interpolation differences between QL and finstack, tight
/// enough to catch real pricing bugs.
const BOND_NPV_TOLERANCE: f64 = 0.05;
/// Tolerance on bond DV01 (relative to QL's value).
const BOND_DV01_REL_TOLERANCE: f64 = 0.02;

#[test]
fn external_quantlib_parity_vanilla_bond_npv_and_dv01() {
    let fixture: BondFixture = load_fixture("bond_5pct_10y_usd.json");
    assert_eq!(fixture.instrument, "FixedRateBond");
    assert_eq!(fixture.currency, "USD");

    let t0 = parse_iso_date(&fixture.scenario.t0);
    let t1 = parse_iso_date(&fixture.scenario.t1);
    let issue = parse_iso_date(&fixture.spec.issue_date);
    let maturity = parse_iso_date(&fixture.spec.maturity_date);

    // Explicit conventions matching the fixture's QuantLib setup:
    // 30/360 BondBasis, semi-annual, Following, USNY, ShortFront, 1 settlement day.
    let bond = Bond::builder()
        .id("QL-PARITY-BOND".into())
        .notional(Money::new(fixture.spec.face_amount, Currency::USD).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: finstack_quant_core::decimal::f64_to_decimal(fixture.spec.coupon_rate)
                        .expect("valid rate fixture"),
                    schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                            day_count: finstack_quant_core::dates::DayCount::Thirty360,
                            business_day_convention:
                                finstack_quant_core::dates::BusinessDayConvention::Following,
                            calendar_id: Some("usny".into()),
                            stub: finstack_quant_core::dates::StubKind::ShortFront,
                            grid: finstack_quant_core::dates::GridMode::Natural,
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )
                    .expect("schedule params"),
                },
            ),
        )
        .discount_curve_id("USD-OIS".into())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                ..Default::default()
            },
        )
        .build()
        .expect("Bond::builder");
    let instrument: Arc<dyn Instrument> = Arc::new(bond);

    let market_t0 = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", t0, fixture.scenario.rate_t0))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", t1, fixture.scenario.rate_t1))
        .expect("insert market curve");

    // NPV parity at both dates.
    let pv_t0 = instrument.value(&market_t0, t0).expect("value t0");
    let pv_t1 = instrument.value(&market_t1, t1).expect("value t1");

    let dt0 = (pv_t0.amount() - fixture.quantlib.t0.npv).abs();
    let dt1 = (pv_t1.amount() - fixture.quantlib.t1.npv).abs();
    assert!(
        dt0 < BOND_NPV_TOLERANCE,
        "T0 NPV parity: finstack={}, quantlib={}, diff={} > tol {}",
        pv_t0.amount(),
        fixture.quantlib.t0.npv,
        dt0,
        BOND_NPV_TOLERANCE
    );
    assert!(
        dt1 < BOND_NPV_TOLERANCE,
        "T1 NPV parity: finstack={}, quantlib={}, diff={} > tol {}",
        pv_t1.amount(),
        fixture.quantlib.t1.npv,
        dt1,
        BOND_NPV_TOLERANCE
    );

    let ql_dv01 = fixture
        .quantlib
        .t0
        .dv01
        .expect("QuantLib T0 DV01 in USD per bp");
    let result = instrument
        .price_with_metrics(&market_t0, t0, &[MetricId::Dv01], Default::default())
        .expect("production DV01");
    let finstack_dv01 = result.get_measures()["dv01"];
    let rel = ((finstack_dv01 - ql_dv01) / ql_dv01).abs();
    assert!(
        rel < BOND_DV01_REL_TOLERANCE,
        "BOND DV01 parity: finstack={finstack_dv01}, quantlib={ql_dv01}, rel_diff={rel}"
    );
}

// IRS parity

#[derive(Debug, Deserialize)]
struct IrsFixture {
    instrument: String,
    currency: String,
    spec: IrsSpec,
    scenario: IrsScenario,
    quantlib: IrsQuantlib,
}

#[derive(Debug, Deserialize)]
struct IrsSpec {
    settlement_date: String,
    maturity_date: String,
    notional: f64,
    fixed_rate: f64,
}

#[derive(Debug, Deserialize)]
struct IrsScenario {
    t0: String,
    t1: String,
    rate_t0: f64,
    rate_t1: f64,
}

#[derive(Debug, Deserialize)]
struct IrsQuantlib {
    t0: IrsQlSnapshot,
    t1: IrsQlSnapshot,
}

#[derive(Debug, Deserialize)]
struct IrsQlSnapshot {
    npv: f64,
    #[serde(default)]
    dv01: Option<f64>,
}

fn flat_irs_discount_curve(id: &str, base: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        id,
        base,
        &[(40.0, rate)],
        Compounding::Continuous,
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("flat IRS discount curve construction")
}

fn flat_forward_curve(id: &str, base: Date, rate: f64) -> ForwardCurve {
    ForwardCurve::flat(id, base, rate, DayCount::Act360).expect("flat forward curve construction")
}

fn irs_market(as_of: Date, rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_irs_discount_curve("USD-OIS", as_of, rate))
        .expect("insert market curve")
        .insert(flat_forward_curve("USD-SOFR-3M", as_of, rate))
        .expect("insert market curve")
}

/// Build a vanilla USD payer IRS matching the QL fixture spec.
pub(super) fn payer_swap(
    notional: f64,
    fixed_rate: f64,
    start: Date,
    end: Date,
) -> finstack_quant_valuations::instruments::rates::irs::InterestRateSwap {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount as DC, StubKind, Tenor};
    use finstack_quant_core::decimal::f64_to_decimal;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations::instruments::PayReceive;
    use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
    use finstack_quant_valuations::instruments::rates::{FixedLegSpec, FloatLegSpec};
    use rust_decimal::Decimal;

    let fixed = FixedLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        rate: f64_to_decimal(fixed_rate).expect("fixed rate decimal"),
        frequency: Tenor::semi_annual(),
        day_count: DC::Thirty360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::None,
        start,
        end,

        payment_lag_days: 0,
        end_of_month: false,
    };
    let float = FloatLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        spread_bp: Decimal::ZERO,
        frequency: Tenor::quarterly(),
        day_count: DC::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        start,
        end,
        compounding: FloatingLegCompounding::Simple,
        payment_lag_days: 0,
        end_of_month: false,
    };
    let swap = InterestRateSwap::builder()
        .id(InstrumentId::new("QL-PARITY-IRS"))
        .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
        .side(PayReceive::Pay)
        .fixed_leg(fixed)
        .float_leg(float)
        .build()
        .expect("InterestRateSwap::builder");
    swap.validate().expect("IRS validate");
    swap
}

/// IRS NPV tolerance (USD on a $10M notional, ≈0.15% of notional).
///
/// QL `MakeVanillaSwap` uses `Backward` date generation with a short front
/// stub by default and `USDLibor3M` fixings (Act/360, 2-day fixing lag);
/// `payer_swap` uses `StubKind::None` and projects the
/// float leg purely from the `USD-SOFR-3M` forward curve. Even at matching
/// effective/maturity dates, the schedule's first coupon length differs
/// slightly, and the projected float rate at each coupon shows a small offset
/// from QL's index-fixing projection. For a flat curve at 5% the cumulative
/// drift is ~$10K on $10M notional (≈2% of NPV) — small enough to confirm
/// finstack-quant's IRS pricer agrees with QL in approach but too large to assert
/// tight parity without bespoke schedule matching.
const IRS_NPV_TOLERANCE_USD: f64 = 15_000.0;
/// Relative tolerance on IRS DV01 (less stringent than bond DV01 — schedule
/// differences propagate through both the level and the sensitivity). The
/// same root cause as `IRS_NPV_TOLERANCE_USD` documented above.
const IRS_DV01_REL_TOLERANCE: f64 = 0.05;

#[test]
fn external_quantlib_parity_vanilla_irs_npv_and_dv01() {
    let fixture: IrsFixture = load_fixture("irs_5y_usd.json");
    assert_eq!(fixture.instrument, "VanillaSwap");
    assert_eq!(fixture.currency, "USD");

    let t0 = parse_iso_date(&fixture.scenario.t0);
    let t1 = parse_iso_date(&fixture.scenario.t1);
    // Use QL's spot-start convention: effective = T+2, maturity = effective+5y.
    // Pricing dates remain T0/T1; the schedule starts 2 business days later.
    let settlement = parse_iso_date(&fixture.spec.settlement_date);
    let end = parse_iso_date(&fixture.spec.maturity_date);

    let swap = payer_swap(
        fixture.spec.notional,
        fixture.spec.fixed_rate,
        settlement,
        end,
    );
    let instrument: Arc<dyn Instrument> = Arc::new(swap);

    let market_t0 = irs_market(t0, fixture.scenario.rate_t0);
    let market_t1 = irs_market(t1, fixture.scenario.rate_t1);

    let pv_t0 = instrument.value(&market_t0, t0).expect("value t0");
    let pv_t1 = instrument.value(&market_t1, t1).expect("value t1");

    let dt0 = (pv_t0.amount() - fixture.quantlib.t0.npv).abs();
    let dt1 = (pv_t1.amount() - fixture.quantlib.t1.npv).abs();
    assert!(
        dt0 < IRS_NPV_TOLERANCE_USD,
        "IRS T0 NPV: finstack={}, quantlib={}, diff={} > tol {}",
        pv_t0.amount(),
        fixture.quantlib.t0.npv,
        dt0,
        IRS_NPV_TOLERANCE_USD
    );
    assert!(
        dt1 < IRS_NPV_TOLERANCE_USD,
        "IRS T1 NPV: finstack={}, quantlib={}, diff={} > tol {}",
        pv_t1.amount(),
        fixture.quantlib.t1.npv,
        dt1,
        IRS_NPV_TOLERANCE_USD
    );

    let ql_dv01 = fixture
        .quantlib
        .t0
        .dv01
        .expect("QuantLib T0 DV01 in USD per bp");
    let result = instrument
        .price_with_metrics(&market_t0, t0, &[MetricId::Dv01], Default::default())
        .expect("production DV01");
    let finstack_dv01 = result.get_measures()["dv01"];
    let rel = ((finstack_dv01 - ql_dv01) / ql_dv01).abs();
    assert!(
        rel < IRS_DV01_REL_TOLERANCE,
        "IRS DV01 parity: finstack={finstack_dv01}, quantlib={ql_dv01}, rel_diff={rel}"
    );
}

// FX-forward parity

#[derive(Debug, Deserialize)]
struct FxForwardFixture {
    instrument: String,
    currency: String,
    spec: FxForwardSpec,
    scenario: FxForwardScenario,
    quantlib: FxForwardQuantlib,
}

#[derive(Debug, Deserialize)]
struct FxForwardSpec {
    base_currency: String,
    quote_currency: String,
    notional_base_currency: f64,
    maturity_date: String,
    strike: f64,
}

#[derive(Debug, Deserialize)]
struct FxForwardScenario {
    t0: String,
    t1: String,
    spot_t0: f64,
    spot_t1: f64,
    r_usd_t0: f64,
    r_usd_t1: f64,
    r_eur_t0: f64,
    r_eur_t1: f64,
}

#[derive(Debug, Deserialize)]
struct FxForwardQuantlib {
    t0: FxForwardQlSnapshot,
    t1: FxForwardQlSnapshot,
}

#[derive(Debug, Deserialize)]
struct FxForwardQlSnapshot {
    npv_usd: f64,
}

fn fx_market(as_of: Date, usd_rate: f64, eur_rate: f64, spot_eur_usd: f64) -> MarketContext {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot_eur_usd)])
        .expect("EUR/USD spot");
    MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", as_of, usd_rate))
        .expect("insert market curve")
        .insert(flat_discount_curve("EUR-OIS", as_of, eur_rate))
        .expect("insert market curve")
        .insert_fx(FxMatrix::new(provider, None))
}

/// FX-forward NPV tolerance (USD on a $1M EUR notional).
const FX_FORWARD_NPV_TOLERANCE_USD: f64 = 5.0;

#[test]
fn external_quantlib_parity_fx_forward_npv() {
    let fixture: FxForwardFixture = load_fixture("fx_forward_1y_eurusd.json");
    assert_eq!(fixture.instrument, "FxForward");
    assert_eq!(fixture.currency, "USD");
    assert_eq!(fixture.spec.base_currency, "EUR");
    assert_eq!(fixture.spec.quote_currency, "USD");

    let t0 = parse_iso_date(&fixture.scenario.t0);
    let t1 = parse_iso_date(&fixture.scenario.t1);
    let maturity = parse_iso_date(&fixture.spec.maturity_date);

    let forward = FxForward::builder()
        .spot_basis(finstack_quant_valuations::instruments::fx::FxSpotBasis::Cash)
        .id(finstack_quant_core::types::InstrumentId::new(
            "QL-PARITY-EURUSD",
        ))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .maturity(maturity)
        .notional(
            Money::new(fixture.spec.notional_base_currency, Currency::EUR)
                .expect("valid money fixture"),
        )
        .domestic_discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(finstack_quant_core::types::CurveId::new("EUR-OIS"))
        .contract_rate(fixture.spec.strike)
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("FxForward::builder");
    let instrument: Arc<dyn Instrument> = Arc::new(forward);

    let market_t0 = fx_market(
        t0,
        fixture.scenario.r_usd_t0,
        fixture.scenario.r_eur_t0,
        fixture.scenario.spot_t0,
    );
    let market_t1 = fx_market(
        t1,
        fixture.scenario.r_usd_t1,
        fixture.scenario.r_eur_t1,
        fixture.scenario.spot_t1,
    );

    let pv_t0 = instrument.value(&market_t0, t0).expect("value t0");
    let pv_t1 = instrument.value(&market_t1, t1).expect("value t1");
    assert_eq!(pv_t0.currency(), Currency::USD);

    let dt0 = (pv_t0.amount() - fixture.quantlib.t0.npv_usd).abs();
    let dt1 = (pv_t1.amount() - fixture.quantlib.t1.npv_usd).abs();
    assert!(
        dt0 < FX_FORWARD_NPV_TOLERANCE_USD,
        "FX-forward T0 NPV: finstack={}, quantlib={}, diff={} > tol {}",
        pv_t0.amount(),
        fixture.quantlib.t0.npv_usd,
        dt0,
        FX_FORWARD_NPV_TOLERANCE_USD
    );
    assert!(
        dt1 < FX_FORWARD_NPV_TOLERANCE_USD,
        "FX-forward T1 NPV: finstack={}, quantlib={}, diff={} > tol {}",
        pv_t1.amount(),
        fixture.quantlib.t1.npv_usd,
        dt1,
        FX_FORWARD_NPV_TOLERANCE_USD
    );
}
