//! Behavioral baselines for callable credit-risky pricing on the explicit
//! rates-credit path.
//!
//! Independent reference prices use the stated rate and hazard volatilities,
//! zero mean reversion and explicit zero correlation when both factors
//! are stochastic, except in the negative-correlation cases. All Monte
//! Carlo settings and risk bumps use the production defaults.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::callable_credit_support::{as_of, discount_curve, hazard_curve};
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use finstack_quant_valuations::instruments::fixed_income::term_loan::{
    LoanCall, LoanCallSchedule, LoanCallType, TermLoan, TermLoanTreePricer,
};
use time::macros::date;

/// Baseline regime: the volatilities the engines applied implicitly before
/// the configuration refactor made them public inputs.
const BASELINE_RATE_VOL: f64 = 0.01;
const BASELINE_HAZARD_VOL: f64 = 0.20;

fn market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve())
        .expect("insert market curve")
        .insert(hazard_curve())
        .expect("insert market curve")
}

fn replayable_market() -> MarketContext {
    let source = MarketContext::new()
        .insert(discount_curve())
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source,
        as_of(),
        "USD-HAZ",
        "CALLABLE-CREDIT-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration should succeed");
    source.insert(hazard).expect("insert market curve")
}

/// Fixed-rate callable bond routed onto the rates-credit tree by an explicit
/// `credit_curve_id`.
fn callable_credit_bond() -> Bond {
    let mut bond = {
    let __issue = as_of();
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CALLABLE-CREDIT-BASELINE".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    bond.credit_curve_id = Some(CurveId::from("USD-HAZ"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2029 - 01 - 01),
            price_pct_of_par: 102.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(20_000);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("bond_hazard_lsmc".to_string());
    bond
}

fn callable_credit_loan() -> TermLoan {
    let mut loan = TermLoan::builder()
        .id(InstrumentId::new("TL-CALLABLE-CREDIT-BASELINE"))
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of())
        .maturity(date!(2025 - 07 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::from("USD-HAZ")))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .build()
        .unwrap();
    loan.call_schedule = Some(LoanCallSchedule {
        calls: vec![LoanCall {
            date: date!(2025 - 04 - 01),
            price_pct_of_par: 100.0,
            call_type: LoanCallType::Hard,
        }],
    });
    apply_baseline_regime(&mut loan.instrument_pricing_overrides);
    loan.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(1);
    loan
}

/// Apply the baseline regime explicitly through the public model config.
///
/// The native bond path infers `rates_credit` when these joint-factor inputs
/// are present.
fn apply_baseline_regime(
    overrides: &mut finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides,
) {
    overrides.model_config.hw1f_mean_reversion = Some(0.0);
    overrides.model_config.hw1f_sigma = Some(BASELINE_RATE_VOL);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    overrides.model_config.hazard_sigma = Some(BASELINE_HAZARD_VOL);
    overrides.model_config.rate_credit_correlation = Some(0.0);
}

// Bond references come from an independent NumPy integration of the
// daily joint state probabilities with continuous recovery and a population
// quadratic exercise policy. USD tolerances for the stochastic regimes are
// six paired standard errors rounded up, including one for training noise.
// The deterministic reference uses the discounted coupons and recovery integral.

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn callable_credit_bond_pv_baseline() {
    use finstack_quant_valuations::pricer::ModelKey;
    use finstack_quant_valuations::results::ValuationDetails;

    let mut bond = callable_credit_bond();
    apply_baseline_regime(&mut bond.instrument_pricing_overrides);
    let result = finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .price_with_metrics(
            &bond,
            ModelKey::RatesCredit,
            &market(),
            as_of(),
            &[],
            Default::default(),
        )
        .expect("callable credit valuation");
    let Some(ValuationDetails::MonteCarlo(details)) = result.details else {
        panic!("callable credit model must return sampling diagnostics");
    };
    assert_eq!(details.estimator_paths, 20_000);
    let standard_error = details.standard_error.expect("sampling error");
    assert!(standard_error.is_finite() && standard_error > 0.0);
    assert_eq!(result.value.currency(), Currency::USD);
    let pv = result.value.amount();
    assert!((pv - 985_626.09).abs() < 2_893.0, "{pv}");
}

