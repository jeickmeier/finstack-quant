//! `recovery01` and `jump_to_default` on hazard-priced bonds and loans.
//!
//! Every curve here is hand-built. It carries no par quotes to hold, so
//! `recovery01` is an error on it. The values, which re-bootstrap a quoted
//! curve at the bumped recovery, need the calibration crate and are tested in
//! the umbrella crate's bond metric tests.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);
const RATE: f64 = 0.03;
const HAZARD: f64 = 0.02;
const RECOVERY: f64 = 0.4;
const NOTIONAL: f64 = 1_000_000.0;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn hazard_curve(recovery: f64) -> HazardCurve {
    HazardCurve::builder("USD-CREDIT")
        .base_date(AS_OF)
        .day_count(DayCount::Act365F)
        .recovery_rate(recovery)
        .knots([(10.0, HAZARD)])
        .build()
        .expect("hazard curve")
}

fn market_at(recovery: f64) -> MarketContext {
    let discount = DiscountCurve::from_zero_rates(
        "USD-OIS",
        AS_OF,
        &[(10.0, RATE)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard_curve(recovery))
        .expect("insert market curve")
}

fn market() -> MarketContext {
    market_at(RECOVERY)
}

fn bond_with_coupon(coupon: f64) -> Bond {
    let mut bond = {
        let __issue = AS_OF;
        let __maturity = date!(2030 - 01 - 01);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(coupon).expect("rate");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("DEFAULT-RISK".into())
                .notional(usd(NOTIONAL))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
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
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    bond
}

fn zero_coupon() -> Bond {
    let mut bond = Bond::zero_coupon(
        "DEFAULT-RISK-ZERO",
        usd(NOTIONAL),
        AS_OF,
        date!(2030 - 01 - 01),
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
        "USD-OIS",
    )
    .expect("zero");
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    bond
}

fn term_loan() -> TermLoan {
    let mut loan = TermLoan::example().expect("loan");
    loan.issue_date = AS_OF;
    loan.maturity = date!(2030 - 01 - 01);
    loan.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
    let model = &mut loan.instrument_pricing_overrides.model_config;
    model.substeps_per_day = Some(1);
    model.hw1f_sigma = Some(0.0);
    model.hw1f_mean_reversion = Some(0.0);
    model.hazard_sigma = Some(0.0);
    model.hazard_mean_reversion = Some(0.0);
    loan
}

fn revolver() -> RevolvingCredit {
    RevolvingCredit::builder()
        .id("DEFAULT-RISK-RCF".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(4_000_000.0))
        .issue_date(AS_OF)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id_opt(Some("USD-CREDIT".into()))
        .recovery_rate(RECOVERY)
        .leq(0.5)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("revolver")
}

fn measure(instrument: &dyn Instrument, market: &MarketContext, id: MetricId) -> f64 {
    instrument
        .price_with_metrics(
            market,
            AS_OF,
            std::slice::from_ref(&id),
            PricingOptions::default(),
        )
        .expect("metric")
        .get_measures()[id.as_str()]
}

fn error_of(instrument: &dyn Instrument, market: &MarketContext, id: MetricId) -> String {
    instrument
        .price_with_metrics(market, AS_OF, &[id], PricingOptions::default())
        .expect_err("not hazard-priced")
        .to_string()
}

/// Closed form of a zero-coupon bond under flat `r`, flat `λ` and recovery `R`.
///
/// Survival to `t` is `e^(−λt)` and default in `dt` has density `λ e^(−λt)`, so
/// discounting the promised par at `T` and `R·N` paid at default gives
///
/// ```text
/// PV = N e^(−(r+λ)T) + R N ∫₀ᵀ λ e^(−(r+λ)t) dt
///    = N e^(−(r+λ)T) + R N λ/(r+λ) (1 − e^(−(r+λ)T))
/// ```
///
/// An immediate default pays `R N`, so `jump_to_default = R N − PV`.
/// References evaluated offline at T = 1,826/365, r = 3%, λ = 2%,
/// R = 40% and N = USD 1mm. The microdollar tolerance allows for rounding
/// when the engine accumulates daily recovery contributions.
#[test]
fn zero_coupon_matches_the_closed_form() {
    let pv = 814_103.048_485_170_5;
    let jump = -414_103.048_485_170_5;
    let bond = zero_coupon();
    let market = market();
    assert!((bond.value_raw(&market, AS_OF).expect("pv") - pv).abs() < 1e-6);
    let got = measure(&bond, &market, MetricId::JumpToDefault);
    assert!((got - jump).abs() < 1e-6, "{got} vs {jump}");
}

#[test]
fn recovery01_on_a_curve_with_no_quotes_is_an_error() {
    let market = market();
    let instruments: [&dyn Instrument; 4] = [
        &bond_with_coupon(0.05),
        &zero_coupon(),
        &term_loan(),
        &revolver(),
    ];
    for instrument in instruments {
        let error = error_of(instrument, &market, MetricId::Recovery01);
        assert!(
            error.contains("requires a lossless calibration recipe"),
            "{error}"
        );
    }
}

#[test]
fn coupon_bond_jump_is_recovery_of_par_with_no_accrued_less_value() {
    let bond = bond_with_coupon(0.05);
    let market = market();
    let seasoned = date!(2025 - 03 - 15);
    let pv = bond.value_raw(&market, seasoned).expect("pv");
    let result = bond
        .price_with_metrics(
            &market,
            seasoned,
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect("jump");
    let got = result.get_measures()["jump_to_default"];
    // Offline flat-hazard valuation from Mar 15. Ten USD 25,000 payments
    // on USNY adjusted dates (QuantLib 1.43), par and continuous recovery
    // through Jan 2, 2030. Immediate recovery excludes accrued interest.
    assert!((pv - 1_041_206.595_950_15).abs() < 1e-6, "{pv}");
    assert!((got + 641_206.595_950_15).abs() < 1e-6, "{got}");
    assert!(got < 0.0, "a long holder loses on default: {got}");
}

#[test]
fn matured_bond_has_no_claim_and_no_value() {
    let bond = bond_with_coupon(0.05);
    let result = bond
        .price_with_metrics(
            &market(),
            date!(2030 - 06 - 01),
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect("jump");
    assert_eq!(result.get_measures()["jump_to_default"], 0.0);
}

#[test]
fn quoted_bond_jumps_from_the_quote() {
    let mut bond = bond_with_coupon(0.05);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);
    let market = market();
    let jump = measure(&bond, &market, MetricId::JumpToDefault);
    let quoted_value = bond.value_raw(&market, AS_OF).expect("pv");
    assert!((quoted_value - 950_000.0).abs() < 1e-6, "{quoted_value}");
    assert!((jump + 550_000.0).abs() < 1e-6, "{jump}");
}

#[test]
fn rates_credit_callable_is_hazard_priced() {
    let mut bond = bond_with_coupon(0.05);
    // One year, because a daily rates-credit tree over five takes seconds a price.
    bond.maturity = date!(2026 - 01 - 01);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2025 - 07 - 01),
            end: date!(2025 - 07 - 01),
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hw1f_mean_reversion(0.03)
        .with_hazard_sigma(0.0);
    bond.instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(20_000);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("default_risk_lsmc".to_string());
    let market = market();
    let pv = bond.value_raw(&market, AS_OF).expect("pv");
    let jump = measure(&bond, &market, MetricId::JumpToDefault);
    // Independent daily binomial valuation with deterministic 2% hazard,
    // continuous recovery, a July 1 ex-coupon call at 101 and the final
    // USNY payment on Jan 2, 2026. Immediate default pays USD 400,000.
    // The public callable pricer uses least-squares Monte Carlo. The offline
    // lattice's second moment gives a standalone path SD of USD 5,540.82.
    // Four standard errors for 20,000 estimators, before antithetic savings.
    let sampling_tolerance = 156.72;
    let pv_error = pv - 1_007_049.028_348_827;
    let jump_error = jump - (-607_049.028_348_827);
    assert!(pv_error.abs() < sampling_tolerance, "{pv}");
    assert!(jump_error.abs() < sampling_tolerance, "{jump}");
    // Conservation remains exact to a microdollar. The two signed sampling
    // errors cancel because the immediate recovery is deterministic.
    assert!((pv_error + jump_error).abs() < 1e-6, "{pv}, {jump}");
}

#[test]
fn a_bond_not_on_a_hazard_curve_is_an_error_and_its_other_metrics_stand() {
    let market = market();
    let mut risk_free = bond_with_coupon(0.05);
    risk_free.credit_curve_id = None;
    for id in [MetricId::Recovery01, MetricId::JumpToDefault] {
        assert!(error_of(&risk_free, &market, id).contains("requires hazard pricing"));
    }
    assert!(measure(&risk_free, &market, MetricId::Dv01) != 0.0);

    // A hazard curve named, with the discounting model selected, is not priced on it.
    let bond = bond_with_coupon(0.05);
    let error = bond
        .price_with_metrics(
            &market,
            AS_OF,
            &[MetricId::Recovery01],
            PricingOptions::default().with_model(ModelKey::Discounting),
        )
        .expect_err("discounting ignores the curve")
        .to_string();
    assert!(error.contains("requires hazard pricing"), "{error}");
}

#[test]
fn notional_cannot_be_negative_so_a_short_is_a_position() {
    let mut bond = bond_with_coupon(0.05);
    bond.notional = usd(-NOTIONAL);
    assert!(bond.value_raw(&market(), AS_OF).is_err());
    let mut loan = term_loan();
    loan.notional_limit = usd(-NOTIONAL);
    assert!(loan.value_raw(&market(), AS_OF).is_err());
}

#[test]
fn term_loan_jump_is_recovery_of_balance() {
    let loan = term_loan();
    let market = market();
    let pv = loan.value_raw(&market, AS_OF).expect("pv");
    let jump = measure(&loan, &market, MetricId::JumpToDefault);
    // Offline deterministic daily valuation from `as_of` (1,826 steps).
    // Quarterly ACT/360 at 6%, 2.5% of remaining principal repaid each quarter.
    // Exact daily survival and FRP on the actual payment dates.
    assert!((pv - 10_655_397.056_076_668).abs() < 1e-6, "{pv}");
    assert!((jump + 6_655_397.056_076_668).abs() < 1e-6, "{jump}");
    assert!(jump < 0.0, "{jump}");
}

#[test]
fn term_loan_without_a_credit_curve_is_an_error() {
    let mut loan = term_loan();
    loan.credit_curve_id = None;
    let market = market();
    for id in [MetricId::Recovery01, MetricId::JumpToDefault] {
        assert!(error_of(&loan, &market, id).contains("requires hazard pricing"));
    }
    assert!(measure(&loan, &market, MetricId::Ytm).is_finite());
}

#[test]
fn revolver_prices_on_its_own_recovery_rate_not_the_curve() {
    let facility = revolver();
    assert_eq!(
        facility.value_raw(&market_at(0.25), AS_OF).expect("pv"),
        facility.value_raw(&market_at(0.75), AS_OF).expect("pv")
    );
}

#[test]
fn revolver_jump_recovers_the_drawn_balance_and_loses_on_the_draw_at_default() {
    let facility = revolver();
    let market = market();
    let pv = facility.value_raw(&market, AS_OF).expect("pv");
    // Offline 50-digit Decimal quarterly ACT/360 cashflows and exact continuous
    // default-leg integral K * (h / (r + h)) * (1 - exp(-(r + h) * T)) per Rec 11 §8.
    // USD 1.6mm is recovered on drawn funds and USD 1.8mm lost on the draw at default.
    let jump = measure(&facility, &market, MetricId::JumpToDefault);
    assert!((pv - 3_988_937.474_604_063).abs() < 1e-6, "{pv}");
    assert!((jump + 4_188_937.474_604_063).abs() < 1e-6, "{jump}");
}

#[test]
fn revolver_without_a_credit_curve_is_an_error() {
    let mut facility = revolver();
    facility.credit_curve_id = None;
    // Validation rejects a draw at default with no default model.
    facility.leq = 0.0;
    let market = market();
    let rec_error = error_of(&facility, &market, MetricId::Recovery01);
    assert!(
        rec_error.contains("quote-replayable credit_curve_id"),
        "{rec_error}"
    );
    let jtd_error = error_of(&facility, &market, MetricId::JumpToDefault);
    assert!(
        jtd_error.contains("requires an active credit route"),
        "{jtd_error}"
    );
}
