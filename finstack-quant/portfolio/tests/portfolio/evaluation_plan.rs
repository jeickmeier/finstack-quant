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
pub(super) struct Probe {
    pub(super) base_calls: Arc<AtomicUsize>,
    pub(super) pv_only_calls: Arc<AtomicUsize>,
    pub(super) metric_calls: Arc<AtomicUsize>,
    observed_dates: Arc<Mutex<Vec<Date>>>,
    observed_configs: Arc<Mutex<Vec<bool>>>,
    observed_metrics: Arc<Mutex<Vec<Vec<MetricId>>>>,
}

#[derive(Clone)]
struct ProbedInstrument<I> {
    inner: I,
    probe: Probe,
}

/// Count calls around a real instrument without supplying its prices, risk, or failure policy.
pub(super) fn watch<I: Instrument + Clone + 'static>(
    inner: I,
    probe: &Probe,
) -> Arc<dyn Instrument> {
    Arc::new(ProbedInstrument {
        inner,
        probe: probe.clone(),
    })
}

impl<I: Instrument> finstack_quant_cashflows::CashflowScheduleSource for ProbedInstrument<I> {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        self.inner.notional()
    }
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.inner.raw_cashflow_schedule(market, as_of)
    }
}
impl<I: Instrument + Clone + 'static> Instrument for ProbedInstrument<I> {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.inner.includes_valuation_date_cashflows()
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        self.inner.market_dependencies()
    }
    fn id(&self) -> &str {
        self.inner.id()
    }
    fn key(&self) -> InstrumentType {
        self.inner.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.inner.default_model()
    }
    fn applicable_metrics(
        &self,
        menu: &[MetricId],
        registry: &finstack_quant_valuations::metrics::MetricRegistry,
    ) -> Vec<MetricId> {
        self.inner.applicable_metrics(menu, registry)
    }
    fn metric_basis(
        &self,
        registry: &finstack_quant_valuations::metrics::MetricRegistry,
        id: &MetricId,
    ) -> Option<finstack_quant_valuations::metrics::MetricBasis> {
        self.inner.metric_basis(registry, id)
    }
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.inner.validate_invariants()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn attributes(&self) -> &Attributes {
        self.inner.attributes()
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        self.inner.attributes_mut()
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.probe.base_calls.fetch_add(1, Ordering::SeqCst);
        self.probe
            .observed_dates
            .lock()
            .expect("date probe lock")
            .push(as_of);
        self.inner.value(market, as_of)
    }
    fn price_with_metrics(
        &self,
        market: &MarketContext,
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
        self.probe
            .observed_configs
            .lock()
            .unwrap()
            .push(options.config.is_some());
        self.inner
            .price_with_metrics(market, as_of, metrics, options)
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
        let instrument = if fail_base_indices.contains(&index) {
            watch(
                finstack_quant_valuations::instruments::equity::spot::Equity::new(
                    instrument_id.as_str(),
                    "UNKNOWN",
                    Currency::USD,
                    1.0,
                    "USD",
                )
                .with_spot_id("MISSING"),
                &probe,
            )
        } else if fail_metrics {
            let mut leg = crate::common::incompatible_book_leg();
            leg.spec.id = instrument_id.clone().into();
            watch(leg, &probe)
        } else {
            watch(
                crate::test_optimization_fixes::share(&instrument_id, (index + 1) as f64),
                &probe,
            )
        };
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

    let bond = crate::test_optimization_fixes::note("BOND", 100., 0.05, "USD-5");

    let basket =
        finstack_quant_valuations::instruments::exotics::basket::Basket::example().unwrap();
    let bond_probe = Probe::default();
    let basket_probe = Probe::default();
    for (index, (instrument, probe)) in [
        (watch(bond, &bond_probe), bond_probe),
        (watch(basket, &basket_probe), basket_probe),
    ]
    .into_iter()
    .enumerate()
    {
        let instrument_id = instrument.id().to_string();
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
    use finstack_quant_core::market_data::scalars::MarketScalar;
    let market = crate::test_optimization_fixes::note_market()
        .insert(
            finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
                "USD-OIS",
                crate::common::base_date(),
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap()
        .insert_price(
            "AAPL-SPOT",
            MarketScalar::price(
                finstack_quant_core::money::Money::new(100.0, Currency::USD).unwrap(),
            ),
        )
        .insert_price(
            "UST10Y-PRICE",
            MarketScalar::price(
                finstack_quant_core::money::Money::new(99.0, Currency::USD).unwrap(),
            ),
        );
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
    let market = crate::common::mixed_market();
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
    assert_eq!(*probes[0].observed_configs.lock().unwrap(), [true, true]);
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
    let market = crate::common::mixed_market();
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
            .contains("incompatible aggregation bases")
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
    let market = crate::common::mixed_market();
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
    let market = crate::common::mixed_market();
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
    let market = crate::common::mixed_market();
    let config = FinstackConfig::default();

    for (position_count, expected) in [(15usize, 120.), (16, 136.), (63, 2016.), (64, 2080.)] {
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
        assert_eq!(valuation.total_base_currency.amount(), expected);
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
    let market = crate::common::mixed_market();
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
    let market = crate::common::mixed_market();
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
