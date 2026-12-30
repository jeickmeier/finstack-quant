//! Qualification tests covering COVENANTS-01..07, 11, and 12 invariants.

use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_covenants::templates::{
    self, MonetaryTemplateTerm, ProjectFinanceDscrTiers, QualitativeTemplateTerm,
    RatioTemplateTerm, TemplateCovenantTerms,
};
use finstack_quant_covenants::{
    ComparisonRounding, ConsequenceApplicationOutcome, ConsequenceConflictPolicy,
    ConsequenceTarget, ConsequenceTargetError, Covenant, CovenantBreach, CovenantConsequence,
    CovenantEngine, CovenantForecastConfig, CovenantOutcome, CovenantReport, CovenantScope,
    CovenantSpec, CovenantType, CovenantValue, CovenantWaiver, CovenantWindow, CureBasis,
    CureRecord, DatedCovenantReports, DatedMetricSeries, DatedMetrics, HashMapMetricSource,
    HeadroomOverflow, IncurrenceAction, IndeterminatePolicy, IndeterminateReason,
    MaturityConflictRule, ModelTimeSeries, RateConflictRule, SpringingCondition, SweepConflictRule,
    ThresholdSource, ThresholdTest, TrackingScope, forecast_breaches, reports_table,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;

#[derive(Clone, Debug)]
struct MockLoan {
    id: String,
    maturity: Option<Date>,
    rate_bp: Decimal,
    sweep: Decimal,
    blocks: bool,
    fail_on_collateral: bool,
}

impl ConsequenceTarget for MockLoan {
    fn target_id(&self) -> &str {
        &self.id
    }

    fn current_maturity(&self) -> Option<Date> {
        self.maturity
    }

    fn apply_consequence(
        &mut self,
        consequence: &CovenantConsequence,
        _execution_date: Date,
    ) -> std::result::Result<(), ConsequenceTargetError> {
        match consequence {
            CovenantConsequence::RateIncrease { bp_increase } => {
                self.rate_bp += *bp_increase;
                Ok(())
            }
            CovenantConsequence::CashSweep { sweep_fraction } => {
                self.sweep = *sweep_fraction;
                Ok(())
            }
            CovenantConsequence::BlockDistributions => {
                self.blocks = true;
                Ok(())
            }
            CovenantConsequence::AccelerateMaturity { new_maturity } => {
                self.maturity = Some(*new_maturity);
                Ok(())
            }
            CovenantConsequence::RequireCollateral { .. } if self.fail_on_collateral => {
                Err(ConsequenceTargetError::MissingTypedInput(
                    "collateral pledge schedule absent".into(),
                ))
            }
            _ => Ok(()),
        }
    }
}

fn lev(label: &str, threshold: f64, scope: CovenantScope, cure: Option<i32>) -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold },
            label,
            scope,
            Tenor::quarterly(),
            true,
            cure,
        ),
        "debt_to_ebitda",
    )
    .with_denominator_metric("ebitda")
}

