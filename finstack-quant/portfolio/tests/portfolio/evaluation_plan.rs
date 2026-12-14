//! Public-boundary acceptance tests for the request-scoped evaluation engine.
//!
//! Exact job-ID and cache-construction details remain crate-private and are
//! covered by the evaluation module's unit tests. These tests exercise the
//! public compatibility adapters that must compile requests into that engine.

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio, value_portfolio_at,
};
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use std::any::Any;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

#[derive(Clone, Default)]
struct Probe {
    base_calls: Arc<AtomicUsize>,
    pv_only_calls: Arc<AtomicUsize>,
    metric_calls: Arc<AtomicUsize>,
    observed_dates: Arc<Mutex<Vec<Date>>>,
    observed_metrics: Arc<Mutex<Vec<Vec<MetricId>>>>,
}

#[derive(Clone)]
struct ProbedInstrument {
    id: String,
    attributes: Attributes,
    instrument_type: InstrumentType,
    value: f64,
    fail_base: bool,
    fail_metrics: bool,
    probe: Probe,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    ProbedInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for ProbedInstrument {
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
        self.instrument_type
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
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.probe.base_calls.fetch_add(1, Ordering::SeqCst);
        self.probe
            .observed_dates
            .lock()
            .expect("date probe lock")
            .push(as_of);
        if self.fail_base {
            return Err(finstack_quant_core::Error::Validation(format!(
                "configured PV failure for {}",
                self.id
            )));
        }
        Ok(Money::new(self.value, Currency::USD).expect("valid money fixture"))
    }

    fn price_with_metrics(
        &self,
        _market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
        options: PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        if metrics.is_empty() {
            self.probe.pv_only_calls.fetch_add(1, Ordering::SeqCst);
        } else {
            self.probe.metric_calls.fetch_add(1, Ordering::SeqCst);
        }
        self.probe
            .observed_dates
            .lock()
            .expect("date probe lock")
            .push(as_of);
        self.probe
            .observed_metrics
            .lock()
            .expect("metric probe lock")
            .push(metrics.to_vec());
        if self.fail_base {
            return Err(finstack_quant_core::Error::Validation(format!(
                "configured PV failure for {}",
                self.id
            ))
            .into());
        }
        let config = options.config.as_deref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "evaluation executor did not attach its request config".to_string(),
            )
        })?;
        let result = ValuationResult::stamped_with_meta(
            self.id(),
            as_of,
            Money::new(self.value, Currency::USD).expect("valid money fixture"),
            finstack_quant_core::config::results_meta(config),
        );
        if self.fail_metrics && !metrics.is_empty() {
            return crate::common::failed_metric_batch(
                result,
                metrics,
                &options,
                format!("configured metric failure for {}", self.id),
            );
        }
        Ok(result)
    }
}

fn build_probed_portfolio(
    position_count: usize,
    fail_base_indices: &[usize],
    fail_metrics: bool,
) -> (Portfolio, Vec<Probe>) {
    let mut builder = Portfolio::builder(format!("EVALUATION_{position_count}"))
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .entity(Entity::new("ENTITY"));
    let mut probes = Vec::with_capacity(position_count);

    for index in 0..position_count {
        let probe = Probe::default();
        let instrument_id = format!("INSTRUMENT_{index:04}");
        let instrument: Arc<dyn Instrument> = Arc::new(ProbedInstrument {
            id: instrument_id.clone(),
            attributes: Attributes::new(),
            // `bond` has calculators for the metrics these tests request; the
            // menu is narrowed per position to the instrument type's own
            // registered metrics.
            instrument_type: InstrumentType::Bond,
            value: (index + 1) as f64,
            fail_base: fail_base_indices.contains(&index),
            fail_metrics,
            probe: probe.clone(),
        });
        builder = builder.position(
            Position::new(
                format!("POSITION_{index:04}"),
                "ENTITY",
                instrument_id,
                instrument,
                1.0,
                PositionUnit::Units,
            )
            .expect("valid probed position"),
        );
        probes.push(probe);
    }

    (builder.build().expect("valid probed portfolio"), probes)
}

/// Two positions of different instrument types, so a single portfolio metric
/// list covers each of them only in part.
///
/// `bond` has a `dv01` calculator; `basket` has none, but both inherit the
/// universally registered `theta`.
fn build_mixed_type_portfolio() -> (Portfolio, Probe, Probe) {
    let mut builder = Portfolio::builder("EVALUATION_MIXED")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .entity(Entity::new("ENTITY"));
    let mut probes = Vec::with_capacity(2);

    for (index, instrument_type) in [InstrumentType::Bond, InstrumentType::Basket]
        .into_iter()
        .enumerate()
    {
        let probe = Probe::default();
        let instrument_id = format!("INSTRUMENT_{index:04}");
        let instrument: Arc<dyn Instrument> = Arc::new(ProbedInstrument {
            id: instrument_id.clone(),
            attributes: Attributes::new(),
            instrument_type,
            value: (index + 1) as f64,
            fail_base: false,
            fail_metrics: false,
            probe: probe.clone(),
        });
        builder = builder.position(
            Position::new(
                format!("POSITION_{index:04}"),
                "ENTITY",
                instrument_id,
                instrument,
                1.0,
                PositionUnit::Units,
            )
            .expect("valid probed position"),
        );
        probes.push(probe);
    }

    let mut probes = probes.into_iter();
    (
        builder.build().expect("valid probed portfolio"),
        probes.next().expect("bond probe"),
        probes.next().expect("basket probe"),
    )
}

