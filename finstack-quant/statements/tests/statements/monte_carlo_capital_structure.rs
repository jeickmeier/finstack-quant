//! Monte Carlo evaluation of models with a capital structure.
//!
//! Independent controls use the c1/v1 SHA-256 key, PCG XSL-RR 128/64,
//! Box–Muller draws and R-7 quantiles prepared off-line with Python's
//! hashlib and statistics. The ACT/360 USD ledger settles interest on
//! April 1, July 1 and October 1 (90, 91, 92 days). Each quarter-end sweep
//! takes half of EBITDA net of cash service, rounded to cents (midpoint
//! away from zero) and effective the following day. Coupons retain full precision.
//! Sub-cent tolerances cover binary to decimal conversions only.
#![allow(clippy::expect_used)]

use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, PeriodId, StubKind, Tenor,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::{EcfSweepSpec, PaymentPriority, WaterfallSpec};
use finstack_quant_statements::evaluator::{Evaluator, MonteCarloConfig};
use finstack_quant_statements::types::FinancialStatementInstrument;
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, ForecastSpec};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use time::Month;

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid quarter")
}

fn term_loan(rate: RateSpec) -> FinancialStatementInstrument {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");
    FinancialStatementInstrument::TermLoan(
        TermLoan::builder()
            .id("TL-001".into())
            .currency(Currency::USD)
            .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money"))
            .issue_date(issue)
            .maturity(maturity)
            .rate(rate)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(None)
            .instrument_pricing_overrides(Default::default())
            .attributes(Default::default())
            .build()
            .expect("valid term loan"),
    )
}

/// A levered model whose EBITDA is either forecast (`Some(spec)`) after an
/// actual 2025Q1, or given explicitly for every quarter (`None` with
/// `explicit`). Cash equals EBITDA. Half the cash after service sweeps the loan.
fn levered_model(
    forecast: Option<ForecastSpec>,
    explicit: &[(PeriodId, f64)],
) -> FinancialModelSpec {
    let mut builder = ModelBuilder::new("mc-cs");
    builder
        .periods("2025Q1..Q4", Some("2025Q1"))
        .expect("valid periods");
    let values: Vec<(PeriodId, AmountOrScalar)> = explicit
        .iter()
        .map(|(period, value)| (*period, AmountOrScalar::scalar(*value)))
        .collect();
    let mut builder = match forecast {
        Some(spec) => {
            let mut node = builder.mixed("ebitda");
            node.values(&values);
            node.forecast(spec);
            node.build().expect("valid mixed node")
        }
        None => {
            builder.value("ebitda", &values);
            builder
        }
    };
    builder.compute("cash", "ebitda").expect("valid formula");
    builder
        .compute("debt", "cs.debt_balance.total")
        .expect("valid formula");
    builder
        .compute("interest", "cs.interest_expense.total")
        .expect("valid formula");
    builder
        .compute(
            "coverage",
            "if(sign(cs.interest_expense.total) > 0, \
             cs.debt_balance.total / cs.interest_expense.total, 0)",
        )
        .expect("valid formula");
    builder.add_debt(
        "TL-001",
        term_loan(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        }),
    );
    builder.waterfall(WaterfallSpec {
        priority_of_payments: vec![
            PaymentPriority::Fees,
            PaymentPriority::Interest,
            PaymentPriority::Amortization,
            PaymentPriority::Sweep,
            PaymentPriority::Equity,
        ],
        ecf_sweep: Some(EcfSweepSpec {
            cash_measure: "ebitda".to_string(),
            deductions: vec![
                finstack_quant_statements::capital_structure::EcfTerm::PaidCashInterest,
                finstack_quant_statements::capital_structure::EcfTerm::PaidFees,
                finstack_quant_statements::capital_structure::EcfTerm::PaidScheduledPrincipal,
            ],
            credits: Vec::new(),
            sweep_fraction: 0.5,
            facilities:
                finstack_quant_statements::capital_structure::FacilitySelection::AllEligible,
            payment_lag_days: None,
            step_down: None,
            price: None,
        }),
        available_cash_node: "cash".into(),
        ..Default::default()
    });
    builder.build().expect("valid model")
}

const LEVERED_METRICS: [&str; 5] = ["ebitda", "cash", "debt", "interest", "coverage"];