#[test]
fn explicit_denominators_required_for_all_ten_built_in_ratios() {
    let ratio_types = [
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        CovenantType::MaxTotalLeverage { threshold: 5.0 },
        CovenantType::MaxSeniorLeverage { threshold: 3.5 },
        CovenantType::MaxNetDebtToEbitda { threshold: 4.0 },
        CovenantType::MinInterestCoverage { threshold: 2.0 },
        CovenantType::MinFixedChargeCoverage { threshold: 1.25 },
        CovenantType::MinDscr { threshold: 1.2 },
        CovenantType::MinAssetCoverage { threshold: 1.5 },
        CovenantType::MaxLtv { threshold: 0.65 },
        CovenantType::MinDebtYield { threshold: 0.08 },
    ];
    for cov_type in ratio_types {
        let missing = CovenantSpec::with_metric(
            Covenant::new(
                cov_type.clone(),
                cov_type.covenant_id(),
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "metric",
        );
        assert!(
            missing.validate().is_err(),
            "{cov_type:?} must require denominator"
        );
        let with_denom = missing.with_denominator_metric("denom");
        assert!(
            with_denom.validate().is_ok(),
            "{cov_type:?} with denominator must validate"
        );
    }
}

#[test]
fn exact_money_decimal_precision_rounding_signed_zero_and_headroom_overflow() {
    let capex = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxCapex {
                threshold: CovenantValue::Money(Money::from_decimal(
                    dec!(100_000_000.00),
                    Currency::USD,
                )),
            },
            "capex",
            CovenantScope::Maintenance,
            Tenor::annual(),
            true,
            None,
        ),
        "capex_metric",
    );
    let eng = CovenantEngine::new(vec![capex]);
    let over_by_cent = HashMapMetricSource::from_pairs([(
        "capex_metric",
        CovenantValue::Money(Money::from_decimal(dec!(100_000_000.01), Currency::USD)),
    )])
    .unwrap();
    let r = &eng
        .evaluate(
            &over_by_cent,
            date!(2026 - 12 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["capex"];
    assert_eq!(r.outcome, CovenantOutcome::Breached);
    assert_eq!(
        r.headroom_raw,
        Some(CovenantValue::Money(Money::from_decimal(
            dec!(-0.01),
            Currency::USD
        )))
    );

    // Currency mismatch rejected.
    let wrong_ccy = HashMapMetricSource::from_pairs([(
        "capex_metric",
        CovenantValue::Money(Money::from_decimal(dec!(50.00), Currency::EUR)),
    )])
    .unwrap();
    assert!(
        eng.evaluate(
            &wrong_ccy,
            date!(2026 - 12 - 31),
            CovenantScope::Maintenance
        )
        .is_err()
    );

    // Agreement rounding (2 decimal places bankers) turns 4.504 into 4.50 => pass.
    let mut rounded = lev("lev_r", 4.50, CovenantScope::Maintenance, Some(30));
    rounded.covenant = rounded
        .covenant
        .with_comparison_rounding(ComparisonRounding {
            scale: 2,
            mode: RoundingMode::Bankers,
        });
    let r_rep = &CovenantEngine::new(vec![rounded])
        .evaluate(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.504), ("ebitda", 10.0)])
                .unwrap(),
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["lev_r"];
    assert_eq!(r_rep.outcome, CovenantOutcome::Passed);
    assert!(r_rep.applied_rounding.is_some());

    // Signed zero value is valid gross leverage; tiny threshold causes relative-only overflow.
    let tiny = lev("tiny", 1e-308, CovenantScope::Maintenance, Some(30));
    let tiny_rep = &CovenantEngine::new(vec![tiny])
        .evaluate(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", 10.0), ("ebitda", 10.0)]).unwrap(),
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["tiny"];
    assert_eq!(tiny_rep.outcome, CovenantOutcome::Breached);
    assert_eq!(tiny_rep.headroom, None);
    assert_eq!(
        tiny_rep.headroom_raw,
        Some(CovenantValue::Scalar(1e-308 - 10.0))
    );
    assert_eq!(
        tiny_rep.headroom_overflow,
        Some(HeadroomOverflow::RelativeOnly)
    );

    let neg_zero = &CovenantEngine::new(vec![lev("gz", 4.5, CovenantScope::Maintenance, Some(30))])
        .evaluate(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", -0.0), ("ebitda", 10.0)]).unwrap(),
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["gz"];
    assert_eq!(neg_zero.outcome, CovenantOutcome::Passed);
    assert_eq!(neg_zero.indeterminate_reason, None);

    // Absolute overflow on extreme f64 values.
    let huge = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::Custom {
                metric: "x".into(),
                test: ThresholdTest::Maximum(CovenantValue::Scalar(-f64::MAX)),
            },
            "huge",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        ),
        "x",
    );
    let huge_rep = &CovenantEngine::new(vec![huge])
        .evaluate(
            &HashMapMetricSource::from_pairs([("x", f64::MAX)]).unwrap(),
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["huge"];
    assert_eq!(huge_rep.outcome, CovenantOutcome::Breached);
    assert_eq!(
        huge_rep.headroom_overflow,
        Some(HeadroomOverflow::AbsoluteAndRelative)
    );
    assert_eq!(huge_rep.headroom_raw, None);
}

#[test]
fn waiver_effective_interval_checks_masked_and_window_only_labels() {
    let mut eng = CovenantEngine::new(vec![lev(
        "base_only",
        4.5,
        CovenantScope::Maintenance,
        Some(30),
    )]);
    eng.add_window(CovenantWindow {
        start: date!(2026 - 01 - 01),
        end: date!(2026 - 06 - 30),
        covenants: vec![lev("win_only", 4.0, CovenantScope::Maintenance, Some(30))],
    });
    // Waiver for base_only entirely inside window where win_only replaces it -> rejected!
    eng.add_waiver(CovenantWaiver {
        covenant_id: "base_only".into(),
        effective_date: date!(2026 - 02 - 01),
        expiry_date: Some(date!(2026 - 05 - 01)),
        amended_threshold: None,
        description: "masked".into(),
    });
    assert!(eng.validate().is_err());

    // Waiver for win_only strictly outside its window -> rejected!
    eng.waivers = vec![CovenantWaiver {
        covenant_id: "win_only".into(),
        effective_date: date!(2026 - 07 - 01),
        expiry_date: Some(date!(2026 - 12 - 31)),
        amended_threshold: None,
        description: "outside window".into(),
    }];
    assert!(eng.validate().is_err());

    // Open-ended waiver for win_only overlaps the window -> accepted!
    eng.waivers = vec![CovenantWaiver {
        covenant_id: "win_only".into(),
        effective_date: date!(2026 - 06 - 30),
        expiry_date: None,
        amended_threshold: Some(CovenantValue::Scalar(5.25)),
        description: "endpoint overlap".into(),
    }];
    assert!(eng.validate().is_ok());

    let rep = &eng
        .evaluate(
            &HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap(),
            date!(2026 - 06 - 30),
            CovenantScope::Maintenance,
        )
        .unwrap()["win_only"];
    assert_eq!(rep.outcome, CovenantOutcome::Passed);
    assert_eq!(rep.threshold_source, Some(ThresholdSource::Amendment));
    assert_eq!(rep.covenant_type, "Debt/EBITDA <= 5.25x");
}

