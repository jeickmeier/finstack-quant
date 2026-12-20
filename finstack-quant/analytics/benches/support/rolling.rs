//! Public daily rolling-risk controls. Every numeric target is a literal from
//! the offline worksheets described in the benchmark README.

use super::fixtures;
use criterion::{BenchmarkGroup, BenchmarkId, Criterion, Throughput, measurement::WallTime};
use finstack_quant_analytics::{DatedSeries, Performance, RollingMetric};
use finstack_quant_core::dates::{Date, PeriodKind};
use finstack_quant_test_utils::assert::{matches_risk, matches_risk_abs, matches_risk_rel};
use time::macros::date;

const METRICS: [RollingMetric; 2] = [RollingMetric::Sharpe, RollingMetric::Volatility];

fn panel(dates: &[Date], returns: Vec<f64>) -> Performance {
    Performance::new(&fixtures::returns_panel(
        dates.to_vec(),
        vec![returns],
        vec!["X".into()],
        None,
        PeriodKind::Daily,
    ))
    .expect("admitted daily returns")
}

fn seed17(n: usize) -> Performance {
    let xs = fixtures::synthetic_returns(n, 17);
    let words = concat!(include_str!("seed17_1.hex"), include_str!("seed17_2.hex"));
    assert_eq!(words.len(), 40_000 * 17);
    assert_eq!(words.lines().count(), 40_000);
    for (x, word) in xs.iter().zip(words.lines()) {
        assert_eq!(word.len(), 16);
        assert_eq!(x.to_bits(), u64::from_str_radix(word, 16).unwrap());
    }
    panel(&fixtures::synthetic_dates(n + 1), xs)
}

// Offline 90-digit controls on the exact binary64 observations. The two
// columns contain Sharpe and annualized SD. See benches/README.md.
fn risk_pair(row: &str) -> [f64; 2] {
    let (ratio, volatility) = row.split_once(',').unwrap();
    [ratio.parse().unwrap(), volatility.parse().unwrap()]
}

fn daily_targets() -> Vec<[f64; 2]> {
    let rows: Vec<_> = concat!(
        include_str!("daily_w63_1.csv"),
        include_str!("daily_w63_2.csv"),
        include_str!("daily_w63_3.csv"),
        include_str!("daily_w63_4.csv"),
    )
    .lines()
    .map(risk_pair)
    .collect();
    assert_eq!(rows.len(), 39_938);
    rows
}

fn periodic<const PERIOD: usize>(
    targets: &[[f64; 2]],
    outputs: usize,
    phase: usize,
    terminal: usize,
) -> Vec<[f64; 2]> {
    assert_eq!(targets.len(), PERIOD);
    assert!(phase < PERIOD);
    assert_eq!((phase + outputs) % PERIOD, terminal);
    (0..outputs)
        .map(|index| targets[(index + phase) % PERIOD])
        .collect()
}

fn check_seed(raw: &DatedSeries, n: usize) {
    let checkpoints = [
        ("first", 0, date!(2020 - 03 - 04), 1.2404866580890144),
        (
            "cancellation",
            561,
            date!(2021 - 09 - 16),
            -0.0019237052589726972,
        ),
        ("rebuild", 1_024, date!(2022 - 12 - 23), -1.2405245333008321),
        (
            "last/2500",
            2_437,
            date!(2026 - 11 - 05),
            1.9515787452430662,
        ),
        ("rebuild", 5_120, date!(2034 - 03 - 11), 3.711133340600931),
        (
            "cancellation",
            6_737,
            date!(2038 - 08 - 14),
            -8.233341180440104e-5,
        ),
        (
            "last/10000",
            9_937,
            date!(2047 - 05 - 19),
            1.8574744257987317,
        ),
        (
            "cancellation",
            17_466,
            date!(2067 - 12 - 29),
            0.00012012629042926246,
        ),
        ("rebuild", 20_480, date!(2076 - 03 - 30), 1.673139089146597),
        (
            "last/40000",
            39_937,
            date!(2129 - 07 - 08),
            -2.386355686896979,
        ),
    ];

    for &(name, slide, date, expected) in &checkpoints {
        if slide >= raw.values.len() {
            break;
        }
        let value = raw.values[slide];
        let numerator = if name == "cancellation" { 3 } else { 100 };
        assert_eq!(raw.dates[slide], date, "seed17/{n}/{name}/{slide}");
        assert!(
            matches_risk_abs(value, expected, numerator, 10_u128.pow(14), false),
            "seed17/{n}/{name}/{slide} on {date}: {value:e} vs {expected:e}"
        );
    }
}

struct Rolling<'a> {
    perf: &'a Performance,
    width: usize,
    cash: f64,
    dates: &'a [Date],
    targets: &'a [[f64; 2]],
}