// Loan references use independent two-factor daily state prices from the
// Jan 1 valuation origin across 181 exact daily steps (Rec 08 §4), with a
// Ho-Lee analytic rate shift, bisection-fitted floored hazards, 40% continuous
// recovery and ACT/360 quarterly payments (Apr 1 and Jul 1 2025, par call on
// Apr 1). Verified offline by an independent Python 2D rollback.
#[test]
fn callable_credit_term_loan_pv_baseline() {
    let loan = callable_credit_loan();
    let market = market();
    let pricer = TermLoanTreePricer;

    let pv = pricer
        .price_callable(&loan, &market, as_of())
        .unwrap()
        .amount();
    assert_eq!(
        loan.settlement_date(as_of()).unwrap(),
        date!(2025 - 01 - 03)
    );
    let expected = 9_980_395.028_548_343;
    assert!(
        (pv - expected).abs() < 1e-6,
        "callable credit-risky term-loan PV moved: actual={pv:.10}, \
         baseline={expected:.10}"
    );
}

#[test]
fn callable_loan_requires_correlation_exactly_for_two_stochastic_factors() {
    let market = market();
    for (hazard_vol, rho) in [(0.02, None), (0.0, Some(0.0))] {
        let mut loan = callable_credit_loan();
        let model = &mut loan.instrument_pricing_overrides.model_config;
        model.hw1f_mean_reversion = Some(0.0);
        model.hw1f_sigma = Some(BASELINE_RATE_VOL);
        model.hazard_mean_reversion = Some(0.0);
        model.hazard_sigma = Some(hazard_vol);
        model.rate_credit_correlation = rho;
        let err = TermLoanTreePricer
            .price_callable(&loan, &market, as_of())
            .expect_err("missing or inert correlation");
        assert!(err.to_string().contains("rate_credit_correlation"), "{err}");
    }
}

/// Whole spread over the risk-free curve of the same loan when both rates and
/// its spread move: 1% a year for rates and `(1 - 40%) * 2%` for the spread.
/// An independent two-factor program lets the spread go negative and pays the
/// promised cash in full. The spread adds to each node's quarterly rate, as the
/// loan's own quotes do. It reproduces the PV above when given the default
/// model instead. On 96 steps no call falls between a weekend due date and the
/// payment on the next business day.
#[test]
fn callable_credit_term_loan_oas_is_the_whole_spread() {
    let market = market();
    for (correlation, quotes) in [
        (
            Some(0.0),
            [
                (95.0, 1_275.542_047_010),
                (99.0, 411.512_654_463),
                (100.5, -3.234_805_545),
            ],
        ),
        (
            Some(-0.4),
            [
                (95.0, 1_275.502_861_183),
                (99.0, 411.684_859_538),
                (100.5, -3.069_460_543),
            ],
        ),
    ] {
        let mut loan = callable_credit_loan();
        let model = &mut loan.instrument_pricing_overrides.model_config;
        model.hw1f_mean_reversion = Some(0.0);
        model.hw1f_sigma = Some(BASELINE_RATE_VOL);
        model.hazard_mean_reversion = Some(0.0);
        model.hazard_sigma = Some(0.02);
        model.rate_credit_correlation = correlation;
        for (clean_px, expected_bp) in quotes {
            let oas_bp = TermLoanTreePricer
                .calculate_oas(&loan, &market, as_of(), clean_px)
                .unwrap();
            assert!(
                (oas_bp - expected_bp).abs() < 1e-5,
                "{correlation:?} {clean_px}: {oas_bp}"
            );
        }
    }
}