#[test]
fn chronology_replay_incurrence_actions_and_captured_threshold_cure_rule() {
    // 1. Replay safety, backdating rejection, and amendment does NOT cure.
    let mut eng = CovenantEngine::new(vec![lev("lev", 4.0, CovenantScope::Maintenance, Some(30))]);
    let breach_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.8), ("ebitda", 100.0)]).unwrap();
    eng.evaluate_and_track(&breach_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    // Identical replay is a no-op.
    eng.evaluate_and_track(&breach_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    assert_eq!(eng.breach_history.len(), 1);
    assert_eq!(eng.tracking_log.len(), 1);
    // Conflicting repeat on same date fails.
    let pass_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 3.5), ("ebitda", 100.0)]).unwrap();
    assert!(
        eng.evaluate_and_track(&pass_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
            .is_err()
    );
    // Backdated call fails.
    assert!(
        eng.evaluate_and_track(&pass_m, date!(2026 - 03 - 30), TrackingScope::Maintenance)
            .is_err()
    );

    // Later amendment raising threshold to 5.0 lets evaluation pass at 4.8,
    // yet leaves the original breach episode OPEN because 4.8 > captured 4.0!
    eng.add_waiver(CovenantWaiver {
        covenant_id: "lev".into(),
        effective_date: date!(2026 - 04 - 05),
        expiry_date: None,
        amended_threshold: Some(CovenantValue::Scalar(5.0)),
        description: "amendment".into(),
    });
    let amended_rep = &eng
        .evaluate_and_track(&breach_m, date!(2026 - 04 - 10), TrackingScope::Maintenance)
        .unwrap()["lev"];
    assert_eq!(amended_rep.outcome, CovenantOutcome::Passed);
    assert!(!eng.breach_history[0].is_cured());

    // Documented cure closes the episode with dated evidence.
    let ep_id = eng.breach_history[0].episode_id.clone();
    eng.record_cure(
        &ep_id,
        CureRecord {
            cured_date: date!(2026 - 04 - 15),
            basis: CureBasis::DocumentedCure,
            observed_value: None,
            evidence: "Executed lender cure notice".into(),
        },
    )
    .unwrap();
    assert!(eng.breach_history[0].is_cured());

    // 2. Two distinct same-day incurrence actions tracked independently.
    let mut inc_eng = CovenantEngine::new(vec![lev("inc", 4.0, CovenantScope::Incurrence, None)]);
    for action_id in ["deal-a", "deal-b"] {
        inc_eng
            .evaluate_and_track(
                &breach_m,
                date!(2026 - 06 - 30),
                TrackingScope::Incurrence(IncurrenceAction {
                    action_id: action_id.into(),
                    occurrence_date: date!(2026 - 06 - 30),
                }),
            )
            .unwrap();
    }
    assert_eq!(inc_eng.breach_history.len(), 2);
}

#[test]
fn consequence_ordering_conflict_policy_partial_commit_and_retry() {
    let spec_a = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinDscr { threshold: 1.25 },
            "a_dscr",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        )
        .with_consequence(CovenantConsequence::CashSweep {
            sweep_fraction: dec!(1.0),
        })
        .with_consequence(CovenantConsequence::RequireCollateral {
            description: "pledge accounts".into(),
        }),
        "dscr",
    )
    .with_denominator_metric("ds");

    let spec_b = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxLtv { threshold: 0.70 },
            "b_ltv",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        )
        .with_consequence(CovenantConsequence::CashSweep {
            sweep_fraction: dec!(0.5),
        })
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(12.5),
        }),
        "ltv",
    )
    .with_denominator_metric("value");

    let mut eng = CovenantEngine::new(vec![spec_a, spec_b]);
    let m = HashMapMetricSource::from_pairs([
        ("dscr", 1.1),
        ("ds", 10.0),
        ("ltv", 0.8),
        ("value", 100.0),
    ])
    .unwrap();
    eng.evaluate_and_track(&m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let ids: Vec<String> = eng
        .breach_history
        .iter()
        .map(|b| b.episode_id.clone())
        .collect();

    let reject_policy = ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::Cumulative,
        cash_sweep: SweepConflictRule::RejectConflict,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    };
    let mut loan = MockLoan {
        id: "tl-1".into(),
        maturity: Some(date!(2030 - 01 - 01)),
        rate_bp: Decimal::ZERO,
        sweep: Decimal::ZERO,
        blocks: false,
        fail_on_collateral: true,
    };
    assert!(
        eng.apply_consequences(&ids, &mut loan, date!(2026 - 04 - 01), reject_policy)
            .is_err()
    );
    assert_eq!(loan.sweep, Decimal::ZERO);

    let max_policy = ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::Cumulative,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    };
    let partial = eng
        .apply_consequences(&ids, &mut loan, date!(2026 - 04 - 01), max_policy)
        .unwrap();
    // CashSweep 1.0 committed, RequireCollateral deferred missing input.
    assert_eq!(partial.committed.len(), 1);
    assert_eq!(loan.sweep, dec!(1.0));
    assert_eq!(
        partial.failure.unwrap().outcome,
        ConsequenceApplicationOutcome::DeferredMissingInput
    );

    // Retry resumes cleanly and keeps sweep at 1.0 (not overwritten by 0.5!).
    loan.fail_on_collateral = false;
    let retry = eng
        .apply_consequences(&ids, &mut loan, date!(2026 - 04 - 02), max_policy)
        .unwrap();
    assert!(retry.failure.is_none());
    assert_eq!(retry.committed.len(), 3);
    assert_eq!(loan.sweep, dec!(1.0));
    assert_eq!(loan.rate_bp, dec!(12.5));
}

