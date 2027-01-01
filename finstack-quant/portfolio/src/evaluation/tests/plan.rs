use super::*;

use crate::evaluation::observed::ObservedEquity;
use crate::position::{Position, PositionUnit};
use crate::test_utils::market_with_usd;
use crate::types::DUMMY_ENTITY_ID;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

fn equity_market() -> MarketContext {
    market_with_usd().insert_price(
        "ABC",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    )
}

fn counting_portfolio(
    id: &str,
    positions: usize,
) -> (Portfolio, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let base_calls = Arc::new(AtomicUsize::new(0));
    let metric_calls = Arc::new(AtomicUsize::new(0));
    let instrument_id = format!("{id}_INSTRUMENT");
    let instrument = ObservedEquity {
        equity: Equity::new(instrument_id.clone(), "ABC", Currency::USD, 1.0, "USD")
            .with_spot_id("ABC"),
        base_value_calls: Arc::clone(&base_calls),
        pv_only_calls: Arc::clone(&metric_calls),
        metric_calls: Arc::clone(&metric_calls),
        configured_calls: Arc::new(AtomicUsize::new(0)),
    };
    let mut builder = Portfolio::builder(id)
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01));
    for index in 0..positions {
        builder = builder.position(
            Position::new(
                format!("{id}_{index}"),
                DUMMY_ENTITY_ID,
                instrument_id.clone(),
                Arc::new(instrument.clone()),
                1.0,
                PositionUnit::Units,
            )
            .expect("counting position"),
        );
    }
    (
        builder.build().expect("counting portfolio"),
        base_calls,
        metric_calls,
    )
}

fn empty_portfolio() -> Portfolio {
    Portfolio::builder("EVALUATION_TEST")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .build()
        .expect("empty portfolio")
}

#[test]
fn empty_only_profile_is_pv_only() {
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Only(Vec::new()),
    });
    assert_eq!(profile.metrics, EvaluationMetricProfile::PvOnly);
    assert_eq!(profile.risk_policy, RiskFailurePolicy::BestEffort);
}

#[test]
fn metric_profiles_are_stably_deduplicated() {
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::Theta, MetricId::Dv01]),
    });
    let EvaluationMetricProfile::Menu(menu) = profile.metrics else {
        panic!("expected metrics profile");
    };
    assert_eq!(menu.as_ref(), &[MetricId::Dv01, MetricId::Theta]);
    assert_eq!(profile.risk_policy, RiskFailurePolicy::Strict);
}

#[test]
fn exact_jobs_are_deduplicated_but_state_and_policy_changes_are_not() {
    let config = FinstackConfig::default();
    let market = market_with_usd();
    let portfolio = empty_portfolio();
    let mut plan = PortfolioEvaluationPlan::new(&config);
    let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
    let market_state = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let best_effort = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Standard,
    });

    let first = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            best_effort.clone(),
            PositionExecution::Auto,
        )
        .expect("first job");
    let duplicate = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            best_effort.clone(),
            PositionExecution::Auto,
        )
        .expect("duplicate job");
    assert_eq!(first, duplicate);
    assert_eq!(plan.jobs.len(), 1);

    let strict = EvaluationProfile {
        risk_policy: RiskFailurePolicy::Strict,
        ..best_effort.clone()
    };
    let strict_job = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            strict,
            PositionExecution::Auto,
        )
        .expect("strict job");
    assert_ne!(first, strict_job);

    let second_market_state = plan.register_market(
        Cow::Borrowed(&market),
        portfolio.as_of + time::Duration::days(1),
    );
    assert_ne!(market_state, second_market_state);
    let dated_job = plan
        .register_evaluation(
            second_market_state,
            portfolio_state,
            best_effort,
            PositionExecution::Auto,
        )
        .expect("dated job");
    assert_ne!(first, dated_job);
}