fn request(
    perf: &Performance,
    ticker: usize,
    width: usize,
    cash: f64,
    metric: RollingMetric,
) -> DatedSeries {
    if metric == RollingMetric::Sharpe {
        perf.rolling_sharpe(ticker, width, cash)
            .expect("rolling Sharpe")
    } else {
        perf.rolling_volatility(ticker, width)
            .expect("rolling volatility")
    }
}

impl Rolling<'_> {
    fn request(&self, metric: RollingMetric) -> DatedSeries {
        request(self.perf, 0, self.width, self.cash, metric)
    }

    fn check(&self, raw: &DatedSeries, metric: RollingMetric) {
        let col = usize::from(metric == RollingMetric::Volatility);
        check_series(
            raw,
            metric,
            self.dates,
            self.targets.iter().map(|row| row[col]),
            &self.perf.get_ticker_names()[0],
        );
    }
}

fn check_series(
    raw: &DatedSeries,
    metric: RollingMetric,
    dates: &[Date],
    targets: impl ExactSizeIterator<Item = f64>,
    ticker: &str,
) {
    assert_eq!(raw.value_column, metric, "{ticker}");
    assert_eq!(raw.dates, dates, "{ticker}/{metric}");
    assert_eq!(raw.values.len(), dates.len(), "{ticker}/{metric}");
    assert_eq!(targets.len(), dates.len(), "{ticker}/{metric}");
    let mut mismatch = None;
    for (slide, (&actual, expected)) in raw.values.iter().zip(targets).enumerate() {
        if !matches_risk(actual, expected) && mismatch.is_none() {
            mismatch = Some((slide, raw.dates[slide], actual, expected));
        }
    }
    assert!(
        mismatch.is_none(),
        "{ticker}/{metric} first mismatch (slide,date,actual,expected): {mismatch:?}"
    );
}

impl Rolling<'_> {
    fn register(
        &self,
        group: &mut BenchmarkGroup<'_, WallTime>,
        metric: RollingMetric,
        name: Option<&str>,
        parameter: &str,
        extra: impl Fn(&DatedSeries),
    ) {
        let id = if let Some(name) = name {
            BenchmarkId::new(name, parameter)
        } else {
            BenchmarkId::from_parameter(parameter)
        };
        if !self.dates.is_empty() {
            group.throughput(Throughput::Elements(self.dates.len() as u64));
        }
        let operation = || self.request(metric);
        let once = std::sync::Once::new();
        group.bench_function(id, |b| {
            once.call_once(|| {
                let raw = operation();
                self.check(&raw, metric);
                extra(&raw);
            });
            b.iter(operation);
        });
    }
}

fn check_tiny(value: f64) {
    assert!(matches_risk_abs(
        value,
        5.291502622129181e-18,
        2,
        10_u128.pow(32),
        true
    ));
}

fn tiny_daily() {
    let perf = panel(
        &[
            date!(2024 - 12 - 31),
            date!(2025 - 01 - 02),
            date!(2025 - 01 - 03),
            date!(2025 - 01 - 06),
        ],
        vec![0.01, -0.01, 1e-20],
    );
    let scalar = perf.sharpe(0.).expect("daily Sharpe");
    let series = perf.rolling_sharpe(0, 3, 0.).expect("rolling");
    assert_eq!(scalar.len(), 1);
    assert_eq!(series.value_column, RollingMetric::Sharpe);
    assert_eq!(series.dates, [date!(2025 - 01 - 06)]);
    assert_eq!(series.values.len(), 1);
    check_tiny(scalar[0]);
    check_tiny(series.values[0]);
}

fn seed_cases(group: &mut BenchmarkGroup<'_, WallTime>, metric: RollingMetric) {
    let targets = daily_targets();
    let dates = fixtures::synthetic_dates(40_001);
    for (n, rows) in [(2_500, 2_438), (10_000, 9_938), (40_000, 39_938)] {
        let perf = seed17(n);
        let risk = Rolling {
            perf: &perf,
            width: 63,
            cash: 0.02,
            dates: &dates[63..=n],
            targets: &targets[..rows],
        };
        risk.register(group, metric, None, &n.to_string(), |raw| {
            if metric == RollingMetric::Sharpe {
                check_seed(raw, n);
            }
        });
    }
}