#[test]
fn series_period_membership_empty_validation_and_cov_lite_forecast_coverage() {
    let eng = CovenantEngine::new(vec![lev("lev", 4.5, CovenantScope::Maintenance, Some(30))]);
    let empty_res = eng
        .evaluate_series(&[], CovenantScope::Maintenance)
        .unwrap();
    assert!(empty_res.is_empty());

    let series = DatedMetricSeries::new(vec![DatedMetrics {
        date: date!(2026 - 03 - 31),
        is_actual: Some(false),
        metrics: [("debt_to_ebitda".into(), CovenantValue::Scalar(4.0))]
            .into_iter()
            .collect(),
    }])
    .unwrap();
    // Non-daily period and unknown daily period rejected.
    assert!(
        series
            .period_end_date(&PeriodId::quarter(2026, 1).unwrap())
            .is_err()
    );
    assert!(
        series
            .period_end_date(&PeriodId::day(2026, 1).unwrap())
            .is_err()
    );

    // CovLite qualitative restriction remains visible in BatchCovenantForecast::coverage.
    let cov_lite = templates::CovenantTemplate::CovLite {
        total_leverage: RatioTemplateTerm {
            terms: TemplateCovenantTerms {
                label: "total_lev".into(),
                scope: CovenantScope::Incurrence,
                test_frequency: Tenor::quarterly(),
                is_active: true,
                cure_period_days: None,
                consequences: Vec::new(),
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
            threshold: 6.0,
            metric_id: "total_leverage".into(),
            denominator_metric_id: "ebitda".into(),
        },
        senior_leverage: RatioTemplateTerm {
            terms: TemplateCovenantTerms {
                label: "senior_lev".into(),
                scope: CovenantScope::Incurrence,
                test_frequency: Tenor::quarterly(),
                is_active: true,
                cure_period_days: None,
                consequences: Vec::new(),
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
            threshold: 4.0,
            metric_id: "senior_leverage".into(),
            denominator_metric_id: "ebitda".into(),
        },
        negative_restriction: QualitativeTemplateTerm {
            terms: TemplateCovenantTerms {
                label: "neg_secured".into(),
                scope: CovenantScope::Incurrence,
                test_frequency: Tenor::annual(),
                is_active: true,
                cure_period_days: None,
                consequences: Vec::new(),
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
            description: "No additional secured debt without consent".into(),
        },
        conflict_policy: ConsequenceConflictPolicy {
            rate_increase: RateConflictRule::Cumulative,
            cash_sweep: SweepConflictRule::MaxFraction,
            cash_trap: SweepConflictRule::MaxFraction,
            accelerate_maturity: MaturityConflictRule::EarliestDate,
        },
    };
    let cl_eng = CovenantEngine::from_template(&cov_lite).unwrap();
    let cl_series = DatedMetricSeries::new(vec![DatedMetrics {
        date: date!(2026 - 03 - 31),
        is_actual: Some(false),
        metrics: [
            ("total_leverage".into(), CovenantValue::Scalar(5.0)),
            ("senior_leverage".into(), CovenantValue::Scalar(3.5)),
            ("ebitda".into(), CovenantValue::Scalar(100.0)),
        ]
        .into_iter()
        .collect(),
    }])
    .unwrap();
    let batch = forecast_breaches(
        &cl_eng,
        &cl_series,
        CovenantForecastConfig::deterministic(CovenantScope::Incurrence),
    )
    .unwrap();
    assert!(batch.breaches.is_empty());
    let neg_cov = batch
        .coverage
        .iter()
        .find(|c| c.covenant_id == "neg_secured")
        .unwrap();
    assert_eq!(neg_cov.outcome, CovenantOutcome::RequiresExternalAssessment);

    // Inverted ProjectFinance DSCR tiers rejected.
    let bad_pf = templates::CovenantTemplate::ProjectFinance {
        dscr_tiers: ProjectFinanceDscrTiers {
            metric_id: "dscr".into(),
            denominator_metric_id: "ds".into(),
            default_dscr: 1.25,
            default_terms: TemplateCovenantTerms {
                label: "d".into(),
                scope: CovenantScope::Maintenance,
                test_frequency: Tenor::quarterly(),
                is_active: true,
                cure_period_days: Some(60),
                consequences: vec![CovenantConsequence::Default],
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
            lockup_dscr: 1.20,
            lockup_terms: TemplateCovenantTerms {
                label: "l".into(),
                scope: CovenantScope::Maintenance,
                test_frequency: Tenor::quarterly(),
                is_active: true,
                cure_period_days: None,
                consequences: vec![CovenantConsequence::BlockDistributions],
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
        },
        min_liquidity: MonetaryTemplateTerm {
            terms: TemplateCovenantTerms {
                label: "liq".into(),
                scope: CovenantScope::Maintenance,
                test_frequency: Tenor::quarterly(),
                is_active: true,
                cure_period_days: None,
                consequences: Vec::new(),
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
            threshold: CovenantValue::Decimal(dec!(1000)),
            metric_id: "liq".into(),
        },
        max_net_leverage: RatioTemplateTerm {
            terms: TemplateCovenantTerms {
                label: "net".into(),
                scope: CovenantScope::Maintenance,
                test_frequency: Tenor::quarterly(),
                is_active: true,
                cure_period_days: None,
                consequences: Vec::new(),
                springing_condition: None,
                indeterminate_policy: IndeterminatePolicy::Indeterminate,
                comparison_rounding: None,
            },
            threshold: 5.0,
            metric_id: "net_lev".into(),
            denominator_metric_id: "ebitda".into(),
        },
        conflict_policy: ConsequenceConflictPolicy {
            rate_increase: RateConflictRule::Cumulative,
            cash_sweep: SweepConflictRule::MaxFraction,
            cash_trap: SweepConflictRule::MaxFraction,
            accelerate_maturity: MaturityConflictRule::EarliestDate,
        },
    };
    assert!(templates::covenant_template(&bad_pf).is_err());

    // Gate ordering: inactive & waived skip missing springing trigger reads; missing trigger is Incomplete.
    let mut g = lev("g", 4.5, CovenantScope::Maintenance, Some(30));
    g.covenant.is_active = false;
    g.covenant.springing_condition = Some(SpringingCondition {
        metric_id: "missing_trigger".into(),
        test: ThresholdTest::Minimum(CovenantValue::Scalar(0.5)),
    });
    let g_rep = &CovenantEngine::new(vec![g.clone()])
        .evaluate(
            &HashMapMetricSource::default(),
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["g"];
    assert_eq!(g_rep.outcome, CovenantOutcome::Inactive);

    g.covenant.is_active = true;
    let inc_rep = &CovenantEngine::new(vec![g])
        .evaluate(
            &HashMapMetricSource::default(),
            date!(2026 - 03 - 31),
            CovenantScope::Maintenance,
        )
        .unwrap()["g"];
    assert_eq!(inc_rep.outcome, CovenantOutcome::Incomplete);
}

#[test]
fn cross_episode_max_rate_earliest_date_and_reject_conflict_seed_history() {
    let ep_a = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "ep_a",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        )
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(50),
        })
        .with_consequence(CovenantConsequence::AccelerateMaturity {
            new_maturity: date!(2026 - 06 - 30),
        }),
        "debt_to_ebitda",
    )
    .with_denominator_metric("ebitda");

    let ep_b = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 2.5 },
            "ep_b",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        )
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(100),
        })
        .with_consequence(CovenantConsequence::AccelerateMaturity {
            new_maturity: date!(2026 - 09 - 30),
        }),
        "interest_coverage",
    )
    .with_denominator_metric("interest");

    let mut eng = CovenantEngine::new(vec![ep_a, ep_b]);
    let m = HashMapMetricSource::from_pairs([
        ("debt_to_ebitda", 5.0),
        ("ebitda", 10.0),
        ("interest_coverage", 1.5),
        ("interest", 10.0),
    ])
    .unwrap();
    eng.evaluate_and_track(&m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let id_a = eng.breach_history[0].episode_id.clone();
    let id_b = eng.breach_history[1].episode_id.clone();

    let policy = ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::MaxRate,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    };
    let mut loan = MockLoan {
        id: "tl-max".into(),
        maturity: Some(date!(2030 - 01 - 01)),
        rate_bp: Decimal::ZERO,
        sweep: Decimal::ZERO,
        blocks: false,
        fail_on_collateral: false,
    };

    // Execute episode A first, then episode B in a separate call.
    let rep_a = eng
        .apply_consequences(
            std::slice::from_ref(&id_a),
            &mut loan,
            date!(2026 - 04 - 01),
            policy,
        )
        .unwrap();
    assert!(rep_a.failure.is_none());
    assert_eq!(loan.rate_bp, dec!(50));
    assert_eq!(loan.maturity, Some(date!(2026 - 06 - 30)));

    // RejectConflict must detect already-applied uncured episode A on the same target.
    let reject = ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::RejectConflict,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    };
    assert!(
        eng.apply_consequences(
            std::slice::from_ref(&id_b),
            &mut loan,
            date!(2026 - 04 - 02),
            reject,
        )
        .is_err()
    );
    assert_eq!(loan.rate_bp, dec!(50));

    // Under MaxRate + EarliestDate: B raises rate by delta 50 (total 100, not 150)
    // and keeps maturity 2026-06-30 without failing on 2026-09-30 >= current maturity.
    let rep_b = eng
        .apply_consequences(&[id_b], &mut loan, date!(2026 - 04 - 02), policy)
        .unwrap();
    assert!(rep_b.failure.is_none());
    assert_eq!(rep_b.committed.len(), 2);
    assert_eq!(loan.rate_bp, dec!(100));
    assert_eq!(loan.maturity, Some(date!(2026 - 06 - 30)));
    // Captured original consequence recorded for exact prefix validation.
    assert_eq!(
        eng.breach_history[1].consequence_applications[0].consequence,
        CovenantConsequence::RateIncrease {
            bp_increase: dec!(100),
        }
    );
    assert!(eng.validate().is_ok());
}