#[test]
fn monte_carlo_runs_a_model_with_debt_and_varies_cs_nodes() {
    let model = levered_model(
        Some(ForecastSpec::normal(1_000_000.0, 300_000.0, 11)),
        &[(q(1), 1_000_000.0)],
    );
    let config =
        MonteCarloConfig::new(64, 7, LEVERED_METRICS).with_percentiles(vec![0.05, 0.5, 0.95]);
    let first = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, None)
        .expect("Monte Carlo with a capital structure");
    let second = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, None)
        .expect("Monte Carlo with a capital structure");

    for run in [&first, &second] {
        assert!(run.incomplete.is_none());
        assert_eq!(run.n_paths, 64);
        assert_eq!(run.percentiles, [0.05, 0.5, 0.95]);
        assert_eq!(run.forecast_periods, [q(2), q(3), q(4)]);
        // Independently sorted 64-path observations for each Q2–Q4
        // metric. The cash input is the full EBITDA amount before service.
        let earnings = [
            [1656479.040084314, 2381744.544609976, 3187091.2463365947],
            [2079902.1905011889, 3109257.875527417, 4091296.7373594875],
            [2534348.0925022024, 3708577.540145369, 4927435.805650296],
        ];
        for (node, controls, tolerance) in [
            ("ebitda", earnings, 1e-6),
            ("cash", earnings, 1e-6),
            (
                "debt",
                [
                    [8295325.95, 6514537.6525, 4216140.667],
                    [8522548.905, 7059682.39, 4998999.415],
                    [8734260.483, 7581824.295, 5931116.046],
                ],
                1e-6,
            ),
            (
                "interest",
                [
                    [125000., 120069.44444444444, 105995.83158333333],
                    [125000., 120069.44444444444, 108899.23600833333],
                    [125000., 120069.44444444444, 111604.439505],
                ],
                1e-6,
            ),
            (
                "coverage",
                [
                    [66.3626076, 54.25641538230191, 39.436777883783336],
                    [68.18039124, 58.79666073799884, 46.41208654799301],
                    [69.874083864, 63.14532669057259, 53.44072931637866],
                ],
                1e-10,
            ),
        ] {
            for (probability, levels) in [0.05, 0.5, 0.95].into_iter().zip(controls) {
                let series = run
                    .percentile_by_period(node, probability)
                    .expect("required metric");
                assert_eq!(
                    series.keys().copied().collect::<Vec<_>>(),
                    [q(2), q(3), q(4)]
                );
                for (period, expected) in [q(2), q(3), q(4)].into_iter().zip(levels) {
                    let actual = series[&period];
                    assert!(
                        (actual - expected).abs() < tolerance,
                        "{node} {period} p{probability}: {actual}"
                    );
                }
            }
        }
    }
    for node in LEVERED_METRICS {
        assert_eq!(
            first.percentile_results[node].values, second.percentile_results[node].values,
            "{node}"
        );
    }
}

#[test]
fn a_monte_carlo_path_equals_deterministic_evaluation_of_its_samples() {
    let model = levered_model(
        Some(ForecastSpec::normal(1_000_000.0, 300_000.0, 11)),
        &[(q(1), 1_000_000.0)],
    );
    // One path: every percentile is that path's value.
    let path = Evaluator::new()
        .evaluate_monte_carlo(
            &model,
            &MonteCarloConfig::new(1, 99, LEVERED_METRICS).with_percentiles(vec![0.5]),
            None,
        )
        .expect("Monte Carlo with a capital structure");
    // Seed 99, path 0. Q1 sweeps 500,000 from the opening 10m face.
    let explicit = [
        (q(1), 1_000_000.),
        (q(2), 1944467.4988112857),
        (q(3), 3221536.441069264),
        (q(4), 3544410.0439889217),
    ];
    let deterministic = Evaluator::new()
        .evaluate(&levered_model(None, &explicit))
        .expect("deterministic evaluation");
    assert!(path.incomplete.is_none());
    assert_eq!(path.n_paths, 1);
    assert_eq!(path.percentiles, [0.5]);
    assert_eq!(path.forecast_periods, [q(2), q(3), q(4)]);
    for (node, controls, tol) in [
        (
            "ebitda",
            [1944467.4988112857, 3221536.441069264, 3544410.0439889217],
            1e-6,
        ),
        (
            "cash",
            [1944467.4988112857, 3221536.441069264, 3544410.0439889217],
            1e-6,
        ),
        ("debt", [8590266.25, 7039532.75, 5322209.98], 1e-6),
        (
            "interest",
            [125000., 120069.44444444444, 109764.51319444444],
            1e-6,
        ),
        (
            "coverage",
            [68.72213, 58.62884418739156, 48.48752866577078],
            1e-10,
        ),
    ] {
        let simulated = path.percentile_by_period(node, 0.5).expect("simulated");
        assert_eq!(simulated.len(), 3);
        for (period, expected) in [q(2), q(3), q(4)].into_iter().zip(controls) {
            let actual = deterministic.get(node, &period).expect("deterministic");
            assert!((actual - expected).abs() < tol, "{node} {period}: {actual}");
            assert!(
                (simulated[&period] - expected).abs() < tol,
                "{node} {period}: {}",
                simulated[&period]
            );
        }
    }
}