#[test]
fn duplicate_pv_only_jobs_price_once() {
    let config = FinstackConfig::default();
    let market = equity_market();
    let (portfolio, base_calls, metric_calls) = counting_portfolio("PV_ONLY", 1);
    let mut plan = PortfolioEvaluationPlan::new(&config);
    let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
    let market_state = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    });

    let first = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            profile.clone(),
            PositionExecution::Auto,
        )
        .expect("first PV-only job");
    let duplicate = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            profile,
            PositionExecution::Parallel,
        )
        .expect("duplicate PV-only job");
    assert_eq!(
        first, duplicate,
        "execution policy does not change a job key"
    );

    let outcome = plan.execute();
    assert_eq!(
        outcome
            .get(first)
            .expect("one share")
            .total_base_currency
            .amount(),
        100.
    );
    assert_eq!(base_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        metric_calls.load(Ordering::SeqCst),
        1,
        "PV-only uses the canonical price_with_metrics(..., &[]) path"
    );
}

#[test]
fn state_identity_keeps_distinct_as_of_dates() {
    let config = FinstackConfig::default();
    let market = equity_market();
    let (portfolio, _, _) = counting_portfolio("DATED", 1);
    let mut plan = PortfolioEvaluationPlan::new(&config);
    let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
    let initial = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let next_date = portfolio.as_of + time::Duration::days(1);
    let next = plan.register_market(Cow::Borrowed(&market), next_date);
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    });
    let initial_job = plan
        .register_evaluation(
            initial,
            portfolio_state,
            profile.clone(),
            PositionExecution::Auto,
        )
        .expect("initial job");
    let next_job = plan
        .register_evaluation(next, portfolio_state, profile, PositionExecution::Auto)
        .expect("next-date job");

    let outcome = plan.execute();
    assert_ne!(initial_job, next_job);
    assert_eq!(
        outcome.get(initial_job).expect("initial result").as_of,
        portfolio.as_of
    );
    assert_eq!(outcome.get(next_job).expect("next result").as_of, next_date);
}

#[test]
fn both_policies_reject_an_error_without_an_admitted_mark() {
    let config = FinstackConfig::default();
    let market = market_with_usd();
    let (portfolio, base_calls, metric_calls) = counting_portfolio("METRICS", 1);
    let mut plan = PortfolioEvaluationPlan::new(&config);
    let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
    let market_state = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let best_effort = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
    });
    let strict = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
    });
    let best_effort_job = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            best_effort,
            PositionExecution::Auto,
        )
        .expect("best-effort job");
    let strict_job = plan
        .register_evaluation(
            market_state,
            portfolio_state,
            strict,
            PositionExecution::Auto,
        )
        .expect("strict job");

    let outcome = plan.execute();
    assert!(
        outcome
            .get(best_effort_job)
            .expect_err("unqualified errors have no admitted mark")
            .to_string()
            .contains("METRICS_0")
    );
    assert!(
        outcome
            .get(strict_job)
            .expect_err("strict job must surface metric failure")
            .to_string()
            .contains("METRICS_0")
    );
    assert_eq!(metric_calls.load(Ordering::SeqCst), 2);
    assert_eq!(base_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn serial_and_parallel_position_evaluation_match_in_logical_order() {
    let config = FinstackConfig::default();
    let market = equity_market();
    let (portfolio, _, _) = counting_portfolio("EXECUTION", 64);
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    });

    let mut serial_plan = PortfolioEvaluationPlan::new(&config);
    let serial_portfolio = serial_plan.register_portfolio(Cow::Borrowed(&portfolio));
    let serial_market = serial_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let serial_job = serial_plan
        .register_evaluation(
            serial_market,
            serial_portfolio,
            profile.clone(),
            PositionExecution::Serial,
        )
        .expect("serial job");
    let serial = serial_plan
        .execute()
        .take_valuation(serial_job)
        .expect("serial result");

    let mut parallel_plan = PortfolioEvaluationPlan::new(&config);
    let parallel_portfolio = parallel_plan.register_portfolio(Cow::Borrowed(&portfolio));
    let parallel_market = parallel_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let parallel_job = parallel_plan
        .register_evaluation(
            parallel_market,
            parallel_portfolio,
            profile,
            PositionExecution::Parallel,
        )
        .expect("parallel job");
    let parallel = parallel_plan
        .execute()
        .take_valuation(parallel_job)
        .expect("parallel result");

    assert_eq!(serial.as_of, parallel.as_of);
    assert_eq!(serial.total_base_currency.amount(), 6_400.);
    assert_eq!(parallel.total_base_currency.amount(), 6_400.);
    assert_eq!(
        serial.position_values.keys().collect::<Vec<_>>(),
        parallel.position_values.keys().collect::<Vec<_>>()
    );
    for (position_id, serial_value) in &serial.position_values {
        assert_eq!(serial_value.value_base.amount(), 100.);
        assert_eq!(
            parallel.position_values[position_id].value_base.amount(),
            100.
        );
    }
}