#[test]
fn numerical_cure_validates_observation_domain_rounding_and_threshold() {
    let mut eng = CovenantEngine::new(vec![lev("lev", 4.5, CovenantScope::Maintenance, Some(30))]);
    let breach_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    eng.evaluate_and_track(&breach_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let ep_id = eng.breach_history[0].episode_id.clone();

    // Still-breaching scalar rejected by record_cure and strict JSON restore.
    let bad_cure = CureRecord {
        cured_date: date!(2026 - 04 - 15),
        basis: CureBasis::NumericalRecovery,
        observed_value: Some(CovenantValue::Scalar(6.0)),
        evidence: "Invalid cure".into(),
    };
    assert!(eng.record_cure(&ep_id, bad_cure.clone()).is_err());
    assert!(!eng.breach_history[0].is_cured());

    let mut bad_breach = eng.breach_history[0].clone();
    bad_breach.cure = Some(bad_cure);
    let bad_json = serde_json::to_string(&bad_breach).unwrap();
    assert!(CovenantBreach::from_json(&bad_json).is_err());

    // Wrong domain (Decimal vs Scalar, Money vs Scalar) rejected.
    for wrong in [
        CovenantValue::Decimal(dec!(4.0)),
        CovenantValue::Money(Money::new(4.0, Currency::USD).unwrap()),
    ] {
        assert!(
            eng.record_cure(
                &ep_id,
                CureRecord {
                    cured_date: date!(2026 - 04 - 15),
                    basis: CureBasis::NumericalRecovery,
                    observed_value: Some(wrong),
                    evidence: "Wrong domain".into(),
                },
            )
            .is_err()
        );
    }

    // Compliant observation closes episode and round-trips through JSON.
    eng.record_cure(
        &ep_id,
        CureRecord {
            cured_date: date!(2026 - 04 - 15),
            basis: CureBasis::NumericalRecovery,
            observed_value: Some(CovenantValue::Scalar(4.4)),
            evidence: "Compliant cure certificate".into(),
        },
    )
    .unwrap();
    assert!(eng.breach_history[0].is_cured());
    let rt = CovenantBreach::from_json(&eng.breach_history[0].to_json().unwrap()).unwrap();
    assert_eq!(rt, eng.breach_history[0]);

    // Rounding-aware numerical cure: 2-dp Bankers accepts 4.504 against 4.50 and rejects 4.506.
    let mut rounded_spec = lev("lev_r", 4.50, CovenantScope::Maintenance, Some(30));
    rounded_spec.covenant = rounded_spec
        .covenant
        .with_comparison_rounding(ComparisonRounding {
            scale: 2,
            mode: RoundingMode::Bankers,
        });
    let mut rounded_eng = CovenantEngine::new(vec![rounded_spec]);
    rounded_eng
        .evaluate_and_track(&breach_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let r_ep_id = rounded_eng.breach_history[0].episode_id.clone();
    assert!(
        rounded_eng
            .record_cure(
                &r_ep_id,
                CureRecord {
                    cured_date: date!(2026 - 04 - 15),
                    basis: CureBasis::NumericalRecovery,
                    observed_value: Some(CovenantValue::Scalar(4.506)),
                    evidence: "Rounds to 4.51".into(),
                },
            )
            .is_err()
    );
    rounded_eng
        .record_cure(
            &r_ep_id,
            CureRecord {
                cured_date: date!(2026 - 04 - 15),
                basis: CureBasis::NumericalRecovery,
                observed_value: Some(CovenantValue::Scalar(4.504)),
                evidence: "Rounds to 4.50".into(),
            },
        )
        .unwrap();
    assert!(rounded_eng.breach_history[0].is_cured());
}

#[test]
fn indeterminate_contractual_breach_retains_rounding_for_cure() {
    let rounding = ComparisonRounding {
        scale: 2,
        mode: RoundingMode::Bankers,
    };
    let mut spec = lev("lev_indet_r", 4.50, CovenantScope::Maintenance, Some(30));
    spec.covenant = spec
        .covenant
        .with_indeterminate_policy(IndeterminatePolicy::ContractualBreach)
        .with_comparison_rounding(rounding);
    let mut eng = CovenantEngine::new(vec![spec]);

    let indet_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", -1.0)]).unwrap();
    let initial = eng
        .evaluate_and_track(&indet_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let initial_rep = &initial["lev_indet_r"];
    assert_eq!(initial_rep.outcome, CovenantOutcome::Breached);
    assert!(initial_rep.actual_value.is_none());
    assert_eq!(
        initial_rep.indeterminate_reason,
        Some(IndeterminateReason::NonPositiveDenominator)
    );
    assert_eq!(eng.breach_history.len(), 1);
    assert!(eng.breach_history[0].actual_value.is_none());
    assert_eq!(
        eng.breach_history[0].indeterminate_reason,
        Some(IndeterminateReason::NonPositiveDenominator)
    );
    assert_eq!(eng.breach_history[0].applied_rounding, Some(rounding));
    assert!(!eng.breach_history[0].is_cured());

    let still_breaching_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.506), ("ebitda", 10.0)]).unwrap();
    let mid = eng
        .evaluate_and_track(
            &still_breaching_m,
            date!(2026 - 04 - 10),
            TrackingScope::Maintenance,
        )
        .unwrap();
    assert_eq!(mid["lev_indet_r"].outcome, CovenantOutcome::Breached);
    assert!(!eng.breach_history[0].is_cured());

    let cure_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.504), ("ebitda", 10.0)]).unwrap();
    let cured_res = eng
        .evaluate_and_track(&cure_m, date!(2026 - 04 - 15), TrackingScope::Maintenance)
        .unwrap();
    assert_eq!(cured_res["lev_indet_r"].outcome, CovenantOutcome::Passed);
    assert!(eng.breach_history[0].is_cured());
    let cure = eng.breach_history[0].cure.as_ref().unwrap();
    assert_eq!(cure.cured_date, date!(2026 - 04 - 15));
    assert_eq!(cure.basis, CureBasis::NumericalRecovery);
    assert_eq!(cure.observed_value, Some(CovenantValue::Scalar(4.504)));
    assert!(eng.validate().is_ok());
    let rt = CovenantBreach::from_json(&eng.breach_history[0].to_json().unwrap()).unwrap();
    assert_eq!(rt, eng.breach_history[0]);
}

