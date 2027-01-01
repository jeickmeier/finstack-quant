//! Regression tests for the 2026-09 revolving-credit review fixes:
//!
//! 1. Seasoned stochastic facilities price (the Monte Carlo grid used to be
//!    rejected for any valuation date after the commitment date) and the
//!    simulated funding leg conserves principal for every valuation date.
//! 2. A facility credit curve requires a market-anchored spread process, so
//!    hazard CS01 can never silently report zero.
//! 3. Reset frequencies shorter than the payment frequency re-fix the coupon
//!    inside the period, in both engines, and the two engines agree.
//! 4. Stochastic (Hull-White) rates keep the index-over-OIS basis.
//! 5. Loan-equivalent exposure (`leq`) adds the cost of draws at default.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepaySpec, InterestRateProcessSpec, McConfig, RevolvingCredit,
    RevolvingCreditFees, StochasticUtilizationSpec, UtilizationProcess,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

const COMMITMENT: Date = date!(2025 - 01 - 01);
const MATURITY: Date = date!(2027 - 01 - 01);

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money fixture")
}

fn term_spec(index: &str) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: index.into(),
        forward_curve_id: Some(index.into()),
        spread_bp: rust_decimal::Decimal::ZERO,
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: Some(DayCount::Act360),
    }
}

/// Zero volatility retains deterministic reversion to the supplied target.
fn stochastic(target: f64, volatility: f64, mc_config: Option<McConfig>) -> DrawRepaySpec {
    DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: target,
            kappa: 1.0,
            sigma: volatility,
            spread_sensitivity: 0.0,
        },
        mc_config,
    }))
}

fn drifting_stochastic(target: f64, mc_config: Option<McConfig>) -> DrawRepaySpec {
    stochastic(target, 0.0, mc_config)
}

fn no_credit_config() -> McConfig {
    McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
        interest_rate_process: None,
        util_credit_corr: None,
    }
}

fn mc_overrides(
    paths: usize,
) -> finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides {
    finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
        .with_mc_paths(paths)
        .with_mc_antithetic(false)
        .with_mc_seed_scenario("base")
}

fn facility(
    id: &str,
    drawn: f64,
    base: RateSpec,
    draw_repay: DrawRepaySpec,
    recovery_rate: f64,
) -> RevolvingCredit {
    let mut b = RevolvingCredit::builder()
        .id(id.into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(drawn))
        .issue_date(COMMITMENT)
        .maturity(MATURITY)
        .rate(base)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(recovery_rate)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        );
    if matches!(draw_repay, DrawRepaySpec::Stochastic(_)) {
        b = b.instrument_pricing_overrides(mc_overrides(8));
    }
    b.draw_repay_spec(draw_repay)
        .build()
        .expect("facility fixture")
}

fn assert_principal_conserved(schedule: &finstack_quant_cashflows::builder::CashFlowSchedule) {
    assert_eq!(
        schedule.get_opening().expect("tracked principal").balance,
        usd(3_000_000.0)
    );
    let balances = schedule.outstanding_by_date().expect("principal ledger");
    assert_eq!(balances.last().expect("terminal balance").1, usd(0.0));
    for flow in schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional)
    {
        let delta = flow.get_principal_delta().expect("funding movement");
        assert!((flow.get_amount().amount() + delta.amount()).abs() < 1e-8);
    }
}