#[test]
fn zero_variance_monte_carlo_equals_deterministic_evaluation() {
    let model = levered_model(
        Some(ForecastSpec::normal(1_200_000.0, 0.0, 11)),
        &[(q(1), 1_000_000.0)],
    );
    let mc = Evaluator::new()
        .evaluate_monte_carlo(&model, &MonteCarloConfig::new(8, 3, LEVERED_METRICS), None)
        .expect("Monte Carlo with a capital structure");
    let deterministic = Evaluator::new()
        .evaluate(&model)
        .expect("deterministic evaluation");

    assert!(mc.incomplete.is_none());
    assert_eq!(mc.n_paths, 8);
    assert_eq!(mc.percentiles, [0.05, 0.5, 0.95]);
    assert_eq!(mc.forecast_periods, [q(2), q(3), q(4)]);
    // Normal increments of 1.2m each period. Closing face after the Q2
    // sweep is USD 8,462,500, the base of the 92-day October coupon.
    for (node, controls, tol) in [
        ("ebitda", [2200000., 3400000., 4600000.], 1e-6),
        ("cash", [2200000., 3400000., 4600000.], 1e-6),
        ("debt", [8462500., 6822534.72, 4576600.69], 1e-6),
        (
            "interest",
            [125000., 120069.44444444444, 108131.94444444444],
            1e-6,
        ),
        (
            "coverage",
            [67.7, 56.82157314517062, 42.324224478838865],
            1e-10,
        ),
    ] {
        for percentile in [0.05, 0.5, 0.95] {
            let series = mc.percentile_by_period(node, percentile).expect("series");
            assert_eq!(series.len(), 3);
            for (period, expected) in [q(2), q(3), q(4)].into_iter().zip(controls) {
                let actual = deterministic.get(node, &period).expect("deterministic");
                assert!((actual - expected).abs() < tol, "{node} {period}: {actual}");
                assert_eq!(series[&period], actual, "{node} {period} p{percentile}");
            }
        }
    }
}

