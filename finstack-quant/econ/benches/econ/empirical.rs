//! Empirical benchmarks paired with `benchmarks/econ.mjs`. Build each synthetic design in
//! code with the same formulas as the Node benchmark, outside the timed loop.

use criterion::Criterion;
use finstack_quant_econ as econ;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::hint::black_box;

fn read<T: DeserializeOwned>(input: Value) -> T {
    serde_json::from_value(input).expect("typed empirical input")
}

/// Repeatable value in [-0.5, 0.5) without a serial pattern.
pub(super) fn noise(index: usize) -> f64 {
    let value = (index as f64 * 12.9898).sin() * 43758.5453;
    value - value.floor() - 0.5
}

fn measure<T>(c: &mut Criterion, name: &str, run: impl Fn() -> T) {
    c.bench_function(&format!("empirical/{name}"), |b| b.iter(&run));
}

pub(super) fn studies(c: &mut Criterion) {
    linear_moments(c);
    panels(c);
    selection(c);
    quantiles(c);
    cutoff(c);
    cohorts(c);
}

/// Panel IV and two-step GMM on 1,000 rows, with one shock common to treatment and outcome.
fn linear_moments(c: &mut Criterion) {
    let (mut x, mut treatment, mut instruments, mut y) = (vec![], vec![], vec![], vec![]);
    let (mut entities, mut periods) = (vec![], vec![]);
    let (mut regressors, mut moments) = (vec![], vec![]);
    for row in 0..1000 {
        let (entity, period) = (row / 10, row % 10);
        let [control, z, w, shock] = [0, 1, 2, 3].map(|j| noise(4 * row + j));
        let d = 0.8 * z + 0.5 * w + 0.3 * control + 0.6 * shock;
        x.push(control);
        treatment.push(d);
        instruments.extend([z, w]);
        y.push(2. * d - control + 0.5 * (entity % 7) as f64 + 0.1 * period as f64 + shock);
        entities.push(entity);
        periods.push(period);
        regressors.extend([control, d]);
        moments.extend([control, z, w]);
    }
    let spec = read(json!({
        "controls": ["x"], "treatment": "d", "instruments": ["z", "w"],
        "intercept": false, "covariance": "cr1", "level": 0.95,
        "panel": {"entities": entities, "periods": periods, "time_effects": true},
    }));
    measure(c, "panel_iv/1000", || {
        econ::iv(black_box(&x), &y, &treatment, &instruments, &spec).expect("panel IV")
    });
    let spec = read(json!({
        "names": ["x", "d"], "instruments": ["x", "z", "w"],
        "intercept": true, "weighting": "two_step",
    }));
    measure(c, "two_step/1000", || {
        econ::gmm(black_box(&regressors), &y, &moments, &spec).expect("two-step GMM")
    });
}

/// Random effects on 10 firms by 20 years and pooled mean group on 20 entities by 40 periods.
fn panels(c: &mut Criterion) {
    // Investment on firm value and capital, in USD millions, with a firm effect.
    let mut data = econ::StaticPanelData {
        names: vec!["value".into(), "capital".into()],
        x: vec![],
        y: vec![],
        entities: vec![],
        periods: vec![],
    };
    for firm in 0..10 {
        for year in 0..20 {
            let k = 3 * (20 * firm + year);
            let value = 400. * (firm + 1) as f64 * (1. + 0.02 * year as f64 + 0.3 * noise(k));
            let capital = 40. * (year + 1) as f64 * (1. + 0.5 * noise(k + 1));
            let effect = 200. * noise(firm);
            data.x.push(vec![value, capital]);
            data.y
                .push(0.11 * value + 0.31 * capital + effect + 100. * noise(k + 2));
            data.entities.push(firm as i32);
            data.periods.push(1935 + year as i32);
        }
    }
    let panel = econ::StaticPanelSpec {
        data,
        method: econ::StaticPanelMethod::Random,
        level: 0.95,
        covariance: None,
        effects: vec![],
    };
    measure(c, "random_effects/200", || {
        econ::static_panel(black_box(&panel)).expect("random effects")
    });

    let mut rows = vec![];
    for entity in 0..20 {
        let mut y = 1.;
        let mut previous = [0.; 2];
        for period in 0..40 {
            let k = 3 * (40 * entity + period);
            let x = [noise(k), noise(k + 1)];
            // Adjustment speed -0.4 and long-run effects 0.75 and -0.25.
            y = 0.2 + 0.6 * y + 0.2 * x[0] - 0.06 * x[1] + 0.1 * previous[0] - 0.04 * previous[1]
                + 0.1 * noise(k + 2);
            rows.push(json!({"entity": entity, "period": period, "y": y, "x": x}));
            previous = x;
        }
    }
    let spec = read(json!({
        "names": ["x", "z"], "order": {"p": 2, "q": 2},
        "method": "pmg", "trend": "constant", "rows": rows,
    }));
    measure(c, "pmg/800", || {
        econ::panel_ardl(black_box(&spec)).expect("pooled mean group")
    });
}