/// Fix 1: the Monte Carlo grid is validated on the anchor-relative axis, so a
/// stochastic facility prices on every date of its life, and the simulated
/// funding leg always nets to the balance outstanding at the valuation date.
#[test]
fn seasoned_stochastic_facility_prices_and_conserves_principal() {
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", COMMITMENT, 0.03, DayCount::Act360))
        .expect("insert market curve");
    let drawn = 3_000_000.0;

    // Valuation dates before, on, and after the first accrual period's midpoint,
    // on an accrual boundary, and deep into the life.
    for as_of in [
        date!(2025 - 01 - 02),
        date!(2025 - 02 - 15),
        date!(2025 - 03 - 01),
        date!(2025 - 04 - 01),
        date!(2026 - 05 - 20),
    ] {
        // Genuine utilization volatility so every path carries simulated
        // draws and repayments after the valuation date.
        let mut f = facility(
            "RC-SEASONED",
            drawn,
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            stochastic(0.6, 0.25, Some(no_credit_config())),
            0.4,
        );
        f.instrument_pricing_overrides.model_config.mc_paths = Some(8);
        let (_, result) = super::captured(&f, &market, as_of);
        assert_eq!(result.paths.len(), 8);
        for (i, path) in result.paths.iter().enumerate() {
            assert_principal_conserved(path.schedule.as_ref().expect("schedule"));
            // Every period after as_of books its utilization change, so the
            // path must carry interim principal flows besides the terminal
            // repayment.
            let interim = path
                .schedule
                .as_ref()
                .expect("schedule")
                .get_flows()
                .iter()
                .filter(|cf| {
                    cf.get_kind() == CFKind::Notional
                        && cf.get_date() > as_of
                        && cf.get_date() < MATURITY
                })
                .count();
            assert!(
                interim >= 1,
                "path {i} at {as_of}: expected simulated draws/repayments"
            );
            assert!(path.pv.is_finite());
        }
    }

    // Theta rolls the valuation date forward one day, which used to fail for
    // every stochastic facility.
    let f = facility(
        "RC-SEASONED-THETA",
        drawn,
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        drifting_stochastic(0.6, Some(no_credit_config())),
        0.4,
    );
    let priced = f
        .price_with_metrics(
            &market,
            COMMITMENT,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("theta on a stochastic facility");
    let theta = priced.get_measures().get("theta").expect("theta measure");
    assert!(theta.is_finite(), "theta must be finite, got {theta}");
}

/// Fix 2: a facility credit curve is the hazard CS01 bump target, so the
/// stochastic spread process must anchor to that same curve.
#[test]
fn stochastic_facility_with_credit_curve_requires_market_anchored_process() {
    let explicit_cir = McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::Cir {
            kappa: 0.5,
            theta: 0.02,
            sigma: 0.05,
            initial: 0.02,
        },
        interest_rate_process: None,
        util_credit_corr: None,
    };
    let err = RevolvingCredit::builder()
        .id("RC-CS01-CIR".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(3_000_000.0))
        .issue_date(COMMITMENT)
        .maturity(MATURITY)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(drifting_stochastic(0.6, Some(explicit_cir)))
        .instrument_pricing_overrides(mc_overrides(8))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("BORROWER-HZ".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect_err("explicit CIR with a facility credit curve must be rejected");
    assert!(
        err.to_string().contains("MarketAnchored") && err.to_string().contains("cir"),
        "unexpected error: {err}"
    );

    let other_curve = McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id: "OTHER-HZ".into(),
            kappa: 0.1,
            implied_vol: 0.3,
            tenor_years: None,
        },
        interest_rate_process: None,
        util_credit_corr: None,
    };
    let err = RevolvingCredit::builder()
        .id("RC-CS01-OTHER".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(3_000_000.0))
        .issue_date(COMMITMENT)
        .maturity(MATURITY)
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(drifting_stochastic(0.6, Some(other_curve)))
        .instrument_pricing_overrides(mc_overrides(8))
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("BORROWER-HZ".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect_err("market-anchored process on a different curve must be rejected");
    assert!(
        err.to_string().contains("must equal"),
        "unexpected error: {err}"
    );
}