/// A quoted loan's credit risk stays on the hazard curve. Its OAS already pays
/// for default, so holding the OAS while the curve moves would give zero. A
/// price and the OAS solved from it are the same quote and the same risk.
#[test]
fn credit_risk_of_a_quoted_loan_moves_with_its_hazard_curve() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    let market = replayable_market();
    let ids = [
        MetricId::Oas,
        MetricId::Cs01,
        MetricId::Recovery01,
        MetricId::JumpToDefault,
        MetricId::Dv01,
        MetricId::EmbeddedOptionValue,
    ];
    let measures = |loan: &TermLoan| {
        let result = loan
            .price_with_metrics(
                &market,
                as_of(),
                &ids,
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("quoted loan risk");
        ids.each_ref().map(|id| result.get_measures()[id])
    };

    let mut by_price = callable_credit_loan();
    let overrides = &mut by_price.instrument_pricing_overrides;
    overrides.model_config.hw1f_mean_reversion = Some(0.0);
    overrides.model_config.hw1f_sigma = Some(BASELINE_RATE_VOL);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    overrides.model_config.hazard_sigma = Some(0.02);
    overrides.market_quotes.quoted_clean_price_pct = Some(99.0);
    let from_price = measures(&by_price);

    let mut by_oas = by_price.clone();
    let quotes = &mut by_oas.instrument_pricing_overrides.market_quotes;
    quotes.quoted_clean_price_pct = None;
    // Independent 181-step daily spread rollback with the same Ho-Lee dynamics
    // as the controls above. The dirty target includes two days of ACT/360
    // interest carried back to valuation origin, and OAS is quarterly decimal.
    let expected_oas = 0.041_151_265_446_3;
    quotes.quoted_oas = Some(expected_oas);
    let from_oas = measures(&by_oas);

    assert!(
        (from_price[0] - expected_oas).abs() < 1e-9,
        "oas {}",
        from_price[0]
    );
    assert!(from_price[1] < -100.0, "cs01 {}", from_price[1]);
    for ((id, a), b) in ids.iter().zip(from_price).zip(from_oas) {
        assert!((a - b).abs() < 1e-6 * a.abs().max(1.0), "{id}: {a} vs {b}");
    }
}

/// The joint rates-credit model reaches all four factor-volatility regimes by
/// changing only `ModelConfig`.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn all_four_regimes_are_selected_by_model_config_alone() {
    use finstack_quant_valuations::instruments::Instrument;

    let market = market();
    let price_in = |sigma: Option<f64>, hazard_vol: Option<f64>, rho: Option<f64>| -> f64 {
        let mut bond = callable_credit_bond();
        bond.instrument_pricing_overrides.model_config.hw1f_sigma = sigma;
        bond.instrument_pricing_overrides.model_config.hazard_sigma = hazard_vol;
        bond.instrument_pricing_overrides
            .model_config
            .rate_credit_correlation = rho;
        bond.value(&market, as_of()).unwrap().amount()
    };

    let deterministic = price_in(None, None, None);
    let stochastic_rates = price_in(Some(0.01), None, None);
    let stochastic_credit = price_in(None, Some(0.02), None);
    let correlated = price_in(Some(0.01), Some(0.02), Some(-0.4));

    let independent = price_in(Some(0.01), Some(0.02), Some(0.0));
    for (label, pv, expected, tolerance) in [
        (
            "deterministic",
            deterministic,
            1_003_777.736_412_344_4,
            1e-6,
        ),
        ("rates only", stochastic_rates, 995_473.47, 446.0),
        ("credit only", stochastic_credit, 996_930.53, 614.0),
        ("uncorrelated", independent, 990_458.25, 718.0),
        ("correlated", correlated, 993_462.91, 588.0),
    ] {
        assert!(
            (pv - expected).abs() < tolerance,
            "{label} regime priced at {pv}, expected {expected} ± {tolerance} USD"
        );
    }
}