/// A floating-rate loan needs a market. The one Monte Carlo entry point takes
/// the same market, valuation date and cutoff as a market-aware evaluation,
/// and every path's debt service is the deterministic one: only the
/// statement forecast is random.
#[test]
fn monte_carlo_evaluates_floating_debt_on_the_supplied_market() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_statements::evaluator::{MonteCarloContext, ObservationCutoff};

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    use finstack_quant_cashflows::builder::FloatingRateSpec;
    use rust_decimal::Decimal;
    let loan = term_loan(RateSpec::Floating(FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
        spread_bp: Decimal::from(400),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: Some(Decimal::ZERO),
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    }));
    let model = {
        let mut builder = ModelBuilder::new("mc-floating");
        builder
            .periods("2025Q1..Q4", Some("2025Q1"))
            .expect("periods");
        let mut ebitda = builder.mixed("ebitda");
        ebitda.values(&[(q(1), AmountOrScalar::scalar(1_000_000.0))]);
        ebitda.forecast(ForecastSpec::normal(1_000_000.0, 100_000.0, 11));
        let mut builder = ebitda.build().expect("mixed node");
        builder.add_debt("TL-001", loan);
        builder
            .compute("interest", "cs.interest_expense_cash.total")
            .expect("capital reference");
        builder.build().expect("model")
    };
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.03, DayCount::Act360).expect("curve"))
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(
                    Date::from_calendar_date(2024, Month::December, 30).expect("valid date"),
                    0.05,
                )],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixing history"),
        );
    let config = MonteCarloConfig::new(32, 7, ["ebitda", "interest"])
        .with_percentiles(vec![0.05, 0.5, 0.95]);

    // Without a market the floating coupon cannot be projected.
    Evaluator::new()
        .evaluate_monte_carlo(&model, &config, None)
        .expect_err("a floating loan needs a market");

    let context = MonteCarloContext {
        market: &market,
        as_of,
        cutoff: ObservationCutoff::FullSnapshot,
    };
    let results = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, Some(context))
        .expect("market-aware Monte Carlo");
    assert!(results.incomplete.is_none());
    let deterministic = Evaluator::new()
        .evaluate_with_market(&model, &market, as_of, ObservationCutoff::FullSnapshot)
        .expect("deterministic evaluation");
    // SOFR fixing 5%, then 3% continuous forwards converted to simple
    // ACT/360 coupons for 91 and 92 days. Margin is 400 bp.
    for (quarter, expected) in [
        (2, 225000.),
        (3, 177232.7073705773),
        (4, 179183.53026888188),
    ] {
        let actual = deterministic
            .get("interest", &q(quarter))
            .expect("deterministic interest");
        assert!(
            (actual - expected).abs() < 1e-6,
            "Q{quarter} interest {actual}"
        );
        // Debt service does not vary across paths: every level is the same.
        for level in [0.05, 0.5, 0.95] {
            let value = results
                .percentile_by_period("interest", level)
                .expect("interest")[&q(quarter)];
            assert!(
                (value - expected).abs() < 1e-6,
                "Q{quarter} p{level}: {value}"
            );
        }
    }
    assert_eq!(results.n_paths, 32);
    assert_eq!(results.forecast_periods, [q(2), q(3), q(4)]);
    assert_eq!(results.percentiles, [0.05, 0.5, 0.95]);
    // The 32-path EBITDA forecast has 100k volatility and run seed 7.
    for (p, levels) in [
        (
            0.05,
            [1838720.3815459143, 2799308.280964265, 3746376.0240819156],
        ),
        (
            0.5,
            [2030282.0330788612, 3011938.0955160274, 4083702.9934973894],
        ),
        (
            0.95,
            [2179453.839164011, 3230716.3702822193, 4296169.6069034105],
        ),
    ] {
        let series = results.percentile_by_period("ebitda", p).expect("ebitda");
        assert_eq!(series.len(), 3);
        for (period, expected) in [q(2), q(3), q(4)].into_iter().zip(levels) {
            assert!((series[&period] - expected).abs() < 1e-6);
        }
    }
    // The same seed and context replay the same result.
    let again = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, Some(context))
        .expect("replay");
    assert_eq!(
        serde_json::to_value(&results).expect("serialize"),
        serde_json::to_value(&again).expect("serialize")
    );
}

