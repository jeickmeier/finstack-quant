//! Canonical mark retained after a deliberately failed risk batch.

use super::{create_selective_benchmark_market, create_selective_benchmark_portfolio, validity};
use criterion::Criterion;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_valuations::metrics::MetricId;

pub(super) fn bench_metric_enrichment(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metric_enrichment");
    for (label, failed) in [("complete_dv01", false), ("withheld_no_history", true)] {
        let mut menu = vec![MetricId::Dv01];
        if failed {
            // A historical risk request needs a history absent from this market.
            menu.push(MetricId::HVar);
        }
        let options = PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(menu.clone()),
        };
        group.bench_function(label, |b| {
            let book = create_selective_benchmark_portfolio(16);
            let market = create_selective_benchmark_market();
            let config = FinstackConfig::default();
            let price = |options: &PortfolioValuationOptions| {
                value_portfolio(&book, &market, &config, options).expect("admitted PV")
            };
            let pv_only = price(&PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(vec![]),
            });
            validity::bench(
                b,
                || price(&options),
                |run| {
                    // Eight USD and eight EUR 100k deposits. ACT/360, 730
                    // days, 4%, D(2) = .92, EUR/USD 1.10, tolerance 0.5 cent.
                    assert!(
                        (run.total_base_currency.amount() - 1_670_965.333_333_333).abs() < 0.005
                    );
                    assert_eq!(run.total_base_currency, pv_only.total_base_currency);
                    assert_eq!(run.by_entity, pv_only.by_entity);
                    assert_eq!(run.position_values.len(), book.positions().len());
                    if failed {
                        assert_eq!(run.degraded_positions.len(), book.positions().len());
                    } else {
                        validity::valuation(&book, run, &menu);
                    }
                    for (id, row) in &run.position_values {
                        assert!((row.value_native.amount() - 99_462.222_222_222).abs() < 0.005);
                        assert_eq!(row.value_native, pv_only.position_values[id].value_native);
                        let result = row.valuation_result.as_ref().expect("canonical result");
                        if failed {
                            let failure = result.metric_failure.as_ref().expect("missing history");
                            assert_eq!(failure.metric_id, Some(MetricId::HVar));
                            assert_eq!(failure.withheld_metrics, [MetricId::Dv01]);
                            assert!(!row.risk_metrics_complete);
                            assert!(!result.get_measures().contains_key(&MetricId::Dv01));
                        } else {
                            // Central ±1 bp continuous shift at two years.
                            assert!(
                                (result.get_measures()[&MetricId::Dv01] + 19.892444577061).abs()
                                    < 1e-7
                            );
                        }
                    }
                },
            );
        });
    }
    group.finish();
}