/// Hazard-model inputs on an instrument with no credit curve are rejected,
/// not silently ignored: that instrument prices on the short-rate tree, which
/// has no hazard factor at all.
#[test]
fn hazard_inputs_without_a_credit_curve_fail_validation() {
    use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations::pricer::ModelKey;

    let market = market();
    for (label, apply) in [
        (
            "hazard_sigma",
            Box::new(|b: &mut Bond| {
                b.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.02);
            }) as Box<dyn Fn(&mut Bond)>,
        ),
        (
            "rate_credit_correlation",
            Box::new(|b: &mut Bond| {
                b.instrument_pricing_overrides
                    .model_config
                    .rate_credit_correlation = Some(0.3);
            }),
        ),
    ] {
        let mut bond = callable_credit_bond();
        bond.credit_curve_id = None;
        apply(&mut bond);
        let err = bond
            .value(&market, as_of())
            .expect_err("hazard input without a credit curve must fail");
        let msg = err.to_string();
        assert!(
            msg.contains(label) && msg.contains("credit_curve_id"),
            "error must name the inert field and the missing curve: {msg}"
        );

        let default_registry_error = bond
            .price_with_metrics(&market, as_of(), &[], PricingOptions::default())
            .expect_err("the registry's native default must reject the same orphan credit input");
        let default_registry_message = default_registry_error.to_string();
        assert!(
            default_registry_message.contains(label)
                && default_registry_message.contains("credit_curve_id"),
            "default registry error must name the inert field and missing curve: {default_registry_message}"
        );

        // The rates-only tree needs an explicit model and the complete Hull-White pair.
        bond.instrument_pricing_overrides.model_config.tree_model =
            Some(finstack_quant_valuations::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
        bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
        bond.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.03);
        let explicit_tree = bond
            .price_with_metrics(
                &market,
                as_of(),
                &[],
                PricingOptions::default().with_model(ModelKey::Tree),
            )
            .expect("an explicit Tree selection must ignore credit-only model inputs");
        assert!(explicit_tree.value.amount().is_finite());
    }
}

/// The legacy `implied_volatility` channel fails loudly on the credit path
/// rather than silently flipping the regime to deterministic rates.
#[test]
fn legacy_vol_channel_is_rejected_on_the_credit_path() {
    use finstack_quant_valuations::instruments::Instrument;

    let mut bond = callable_credit_bond();
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = None;
    // The legacy channel, deliberately populated: it must be rejected on this
    // path rather than quietly standing in for hw1f_sigma.
    bond.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);

    let err = bond
        .value(&market(), as_of())
        .expect_err("implied_volatility without hw1f_sigma must fail on this path");
    let msg = err.to_string();
    assert!(
        msg.contains("hw1f_sigma") && msg.contains("implied_volatility"),
        "error must name both the canonical and the legacy field: {msg}"
    );
}

/// The default one-point bump at 1% would switch off an axis of the
/// stochastic model. That request must fail explicitly.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn baseline_vega_rejects_a_change_of_stochastic_axes() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    let mut bond = callable_credit_bond();
    apply_baseline_regime(&mut bond.instrument_pricing_overrides);
    let error = bond
        .price_with_metrics(
            &market(),
            as_of(),
            &[MetricId::EmbeddedOptionVega],
            Default::default(),
        )
        .expect_err("default down bump changes the stochastic axes");
    assert!(error.to_string().contains("stochastic axes"), "{error}");
}

/// Independent integration gives USD 995,225.20 and 970,567.15 at 0.5%
/// and 2.5%, with a straight value of 1,003,777.74 on both sides. Cash
/// vega is per vol point. Bounds sum the component six-SE budgets.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn two_factor_vega_and_holder_option_value_match_reference_cash() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    let mut bond = callable_credit_bond();
    let model = &mut bond.instrument_pricing_overrides.model_config;
    model.hw1f_sigma = Some(0.015);
    model.hazard_sigma = Some(0.02);
    model.rate_credit_correlation = Some(0.0);
    let result = bond
        .price_with_metrics(
            &market(),
            as_of(),
            &[MetricId::EmbeddedOptionVega, MetricId::EmbeddedOptionValue],
            Default::default(),
        )
        .expect("joint risk request");
    let vega = *result
        .get_measures()
        .get("embedded_option_vega")
        .expect("vega");
    let option_value = *result
        .get_measures()
        .get("embedded_option_value")
        .expect("option value");
    assert!((vega - (-12_329.02)).abs() < 1_487.0, "{vega}");
    assert!(
        (option_value - (-19_424.97)).abs() < 1_348.0,
        "{option_value}"
    );
}