fn exceptional(group: &mut BenchmarkGroup<'_, WallTime>, family: &str) {
    // Independent 90-digit decimal worksheet with exact binary inputs and
    // sample risk. Each outlier replaces the first observation of 126.
    for (name, sample, first, scalar) in [
        (
            "ordinary",
            [0.01, 0.02, 0.03],
            [31.74901573277509, 38.57460304397182],
            [38.876663411141564, 38.88249972517827],
        ),
        (
            "cancelling",
            [0.01, -0.01, 1e-20],
            [5.291502622129181e-18, 6.429100507328636e-18],
            [6.479443901856927e-18, 6.4804166208630435e-18],
        ),
        (
            "outlier",
            [0.01, 0.02, 0.03],
            [9.16515138991168, 2.0],
            [1.4255750760339356, 1.4255734576907957],
        ),
    ] {
        for (n, expected) in [2_499_usize, 9_999].into_iter().zip(scalar) {
            let mut returns = sample.repeat(n / 3);
            if name == "outlier" {
                for x in returns.iter_mut().step_by(126) {
                    *x = 1e20;
                }
            }

            let dates = fixtures::synthetic_dates(n + 1);
            let perf = panel(&dates, returns);
            group.throughput(Throughput::Elements(n as u64));
            let scalar = || perf.sharpe(0.).expect("scalar");
            let once = std::sync::Once::new();
            let case = format!("{family}/{name}_scalar/{n}");
            group.bench_function(BenchmarkId::new(format!("{name}_scalar"), n), |b| {
                once.call_once(|| {
                    let values = scalar();
                    assert_eq!(values.len(), 1);
                    assert!(
                        matches_risk_rel(values[0], expected, 1, 10_u128.pow(12), false),
                        "{case}: {:e} vs {expected:e}",
                        values[0]
                    );
                });
                b.iter(scalar);
            });
            for (window, expected) in [3, 63].into_iter().zip(first) {
                // One complete 126-observation cycle. The outlier at
                // index 0 is absent on slides 1..=123 or 1..=63.
                let mut references = match (name, window) {
                    ("outlier", 3) => vec![[expected, 9.16515138991168e20]; 126],
                    ("outlier", 63) => vec![[expected, 2e20]; 126],
                    (_, 3) => vec![[expected, 0.15874507866387544]],
                    ("cancelling", _) => vec![[expected, 0.1306559135360336]],
                    _ => vec![[expected, 0.13065591353603356]],
                };
                if name == "outlier" {
                    if window == 3 {
                        references[1..=123].fill([31.74901573277509, 0.15874507866387544]);
                    } else {
                        references[1..=63].fill([38.57460304397182, 0.13065591353603356]);
                    }
                }

                let labels = &dates[window..];
                let targets = if name == "outlier" {
                    let terminal = match (n, window) {
                        (2499, 3) => 103,
                        (2499, 63) | (9999, 3) => 43,
                        (9999, 63) => 109,
                        _ => unreachable!(),
                    };
                    periodic::<126>(&references, labels.len(), 0, terminal)
                } else {
                    periodic::<1>(&references, labels.len(), 0, 0)
                };
                let risk = Rolling {
                    perf: &perf,
                    width: window,
                    cash: 0.,
                    dates: labels,
                    targets: &targets,
                };
                for metric in METRICS {
                    let prefix = if metric == RollingMetric::Sharpe {
                        ""
                    } else {
                        "volatility_"
                    };
                    risk.register(
                        group,
                        metric,
                        Some(&format!("{name}_{prefix}w{window}")),
                        &n.to_string(),
                        |raw| {
                            if metric == RollingMetric::Sharpe {
                                assert!(matches_risk_rel(
                                    raw.values[0],
                                    expected,
                                    1,
                                    10_u128.pow(12),
                                    true
                                ));
                            }
                        },
                    );
                }
            }
        }
    }
}

fn periodic_cases(group: &mut BenchmarkGroup<'_, WallTime>) {
    let period = [0.01, -0.01, 1e-20, 0.025, 0.015, -0.015, -0.04, 0.03];
    let dates = fixtures::synthetic_dates(250_001);
    for (n, tails) in [
        (2_500, [3, 2, 1, 0, 6, 1, 5, 5]),
        (40_000, [7, 6, 5, 4, 2, 5, 1, 1]),
        (250_000, [7, 6, 5, 4, 2, 5, 1, 1]),
    ] {
        let perf = panel(&dates[..=n], period.into_iter().cycle().take(n).collect());
        for (width, terminal) in [2, 3, 4, 21, 63, 252, 1024, 2048].into_iter().zip(tails) {
            let rows: Vec<_> = include_str!("periodic_risk.csv")
                .lines()
                .map(|line| line.split_once(',').unwrap())
                .filter(|(w, _)| w.parse::<usize>().unwrap() == width)
                .map(|(_, row)| risk_pair(row))
                .collect();
            let labels = &dates[width..=n];
            let targets = periodic::<8>(&rows, labels.len(), 0, terminal);
            let risk = Rolling {
                perf: &perf,
                width,
                cash: 0.,
                dates: labels,
                targets: &targets,
            };
            for metric in METRICS {
                risk.register(
                    group,
                    metric,
                    Some(&format!("{metric}_w{width}")),
                    &n.to_string(),
                    |_| {},
                );
            }
        }
    }
}

