//! Public production routes against externally prepared, binary64-exact fixtures.
//! Also exercised on wasm32 via the binding crate's Rust tests.

use super::risk_inputs::{RiskCase, expand, number, registered_ids, risk_cases};
use super::support::{prices_panel, returns_panel};
use super::{matches_risk, matches_risk_abs};
use finstack_quant_analytics::{
    DatedSeries, Performance, ReturnKind, RollingMetric, multi_factor_greeks, sharpe, volatility,
};
use finstack_quant_core::dates::{Date, PeriodKind, parse_iso_date};
use finstack_quant_core::math::growth::periodic_rate;
use finstack_quant_core::{Error, Result};
use serde::Deserialize;
use std::fmt::Write;
use time::{Duration, macros::date};

fn grid(open: Date, length: usize) -> Vec<Date> {
    (0..=length)
        .map(|offset| open + Duration::days(offset as i64))
        .collect()
}

fn restored(panel: &Performance) -> Performance {
    serde_json::from_str(&serde_json::to_string(panel).unwrap()).unwrap()
}

fn same_words(label: &str, actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len(), "{label}");
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "{label} [{i}]");
    }
}

fn dated(series: DatedSeries, dates: &[Date], metric: RollingMetric) -> Vec<f64> {
    assert_eq!(series.value_column, metric);
    assert_eq!(series.dates, dates);
    assert_eq!(series.values.len(), dates.len());
    series.values
}

fn computation(error: Error, cause: &str) {
    assert!(
        matches!(&error, Error::Internal(message) if message.contains(cause)),
        "{error:?}"
    );
}

fn cash_failure(case: &RiskCase) -> &'static str {
    if case.id == "growth_overflow" {
        "period cash calculation is not representable"
    } else {
        "period cash lost its positive-growth or nonzero identity"
    }
}

fn write_words(out: &mut String, id: &str, operation: &str, values: &[f64]) {
    write!(out, "{id}\t{operation}\t").unwrap();
    for (i, value) in values.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if value.is_nan() {
            out.push_str("nan");
        } else {
            write!(out, "{:016x}", value.to_bits()).unwrap();
        }
    }
    out.push('\n');
}

fn check_risk(
    case: &RiskCase,
    operation: &str,
    result: Result<Vec<f64>>,
    targets: &[String],
    out: &mut String,
) {
    let id = &case.id;
    if matches!(targets, [only] if only == "error") {
        let cause = if operation.contains("sharpe") && case.periodic == "error" {
            cash_failure(case)
        } else {
            "outside the finite nonzero binary64 range"
        };
        computation(result.unwrap_err(), cause);
        writeln!(out, "{id}\t{operation}\tcomputation").unwrap();
        return;
    }
    let actual = result.unwrap_or_else(|error| panic!("{id} {operation}: {error:?}"));
    assert_eq!(actual.len(), targets.len(), "{id} {operation}");
    for (i, (&a, target)) in actual.iter().zip(targets).enumerate() {
        let b = number(target);
        assert!(
            matches_risk(a, b),
            "{id} {operation}[{i}]: {a:e} ({:016x}) vs {target}",
            a.to_bits()
        );
    }
    write_words(out, id, operation, &actual);
}

