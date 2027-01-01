//! Independent Python-verified numerical reference tests for bond pricing,
//! hazard-rate credit discounting, Moosmüller irregular schedules, Merton
//! cash-flow calibration, and deterministic rates-credit call exercise.
//!
//! All reference values in this module were computed offline with Python 3
//! (`decimal` at 50-digit precision / closed-form analytical formulas) outside
//! test execution, per ADR 0039.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::calibration::calibrate_parameter_to_market;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_valuations_fixed_income::{
    BondQuoteInput, CalibrationParameter, MertonMcCalibrationSpec, MertonMcConfig,
};
use time::macros::date;

struct UnadjustedBondParams<'a> {
    id: &'a str,
    notional: f64,
    currency: Currency,
    coupon_rate: f64,
    issue_date: Date,
    maturity: Date,
    stub: StubKind,
    compounding: Compounding,
    discount_curve_id: &'a str,
}

fn unadjusted_fixed_bond(p: UnadjustedBondParams<'_>) -> Bond {
    let mut spec =
        CashflowSpec::fixed(p.coupon_rate, Tenor::annual(), DayCount::Act365F).expect("fixed spec");
    if let CashflowSpec::Fixed(ref mut inner) = spec {
        inner
            .schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Unadjusted;
                input.stub = p.stub;
                input.calendar_id = Some("weekends_only".into());
            })
            .expect("valid schedule update");
    }
    Bond::builder()
        .id(p.id.into())
        .notional(Money::new(p.notional, p.currency).expect("notional"))
        .issue_date(p.issue_date)
        .maturity(p.maturity)
        .cashflow_spec(spec)
        .quote_compounding(p.compounding)
        .discount_curve_id(p.discount_curve_id.into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond")
}

/// Piecewise-constant hazard curve + non-flat log-linear discount curve with
/// fractional recovery of par (R = 0.40), checked against exact piecewise
/// analytical integration computed offline in Python.
#[test]
fn curved_credit_hazard_pricing_matches_offline_piecewise_integral() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed_bond(UnadjustedBondParams {
        id: "CURVED-HAZARD-REF",
        notional: 1_000.0,
        currency: Currency::USD,
        coupon_rate: 0.05,
        issue_date: as_of,
        maturity: date!(2028 - 01 - 01),
        stub: StubKind::None,
        compounding: Compounding::Periodic(std::num::NonZeroU32::MIN),
        discount_curve_id: "USD-OIS",
    });
    bond.credit_curve_id = Some(CurveId::new("ACME-HZD"));

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.93), (3.0, 0.88)])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let hazard = HazardCurve::builder("ACME-HZD")
        .base_date(as_of)
        .knots([(1.0, 0.015), (2.0, 0.030), (3.0, 0.050)])
        .recovery_rate(0.40)
        .day_count(DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(hazard)
        .expect("insert hazard");

    let pv = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::HazardRate),
        )
        .expect("hazard price")
        .value
        .amount();

    // Offline Python exact piecewise FRP integral:
    // CF PV = 932.492403424633608, Recovery PV = 33.806366691543722.
    let expected = 966.298_770_116_177_4;
    assert!(
        (pv - expected).abs() < 1e-6,
        "curved-credit hazard PV {pv} vs offline reference {expected}"
    );
}

/// Terminal Merton structural debt-barrier calibration on a 2Y zero-coupon
/// bond against the closed-form Black–Scholes/Merton target PV computed
/// offline in Python (true barrier B = 140.0).
#[test]
fn merton_barrier_calibration_recovers_closed_form_barrier() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let mut bond = Bond::zero_coupon(
        "MERTON-CAL-REF",
        Money::from((100_i64, Currency::USD)),
        as_of,
        maturity,
        Compounding::Continuous,
        "USD-OIS",
    )
    .expect("zcb");
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_mc_paths(8_000)
        .with_mc_antithetic(true)
        .with_mc_seed_scenario("full");

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("flat curve"))
        .expect("insert disc");

    let merton = MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("merton");
    let cfg = MertonMcConfig::new(merton, 0.40, 12).expect("cfg");
    // Offline Python closed-form terminal Merton ZCB PV for B = 140.0:
    // PD = 0.144953293890131, PV = 84.283109335509607.
    let target_dirty = 84.283_109_335_509_61;
    let spec = MertonMcCalibrationSpec {
        target: BondQuoteInput::DirtyPriceCurrency(target_dirty),
        parameter: CalibrationParameter::DebtBarrier,
        low_paths: 4_000,
        max_iterations: 30,
        tolerance_pv: 0.01,
        bracket: Some((100.0, 180.0)),
        seed: Some(12_345),
    };
    let output = calibrate_parameter_to_market(&bond, &market, as_of, 0.04, &cfg, &spec)
        .expect("barrier calibration");

    assert!((output.target_pv - target_dirty).abs() < 1e-10);
    assert!(
        output.residual_pv.abs() <= spec.tolerance_pv,
        "residual_pv {} exceeds tolerance {}",
        output.residual_pv,
        spec.tolerance_pv
    );
    // Tolerance covers MC standard error at 4,000 antithetic pairs.
    assert!(
        (output.solved_parameter - 140.0).abs() < 2.0,
        "calibrated barrier {} vs closed-form 140.0",
        output.solved_parameter
    );
}