fn date(s: &str) -> Date {
    Date::parse(s, time::macros::format_description!("[year]-[month]-[day]")).unwrap()
}

fn dates_after(opening: &str, n: usize) -> Vec<Date> {
    std::iter::successors(Some(date(opening)), |d| d.next_day())
        .take(n + 1)
        .collect()
}

fn numbers(s: &str) -> Vec<f64> {
    s.split('|').map(|x| x.parse().unwrap()).collect()
}

fn table(ratios: &str, volatilities: &str) -> Vec<[f64; 2]> {
    let ratios = numbers(ratios);
    let volatilities = numbers(volatilities);
    assert_eq!(ratios.len(), volatilities.len());
    ratios
        .into_iter()
        .zip(volatilities)
        .map(|(r, v)| [r, v])
        .collect()
}

fn transition_cases(group: &mut BenchmarkGroup<'_, WallTime>) {
    let mut cases = include_str!("eviction.csv").lines();
    assert_eq!(
        cases.next(),
        Some("case,width,cash,opening,returns,dates,sharpe,volatility")
    );
    assert_eq!(cases.clone().count(), 68);
    for row in cases {
        let [id, w, cash, opening, returns, days, ratios, vol]: [&str; 8] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        let width = w.parse().unwrap();
        let returns = numbers(returns);
        let n = returns.len();
        let dates = dates_after(opening, n);
        let targets = table(ratios, vol);
        let labels: Vec<_> = days.split('|').map(date).collect();
        assert_eq!(labels, &dates[width..]);
        assert_eq!(targets.len(), labels.len());
        let perf = panel(&dates, returns);
        let risk = Rolling {
            perf: &perf,
            width,
            cash: cash.parse().unwrap(),
            dates: &labels,
            targets: &targets,
        };
        for metric in METRICS {
            risk.register(group, metric, Some(metric.as_str()), id, |raw| {
                if metric == RollingMetric::Sharpe && id == "w3_tiny" {
                    check_tiny(raw.values[0]);
                }
            });
        }
    }
}

fn reset_cases(group: &mut BenchmarkGroup<'_, WallTime>) {
    let mut cases = include_str!("reset_risk.csv").lines();
    assert_eq!(
        cases.next(),
        Some("width,opening,first,last,returns,indices,sharpe,volatility")
    );
    assert_eq!(cases.clone().count(), 8);
    for (row, width) in cases.zip([2, 3, 4, 21, 63, 252, 1024, 2048]) {
        let [w, opening, first, last, returns, indices, sharpe, vol]: [&str; 8] =
            row.split(',').collect::<Vec<_>>().try_into().unwrap();
        assert_eq!(w.parse::<usize>().unwrap(), width);
        let values: Vec<_> = returns
            .bytes()
            .map(|b| [0., 0.00006103515625, 1.1][usize::from(b - b'0')])
            .collect();
        let refs = table(sharpe, vol);
        let targets: Vec<_> = indices
            .bytes()
            .map(|i| refs[usize::from(i - b'A')])
            .collect();
        let n = values.len();
        assert_eq!(n, width + 12_290);
        assert_eq!(targets.len(), 12_291);
        let dates = dates_after(opening, n);
        assert_eq!(dates[width], date(first));
        assert_eq!(dates[n], date(last));
        let perf = panel(&dates, values);
        let risk = Rolling {
            perf: &perf,
            width,
            cash: 0.,
            dates: &dates[width..],
            targets: &targets,
        };
        for metric in METRICS {
            risk.register(
                group,
                metric,
                Some(metric.as_str()),
                &format!("w{w}"),
                |_| {},
            );
        }
    }
}

fn empty_cases(group: &mut BenchmarkGroup<'_, WallTime>) {
    let perf = panel(&dates_after("2023-12-31", 3), vec![0.01, -0.01, 1e-20]);
    let risk = Rolling {
        perf: &perf,
        width: 4,
        cash: 0.,
        dates: &[],
        targets: &[],
    };
    for metric in METRICS {
        risk.register(group, metric, Some(metric.as_str()), "w4_overlong", |_| {});
    }
}

pub(super) fn scaling(c: &mut Criterion) {
    tiny_daily();
    for kind in [
        "sharpe",
        "volatility",
        "risk",
        "transition",
        "reset",
        "empty",
    ] {
        let family = format!("scaling_rolling_{kind}");
        let mut group = c.benchmark_group(&family);
        match kind {
            "sharpe" => {
                seed_cases(&mut group, RollingMetric::Sharpe);
                exceptional(&mut group, &family);
            }
            "volatility" => seed_cases(&mut group, RollingMetric::Volatility),
            "risk" => periodic_cases(&mut group),
            "transition" => transition_cases(&mut group),
            "reset" => reset_cases(&mut group),
            "empty" => empty_cases(&mut group),
            _ => unreachable!(),
        }
        group.finish();
    }
}