/// Fix 3: monthly resets on a quarterly-pay facility re-fix the coupon at each
/// reset in the deterministic engine, and the zero-volatility stochastic engine
/// reproduces the same schedule.
#[test]
fn intra_period_resets_refix_the_coupon_in_both_engines() {
    let as_of = COMMITMENT;
    // A lender's cost-of-funds index has no tenor of its own, so each fixing is
    // a deposit to the next reset. Knots sit on the monthly reset dates, with
    // chained simple-rate factors that project 2%, 4% and 6%.
    let d_jan = COMMITMENT;
    let d_feb = date!(2025 - 02 - 01);
    let d_mar = date!(2025 - 03 - 01);
    let d_apr = date!(2025 - 04 - 01);
    let d_end = date!(2028 - 01 - 01);
    let f_feb = 0.998_280_738_727_746_7;
    let f_mar = 0.995_184_608_833_597_8;
    let f_apr = 0.990_069_251_036_575_4;
    let f_end = 0.791_905_097_218_945_6;
    let fwd = ForwardCurve::from_dates(
        "LENDER-COF",
        as_of,
        &[
            (d_jan, 1.0),
            (d_feb, f_feb),
            (d_mar, f_mar),
            (d_apr, f_apr),
            (d_end, f_end),
        ],
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        None,
    )
    .expect("forward curve");
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let monthly = Tenor::new(1, TenorUnit::Months).expect("tenor");

    let deterministic = RevolvingCredit::builder()
        .id("RC-RESET-DET".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(10_000_000.0))
        .issue_date(COMMITMENT)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Floating(term_spec("LENDER-COF")))
        .reset_frequency_opt(Some(monthly))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deterministic facility");
    let schedule = deterministic
        .raw_cashflow_schedule(&market, as_of)
        .expect("schedule");
    let first = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("first coupon");
    // 31, 28, 31 days at 2%, 4%, 6% on $10m Act/360.
    let expected = 100_000.0;
    let period_start_only = 50_000.0;
    assert!(
        (first.get_amount().amount() - expected).abs() < 1e-6,
        "first coupon {} must re-fix monthly (expected {expected}, period-start-only would be \
         {period_start_only})",
        first.get_amount().amount()
    );

    // Zero-volatility stochastic twin at 100% utilization must reproduce the
    // deterministic schedule coupon for coupon.
    let mut stochastic = RevolvingCredit::builder()
        .id("RC-RESET-STOCH".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(10_000_000.0))
        .issue_date(COMMITMENT)
        .maturity(date!(2026 - 01 - 01))
        .rate(RateSpec::Floating(term_spec("LENDER-COF")))
        .reset_frequency_opt(Some(monthly))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(drifting_stochastic(1.0, Some(no_credit_config())))
        .instrument_pricing_overrides(mc_overrides(2))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("stochastic facility");
    stochastic
        .instrument_pricing_overrides
        .model_config
        .mc_paths = Some(2);
    let (result_details, result) = super::captured(&stochastic, &market, as_of);
    let path_coupons: Vec<f64> = result.paths[0]
        .schedule
        .as_ref()
        .expect("schedule")
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_amount().amount())
        .collect();
    let det_coupons: Vec<f64> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Floating)
        .map(|cf| cf.get_amount().amount())
        .collect();
    assert_eq!(path_coupons.len(), det_coupons.len());
    for (i, (p, d)) in path_coupons.iter().zip(&det_coupons).enumerate() {
        assert!(
            (p - d).abs() < 1e-6,
            "coupon {i}: stochastic {p} vs deterministic {d}"
        );
    }
    let pv_det = deterministic.value(&market, as_of).expect("pv").amount();
    let pv_stoch = result_details.pv.mean.amount();
    assert!(
        ((pv_det - pv_stoch) / pv_det).abs() < 1e-9,
        "monthly-reset parity: det {pv_det} vs stoch {pv_stoch}"
    );
}