/// Moosmüller YTM on a mid-coupon annual bond and a short-front stub bond,
/// verified against offline 50-digit Python Decimal bisection roots.
#[test]
fn moosmuller_mid_coupon_and_short_front_stub_match_offline_decimal_roots() {
    let market_a = MarketContext::new()
        .insert(
            DiscountCurve::flat("EUR-BUND", date!(2025 - 04 - 16), 0.04, DayCount::Act365F)
                .expect("curve"),
        )
        .expect("insert");
    let mut bond_a = unadjusted_fixed_bond(UnadjustedBondParams {
        id: "MOO-MID-COUPON",
        notional: 100.0,
        currency: Currency::EUR,
        coupon_rate: 0.045,
        issue_date: date!(2025 - 01 - 01),
        maturity: date!(2028 - 01 - 01),
        stub: StubKind::None,
        compounding: Compounding::Periodic(std::num::NonZeroU32::MIN),
        discount_curve_id: "EUR-BUND",
    });
    bond_a.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(97.5);
    let res_a = bond_a
        .price_with_metrics(
            &market_a,
            date!(2025 - 04 - 16),
            &[MetricId::Accrued, MetricId::MoosmullerYtm],
            PricingOptions::default(),
        )
        .expect("mid-coupon moosmuller");
    assert!(
        (res_a.get_measures()["accrued"] - 1.294_520_547_945_205_5).abs() < 1e-10,
        "accrued {}",
        res_a.get_measures()["accrued"]
    );
    assert!(
        (res_a.get_measures()["moosmuller_ytm"] - 0.054_954_756_813_732_9).abs() < 1e-10,
        "moosmuller_ytm {}",
        res_a.get_measures()["moosmuller_ytm"]
    );

    // Short-front stub: 2025-07-01 -> 2026-01-01 (184 days), settled at issue.
    let market_b = MarketContext::new()
        .insert(
            DiscountCurve::flat("EUR-BUND", date!(2025 - 07 - 01), 0.04, DayCount::Act365F)
                .expect("curve"),
        )
        .expect("insert");
    let mut bond_b = unadjusted_fixed_bond(UnadjustedBondParams {
        id: "MOO-SHORT-FRONT",
        notional: 100.0,
        currency: Currency::EUR,
        coupon_rate: 0.045,
        issue_date: date!(2025 - 07 - 01),
        maturity: date!(2028 - 01 - 01),
        stub: StubKind::ShortFront,
        compounding: Compounding::Periodic(std::num::NonZeroU32::MIN),
        discount_curve_id: "EUR-BUND",
    });
    bond_b.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);
    let res_b = bond_b
        .price_with_metrics(
            &market_b,
            date!(2025 - 07 - 01),
            &[MetricId::MoosmullerYtm],
            PricingOptions::default(),
        )
        .expect("short-front moosmuller");
    assert!(
        (res_b.get_measures()["moosmuller_ytm"] - 0.053_727_232_557_975_99).abs() < 1e-10,
        "moosmuller_ytm {}",
        res_b.get_measures()["moosmuller_ytm"]
    );
}

/// Deterministic zero-volatility `RatesCredit` callable bond (LSMC exact
/// limit) priced at 0 bp whole-spread OAS against closed-form offline PV.
#[test]
fn rates_credit_deterministic_callable_matches_closed_form_exercise_pv() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed_bond(UnadjustedBondParams {
        id: "RC-DET-CALL",
        notional: 100.0,
        currency: Currency::USD,
        coupon_rate: 0.06,
        issue_date: as_of,
        maturity: date!(2028 - 01 - 01),
        stub: StubKind::None,
        compounding: Compounding::Continuous,
        discount_curve_id: "USD-OIS",
    });
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 01),
            end: date!(2026 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let mut overrides = InstrumentPricingOverrides::default()
        .with_quoted_oas(0.0)
        .with_hw1f_sigma(0.0)
        .with_hazard_sigma(0.0);
    overrides.model_config.hw1f_mean_reversion = Some(0.0);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    overrides.model_config.oas_quote_compounding = Some(Compounding::Continuous);
    bond.instrument_pricing_overrides = overrides;

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(HazardCurve::flat("USD-CREDIT", as_of, 0.02, 0.4, DayCount::Act365F).expect("hzd"))
        .expect("insert hzd");

    let called_pv = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("rates_credit deterministic callable")
        .value
        .amount();
    // Continuation at 2026-01-01 is 103.615069 > 100 par call => called at 2026-01-01.
    // Exact PV = 106 * exp(-0.04) = 101.843680550146260.
    assert!(
        (called_pv - 101.843_680_550_146_26).abs() < 1e-8,
        "rates_credit callable PV {called_pv} vs offline 101.843680550146260"
    );

    let mut straight = bond;
    straight.call_put = None;
    let straight_pv = straight
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("rates_credit deterministic straight")
        .value
        .amount();
    // Exact straight PV = 6*e^-0.04 + 6*e^-0.08 + 106*e^-0.12 = 105.317001005252450.
    assert!(
        (straight_pv - 105.317_001_005_252_45).abs() < 1e-8,
        "rates_credit straight PV {straight_pv} vs offline 105.317001005252450"
    );
}