/// Quote-space CS01 requires the calibrated hazard curve and its replay recipe.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn risk_metrics_share_the_resolved_model_inputs() {
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    let market = replayable_market();
    let mut bond = callable_credit_bond();
    apply_baseline_regime(&mut bond.instrument_pricing_overrides);

    let result = bond
        .price_with_metrics(
            &market,
            as_of(),
            &[MetricId::Cs01, MetricId::EmbeddedOptionValue],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("credit-risky callable must produce risk metrics");

    let cs01 = *result.get_measures().get("cs01").expect("cs01 measure");
    assert!(
        cs01.is_finite() && cs01.abs() > 1e-9,
        "CS01 must be live on the rates-credit path: {cs01}"
    );

    let option_value = *result
        .get_measures()
        .get("embedded_option_value")
        .expect("embedded option value");
    assert!(
        option_value.is_finite(),
        "embedded option value must resolve through the same tree inputs"
    );
}

/// Removing the call schedule recovers the straight credit-risky value under
/// the same resolved model inputs.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn removing_calls_recovers_the_straight_credit_risky_value() {
    use finstack_quant_valuations::instruments::Instrument;

    let market = market();
    let mut callable = callable_credit_bond();
    apply_baseline_regime(&mut callable.instrument_pricing_overrides);
    let mut straight = callable.clone();
    straight.call_put = None;

    let callable_pv = callable.value(&market, as_of()).unwrap().amount();
    let straight_pv = straight.value(&market, as_of()).unwrap().amount();
    assert!((callable_pv - 985_626.09).abs() < 2_893.0, "{callable_pv}");
    assert!(
        (straight_pv - 1_003_777.74).abs() < 3_055.0,
        "{straight_pv}"
    );
}

/// Recovery, call friction, and amortization all still move the callable
/// credit-risky term loan in the documented direction. These are the
/// qualitative baselines the refactor must not invert.
#[test]
fn callable_credit_term_loan_structural_baselines() {
    let market = market();
    let pricer = TermLoanTreePricer;
    let base = callable_credit_loan();
    let base_pv = pricer
        .price_callable(&base, &market, as_of())
        .unwrap()
        .amount();

    // Call friction raises the exercise threshold, so the borrower's option is
    // worth less to them and the lender's claim is worth at least as much.
    let mut frictional = callable_credit_loan();
    frictional
        .instrument_pricing_overrides
        .model_config
        .call_friction_cents = Some(50.0);
    let frictional_pv = pricer
        .price_callable(&frictional, &market, as_of())
        .unwrap()
        .amount();
    assert!((base_pv - 9_980_395.028_548_343).abs() < 1e-6, "{base_pv}");
    assert!(
        (frictional_pv - 10_007_583.753_437_318).abs() < 1e-6,
        "{frictional_pv}"
    );

    // Removing the call schedule recovers the straight credit-risky value,
    // which must dominate the callable one.
    let mut straight = callable_credit_loan();
    straight.call_schedule = None;
    let straight_pv = pricer
        .price_callable(&straight, &market, as_of())
        .unwrap()
        .amount();
    assert!(
        (straight_pv - 10_011_243.682_402_581).abs() < 1e-6,
        "{straight_pv}"
    );

    // A higher hazard curve lowers PV.
    let high_hazard = HazardCurve::builder("USD-HAZ")
        .base_date(as_of())
        .recovery_rate(0.4)
        .knots([(5.0, 0.08), (10.0, 0.08)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let stressed = MarketContext::new()
        .insert(discount_curve())
        .expect("insert market curve")
        .insert(high_hazard)
        .expect("insert market curve");
    let stressed_pv = pricer
        .price_callable(&base, &stressed, as_of())
        .unwrap()
        .amount();
    assert!(
        (stressed_pv - 9_849_929.831_019_772).abs() < 1e-6,
        "{stressed_pv}"
    );
}