/// Fix 4: with a stochastic Hull-White short rate the index fixing is
/// `F_index(t) + (r_t − f_OIS(t))`, so a 200 bp OIS/index basis survives and
/// the σ → 0 limit matches the deterministic-forward valuation.
#[test]
fn stochastic_hull_white_rates_keep_the_index_basis() {
    let as_of = COMMITMENT;
    // Continuous forward rate chosen so the 90-day Act/360 simple forward equals 5%.
    let curve_rate = 0.049_690_079_994_228_44;
    let fwd = ForwardCurve::flat("USD-SOFR-3M", as_of, curve_rate, DayCount::Act360)
        .expect("forward curve");
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let hull_white = McConfig {
        correlation_matrix: None,
        credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
        interest_rate_process: Some(InterestRateProcessSpec::HullWhite1F {
            hw1f_mean_reversion: 0.05,
            hw1f_sigma: 1e-6,
        }),
        util_credit_corr: None,
    };

    let mut forward_mode = facility(
        "RC-BASIS-FWD",
        3_000_000.0,
        RateSpec::Floating(term_spec("USD-SOFR-3M")),
        drifting_stochastic(0.6, Some(no_credit_config())),
        0.0,
    );
    forward_mode
        .instrument_pricing_overrides
        .model_config
        .mc_paths = Some(2);
    let mut hw_mode = facility(
        "RC-BASIS-HW",
        3_000_000.0,
        RateSpec::Floating(term_spec("USD-SOFR-3M")),
        drifting_stochastic(0.6, Some(hull_white)),
        0.0,
    );
    hw_mode.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    let (pv_fwd_details, pv_fwd) = super::captured(&forward_mode, &market, as_of);
    let (pv_hw_details, pv_hw) = super::captured(&hw_mode, &market, as_of);
    assert_eq!(pv_fwd.parameters["model_days_per_year"], 365.0);
    assert_eq!(pv_fwd.parameters["normals_per_step"], 3.0);
    assert_eq!(pv_fwd.parameters["rate_type"], 2.0);
    assert!(pv_fwd.parameters.contains_key("rate_forward_0"));
    assert!(!pv_fwd.parameters.contains_key("rate_sigma"));
    assert_eq!(pv_hw.parameters["model_days_per_year"], 365.0);
    assert_eq!(pv_hw.parameters["normals_per_step"], 4.0);
    assert_eq!(pv_hw.parameters["rate_type"], 1.0);
    assert_eq!(pv_hw.parameters["rate_kappa"], 0.05);
    assert_eq!(pv_hw.parameters["rate_sigma"], 1e-6);
    assert!(!pv_hw.parameters.contains_key("rate_fixed"));

    let first_rate = |r: &finstack_quant_models::capture::PathDataset| {
        r.paths[0]
            .schedule
            .as_ref()
            .expect("schedule")
            .get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Floating)
            .and_then(|cf| cf.get_rate())
            .expect("first coupon rate")
    };
    let rate_hw = first_rate(&pv_hw);
    assert!(
        (rate_hw - 0.05).abs() < 1e-5,
        "HW-mode first coupon must carry the index forward (5%), got {rate_hw}"
    );
    let a = pv_fwd_details.pv.mean.amount();
    let b = pv_hw_details.pv.mean.amount();
    // Flat OIS curve, exact θ(t) fit and a trapezoid over a constant short
    // rate make the pathwise bank account equal the static curve, so the two
    // modes agree to solver precision rather than a loose tolerance.
    assert!(
        ((a - b) / a).abs() < 1e-5,
        "σ → 0 Hull-White PV {b} must match the deterministic-forward PV {a}"
    );
}

