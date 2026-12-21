//! Portfolio workloads for the valuation trace. Validate the requested
//! coordinates with independent reference tables before starting each timer.
use super::{
    bench_common::{
        TRACE_DV01_USD, TRACE_ENTITY_DV01_USD, TRACE_NAV_USD, create_institutional_portfolio,
        create_market_context,
    },
    validity,
};
use criterion::Criterion;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_portfolio::{
    Portfolio,
    metrics::aggregate_metrics,
    position::Position,
    valuation::{PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio},
};
use finstack_quant_valuations::{
    instruments::equity::equity_option::EquityOption,
    metrics::{MetricId, STANDARD_BUCKETS_YEARS},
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
    // Reference subtotals in USD. The frozen book has 12 increasing lots
    // of each simple instrument, 152 USD filler deposits, and six matched
    // pay/receive CDS pairs. The other lots appear with unit quantity
    // except FX spot (one million of each base currency). FX conversion
    // uses EUR 1.10, GBP 1.25 and JPY .0067. A cent covers integration
    // errors, including the independent Gaussian quadrature below.
    let reference = match label.split_once('/').expect("named trace").0 {
        "full" | "separated" => Some(TRACE_NAV_USD),
        // The trace less both tranches: the former 214,527,278.32186533
        // moves with the variance pair exactly as TRACE_NAV_USD does.
        "no_tranches" => Some(214_527_149.628_360_1),
        // 730 days at 4% ACT/360 with linear two-year discount factors.
        "DEPOSIT_164" => Some(102_321_761.111_111_12),
        // USNY-adjusted cash flows as in the key-rate worksheet below.
        "BOND_12" | "bond12" => Some(84_316_781.773_972_62),
        // QuantLib US settlement payment calendar and SOFR T+2
        // projection. Quarterly ACT/360 vs semiannual 30/360 at 4%,
        // log-linear projection DFs, six net received unit notionals.
        "IRS_12" | "irs12" => Some(-828_218.948_002_379),
        "EQUITY_12" => Some(1_170_000.),
        "OPTION_12" => Some(182_211.657_272_071_43),
        "CDS_12" => Some(0.),
        "FXSPOT_3" => Some(3_350_000.),
        // 3% ACT/360 from Jan 2 2025 to Jan 4 2027, both legs discounted.
        "REPO_3" => Some(-442_017.534_246_576),
        // Physical Black payer, 20% vol, 3.3470095890411 annuity,
        // F=.0482482880542, K=.04. Weekend payments, SOFR T+2 resets.
        "SWAPTION_3" | "swaption3" => Some(482_585.739_470_874),
        // Garman–Kohlhagen call K=1.15, 10% vol, 2y USD/EUR D=.915/.9325.
        "FXOPTION_2" => Some(92_537.798_717_022_46),
        "CDSOPTION_2" => Some(279_783.789_971_789_1),
        // Two identical swaps, per-swap worksheet below.
        "VARSWAP_2" => Some(127.356_673_218_035),
        "single_tranche" => Some(4_041_230.202_321_41),
        "tranches" => Some(8_082_460.404_642_82),
        // ACT/365F semiannual coupons, three-month lagged linear CPI.
        // The maturity floor is a Black put with 2% vol to Oct 1 2029.
        "TIPS_2" => Some(1_800_847.443_627_24),
        // Quarterly par-preserving senior note on ten bullet loans.
        // Independent NYSE schedule, 2% annual CDR then 20% CPR on
        // survivors, 60% recoveries after twelve months, ACT/360 4%
        // on opening par. Includes four post-maturity recovery dates.
        "CLO_2" => Some(19_206_798.806_052_156),
        // Ten ACT/365F coupons and par. At ten shares per million the
        // lognormal conversion tail contributes less than a micro-dollar.
        "CONV_3" => Some(2_736_313.934_997_19),
        // Oct 2029 lagged CPI 109.50137 vs 2% compounded for 1826 days.
        "INFLSWAP_2" => Some(-142_363.301_256_244),
        "american" | "european" => None, // Single contracts checked below.
        _ => unreachable!("trace class or position count has no reference: {label}"),
    };
    if let Some(reference) = reference {
        let total = priced.total_base_currency.amount();
        assert!(
            (total - reference).abs() < 0.01,
            "{label}: {total} vs {reference}"
        );
    }

    for row in priced.position_values.values() {
        let mark = row.valuation_result.as_ref().expect("canonical mark");
        if matches!(mark.instrument_id.as_str(), "CDSOPTION_0" | "CDSOPTION_1") {
            // Independent quarterly ACT/360 schedule using QuantLib US Fed.
            // Daily expected defaults settle T+3 with 40% recovery. Integrate
            // 30% log-spread volatility via 96-point Gauss–Legendre split at
            // the 100 bp strike. Allow a cent for quadrature and spread solves.
            assert!(
                (mark.value.amount() - 139_891.894_985_895).abs() < 0.01,
                "{:?}",
                mark.value
            );
        }
        if matches!(mark.instrument_id.as_str(), "VARSWAP_0" | "VARSWAP_1") {
            // VALUATIONS-EQUITY-AND-COMPOSITION-15 uses the daily squared
            // log-return forecast instead of the terminal annualized strip.
            // Offline erfc Black-76 forward-split strip: the 11 quoted
            // strikes, F, 64 flat-vol panels per wing to k_min/3 and
            // 3*k_max, and F*exp(j*s/8) for |j| <= 64, s = vol*sqrt(T),
            // cash-strike trapezoids; ACT/365F, 25% vol, q=2%, linear
            // discount factors (varswap-references/portfolio_benches.py,
            // whose K0 mode reproduces the former 128.025089225502).
            // USNY Jan 2 2025 to Jan 4 2027 gives 501 daily returns.
            // W(1)=.000171678872104999, W(733)=.125811121449420900.
            // Squared interval drifts sum to .000000660540232160.
            // At 252 samples/year this gives .0631962195321798,
            // strike .0625, USD 100k notional, D(733)=.9146301369863014.
            // Allow one micro-dollar for the normal CDF and summation.
            assert!(
                (mark.value.amount() - 63.678_336_609_017).abs() < 1e-6,
                "{:?}",
                mark.value
            );
            if let Some(dv01) = mark.measures.get(&MetricId::Dv01) {
                // The same independent strips at continuous zero shifts
                // of ±1 bp give USD 63.698192921201 and 63.659265277855.
                assert!((dv01 - 0.019_463_821_673_110).abs() < 1e-6, "{dv01}");
            }
        }
        for id in menu {
            let expected = *id != MetricId::Dv01 || !mark.instrument_id.starts_with("FXSPOT_");
            assert_eq!(
                mark.measures.contains_key(id),
                expected,
                "{label} {} {id}",
                mark.instrument_id
            );
        }
        // Independent 201-step Leisen–Reimer tree (1% central spot
        // delta, one-day theta) and QuantLib analytic European option.
        // 100 calls, S=K=150, T=2, D=.915, sigma=.25, q=.02.
        // Micro-dollar accuracy accommodates tree and CDF roundoff.
        let (pv, delta, theta) = if label.starts_with("american/") {
            (2336.310164479106, 59.926754725770, -1.644399149105)
        } else if label.starts_with("european/") {
            (2336.04688810348, 59.912740413265, -1.641839092348)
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

// Per-instrument native money per bp, with no lot scaling. Bond workbook:
// ten USNY-adjusted semiannual 25k coupons plus 1mm on Jan 2 2030.
// Tranche workbook: conditional binomial expansion for 125 names,
// 256-point Gaussian-factor quadrature, quarterly ACT/360 premiums at
// 5% and expected default timing. Both use ACT/365F linear DFs with
// triangular ±1 bp continuous zero-rate shifts. Allow 1e-7 relative
// or absolute for central differences of million-unit cash flows.
fn check_buckets(priced: &PortfolioValuation, grid: &[f64]) {
    let short = grid == SHORT_GRID;
    let tenors = if short {
        [
            "3m", "6m", "1y", "2y", "3y", "4y", "5y", "6y", "7y", "8y", "10y",
        ]
    } else {
        [
            "3m", "6m", "1y", "2y", "3y", "5y", "7y", "10y", "15y", "20y", "30y",
        ]
    };
    for (id, row) in &priced.position_values {
        let detail = row.valuation_result.as_ref().expect("instrument result");
        let (curve, parallel, amounts): (_, f64, [f64; 11]) =
            if detail.instrument_id.starts_with("CDSTRANCHE_") {
                (
                    "USD-OIS",
                    -798.636707105,
                    if short {
                        [
                            -8.553556081,
                            -18.015020870,
                            -108.756942274,
                            -198.212046954,
                            -198.814498693,
                            -187.217373372,
                            -79.074248123,
                            0.006986027,
                            0.,
                            0.,
                            0.,
                        ]
                    } else {
                        [
                            -8.553556081,
                            -18.015020870,
                            -108.756942274,
                            -198.212046954,
                            -292.423185249,
                            -172.679442112,
                            0.003493013,
                            0.,
                            0.,
                            0.,
                            0.,
                        ]
                    },
                )
            } else if matches!(
                detail.instrument_id.as_str(),
                "BOND_0" | "BOND_2" | "BOND_4" | "BOND_6" | "BOND_8" | "BOND_10"
            ) {
                (
                    "USD-OIS",
                    -448.623822356,
                    if short {
                        [
                            -0.019974827,
                            -1.195160471,
                            -4.167427179,
                            -9.107671895,
                            -12.980014285,
                            -16.493967264,
                            -402.467348907,
                            -2.192256852,
                            0.,
                            0.,
                            0.,
                        ]
                    } else {
                        [
                            -0.019974827,
                            -1.195160471,
                            -4.167427179,
                            -9.107671895,
                            -21.226997857,
                            -411.810461085,
                            -1.096128426,
                            0.,
                            0.,
                            0.,
                            0.,
                        ]
                    },
                )
            } else {
                (
                    "EUR-OIS",
                    -470.629244300,
                    if short {
                        [
                            -0.020075885,
                            -1.201207096,
                            -4.218342191,
                            -9.287372299,
                            -13.358543861,
                            -17.149636691,
                            -423.089326046,
                            -2.304739528,
                            0.,
                            0.,
                            0.,
                        ]
                    } else {
                        [
                            -0.020075885,
                            -1.201207096,
                            -4.218342191,
                            -9.287372299,
                            -21.933362144,
                            -432.816514282,
                            -1.152369764,
                            0.,
                            0.,
                            0.,
                            0.,
                        ]
                    },
                )
            };
        assert_eq!(
            detail
                .measures
                .keys()
                .filter(|k| k.as_str().starts_with("bucketed_dv01::"))
                .count(),
            11
        );
        let dv01 = detail.measures[&MetricId::Dv01];
        assert!(
            (dv01 - parallel).abs() < 1e-7 * parallel.abs(),
            "{id}: {dv01} vs {parallel}"
        );
        for (tenor, reference) in tenors.into_iter().zip(amounts) {
            let key = MetricId::composite(&MetricId::BucketedDv01, &[curve, tenor]);
            let reported = detail.measures[&key];
            assert!(
                (reported - reference).abs() < 1e-7 * reference.abs().max(1.),
                "{id} {key}: {reported} vs {reference}"
            );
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
                            check_buckets(v, grid);
                        }
                        if label == "full/standard" || label == "separated/standard" {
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
                            // Ordering invariant only. Independent subtotals
                            // and marks above cover numerical correctness.
                            assert_eq!(v.total_base_currency, original.total_base_currency);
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
                let dv01 = totals.get_metric("dv01").expect("single USD DV01 total");
                assert!(
                    (dv01.total - TRACE_DV01_USD).abs() < 0.01,
                    "full book dv01 {}",
                    dv01.total
                );
                assert_eq!(dv01.by_entity.len(), TRACE_ENTITY_DV01_USD.len());
                for &(entity, target) in TRACE_ENTITY_DV01_USD {
                    assert!(
                        (dv01.by_entity[entity] - target).abs() < 0.01,
                        "{entity} dv01 {} vs {target}",
                        dv01.by_entity[entity]
                    );
                }
            },
        );
    });
    group.finish();
}