#[test]
fn monte_carlo_covenant_consequences_are_independent_per_path() {
    use finstack_quant_covenants::{CovenantConsequence, CovenantType};
    use finstack_quant_statements::capital_structure::{
        CapitalStructureCovenantsSpec, CovenantObservationBinding, CovenantStatementUnit,
        FacilitySelection,
    };
    use std::collections::BTreeMap;

    let mut builder = ModelBuilder::new("mc-covenant-isolation");
    builder
        .periods("2025Q1..Q4", Some("2025Q1"))
        .expect("periods");
    builder.currency(Currency::USD);
    builder.add_debt(
        "TL-001",
        term_loan(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        }),
    );

    let mut ebitda = builder.mixed("ebitda");
    ebitda.values(&[(
        q(1),
        AmountOrScalar::Amount(Money::new(3_000_000.0, Currency::USD).expect("money")),
    )]);
    ebitda.forecast(ForecastSpec::log_normal(-0.18, 0.25, 99));
    let mut builder = ebitda.build().expect("mixed ebitda");

    // Ratio: Debt / EBITDA. Breaches > 4.0x when EBITDA < 2.5M (~50% of paths in Q2).
    builder
        .compute("leverage", "cs.debt_balance.total / ebitda")
        .expect("leverage");
    builder
        .compute("interest", "cs.interest_expense_cash.total")
        .expect("interest");

    let covenant_spec = finstack_quant_covenants::CovenantSpec::with_metric(
        finstack_quant_covenants::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max-lev",
            finstack_quant_covenants::CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        )
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: rust_decimal::Decimal::from(300_u32),
        }),
        "debt_to_ebitda",
    )
    .with_denominator_metric("ebitda");
    builder.covenants(CapitalStructureCovenantsSpec {
        specs: vec![covenant_spec],
        bindings: BTreeMap::from([
            (
                "debt_to_ebitda".to_string(),
                CovenantObservationBinding {
                    node: "leverage".to_string(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "ebitda".to_string(),
                CovenantObservationBinding {
                    node: "ebitda".to_string(),
                    unit: CovenantStatementUnit::Money {
                        currency: Currency::USD,
                    },
                },
            ),
        ]),
        waivers: Vec::new(),
        consequence_targets: FacilitySelection::AllEligible,
        conflict_policy: finstack_quant_covenants::ConsequenceConflictPolicy {
            rate_increase: finstack_quant_covenants::RateConflictRule::Cumulative,
            cash_sweep: finstack_quant_covenants::SweepConflictRule::MaxFraction,
            cash_trap: finstack_quant_covenants::SweepConflictRule::MaxFraction,
            accelerate_maturity: finstack_quant_covenants::MaturityConflictRule::EarliestDate,
        },
        enforce_consequences: true,
    });

    let model = builder.build().expect("model with covenants");

    // Deterministic baseline where EBITDA is comfortably high (no breach): 5% base coupon.
    let base_model = {
        let mut b = ModelBuilder::new("mc-cov-base");
        b.periods("2025Q1..Q4", Some("2025Q1")).expect("periods");
        b.currency(Currency::USD);
        b.add_debt(
            "TL-001",
            term_loan(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            }),
        );
        b.constant(
            "ebitda",
            AmountOrScalar::Amount(Money::new(10_000_000.0, Currency::USD).expect("money")),
        )
        .expect("ebitda");
        b.compute("interest", "cs.interest_expense_cash.total")
            .expect("interest");
        b.build().expect("base model")
    };
    let base_eval = Evaluator::new().evaluate(&base_model).expect("base eval");
    for (quarter, expected) in [
        (2, 125000.),
        (3, 126388.88888888889),
        (4, 127777.77777777778),
    ] {
        assert!(
            (base_eval
                .get("interest", &q(quarter))
                .expect("base interest")
                - expected)
                .abs()
                < 1e-6
        );
    }

    let config = MonteCarloConfig::new(64, 17, ["interest", "leverage"])
        .with_percentiles(vec![0.05, 0.5, 0.95]);
    let results = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, None)
        .expect("monte carlo covenants");

    assert!(results.incomplete.is_none());
    assert_eq!(results.n_paths, 64);
    assert_eq!(results.forecast_periods, [q(2), q(3), q(4)]);
    // Constant USD 10m face and lognormal EBITDA, sorted by path ratio.
    for (p, levels) in [
        (
            0.05,
            [2.511956247831013, 3.06183301011519, 3.347495941388312],
        ),
        (
            0.5,
            [3.873145959911126, 5.371124886751198, 5.953801437222872],
        ),
        (
            0.95,
            [5.745614283066486, 8.836765956406085, 10.211058471562552],
        ),
    ] {
        let series = results
            .percentile_by_period("leverage", p)
            .expect("leverage");
        assert_eq!(series.len(), 3);
        for (period, expected) in [q(2), q(3), q(4)].into_iter().zip(levels) {
            assert!((series[&period] - expected).abs() < 1e-10);
        }
    }
    // Seed 17 gives 29 Q2 breaches out of 64 paths. The 300 bp step
    // begins July 1 and is paid on October 1, so only the upper tail
    // of the October coupon reflects 8% instead of 5%.
    assert_eq!(results.percentiles, [0.05, 0.5, 0.95]);
    for (probability, october) in [
        (0.05, 127777.77777777778),
        (0.5, 127777.77777777778),
        (0.95, 204444.44444444444),
    ] {
        let series = results
            .percentile_by_period("interest", probability)
            .expect("interest series");
        assert_eq!(series.len(), 3);
        for (quarter, expected) in [(2, 125000.), (3, 126388.88888888889), (4, october)] {
            let actual = series[&q(quarter)];
            assert!(
                (actual - expected).abs() < 1e-6,
                "Q{quarter} p{probability} interest {actual}"
            );
        }
    }

    // Deterministic replay with the same seed matches bit-for-bit.
    let replay = Evaluator::new()
        .evaluate_monte_carlo(&model, &config, None)
        .expect("replay");
    assert_eq!(
        serde_json::to_value(&results).expect("serialize"),
        serde_json::to_value(&replay).expect("serialize")
    );
}