/// A portfolio metric list is a menu: each position is asked for the part its
/// own instrument type supports, and the remainder is reported rather than
/// dropped unseen. Without this a mixed book could not be valued under any
/// risk list broader than the metrics every instrument type happens to share.
#[test]
fn a_metric_list_is_narrowed_per_position_and_the_narrowing_is_reported() {
    let (portfolio, bond_probe, basket_probe) = build_mixed_type_portfolio();
    let market = MarketContext::new();
    let config = FinstackConfig::default();

    let valuation = value_portfolio(
        &portfolio,
        &market,
        &config,
        &PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::Theta]),
        },
    )
    .expect("a mixed book values under a metric list no single position supports");

    assert_eq!(
        bond_probe.observed_metrics.lock().expect("probe lock")[0],
        vec![MetricId::Dv01, MetricId::Theta]
    );
    assert_eq!(
        basket_probe.observed_metrics.lock().expect("probe lock")[0],
        vec![MetricId::Theta],
        "basket has no dv01 calculator, so dv01 is never requested of it"
    );

    let bond = &valuation.position_values["POSITION_0000"];
    assert!(bond.inapplicable_metrics.is_empty());
    assert!(bond.risk_metrics_complete);

    let basket = &valuation.position_values["POSITION_0001"];
    assert_eq!(basket.inapplicable_metrics, vec![MetricId::Dv01]);
    assert!(
        basket.risk_metrics_complete,
        "structural narrowing is not a risk failure"
    );
    assert!(valuation.degraded_positions.is_empty());
}

fn pv_only_options() -> PortfolioValuationOptions {
    PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(Vec::new()),
    }
}

#[test]
fn public_profile_normalization_preserves_pv_only_and_stable_metric_order() {
    let (portfolio, probes) = build_probed_portfolio(1, &[], false);
    let market = MarketContext::new();
    let config = FinstackConfig::default();

    value_portfolio(&portfolio, &market, &config, &pv_only_options()).expect("PV-only valuation");
    assert_eq!(probes[0].base_calls.load(Ordering::SeqCst), 0);
    assert_eq!(probes[0].pv_only_calls.load(Ordering::SeqCst), 1);
    assert_eq!(probes[0].metric_calls.load(Ordering::SeqCst), 0);

    let metric_options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::Theta, MetricId::Dv01]),
    };
    value_portfolio(&portfolio, &market, &config, &metric_options).expect("exact-metric valuation");

    assert_eq!(probes[0].metric_calls.load(Ordering::SeqCst), 1);
    let observed_metrics = probes[0]
        .observed_metrics
        .lock()
        .expect("metric probe lock");
    assert_eq!(observed_metrics[0], Vec::<MetricId>::new());
    assert_eq!(
        observed_metrics[1],
        vec![MetricId::Dv01, MetricId::Theta],
        "the executor must stably deduplicate an exact metric profile"
    );
}

#[test]
fn strict_and_best_effort_profiles_remain_distinct() {
    let (portfolio, probes) = build_probed_portfolio(1, &[], true);
    let market = MarketContext::new();
    let config = FinstackConfig::default();
    let metrics = RequestedMetrics::Only(vec![MetricId::Dv01]);

    let best_effort = value_portfolio(
        &portfolio,
        &market,
        &config,
        &PortfolioValuationOptions {
            strict_risk: false,
            metrics: metrics.clone(),
        },
    )
    .expect("best-effort valuation should retain PV");
    assert_eq!(best_effort.degraded_positions.len(), 1);
    assert!(!best_effort.position_values["POSITION_0000"].risk_metrics_complete);

    let strict_error = value_portfolio(
        &portfolio,
        &market,
        &config,
        &PortfolioValuationOptions {
            strict_risk: true,
            metrics,
        },
    )
    .expect_err("strict profile must not reuse a degraded result");
    assert!(
        strict_error
            .to_string()
            .contains("configured metric failure for INSTRUMENT_0000")
    );
    assert_eq!(probes[0].metric_calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        probes[0].base_calls.load(Ordering::SeqCst),
        0,
        "neither policy may switch pricing paths"
    );
}

