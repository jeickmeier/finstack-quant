use super::*;

use crate::position::{Position, PositionUnit};
use crate::test_utils::market_with_usd;
use crate::types::DUMMY_ENTITY_ID;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use std::any::Any;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

#[derive(Clone)]
struct CountingInstrument {
    id: String,
    attributes: Attributes,
    base_calls: Arc<AtomicUsize>,
    metric_calls: Arc<AtomicUsize>,
    metrics_fail: bool,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    CountingInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for CountingInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        Ok(finstack_quant_valuations::instruments::MarketDependencies::new())
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> InstrumentType {
        // Bond, not Basket: the metric menu is narrowed per position to
        // what the instrument type has calculators for, and `basket` has
        // no `dv01`. The mock must claim a type that can produce the
        // metrics these tests request.
        InstrumentType::Bond
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        &self.attributes
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.base_calls.fetch_add(1, Ordering::SeqCst);
        Ok(Money::from((100_i64, Currency::USD)))
    }

    fn price_with_metrics(
        &self,
        _market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        options: PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        self.metric_calls.fetch_add(1, Ordering::SeqCst);
        if self.metrics_fail {
            return Err(finstack_quant_core::Error::Validation(format!(
                "metric failure for {}",
                self.id
            ))
            .into());
        }
        let config = options
            .config
            .ok_or_else(|| finstack_quant_core::Error::Validation("missing config".to_string()))?;
        Ok(ValuationResult::stamped_with_meta(
            self.id(),
            as_of,
            Money::from((100_i64, Currency::USD)),
            finstack_quant_core::config::results_meta(config.as_ref()),
        ))
    }
}

fn counting_portfolio(
    id: &str,
    positions: usize,
    metrics_fail: bool,
) -> (Portfolio, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let base_calls = Arc::new(AtomicUsize::new(0));
    let metric_calls = Arc::new(AtomicUsize::new(0));
    let instrument_id = format!("{id}_INSTRUMENT");
    let instrument = CountingInstrument {
        id: instrument_id.clone(),
        attributes: Attributes::new(),
        base_calls: Arc::clone(&base_calls),
        metric_calls: Arc::clone(&metric_calls),
        metrics_fail,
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
    let market = market_with_usd();
    let (portfolio, base_calls, metric_calls) = counting_portfolio("PV_ONLY", 1, false);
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
    assert!(outcome.get(first).is_ok());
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
    let market = market_with_usd();
    let (portfolio, _, _) = counting_portfolio("DATED", 1, false);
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
    let (portfolio, base_calls, metric_calls) = counting_portfolio("METRICS", 1, true);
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
            .contains("metric failure for METRICS_INSTRUMENT")
    );
    assert!(
        outcome
            .get(strict_job)
            .expect_err("strict job must surface metric failure")
            .to_string()
            .contains("metric failure for METRICS_INSTRUMENT")
    );
    assert_eq!(metric_calls.load(Ordering::SeqCst), 2);
    assert_eq!(base_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn serial_and_parallel_position_evaluation_match_in_logical_order() {
    let config = FinstackConfig::default();
    let market = market_with_usd();
    let (portfolio, _, _) = counting_portfolio("EXECUTION", 64, false);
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
    assert_eq!(serial.total_base_currency, parallel.total_base_currency);
    assert_eq!(
        serial.position_values.keys().collect::<Vec<_>>(),
        parallel.position_values.keys().collect::<Vec<_>>()
    );
    for (position_id, serial_value) in &serial.position_values {
        assert_eq!(
            parallel.position_values[position_id].value_base,
            serial_value.value_base
        );
    }
}

#[test]
fn state_parallel_failures_remain_in_registration_order() {
    let config = FinstackConfig::default();
    let market = market_with_usd();
    let (first_portfolio, _, _) = counting_portfolio("FIRST", 1, true);
    let (second_portfolio, _, _) = counting_portfolio("SECOND", 1, true);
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
            .contains("FIRST_INSTRUMENT")
    );
}
