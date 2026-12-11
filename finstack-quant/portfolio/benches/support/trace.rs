//! Portfolio workloads for the valuation trace. Validate the requested
//! coordinates with independent PV-only shocks before starting each timer.
use super::{
    bench_common::{create_institutional_portfolio, create_market_context},
    validity,
};
use criterion::Criterion;
use finstack_quant_core::{
    config::FinstackConfig,
    market_data::{
        bumps::{BumpSpec, MarketBump},
        context::MarketContext,
    },
};
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_portfolio::{
    Portfolio,
    metrics::aggregate_metrics,
    position::Position,
    valuation::{PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio},
};
use finstack_quant_valuations::{
    instruments::equity::equity_option::EquityOption,
    metrics::{MetricId, STANDARD_BUCKETS_YEARS, format_key_rate_label},
};
use std::{collections::BTreeMap, sync::Arc};
const SHORT_GRID: [f64; 11] = [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.];

fn subset(source: &Portfolio, holdings: impl IntoIterator<Item = Position>) -> Portfolio {
    let mut b = Portfolio::builder("SUBSET")
        .base_currency(source.base_currency)
        .as_of(source.as_of);
    for e in source.entities.values() {
        b = b.entity(e.clone());
    }
    for p in holdings {
        b = b.position(p);
    }
    b.build().expect("valid book")
}

// These expectations come from the frozen book, independently of registry
// eligibility. The three FX spots are the only rows without parallel risk.
fn check_menu(label: &str, priced: &PortfolioValuation, menu: &[MetricId]) {
    for row in priced.position_values.values() {
        let mark = row.valuation_result.as_ref().expect("canonical mark");
        for id in menu {
            let expected = *id != MetricId::Dv01 || !mark.instrument_id.starts_with("FXSPOT_");
            assert_eq!(
                mark.measures.contains_key(id),
                expected,
                "{label} {} {id}",
                mark.instrument_id
            );
        }
        let (pv, delta, theta) = if label.starts_with("american/") {
            (2336.3101644793624, 59.92675472609671, -1.6443991486749354)
        } else if label.starts_with("european/") {
            (2336.0468881034803, 59.912740413264686, -1.6418390923483426)
        } else {
            continue;
        };
        assert!((mark.value.amount() - pv).abs() < 1e-6, "{label}");
        for (id, reference) in [(MetricId::Delta, delta), (MetricId::Theta, theta)] {
            assert_eq!(mark.measures.contains_key(&id), menu.contains(&id));
            if let Some(value) = mark.measures.get(&id) {
                assert!((value - reference).abs() < 1e-6, "{label} {id} {value}");
            }
        }
    }
}

fn check_buckets(
    book: &Portfolio,
    market: &MarketContext,
    cfg: &FinstackConfig,
    priced: &PortfolioValuation,
    grid: &[f64],
) {
    let pv_only = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![]),
    };
    for (i, &tenor) in grid.iter().enumerate() {
        let endpoint = |bp| {
            let spec = BumpSpec::triangular_key_rate_bucket_bp(
                grid[..i].last().copied(),
                tenor,
                grid.get(i + 1).copied(),
                bp,
            );
            // Each row has one discount source. Bumping both currencies together
            // obtains a fresh endpoint for all rows without consulting the risk calculator.
            let shifted = market
                .bump(["USD-OIS", "EUR-OIS"].map(|id| MarketBump::DiscountCurve {
                    id: id.into(),
                    spec,
                }))
                .expect("valid discount shock");
            value_portfolio(book, &shifted, cfg, &pv_only).expect("full shock valuation")
        };
        let up = endpoint(1.);
        let down = endpoint(-1.);
        for (id, row) in &priced.position_values {
            let detail = row.valuation_result.as_ref().expect("instrument result");
            let curve = format!("{}-OIS", row.value_native.currency());
            let key = MetricId::composite(
                &MetricId::BucketedDv01,
                &[&curve, &format_key_rate_label(tenor)],
            );
            let reported = detail.measures[&key] * row.metric_scale;
            let reference = (up.position_values[id].value_native.amount()
                - down.position_values[id].value_native.amount())
                * 0.5;
            assert!(
                (reported - reference).abs() < 1e-7 * reference.abs().max(1.),
                "{id} {key}: {reported} vs {reference}"
            );
            if i == 0 {
                assert_eq!(
                    detail
                        .measures
                        .keys()
                        .filter(|k| k.as_str().starts_with("bucketed_dv01::"))
                        .count(),
                    grid.len()
                );
                assert!(detail.measures[&MetricId::Dv01].abs() > 1e-6);
            }
        }
    }
}