#[test]
fn state_parallel_failures_remain_in_registration_order() {
    let config = FinstackConfig::default();
    let market = market_with_usd();
    let (first_portfolio, _, _) = counting_portfolio("FIRST", 1);
    let (second_portfolio, _, _) = counting_portfolio("SECOND", 1);
    let mut plan = PortfolioEvaluationPlan::new(&config);
    let first_state = plan.register_portfolio(Cow::Borrowed(&first_portfolio));
    let second_state = plan.register_portfolio(Cow::Borrowed(&second_portfolio));
    let market_state = plan.register_market(Cow::Borrowed(&market), first_portfolio.as_of);
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
    });
    let first = plan
        .register_evaluation(
            market_state,
            first_state,
            profile.clone(),
            PositionExecution::Auto,
        )
        .expect("first failure");
    let second = plan
        .register_evaluation(
            market_state,
            second_state,
            profile.clone(),
            PositionExecution::Auto,
        )
        .expect("second failure");
    for _ in 0..3 {
        let state = plan.register_portfolio(Cow::Borrowed(&first_portfolio));
        plan.register_evaluation(
            market_state,
            state,
            profile.clone(),
            PositionExecution::Auto,
        )
        .expect("additional failure");
        let state = plan.register_portfolio(Cow::Borrowed(&second_portfolio));
        plan.register_evaluation(
            market_state,
            state,
            profile.clone(),
            PositionExecution::Auto,
        )
        .expect("additional failure");
    }

    let outcome = plan.execute();
    let failure_ids = outcome
        .results
        .iter()
        .filter_map(|(id, result)| result.is_err().then_some(*id))
        .collect::<Vec<_>>();
    assert_eq!(failure_ids[0], first);
    assert_eq!(failure_ids[1], second);
    assert!(
        outcome
            .get(first)
            .expect_err("first failure")
            .to_string()
            .contains("FIRST_0")
    );
}