#[test]
fn withheld_batches_keep_position_order_and_do_not_mask_a_base_failure() {
    let market = MarketContext::new();
    let config = FinstackConfig::default();
    let options = PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::Theta]),
    };
    for count in [3, 64] {
        let (portfolio, probes) = build_probed_portfolio(count, &[], true);
        let result = value_portfolio(&portfolio, &market, &config, &options).unwrap();
        assert_eq!(result.degraded_positions.len(), count);
        for (index, id) in result.degraded_positions.iter().enumerate() {
            assert_eq!(id.as_str(), format!("POSITION_{index:04}"));
            let row = &result.position_values[id];
            let failure = row
                .valuation_result
                .as_ref()
                .unwrap()
                .metric_failure
                .as_ref()
                .unwrap();
            assert_eq!(failure.metric_id, Some(MetricId::Dv01));
            assert_eq!(failure.withheld_metrics, [MetricId::Theta]);
            assert_eq!(probes[index].base_calls.load(Ordering::SeqCst), 0);
            assert_eq!(probes[index].metric_calls.load(Ordering::SeqCst), 1);
        }
        let (broken, _) = build_probed_portfolio(count, &[1, count - 1], true);
        let error = value_portfolio(&broken, &market, &config, &options).unwrap_err();
        assert!(error.to_string().contains("POSITION_0001"));
    }
}

#[test]
fn explicit_dates_remain_isolated_and_stamp_each_result() {
    let (portfolio, probes) = build_probed_portfolio(1, &[], false);
    let market = MarketContext::new();
    let config = FinstackConfig::default();
    let first_date = portfolio.as_of;
    let second_date = first_date + time::Duration::days(1);
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Theta]),
    };

    let first = value_portfolio_at(&portfolio, &market, &config, &options, first_date)
        .expect("first dated valuation");
    let second = value_portfolio_at(&portfolio, &market, &config, &options, second_date)
        .expect("second dated valuation");

    assert_eq!(first.as_of, first_date);
    assert_eq!(second.as_of, second_date);
    assert_eq!(
        first.position_values["POSITION_0000"]
            .valuation_result
            .as_ref()
            .expect("first valuation stamp")
            .as_of,
        first_date
    );
    assert_eq!(
        second.position_values["POSITION_0000"]
            .valuation_result
            .as_ref()
            .expect("second valuation stamp")
            .as_of,
        second_date
    );
    assert_eq!(
        probes[0]
            .observed_dates
            .lock()
            .expect("date probe lock")
            .as_slice(),
        &[first_date, second_date],
        "a result from one registered date must not satisfy another date"
    );
}

#[test]
fn rayon_threshold_preserves_order_and_totals() {
    let market = MarketContext::new();
    let config = FinstackConfig::default();

    for position_count in [15usize, 16, 63, 64] {
        let (portfolio, probes) = build_probed_portfolio(position_count, &[], false);
        let valuation = value_portfolio(&portfolio, &market, &config, &pv_only_options())
            .expect("threshold valuation");
        let expected_ids = (0..position_count)
            .map(|index| format!("POSITION_{index:04}"))
            .collect::<Vec<_>>();
        let actual_ids = valuation
            .position_values
            .keys()
            .map(ToString::to_string)
            .collect::<Vec<_>>();

        assert_eq!(actual_ids, expected_ids);
        assert_eq!(
            valuation.total_base_currency.amount(),
            (position_count * (position_count + 1) / 2) as f64
        );
        assert_eq!(
            probes
                .iter()
                .map(|probe| probe.pv_only_calls.load(Ordering::SeqCst))
                .sum::<usize>(),
            position_count
        );
    }
}

#[test]
fn parallel_position_failures_select_the_earliest_logical_position() {
    let (portfolio, _) = build_probed_portfolio(64, &[3, 51], false);
    let market = MarketContext::new();
    let config = FinstackConfig::default();

    for _ in 0..12 {
        let error = value_portfolio(&portfolio, &market, &config, &pv_only_options())
            .expect_err("configured valuation must fail");
        let message = error.to_string();
        assert!(
            message.contains("POSITION_0003"),
            "parallel completion order must not replace the first logical error: {message}"
        );
        assert!(!message.contains("POSITION_0051"));
    }
}

#[test]
fn selective_repricing_retries_a_withheld_batch_even_if_row_flags_are_edited() {
    use finstack_quant_portfolio::valuation::revalue_affected;

    let (portfolio, probes) = build_probed_portfolio(1, &[], true);
    let market = MarketContext::new();
    let config = FinstackConfig::default();
    let options = PortfolioValuationOptions {
        strict_risk: false,
        metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
    };
    let mut prior = value_portfolio(&portfolio, &market, &config, &options).expect("opening");
    prior.degraded_positions.clear();
    let row = &mut prior.position_values["POSITION_0000"];
    row.risk_metrics_complete = true;
    row.risk_error = None;
    let result = revalue_affected(&portfolio, &market, &config, &options, &prior, &[])
        .expect("best effort retry");
    assert_eq!(probes[0].metric_calls.load(Ordering::SeqCst), 2);
    assert_eq!(result.degraded_positions.len(), 1);
    assert!(!result.position_values["POSITION_0000"].risk_metrics_complete);
    assert!(result.position_values["POSITION_0000"].risk_error.is_some());
}