#[test]
fn fitted_rates_report_the_as_of_grid_and_contractual_resets_separately() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_models::rates::clock::model_time;
    let as_of = date!(2025 - 02 - 14);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", COMMITMENT, 0.03, DayCount::Act360))
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-3M", COMMITMENT, 0.05, DayCount::Act360).unwrap())
        .unwrap()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(COMMITMENT, 0.04), (date!(2025 - 01 - 02), 0.04)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        );
    let config = McConfig {
        interest_rate_process: Some(InterestRateProcessSpec::HullWhite1F {
            hw1f_mean_reversion: 0.1,
            hw1f_sigma: 0.01,
        }),
        ..no_credit_config()
    };
    let mut facility = facility(
        "RC-SEASONED-HW",
        3_000_000.0,
        RateSpec::Floating(term_spec("USD-SOFR-3M")),
        stochastic(0.6, 0.25, Some(config)),
        0.4,
    );
    facility.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    let plain = facility.value(&market, as_of).unwrap();
    let (details, dataset) = super::captured(&facility, &market, as_of);
    assert_eq!(details.pv.mean, plain);
    assert_eq!(dataset.as_of, Some(as_of));
    assert_eq!(dataset.parameters["rate_type"], 1.0);
    assert_eq!(dataset.parameters["rate_kappa"], 0.1);
    assert_eq!(dataset.parameters["rate_sigma"], 0.01);
    assert!(!dataset.parameters.contains_key("rate_fixed"));
    assert!(!dataset.parameters.contains_key("rate_theta"));
    assert_eq!(dataset.simulation_factors.len(), 3);
    assert_eq!(dataset.simulation_factors[1].name, "short_rate");
    let n = dataset.run.unwrap().num_steps + 1;
    for path in &dataset.paths {
        assert_eq!(path.simulation_times.len(), n);
        assert_eq!(path.simulation_states.len(), n * 3);
        assert_eq!(path.simulation_times[0], 0.0);
        assert_eq!(
            path.simulation_states[1],
            dataset.parameters["rate_initial"]
        );
        assert!((path.simulation_states[1] - 0.03).abs() < 5e-4);
        assert_ne!(path.simulation_states[1], path.simulation_states[4]);
        assert_eq!(path.dates[0], Some(COMMITMENT));
        // Record 11 §3: weekly-refined observations from `as_of` are retained
        // on the observation grid alongside contractual dates.
        assert!(path.dates.contains(&Some(as_of)));
        assert!(path.times.len() <= n + 1);
        for (index, date) in path.dates.iter().enumerate() {
            let date = date.expect("contractual observation date");
            assert_eq!(path.times[index], model_time(COMMITMENT, date));
            let t = model_time(as_of, date).max(0.0);
            let model_step = path
                .simulation_times
                .binary_search_by(|x| x.total_cmp(&t))
                .unwrap();
            assert_eq!(
                path.state(index, 3).unwrap(),
                &path.simulation_states[model_step * 3..(model_step + 1) * 3]
            );
        }
    }
}

/// Fix 5: `leq` adds the cost of the undrawn commitment drawn at default. For
/// a zero-coupon facility with flat DF = 1 and flat hazard the risky PV is
/// `D·SP + (1 − SP)·[R·D + LEQ·U·(R − 1)]`.
#[test]
fn leq_prices_the_draw_at_default() {
    let start = COMMITMENT;
    let end = date!(2026 - 01 - 01);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat unit curve");
    let hazard = HazardCurve::builder("USD-HZ")
        .base_date(start)
        .knots([(1.0, 0.20), (5.0, 0.20)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let build = |id: &str, leq: f64| {
        RevolvingCredit::builder()
            .id(id.into())
            .commitment(usd(1_000_000.0))
            .drawn(usd(400_000.0))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            })
            .day_count(DayCount::Act365F)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
            .frequency(Tenor::annual())
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("USD-HZ".into())
            .recovery_rate(0.4)
            .leq(leq)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("facility")
    };

    // One-year 20% hazard with 40% recovery on $400k drawn.
    let plain = 356_495.380_738_715_64;

    let pv_zero = build("RC-LEQ-0", 0.0)
        .value(&market, start)
        .expect("price")
        .amount();
    assert!(
        (pv_zero - plain).abs() < 1.0,
        "leq = 0 must reproduce the plain recovery leg: {pv_zero} vs {plain}"
    );

    let leq = 0.5;
    // A further $300k is funded at default with 60% loss.
    let expected = 323_866.916_292_752_4;
    let pv_leq = build("RC-LEQ-50", leq)
        .value(&market, start)
        .expect("price")
        .amount();
    assert!(
        (pv_leq - expected).abs() < 1.0,
        "leq = 0.5 PV {pv_leq} must equal {expected}"
    );
    assert!(pv_leq < pv_zero, "a draw at default must cost the lender");

    // Default is zero and out-of-range values are rejected.
    let default_leq = RevolvingCredit::example().expect("example").leq;
    assert_eq!(default_leq, 0.0);
    let mut bad = build("RC-LEQ-BAD", 0.0);
    bad.leq = 1.5;
    assert!(
        bad.validate()
            .expect_err("leq > 1 must fail")
            .to_string()
            .contains("leq")
    );
}