#[test]
fn row_evidence_rejects_dead_or_detached_weak_references() {
    let config = FinstackConfig::default();
    let market = equity_market();
    let (portfolio, _, metric_calls) = counting_portfolio("EVIDENCE", 1);
    // Request a supported equity metric so `metric_bases` is heap-allocated
    // rather than sharing the thread-local static `EMPTY_BASES`.
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Delta]),
    });

    let mut initial_plan = PortfolioEvaluationPlan::new(&config);
    let portfolio_state = initial_plan.register_portfolio(Cow::Borrowed(&portfolio));
    let market_state = initial_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let initial_job = initial_plan
        .register_evaluation(
            market_state,
            portfolio_state,
            profile.clone(),
            PositionExecution::Serial,
        )
        .expect("initial job");
    let mut valuation = initial_plan
        .execute()
        .take_valuation(initial_job)
        .expect("baseline valuation");
    let instrument_id = portfolio.positions()[0].instrument.id();
    assert!(
        !valuation.position_values[0].metric_bases.is_empty(),
        "requested metric must allocate non-empty metric_bases"
    );
    assert_eq!(
        Arc::strong_count(&valuation.position_values[0].metric_bases),
        1
    );
    assert_eq!(
        Arc::strong_count(
            valuation.position_values[0]
                .valuation_result
                .as_ref()
                .expect("valuation result")
        ),
        1
    );
    assert!(
        valuation.provenance.as_ref().expect("provenance").rows[0]
            .matches(&valuation.position_values[0], instrument_id)
    );

    // Intact provenance reuses the prior row without repricing.
    {
        let calls_before_reuse = metric_calls.load(Ordering::SeqCst);
        let mut reuse_plan = PortfolioEvaluationPlan::new(&config);
        let sel_portfolio = reuse_plan.register_portfolio(Cow::Borrowed(&portfolio));
        let sel_market = reuse_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let sel_job = reuse_plan
            .register_selective_evaluation(
                sel_market,
                sel_portfolio,
                profile.clone(),
                &valuation,
                PositionInvalidation::new(Vec::new(), false),
            )
            .expect("intact selective job");
        let reused = reuse_plan
            .execute()
            .take_valuation(sel_job)
            .expect("reused valuation");
        assert_eq!(reused.total_base_currency.amount(), 100.0);
        assert_eq!(
            metric_calls.load(Ordering::SeqCst),
            calls_before_reuse,
            "intact provenance must reuse prior valuation without repricing"
        );
    }

    // 1. Cloned-Arc pointer inequality while original strong Arcs stay alive.
    {
        let provenance = valuation.provenance.as_ref().expect("provenance");
        let mut cloned_bases_row = valuation.position_values[0].clone();
        cloned_bases_row.metric_bases = Arc::new((*cloned_bases_row.metric_bases).clone());
        assert_eq!(provenance.rows[0].bases.strong_count(), 1);
        assert!(provenance.rows[0].bases.upgrade().is_some());
        assert!(!provenance.rows[0].matches(&cloned_bases_row, instrument_id));
        drop(cloned_bases_row);

        let mut cloned_result_row = valuation.position_values[0].clone();
        cloned_result_row.valuation_result = cloned_result_row
            .valuation_result
            .as_ref()
            .map(|result| Arc::new((**result).clone()));
        assert_eq!(provenance.rows[0].result.strong_count(), 1);
        assert!(provenance.rows[0].result.upgrade().is_some());
        assert!(!provenance.rows[0].matches(&cloned_result_row, instrument_id));
    }

    // 2. Drop the only strong `metric_bases` Arc in place so `Weak::upgrade()`
    // returns `None`, then verify `matches` is false and selective reuse reprices.
    valuation.position_values[0].metric_bases =
        Arc::new((*valuation.position_values[0].metric_bases).clone());
    {
        let provenance = valuation.provenance.as_ref().expect("provenance");
        assert_eq!(provenance.rows[0].bases.strong_count(), 0);
        assert!(provenance.rows[0].bases.upgrade().is_none());
        assert_eq!(provenance.rows[0].result.strong_count(), 1);
        assert!(!provenance.rows[0].matches(&valuation.position_values[0], instrument_id));
    }
    let calls_before_bases = metric_calls.load(Ordering::SeqCst);
    let mut bases_selective_plan = PortfolioEvaluationPlan::new(&config);
    let sel_portfolio = bases_selective_plan.register_portfolio(Cow::Borrowed(&portfolio));
    let sel_market = bases_selective_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let sel_job = bases_selective_plan
        .register_selective_evaluation(
            sel_market,
            sel_portfolio,
            profile.clone(),
            &valuation,
            PositionInvalidation::new(Vec::new(), false),
        )
        .expect("selective job after bases drop");
    let mut repriced = bases_selective_plan
        .execute()
        .take_valuation(sel_job)
        .expect("repriced valuation after bases drop");
    assert_eq!(repriced.total_base_currency.amount(), 100.0);
    assert_eq!(
        metric_calls.load(Ordering::SeqCst),
        calls_before_bases + 1,
        "expired metric_bases Weak must trigger fresh evaluation"
    );

    // 3. Drop the only strong `valuation_result` Arc in place so `Weak::upgrade()`
    // returns `None`, then verify `matches` is false and selective reuse reprices.
    assert!(
        repriced.provenance.as_ref().expect("provenance").rows[0]
            .matches(&repriced.position_values[0], instrument_id)
    );
    repriced.position_values[0].valuation_result = repriced.position_values[0]
        .valuation_result
        .as_ref()
        .map(|result| Arc::new((**result).clone()));
    {
        let provenance = repriced.provenance.as_ref().expect("provenance");
        assert_eq!(provenance.rows[0].result.strong_count(), 0);
        assert!(provenance.rows[0].result.upgrade().is_none());
        assert_eq!(provenance.rows[0].bases.strong_count(), 1);
        assert!(!provenance.rows[0].matches(&repriced.position_values[0], instrument_id));
    }
    let calls_before_result = metric_calls.load(Ordering::SeqCst);
    let mut result_selective_plan = PortfolioEvaluationPlan::new(&config);
    let sel_portfolio = result_selective_plan.register_portfolio(Cow::Borrowed(&portfolio));
    let sel_market = result_selective_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
    let sel_job = result_selective_plan
        .register_selective_evaluation(
            sel_market,
            sel_portfolio,
            profile,
            &repriced,
            PositionInvalidation::new(Vec::new(), false),
        )
        .expect("selective job after result drop");
    let live = result_selective_plan
        .execute()
        .take_valuation(sel_job)
        .expect("repriced valuation after result drop");
    assert_eq!(live.total_base_currency.amount(), 100.0);
    assert_eq!(
        metric_calls.load(Ordering::SeqCst),
        calls_before_result + 1,
        "expired valuation_result Weak must trigger fresh evaluation"
    );

    // 4. Dangling `Weak::new()` must never match a live row.
    let mut empty_evidence = RowEvidence {
        result: Weak::new(),
        bases: Arc::downgrade(&live.position_values[0].metric_bases),
        native: live.position_values[0].value_native,
        base: live.position_values[0].value_base,
        fx_rate: live.position_values[0].fx_rate.map(f64::to_bits),
        triangulated: live.position_values[0].fx_triangulated,
        inapplicable: live.position_values[0]
            .inapplicable_metrics
            .as_slice()
            .into(),
    };
    assert!(!empty_evidence.matches(&live.position_values[0], instrument_id));
    empty_evidence.result = Arc::downgrade(
        live.position_values[0]
            .valuation_result
            .as_ref()
            .expect("live valuation result"),
    );
    empty_evidence.bases = Weak::new();
    assert!(!empty_evidence.matches(&live.position_values[0], instrument_id));
    empty_evidence.result = Weak::new();
    assert!(!empty_evidence.matches(&live.position_values[0], instrument_id));
}

#[test]
fn take_valuation_drains_all_jobs_in_order_and_rejects_double_take() {
    let config = FinstackConfig::default();
    let market = equity_market();
    let (portfolio, _, _) = counting_portfolio("DRAIN", 1);
    let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    });

    let mut plan = PortfolioEvaluationPlan::new(&config);
    let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
    let mut jobs = Vec::new();
    for day_offset in 0..10_i64 {
        let date = portfolio.as_of + time::Duration::days(day_offset);
        let market_state = plan.register_market(Cow::Borrowed(&market), date);
        let job = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("register dated job");
        jobs.push((date, job));
    }

    let mut outcome = plan.execute();
    for &(expected_date, job) in &jobs {
        let valuation = outcome
            .take_valuation(job)
            .expect("each registered job must drain cleanly");
        assert_eq!(valuation.as_of, expected_date);
        assert_eq!(valuation.total_base_currency.amount(), 100.0);
    }

    let err = outcome
        .take_valuation(jobs[0].1)
        .expect_err("taking a job twice must fail");
    assert!(
        matches!(&err, Error::InvalidInput(msg) if msg.contains("unknown evaluation result")),
        "unexpected error: {err:?}"
    );
}