#[test]
fn consequence_execution_and_recording_reject_target_changes() {
    let mut spec_a = lev("lev_a", 4.5, CovenantScope::Maintenance, None);
    spec_a.covenant = spec_a
        .covenant
        .with_consequence(CovenantConsequence::BlockDistributions)
        .with_consequence(CovenantConsequence::RequireCollateral {
            description: "pledge".into(),
        });
    let mut spec_b = lev("lev_b", 4.5, CovenantScope::Maintenance, None);
    spec_b.covenant = spec_b
        .covenant
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(25),
        });
    let mut eng = CovenantEngine::new(vec![spec_a, spec_b]);
    let m = HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    eng.evaluate_and_track(&m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let ep_a = eng.breach_history[0].episode_id.clone();
    let ep_b = eng.breach_history[1].episode_id.clone();

    let policy = ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::Cumulative,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    };

    // Empty target ID is rejected before any mutation.
    let mut blank = MockLoan {
        id: "   ".into(),
        maturity: None,
        rate_bp: Decimal::ZERO,
        sweep: Decimal::ZERO,
        blocks: false,
        fail_on_collateral: false,
    };
    assert!(
        eng.apply_consequences(
            std::slice::from_ref(&ep_a),
            &mut blank,
            date!(2026 - 04 - 01),
            policy,
        )
        .is_err()
    );

    // Partial execution on loan A commits action 0 and defers action 1.
    let mut loan_a = MockLoan {
        id: "loan-a".into(),
        maturity: None,
        rate_bp: Decimal::ZERO,
        sweep: Decimal::ZERO,
        blocks: false,
        fail_on_collateral: true,
    };
    let partial = eng
        .apply_consequences(
            std::slice::from_ref(&ep_a),
            &mut loan_a,
            date!(2026 - 04 - 01),
            policy,
        )
        .unwrap();
    assert_eq!(partial.committed.len(), 1);
    assert!(loan_a.blocks);

    // Applying partially executed ep_a to loan B rejects before mutation (even in a batch with ep_b).
    let mut loan_b = MockLoan {
        id: "loan-b".into(),
        maturity: None,
        rate_bp: Decimal::ZERO,
        sweep: Decimal::ZERO,
        blocks: false,
        fail_on_collateral: false,
    };
    assert!(
        eng.apply_consequences(
            &[ep_b, ep_a.clone()],
            &mut loan_b,
            date!(2026 - 04 - 02),
            policy,
        )
        .is_err()
    );
    assert!(!loan_b.blocks);
    assert_eq!(loan_b.rate_bp, Decimal::ZERO);
    assert!(eng.breach_history[1].consequence_applications.is_empty());

    // Finish ep_a on loan A, then confirm full episode still rejects loan B.
    loan_a.fail_on_collateral = false;
    let done = eng
        .apply_consequences(
            std::slice::from_ref(&ep_a),
            &mut loan_a,
            date!(2026 - 04 - 03),
            policy,
        )
        .unwrap();
    assert!(done.failure.is_none());
    assert_eq!(done.committed.len(), 1);
    assert!(
        eng.apply_consequences(
            std::slice::from_ref(&ep_a),
            &mut loan_b,
            date!(2026 - 04 - 04),
            policy,
        )
        .is_err()
    );
    assert!(!loan_b.blocks);

    // record_applied_consequence and CovenantBreach::from_json reject mixed targets.
    assert!(
        eng.record_applied_consequence(
            &ep_a,
            "loan-b",
            date!(2026 - 04 - 05),
            CovenantConsequence::BlockDistributions,
        )
        .is_err()
    );
    let mut mixed = eng.breach_history[0].clone();
    mixed.consequence_applications[1].instrument_id = "loan-b".into();
    let mixed_json = serde_json::to_string(&mixed).unwrap();
    assert!(CovenantBreach::from_json(&mixed_json).is_err());
}