/// Joint selection likelihood on 1,000 rows with correlated errors.
fn selection(c: &mut Criterion) {
    let (mut x, mut z, mut y) = (vec![], vec![], vec![]);
    for row in 0..1000 {
        let [outcome, screen, first, second] = [0, 1, 2, 3].map(|j| noise(4 * row + j));
        x.push([outcome]);
        z.push([screen]);
        y.push(
            (0.2 + 1.5 * screen + first > 0.).then_some(1. + 2. * outcome + 0.6 * first + second),
        );
    }
    let spec = read(json!({
        "method": "joint", "names": ["xo"], "x": x, "y": y,
        "selection_names": ["xs"], "selection": z,
    }));
    measure(c, "joint_selection/1000", || {
        econ::heckman(black_box(&spec)).expect("joint selection")
    });
}

/// Three quantiles of 1,000 rows with a scale that depends on one predictor.
fn quantiles(c: &mut Criterion) {
    let (mut x, mut y) = (vec![], vec![]);
    for row in 0..1000 {
        let [a, b, shock] = [0, 1, 2].map(|j| noise(3 * row + j));
        x.extend([a, b]);
        y.push(1. + 2. * a - b + (1. + a) * shock);
    }
    let spec = read(json!({
        "names": ["x", "z"], "intercept": true, "quantiles": [0.1, 0.5, 0.9],
    }));
    measure(c, "three_quantiles/1000", || {
        econ::quantile(black_box(&x), &y, &spec).expect("three quantiles")
    });
}

/// Automatic bandwidths for a fuzzy cutoff on 400 rows.
fn cutoff(c: &mut Criterion) {
    let (mut score, mut y, mut treatment) = (vec![], vec![], vec![]);
    for row in 0..400 {
        let [position, draw, shock] = [0, 1, 2].map(|j| noise(3 * row + j));
        let treated = draw + 0.5 < if position >= 0. { 0.9 } else { 0.1 };
        score.push(4. * position);
        treatment.push(f64::from(u8::from(treated)));
        y.push(position + 2. * f64::from(u8::from(treated)) + shock);
    }
    let spec = read(json!({
        "score": score, "y": y, "treatment": treatment,
        "cutoff": 0., "level": 0.95, "degree": 2, "kernel": "triangular",
    }));
    measure(c, "automatic_rd/400", || {
        econ::discontinuity(black_box(&spec)).expect("automatic cutoff")
    });
}

/// Joint bands for 120 entities over eight periods. A quarter never enter treatment.
fn cohorts(c: &mut Criterion) {
    let (mut entities, mut periods) = (vec![], vec![]);
    let (mut outcomes, mut treated) = (vec![], vec![]);
    for entity in 0..120 {
        for period in 1..=8 {
            let start = 3 + entity % 4;
            let active = entity % 4 < 3 && period >= start;
            entities.push(entity);
            periods.push(period);
            treated.push(active);
            let effect = if active {
                1. + 0.5 * (period - start) as f64
            } else {
                0.
            };
            outcomes.push(
                0.1 * (entity % 10) as f64
                    + 0.3 * period as f64
                    + effect
                    + noise(8 * entity + period),
            );
        }
    }
    let spec = read(json!({
        "panel": {"entities": entities, "periods": periods, "level": 0.95},
        "outcomes": outcomes, "treated": treated,
        "method": "group_time", "horizons": [-2, 0, 1, 2], "seed": 419, "draws": 999,
        "sensitivity": {"relative": 1.5, "smoothness": 0.1},
    }));
    measure(c, "joint_bands/960", || {
        econ::adoption(black_box(&spec)).expect("joint bands")
    });
}