/// Draws smaller than the old booking threshold are still funded: a
/// utilization mean-reverting (speed 1, volatility 1e-8) from 30% toward
/// 30.0002% moves the balance by at most 10M × 2e-6 × (1 − e^-0.25) ≈ 4.4
/// dollars per quarter (below 1e-6 of the commitment, which used to be
/// dropped) and about 17 dollars over two years, yet the principal leg must still
/// net to the 3M drawn at the valuation date (lender view: funding outflows
/// plus the terminal repayment).
#[test]
fn stochastic_funding_leg_conserves_cash_for_small_draws() {
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", COMMITMENT, 0.03, DayCount::Act360))
        .expect("insert market curve");
    let drawn = 3_000_000.0;
    let mut f = facility(
        "RC-SMALL-DRAWS",
        drawn,
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        stochastic(0.300_002, 1e-8, Some(no_credit_config())),
        0.4,
    );
    f.instrument_pricing_overrides.model_config.mc_paths = Some(2);
    let (_, result) = super::captured(&f, &market, COMMITMENT);
    for path in &result.paths {
        let schedule = path.schedule.as_ref().expect("schedule");
        let terminal = schedule
            .get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() >= MATURITY)
            .expect("terminal principal")
            .get_amount()
            .amount();
        assert!(terminal > 3_000_010.0, "the balance drifted up: {terminal}");
        assert_principal_conserved(schedule);
    }
}

#[test]
fn recovery_exposure_changes_after_each_deterministic_event() {
    use finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent;
    let start = date!(2025 - 01 - 01);
    let event_date = date!(2025 - 02 - 01);
    let end = date!(2025 - 03 - 01);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(start)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(
            HazardCurve::builder("USD-HZ")
                .base_date(start)
                .knots([(1.0, 0.12), (5.0, 0.12)])
                .recovery_rate(0.4)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard"),
        )
        .expect("insert market curve");
    // Offline 50-digit Decimal USD DCF under 12% hazard, 40% recovery and unit
    // discounts (Record 11 §8): exposure changes Feb 1, Mar 1 maturity settles
    // Mar 3 with pending principal recovery on [Mar 1, Mar 3).
    for (is_draw, expected, expected_zero) in [
        (true, -582_900.847_333_835_4, -971_501.412_223_059),
        (false, 99_391_598.763_046_43, 98_985_997.938_410_71),
    ] {
        let mut facility = RevolvingCredit::builder()
            .id("EVENT-RECOVERY".into())
            .commitment(usd(100_000_000.0))
            .drawn(usd(if is_draw { 0.0 } else { 100_000_000.0 }))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            })
            .day_count(DayCount::Act365F)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
            .frequency(Tenor::monthly())
            .quote_compounding(finstack_quant_core::math::Compounding::MONTHLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
                date: event_date,
                amount: usd(100_000_000.0),
                is_draw,
            }]))
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("USD-HZ".into())
            .recovery_rate(0.4)
            .leq(0.0)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("facility");
        let recovered = facility
            .value(&market, start)
            .expect("recovery PV")
            .amount();
        facility.recovery_rate = 0.0;
        let no_recovery = facility
            .value(&market, start)
            .expect("no recovery PV")
            .amount();
        assert!(
            (recovered - expected).abs() < 5e-7,
            "draw={is_draw}, PV={recovered}"
        );
        assert!(
            (no_recovery - expected_zero).abs() < 5e-7,
            "draw={is_draw}, zero-recovery PV={no_recovery}"
        );
    }
}