#[test]
fn rounded_scalar_report_roundtrips_and_exports_tables() {
    let mut rounded = lev("lev_r", 4.50, CovenantScope::Maintenance, Some(30));
    rounded.covenant = rounded
        .covenant
        .with_comparison_rounding(ComparisonRounding {
            scale: 2,
            mode: RoundingMode::Bankers,
        });
    let eng = CovenantEngine::new(vec![rounded]);
    let src =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.504), ("ebitda", 10.0)]).unwrap();
    let reports = eng
        .evaluate(&src, date!(2026 - 03 - 31), CovenantScope::Maintenance)
        .unwrap();
    let rep = &reports["lev_r"];
    assert_eq!(rep.outcome, CovenantOutcome::Passed);
    assert_eq!(rep.threshold, Some(CovenantValue::Scalar(4.50)));
    assert_eq!(rep.headroom_raw, Some(CovenantValue::Decimal(dec!(0))));
    assert!(rep.validate().is_ok());

    let json = rep.to_json().unwrap();
    let rt = CovenantReport::from_json(&json).unwrap();
    assert_eq!(&rt, rep);
    assert_eq!(rep.to_table().unwrap().get_row_count(), 1);
    assert_eq!(
        reports_table(reports.iter().map(|(k, v)| (k.as_str(), v)))
            .unwrap()
            .get_row_count(),
        1
    );
    let mut tampered = rep.clone();
    tampered.headroom_raw = Some(CovenantValue::Scalar(0.0));
    assert!(tampered.validate().is_err());

    let dated = vec![DatedCovenantReports {
        as_of: date!(2026 - 03 - 31),
        is_actual: None,
        reports,
    }];
    assert_eq!(
        DatedCovenantReports::to_table(&dated)
            .unwrap()
            .get_row_count(),
        1
    );
}