pub(super) fn bench_trace(c: &mut Criterion) {
    let market = create_market_context();
    let cfg = FinstackConfig::default();
    let book = create_institutional_portfolio(250);
    let select = |prefix: &str, keep: bool| {
        subset(
            &book,
            book.positions()
                .iter()
                .filter(|p| p.instrument_id.starts_with(prefix) == keep)
                .cloned(),
        )
    };
    let mut counts = BTreeMap::new();
    for p in book.positions() {
        *counts
            .entry(format!("{:?}", p.instrument.key()))
            .or_insert(0usize) += 1;
    }
    assert_eq!(counts.len(), 17);
    assert_eq!(counts["Deposit"], 164);
    let original = select("OPTION_", true).positions()[0].clone();
    let mut american = original.clone();
    let mut opt = american
        .instrument
        .as_any()
        .downcast_ref::<EquityOption>()
        .expect("equity option fixture")
        .clone();
    opt.exercise_style = ExerciseStyle::American;
    american.instrument = Arc::new(opt);
    let a = subset(&book, [american]);
    let e = subset(&book, [original]);
    let tranche = select("CDSTRANCHE_", true);
    let rest = select("CDSTRANCHE_", false);
    let mut spaced = rest.positions().to_vec();
    for (i, p) in tranche.positions().iter().enumerate() {
        spaced.insert(i * 125, p.clone());
    }
    let separated = subset(&book, spaced);
    let single = subset(&book, [tranche.positions()[0].clone()]);
    let mut cases = vec![];
    for (label, p) in [
        ("full", &book),
        ("separated", &separated),
        ("no_tranches", &rest),
        ("tranches", &tranche),
        ("single_tranche", &single),
    ] {
        cases.push((format!("{label}/pv"), p.clone(), vec![]));
        cases.push((format!("{label}/standard"), p.clone(), vec![MetricId::Dv01]));
    }
    cases.push((
        "single_tranche/parallel+bucketed".into(),
        single,
        vec![MetricId::Dv01, MetricId::BucketedDv01],
    ));
    for (label, p) in [("european", e), ("american", a)] {
        for (name, ids) in [
            ("pv", vec![]),
            ("delta", vec![MetricId::Delta]),
            ("delta_theta", vec![MetricId::Delta, MetricId::Theta]),
            ("theta_delta", vec![MetricId::Theta, MetricId::Delta]),
        ] {
            cases.push((format!("{label}/{name}"), p.clone(), ids));
        }
    }
    for prefix in [
        "DEPOSIT_",
        "BOND_",
        "IRS_",
        "EQUITY_",
        "OPTION_",
        "CDS_",
        "REPO_",
        "FXSPOT_",
        "SWAPTION_",
        "FXOPTION_",
        "CDSOPTION_",
        "VARSWAP_",
        "TIPS_",
        "INFLSWAP_",
        "CLO_",
        "CONV_",
    ] {
        let p = select(prefix, true);
        cases.push((
            format!("{prefix}{}/pv", p.positions().len()),
            p.clone(),
            vec![],
        ));
        cases.push((
            format!("{prefix}{}/standard", p.positions().len()),
            p,
            vec![MetricId::Dv01],
        ));
    }
    cases.push((
        "irs12/legs".into(),
        select("IRS_", true),
        vec![
            MetricId::ParRate,
            MetricId::Annuity,
            MetricId::PvFixed,
            MetricId::PvFloat,
        ],
    ));
    cases.push((
        "swaption3/greeks".into(),
        select("SWAPTION_", true),
        vec![MetricId::Delta, MetricId::Gamma, MetricId::Vega],
    ));
    cases.push((
        "bond12/parallel+bucketed".into(),
        select("BOND_", true),
        vec![MetricId::Dv01, MetricId::BucketedDv01],
    ));
    let options = |m: &[MetricId]| PortfolioValuationOptions {
        strict_risk: true,
        metrics: if m == [MetricId::Dv01] {
            RequestedMetrics::Standard
        } else {
            RequestedMetrics::Only(m.to_vec())
        },
    };

    let mut bounded = cfg.clone();
    bounded
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({"dv01_buckets_years": SHORT_GRID}),
        )
        .expect("valid bounded risk grid");
    let mut group = c.benchmark_group("valuation_trace");
    for (label, book, menu) in cases {
        let opts = options(&menu);
        let bucketed = menu.contains(&MetricId::BucketedDv01);
        let mut run = |name: &str, config: &FinstackConfig, grid: &[f64]| {
            group.bench_function(name, |b| {
                validity::bench(
                    b,
                    || value_portfolio(&book, &market, config, &opts).expect("strict valuation"),
                    |v| {
                        validity::valuation(&book, v, &menu);
                        check_menu(&label, v, &menu);
                        if bucketed {
                            check_buckets(&book, &market, config, v, grid);
                        }
                        if label == "full/standard" || label == "separated/standard" {
                            assert!(
                                (v.total_base_currency.amount() - 222_610_776.748_487_5).abs()
                                    < 0.01
                            );
                            assert_eq!(
                                v.position_values
                                    .values()
                                    .filter(|row| row
                                        .valuation_result
                                        .as_ref()
                                        .is_some_and(|r| r.measures.contains_key(&MetricId::Dv01)))
                                    .count(),
                                247
                            );
                        }
                        if label == "separated/standard" {
                            let original = value_portfolio(
                                &create_institutional_portfolio(250),
                                &market,
                                config,
                                &opts,
                            )
                            .expect("original order");
                            for (id, row) in &v.position_values {
                                let before = &original.position_values[id];
                                assert_eq!(row.value_base, before.value_base);
                                assert_eq!(
                                    row.valuation_result.as_ref().expect("mark").measures,
                                    before
                                        .valuation_result
                                        .as_ref()
                                        .expect("original mark")
                                        .measures
                                );
                            }
                        }
                    },
                );
            });
        };
        run(&label, if bucketed { &bounded } else { &cfg }, &SHORT_GRID);
        if bucketed {
            run(&format!("{label}_default"), &cfg, &STANDARD_BUCKETS_YEARS);
        }
    }
    group.bench_function("full/aggregation_only", |b| {
        let standard = value_portfolio(&book, &market, &cfg, &options(&[MetricId::Dv01]))
            .expect("standard book");
        validity::bench(
            b,
            || aggregate_metrics(&standard).expect("aggregate"),
            |totals| {
                assert!(totals.skipped_metrics.is_empty() && totals.degraded_positions.is_empty());
                assert_eq!(totals.by_position.len(), 250);
                assert!(!totals.aggregated.is_empty() || !totals.subtotals.is_empty());
            },
        );
    });
    group.finish();
}