fn panel_risk(
    case: &RiskCase,
    panel: &Performance,
    returns: &[f64],
    dates: &[Date],
    out: &mut String,
) {
    same_words(&case.id, &panel.get_returns_for_ticker(0).unwrap(), returns);
    assert_eq!(panel.get_active_dates(), &dates[1..]);
    let cash = number(&case.cash);
    let excess = panel.excess_returns(&vec![cash; returns.len()]);
    if case.periodic == "error" {
        assert!(case.excess.is_empty());
        computation(excess.unwrap_err(), cash_failure(case));
        writeln!(out, "{}\texcess\tcomputation", case.id).unwrap();
    } else {
        let rows = excess.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), returns.len());
        same_words(&case.id, &rows[0], &expand(&case.excess));
        write_words(out, &case.id, "excess", &rows[0]);
    }
    check_risk(
        case,
        "sharpe",
        panel.sharpe(cash),
        std::slice::from_ref(&case.sharpe),
        out,
    );
    check_risk(
        case,
        "volatility",
        panel.volatility(true),
        std::slice::from_ref(&case.volatility),
        out,
    );
    check_risk(
        case,
        "period_volatility",
        panel.volatility(false),
        std::slice::from_ref(&case.period_volatility),
        out,
    );
    let labels = dates.get(case.width..).unwrap_or_default();
    check_risk(
        case,
        "rolling_sharpe",
        panel
            .rolling_sharpe(0, case.width, cash)
            .map(|s| dated(s, labels, RollingMetric::Sharpe)),
        &case.rolling_sharpe,
        out,
    );
    check_risk(
        case,
        "rolling_volatility",
        panel
            .rolling_volatility(0, case.width)
            .map(|s| dated(s, labels, RollingMetric::Volatility)),
        &case.rolling_volatility,
        out,
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(crate) fn shared_risk_words() {
    let mut out = String::from("id\toperation\tvalue\n");
    for case in risk_cases() {
        let returns = expand(&case.returns);
        let factor = number(&case.factor);
        let cash = number(&case.cash);
        let periodic = periodic_rate(cash, factor);
        if case.periodic == "error" {
            computation(periodic.unwrap_err(), cash_failure(&case));
        } else {
            assert_eq!(
                periodic.unwrap().to_bits(),
                number(&case.periodic).to_bits(),
                "{}",
                case.id
            );
        }
        check_risk(
            &case,
            "direct_sharpe",
            sharpe(&returns, cash, factor).map(|v| vec![v]),
            std::slice::from_ref(&case.sharpe),
            &mut out,
        );
        check_risk(
            &case,
            "direct_volatility",
            volatility(&returns, factor).map(|v| vec![v]),
            std::slice::from_ref(&case.volatility),
            &mut out,
        );
        if case.frequency == "direct" {
            continue;
        }
        let dates = grid(date!(1900 - 01 - 01), returns.len());
        let panel = Performance::new(&returns_panel(
            dates[0],
            dates[1..].to_vec(),
            vec![returns.clone()],
            vec!["X".into()],
            None,
            case.frequency.parse().unwrap(),
        ))
        .unwrap_or_else(|error| panic!("{}: {error:?}", case.id));
        let beginning = out.len();
        panel_risk(&case, &panel, &returns, &dates, &mut out);
        let mut wire = String::new();
        panel_risk(&case, &restored(&panel), &returns, &dates, &mut wire);
        assert_eq!(wire, out[beginning..], "{} wire round trip", case.id);
    }
}

fn columns(data: &str, parse: fn(&str) -> f64) -> [Vec<f64>; 2] {
    let (left, right) = data
        .lines()
        .map(|line| {
            let (a, b) = line.split_once(',').unwrap();
            (parse(a), parse(b))
        })
        .unzip();
    [left, right]
}

fn decimal(cell: &str) -> f64 {
    cell.parse().unwrap()
}

fn changed_sharpes(id: &str, legacy: &[f64], actual: &[f64], expected_count: usize) {
    // Retain the original checks for every window and additionally require
    // the independently recomputed targets for the approved cash convention.
    let (changes, rows) = match id {
        "price_10000" | "w60_252" => (include_str!("../data/risk_v2_changes.csv"), 1086),
        "seed17" | "w4_cash" | "w63_cash" => {
            (include_str!("../data/risk_v2_seed_changes.csv"), 4183)
        }
        _ => panic!("unknown cash worksheet {id}"),
    };
    assert_eq!(changes.lines().count(), rows);
    let mut previous = None;
    let mut count = 0;
    for row in changes.lines() {
        let [name, index, old, new]: [&str; 4] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        if name != id {
            continue;
        }
        let index: usize = index.parse().unwrap();
        assert!(previous.is_none_or(|before| before < index));
        previous = Some(index);
        if id == "seed17" && index >= actual.len() {
            continue; // The two shorter seed histories use the same worksheet.
        }
        assert_eq!(legacy[index].to_bits(), number(old).to_bits());
        assert_ne!(old, new);
        assert!(
            matches_risk(actual[index], number(new)),
            "{name}[{index}] vs {new}"
        );
        count += 1;
    }
    assert_eq!(count, expected_count);
}

fn daily_controls(
    id: &str,
    panel: &Performance,
    width: usize,
    labels: &[Date],
    targets: [&[f64]; 2],
    changed: usize,
) {
    for (series, metric, refs) in [
        (
            panel.rolling_sharpe(0, width, 0.02).unwrap(),
            RollingMetric::Sharpe,
            targets[0],
        ),
        (
            panel.rolling_volatility(0, width).unwrap(),
            RollingMetric::Volatility,
            targets[1],
        ),
    ] {
        assert_eq!(refs.len(), labels.len());
        let values = dated(series, labels, metric);
        if metric == RollingMetric::Sharpe {
            changed_sharpes(id, refs, &values, changed);
        }
        for (i, (&actual, &target)) in values.iter().zip(refs).enumerate() {
            assert!(
                matches_risk(actual, target),
                "{id} {metric:?} W{width} {} {actual:e} vs {target:e}",
                labels[i]
            );
        }
    }
}

// Reuse the native preflight's independent, frozen binary64 history. These are
// observations for one ticker. No generator, benchmark or timing mode runs.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn seed_and_cash_eviction_worksheets() {
    let inputs: Vec<_> = concat!(
        include_str!("../../benches/support/seed17_1.hex"),
        include_str!("../../benches/support/seed17_2.hex"),
    )
    .lines()
    .map(number)
    .collect();
    let [ratios, risks] = columns(
        concat!(
            include_str!("../../benches/support/daily_w63_1.csv"),
            include_str!("../../benches/support/daily_w63_2.csv"),
            include_str!("../../benches/support/daily_w63_3.csv"),
            include_str!("../../benches/support/daily_w63_4.csv"),
        ),
        decimal,
    );
    assert_eq!(inputs.len(), 40_000);
    assert_eq!(ratios.len(), 39_938);
    assert_eq!(risks.len(), 39_938);
    for (size, changed) in [(2500, 264), (10_000, 1076), (40_000, 4173)] {
        let dates = grid(date!(2020 - 01 - 01), size);
        let panel = Performance::new(&returns_panel(
            dates[0],
            dates[1..].to_vec(),
            vec![inputs[..size].to_vec()],
            vec!["X".into()],
            None,
            PeriodKind::Daily,
        ))
        .unwrap();
        let labels = &dates[63..];
        daily_controls(
            "seed17",
            &panel,
            63,
            labels,
            [&ratios[..labels.len()], &risks[..labels.len()]],
            changed,
        );
    }
    let mut ids = Vec::new();
    for row in include_str!("../../benches/support/eviction.csv")
        .lines()
        .skip(1)
    {
        let [id, width, cash, opening, history, closes, ratios, risks]: [&str; 8] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        if !matches!(id, "w4_cash" | "w63_cash") {
            continue;
        }
        ids.push(id);
        assert_eq!(decimal(cash).to_bits(), 0.02_f64.to_bits());
        let read_values = |s: &str| s.split('|').map(decimal).collect::<Vec<_>>();
        let history = read_values(history);
        let dates = grid(parse_iso_date(opening).unwrap(), history.len());
        let panel = Performance::new(&returns_panel(
            dates[0],
            dates[1..].to_vec(),
            vec![history],
            vec!["X".into()],
            None,
            PeriodKind::Daily,
        ))
        .unwrap();
        let labels: Vec<_> = closes
            .split('|')
            .map(|date| parse_iso_date(date).unwrap())
            .collect();
        daily_controls(
            id,
            &panel,
            width.parse().unwrap(),
            &labels,
            [&read_values(ratios), &read_values(risks)],
            5,
        );
    }
    assert_eq!(ids, ["w4_cash", "w63_cash"]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(crate) fn w60_and_prices() {
    let daily = PeriodKind::Daily;
    let w60 = grid(date!(2024 - 12 - 31), 252);
    let prices = grid(date!(2000 - 01 - 01), 9999);
    let inputs = columns(include_str!("../data/w60_inputs.csv"), number);
    let returns = returns_panel(
        w60[0],
        w60[1..].to_vec(),
        inputs.to_vec(),
        vec!["bench".into(), "benchmark".into()],
        Some("benchmark"),
        daily,
    );
    let price_panel = prices_panel(
        prices.clone(),
        columns(include_str!("../data/rolling_prices.csv"), decimal).into(),
        vec!["ASSET".into(), "BENCH".into()],
        Some("BENCH"),
        daily,
    );
    for (spec, labels, expected, targets, width, id, changed) in [
        (
            returns,
            &w60[60..],
            inputs,
            include_str!("../data/rolling_w60.csv"),
            60,
            "w60_252",
            46,
        ),
        (
            price_panel,
            &prices[63..],
            columns(include_str!("../data/price_returns.csv"), number),
            include_str!("../data/rolling_price_targets.csv"),
            63,
            "price_10000",
            1040,
        ),
    ] {
        let fresh = Performance::new(&spec).unwrap();
        let targets = columns(targets, decimal);
        for panel in [&fresh, &restored(&fresh)] {
            assert_eq!(panel.get_benchmark_idx(), Some(1));
            assert_eq!(panel.get_ticker_names(), spec.ticker_names);
            assert_eq!(panel.get_active_dates(), &spec.dates[1..]);
            for (ticker, observations) in expected.iter().enumerate() {
                same_words(
                    &spec.ticker_names[ticker],
                    &panel.get_returns_for_ticker(ticker).unwrap(),
                    observations,
                );
            }
            daily_controls(
                id,
                panel,
                width,
                labels,
                [&targets[0], &targets[1]],
                changed,
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(crate) fn frequency_controls() {
    let data = include_str!("../data/rolling_frequency.csv");
    assert_eq!(data.lines().count(), 8);
    for line in data.lines().skip(1) {
        let [frequency, first, second, value, ratio, risk]: [&str; 6] =
            line.split(',').collect::<Vec<_>>().try_into().unwrap();
        let labels = [
            parse_iso_date(first).unwrap(),
            parse_iso_date(second).unwrap(),
        ];
        let panel = Performance::new(&returns_panel(
            date!(2024 - 01 - 01),
            labels.to_vec(),
            vec![vec![0., decimal(value)]],
            vec!["X".into()],
            None,
            frequency.parse().unwrap(),
        ))
        .unwrap();
        for (actual, target) in [
            (panel.sharpe(0.).unwrap()[0], ratio),
            (panel.volatility(true).unwrap()[0], risk),
            (
                dated(
                    panel.rolling_sharpe(0, 2, 0.).unwrap(),
                    &labels[1..],
                    RollingMetric::Sharpe,
                )[0],
                ratio,
            ),
            (
                dated(
                    panel.rolling_volatility(0, 2).unwrap(),
                    &labels[1..],
                    RollingMetric::Volatility,
                )[0],
                risk,
            ),
        ] {
            assert!(
                matches_risk(actual, decimal(target)),
                "{line} {actual:e} vs {target}"
            );
        }
    }
    let tiny = [0.01, -0.01, 1e-20];
    assert!(matches_risk_abs(
        sharpe(&tiny, 0., 252.).unwrap(),
        5.291502622129181e-18,
        2,
        10_u128.pow(32),
        true
    ));
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DerivedInputs {
    version: u32,
    opening: String,
    frequency: String,
    cases: Vec<Derived>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Derived {
    id: String,
    cash: String,
    confidence: String,
    width: usize,
    returns: Vec<String>,
    benchmark: Vec<String>,
    modified_sharpe: String,
    treynor: String,
    m_squared: String,
    alpha: String,
    beta: String,
    r_squared: String,
    adjusted_r_squared: String,
    alphas: Vec<String>,
    betas: Vec<String>,
    total_alpha: String,
    excess_alpha: String,
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(crate) fn derived_consumers() {
    let fixture: DerivedInputs =
        serde_json::from_str(include_str!("../data/derived_v2.json")).unwrap();
    assert_eq!(fixture.version, 2);
    assert_eq!(fixture.opening, "2020-01-01");
    assert_eq!(fixture.frequency, "daily");
    registered_ids(fixture.cases.iter().map(|case| case.id.as_str()), true);
    for case in fixture.cases {
        let cash = number(&case.cash);
        let confidence = number(&case.confidence);
        let returns: Vec<_> = case.returns.iter().map(|v| number(v)).collect();
        let benchmark: Vec<_> = case.benchmark.iter().map(|v| number(v)).collect();
        let factors = [benchmark.as_slice()];
        let dates = grid(date!(2020 - 01 - 01), returns.len());
        let fresh = Performance::new(&returns_panel(
            dates[0],
            dates[1..].to_vec(),
            vec![returns.clone(), benchmark.clone()],
            vec!["X".into(), "BENCH".into()],
            Some("BENCH"),
            PeriodKind::Daily,
        ))
        .unwrap();
        let check = |metric: &str, actual: f64, target: &str| {
            let expected = number(target);
            let valid = if expected.is_finite() {
                (actual - expected).abs() < 1e-12
            } else {
                matches_risk(actual, expected)
            };
            assert!(valid, "{} {metric} {actual:e} vs {expected:e}", case.id);
        };
        let excess = multi_factor_greeks(&returns, &factors, 252., ReturnKind::Excess).unwrap();
        let total = multi_factor_greeks(
            &returns,
            &factors,
            252.,
            ReturnKind::Total {
                risk_free_rate: cash,
            },
        )
        .unwrap();
        for panel in [&fresh, &restored(&fresh)] {
            same_words(
                &case.id,
                &panel.get_returns_for_ticker(0).unwrap(),
                &returns,
            );
            same_words(
                &case.id,
                &panel.get_returns_for_ticker(1).unwrap(),
                &benchmark,
            );
            check(
                "modified_sharpe",
                panel.modified_sharpe(cash, confidence).unwrap()[0],
                &case.modified_sharpe,
            );
            check("treynor", panel.treynor(cash).unwrap()[0], &case.treynor);
            check(
                "m_squared",
                panel.m_squared(cash).unwrap()[0],
                &case.m_squared,
            );
            let greeks = &panel.greeks(cash).unwrap()[0];
            assert_eq!(greeks.n_obs, returns.len());
            check("alpha", greeks.alpha, &case.alpha);
            check("beta", greeks.beta, &case.beta);
            check("r_squared", greeks.r_squared, &case.r_squared);
            check(
                "adjusted_r_squared",
                greeks.adjusted_r_squared,
                &case.adjusted_r_squared,
            );
            let rolling = panel.rolling_greeks(0, case.width, cash).unwrap();
            assert_eq!(rolling.dates, dates[case.width..]);
            for (metric, actual, targets) in [
                ("rolling_alpha", &rolling.alphas, &case.alphas),
                ("rolling_beta", &rolling.betas, &case.betas),
            ] {
                assert_eq!(actual.len(), rolling.dates.len());
                assert_eq!(actual.len(), targets.len());
                for (&a, b) in actual.iter().zip(targets) {
                    check(metric, a, b);
                }
            }
            let panel_total = panel.multi_factor_greeks(0, &factors, cash).unwrap();
            for (name, fit, target) in [
                ("direct_excess", &excess, &case.excess_alpha),
                ("direct_total", &total, &case.total_alpha),
                ("panel_total", &panel_total, &case.total_alpha),
            ] {
                assert_eq!(fit.n_obs, returns.len());
                assert_eq!(fit.betas.len(), 1);
                check(name, fit.alpha, target);
                check("multi_factor_beta", fit.betas[0], &case.beta);
            }
        }
    }
}

fn validation(error: Error, reason: &str) {
    assert!(
        matches!(&error, Error::Validation(message) if message.contains(reason)),
        "{error:?}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(crate) fn cash_and_validation() {
    let dates = grid(date!(2024 - 12 - 31), 4);
    let mut spec = returns_panel(
        dates[0],
        dates[1..].to_vec(),
        vec![vec![-0., 0., 0., -0.], vec![f64::NAN, -0., 0., f64::NAN]],
        vec!["Ω".into(), "0".into()],
        Some("0"),
        PeriodKind::Daily,
    );
    let fresh = Performance::new(&spec).unwrap();
    for panel in [&fresh, &restored(&fresh)] {
        assert_eq!(panel.get_ticker_index("Ω").unwrap(), 0);
        assert_eq!(panel.get_ticker_index("0").unwrap(), 1);
        assert!(matches!(panel.get_ticker_index("Ωx"),
            Err(Error::Input(finstack_quant_core::InputError::NotFound {id})) if id.contains("Ωx")));
        assert_eq!(panel.get_active_dates_for_ticker(1).unwrap(), &dates[2..4]);
        same_words(
            "Ω",
            &panel.get_returns_for_ticker(0).unwrap(),
            &spec.series[0],
        );
        same_words("0", &panel.get_returns_for_ticker(1).unwrap(), &[-0., 0.]);
        // Frozen daily equivalents from daily_positive and negative_limit.
        let excess = panel
            .excess_returns(&[0.02, 0., -0., -0.9999999999999999])
            .unwrap();
        assert_eq!(excess.len(), 2);
        same_words(
            "Ω",
            &excess[0],
            &[
                number("bf1499bf05ebd23c"),
                0.,
                0.,
                number("3fc15d13b9fc5adc"),
            ],
        );
        same_words("0", &excess[1], &[-0., 0.]);
        validation(panel.excess_returns(&[f64::NAN]).unwrap_err(), "rf.len()");
        for bad in [-1., -1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            validation(
                panel.excess_returns(&[bad, 0., 0., 0.]).unwrap_err(),
                "annual-effective cash",
            );
            validation(
                panel.rolling_sharpe(1, 5, bad).unwrap_err(),
                "annual-effective cash",
            );
            validation(
                sharpe(&[-1., 0.], bad, 0.).unwrap_err(),
                "annual-effective cash",
            );
        }
        for width in [u32::MAX as u64, 1 << 32, (1 << 53) - 1, 1 << 53, u64::MAX] {
            if let Ok(width) = usize::try_from(width) {
                validation(
                    panel.rolling_sharpe(width, 0, f64::NAN).unwrap_err(),
                    &format!("ticker_idx {width}"),
                );
                assert!(
                    dated(
                        panel.rolling_sharpe(0, width, 0.).unwrap(),
                        &[],
                        RollingMetric::Sharpe
                    )
                    .is_empty()
                );
                assert!(
                    dated(
                        panel.rolling_volatility(0, width).unwrap(),
                        &[],
                        RollingMetric::Volatility
                    )
                    .is_empty()
                );
            }
        }
    }
    for factor in [0., -0., -1., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        validation(
            sharpe(&[-1., 0.], 0., factor).unwrap_err(),
            "observation frequency",
        );
        validation(
            volatility(&[-1., 0.], factor).unwrap_err(),
            "observation frequency",
        );
    }
    validation(sharpe(&[-1., 0.], 0., 252.).unwrap_err(), "return 0");
    validation(volatility(&[0., f64::NAN], 252.).unwrap_err(), "return 1");
    spec.frequency = None;
    let panel = Performance::new(&spec).unwrap();
    same_words(
        "period volatility",
        &panel.volatility(false).unwrap(),
        &[0., 0.],
    );
    validation(panel.volatility(true).unwrap_err(), "observation frequency");
    validation(
        panel.excess_returns(&[f64::NAN]).unwrap_err(),
        "observation frequency",
    );
    validation(panel.sharpe(-1.).unwrap_err(), "annual-effective cash");
    validation(
        panel.rolling_sharpe(0, 0, -1.).unwrap_err(),
        "rolling window",
    );
    validation(
        panel.rolling_sharpe(0, 5, -1.).unwrap_err(),
        "observation frequency",
    );

    for (column, reason) in [
        (vec![0., f64::NAN, 0., 0.], "row 1"),
        (vec![f64::NAN; 4], "no observations"),
        (vec![0., 0., -1., 0.], "row 2"),
    ] {
        spec.series[1] = column;
        validation(Performance::new(&spec).map(drop).unwrap_err(), reason);
    }
    spec.dates[1] = dates[0];
    validation(
        Performance::new(&spec).map(drop).unwrap_err(),
        "duplicate date",
    );
    spec.dates[1] = dates[3];
    validation(
        Performance::new(&spec).map(drop).unwrap_err(),
        "dates not strictly ascending",
    );
    spec.dates = dates[1..].to_vec();
    validation(
        Performance::new(&spec).map(drop).unwrap_err(),
        "valuation-grid length minus one",
    );
    for invalid in [0., -0.5, f64::NAN, f64::INFINITY] {
        let prices = prices_panel(
            dates.clone(),
            vec![vec![1., 2., invalid, 1., 0.]],
            vec!["Ω".into()],
            None,
            PeriodKind::Daily,
        );
        validation(Performance::new(&prices).map(drop).unwrap_err(), "row 2");
    }
}