#[test]
fn consequence_watermark_cured_recording_and_episode_id_encoding() {
    // 1. Watermark rejects backdated apply_consequences and record_applied_consequence
    //    without mutating target or engine, while preserving completed-replay no-ops.
    let mut spec = lev("lev_wm", 4.5, CovenantScope::Maintenance, None);
    spec.covenant = spec
        .covenant
        .with_consequence(CovenantConsequence::RateIncrease {
            bp_increase: dec!(25),
        })
        .with_consequence(CovenantConsequence::BlockDistributions);
    let mut eng = CovenantEngine::new(vec![spec]);
    let breach_m =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 5.0), ("ebitda", 10.0)]).unwrap();
    eng.evaluate_and_track(&breach_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let ep_id = eng.breach_history[0].episode_id.clone();

    assert!(
        eng.record_applied_consequence(
            &ep_id,
            "loan-wm",
            date!(2026 - 04 - 10),
            CovenantConsequence::RateIncrease {
                bp_increase: dec!(25),
            },
        )
        .unwrap()
    );
    // Backdated new application before 2026-04-10 watermark fails.
    let policy = ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::Cumulative,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    };
    let mut loan = MockLoan {
        id: "loan-wm".into(),
        maturity: None,
        rate_bp: dec!(25),
        sweep: Decimal::ZERO,
        blocks: false,
        fail_on_collateral: false,
    };
    assert!(
        eng.apply_consequences(
            std::slice::from_ref(&ep_id),
            &mut loan,
            date!(2026 - 04 - 05),
            policy,
        )
        .is_err()
    );
    assert!(!loan.blocks);
    assert!(
        eng.record_applied_consequence(
            &ep_id,
            "loan-wm",
            date!(2026 - 04 - 05),
            CovenantConsequence::BlockDistributions,
        )
        .is_err()
    );
    assert_eq!(eng.breach_history[0].consequence_applications.len(), 1);

    // At watermark, remaining action succeeds; replaying completed episode before watermark is a no-op.
    assert!(
        eng.record_applied_consequence(
            &ep_id,
            "loan-wm",
            date!(2026 - 04 - 10),
            CovenantConsequence::BlockDistributions,
        )
        .unwrap()
    );
    let replay = eng
        .apply_consequences(
            std::slice::from_ref(&ep_id),
            &mut loan,
            date!(2026 - 04 - 05),
            policy,
        )
        .unwrap();
    assert!(replay.committed.is_empty());
    assert!(replay.failure.is_none());
    assert!(
        !eng.record_applied_consequence(
            &ep_id,
            "loan-wm",
            date!(2026 - 04 - 05),
            CovenantConsequence::BlockDistributions,
        )
        .unwrap()
    );

    // 2. record_applied_consequence rejects new applications after a documented cure,
    //    while preserving replay no-op for an already applied entry.
    let mut cured_spec = lev("lev_cured", 4.5, CovenantScope::Maintenance, None);
    cured_spec.covenant = cured_spec
        .covenant
        .with_consequence(CovenantConsequence::BlockDistributions)
        .with_consequence(CovenantConsequence::DrawStop);
    let mut cured_eng = CovenantEngine::new(vec![cured_spec]);
    cured_eng
        .evaluate_and_track(&breach_m, date!(2026 - 03 - 31), TrackingScope::Maintenance)
        .unwrap();
    let cured_ep = cured_eng.breach_history[0].episode_id.clone();
    assert!(
        cured_eng
            .record_applied_consequence(
                &cured_ep,
                "loan-c",
                date!(2026 - 04 - 01),
                CovenantConsequence::BlockDistributions,
            )
            .unwrap()
    );
    cured_eng
        .record_cure(
            &cured_ep,
            CureRecord {
                cured_date: date!(2026 - 04 - 05),
                basis: CureBasis::DocumentedCure,
                observed_value: None,
                evidence: "Lender cure letter".into(),
            },
        )
        .unwrap();
    assert!(
        cured_eng
            .record_applied_consequence(
                &cured_ep,
                "loan-c",
                date!(2026 - 04 - 06),
                CovenantConsequence::DrawStop,
            )
            .is_err()
    );
    assert!(
        !cured_eng
            .record_applied_consequence(
                &cured_ep,
                "loan-c",
                date!(2026 - 04 - 06),
                CovenantConsequence::BlockDistributions,
            )
            .unwrap()
    );

    // 3. Colon-containing covenant/action pairs produce distinct episode IDs.
    let mut inc_eng = CovenantEngine::new(vec![
        lev("a:b", 4.5, CovenantScope::Incurrence, None),
        lev("a", 4.5, CovenantScope::Incurrence, None),
    ]);
    inc_eng
        .evaluate_and_track(
            &breach_m,
            date!(2026 - 06 - 30),
            TrackingScope::Incurrence(IncurrenceAction {
                action_id: "c".into(),
                occurrence_date: date!(2026 - 06 - 30),
            }),
        )
        .unwrap();
    inc_eng
        .evaluate_and_track(
            &breach_m,
            date!(2026 - 06 - 30),
            TrackingScope::Incurrence(IncurrenceAction {
                action_id: "b:c".into(),
                occurrence_date: date!(2026 - 06 - 30),
            }),
        )
        .unwrap();
    let ids: std::collections::BTreeSet<&str> = inc_eng
        .breach_history
        .iter()
        .map(|b| b.episode_id.as_str())
        .collect();
    assert_eq!(ids.len(), 4);
    assert!(inc_eng.validate().is_ok());
}
