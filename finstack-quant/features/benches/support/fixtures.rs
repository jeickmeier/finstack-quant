//! Deterministic panel fixtures shared by features Criterion targets.
//!
//! No RNG crate and no clock. A seeded generator is required: these inputs
//! feed the same code paths the correctness tests pin.
//!
//! Compiled independently into each bench binary via `#[path]`, so items used
//! by only one target look unused to the other.
#![allow(dead_code)]

use finstack_quant_features::PanelTransformColumn;
use serde_json::{Value, json};

/// Default research-year panel used by the absolute-cost benches: 100 names
/// times 252 daily observations (25,200 rows).
pub const HOT_ENTITIES: usize = 100;
/// Daily observations in the default research-year panel.
pub const HOT_OBS: usize = 252;
/// Default trailing window (one quarter of daily bars).
pub const HOT_WINDOW: usize = 63;
/// Default OLS factor count for neutralize / residual benches.
pub const HOT_FACTORS: usize = 3;
/// Industry-style groups for the grouped cross-section bench.
pub const HOT_GROUPS: usize = 10;

// Seeded uniform samples used only to supply benchmark inputs.
fn samples(n: usize, seed: u64, center: f64, width: f64) -> Vec<f64> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (0..n)
        .map(|_| {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            let u = ((z ^ (z >> 31)) as f64) / (u64::MAX as f64);
            center + (u - 0.5) * width
        })
        .collect()
}

/// ISO-8601 calendar days starting at 2020-01-01, one string per observation.
pub fn iso_dates(n: usize) -> Vec<String> {
    std::iter::successors(Some(time::macros::date!(2020 - 01 - 01)), |d| d.next_day())
        .take(n)
        .map(|d| d.to_string())
        .collect()
}

/// Date-major research panel consumed by every public features entry point.
pub struct FeaturePanel {
    /// Row-aligned return-like observations; ~5% missing.
    pub values: Vec<Option<f64>>,
    /// Positive price observations for `drawdown`.
    pub levels: Vec<Option<f64>>,
    /// Second return column for pairwise rolling stats.
    pub other: Vec<Option<f64>>,
    /// Strictly positive vols for `risk_scaled_weights`.
    pub volatility: Vec<Option<f64>>,
    /// Entity key, date-major (interleaved across names).
    pub entity: Vec<String>,
    /// Lexicographic order key (ISO-8601 date), aligned with `values`.
    pub order: Vec<String>,
    /// Cross-section partition key (same strings as `order`).
    pub time_key: Vec<String>,
    /// `(time, industry)` group labels for grouped cross-sections.
    pub groups: Vec<String>,
    /// Full-rank per-date exposure columns for OLS helpers.
    pub exposures: Vec<Vec<Option<f64>>>,
    /// Total row count (`n_entities * n_obs`).
    pub n_rows: usize,
}

/// Build a date-major panel: all names on day 0, then all names on day 1, …
///
/// # Arguments
///
/// * `n_entities` - Distinct names in the cross-section.
/// * `n_obs` - Daily observations per name.
/// * `n_factors` - Exposure columns; must be less than `n_entities` so each
///   date's OLS design is overdetermined when an intercept is fit.
/// * `seed` - Deterministic splitmix64 seed for the return draws.
#[must_use]
pub fn feature_panel(n_entities: usize, n_obs: usize, n_factors: usize, seed: u64) -> FeaturePanel {
    assert!(n_entities > 0, "panel needs at least one entity");
    assert!(n_obs > 0, "panel needs at least one observation");
    assert!(
        n_entities > n_factors + 1,
        "need more names than OLS columns"
    );

    let n_rows = n_entities * n_obs;
    let dates = iso_dates(n_obs);
    let entity_ids = (0..n_entities)
        .map(|entity| format!("E{entity:04}"))
        .collect::<Vec<_>>();
    let group_ids = (0..HOT_GROUPS)
        .map(|group| format!("G{group:02}"))
        .collect::<Vec<_>>();

    let returns = samples(n_rows, seed, 0., 0.04);
    let other_raw = samples(n_rows, seed.wrapping_add(1), 0., 0.04);
    let prices = samples(n_rows, seed.wrapping_add(2), 100., 20.);
    let vols = samples(n_rows, seed.wrapping_add(3), 0.02, 0.02);

    let mut values = Vec::with_capacity(n_rows);
    let mut levels = Vec::with_capacity(n_rows);
    let mut other = Vec::with_capacity(n_rows);
    let mut volatility = Vec::with_capacity(n_rows);
    let mut entity = Vec::with_capacity(n_rows);
    let mut order = Vec::with_capacity(n_rows);
    let mut time_key = Vec::with_capacity(n_rows);
    let mut groups = Vec::with_capacity(n_rows);
    // Separate seeded input streams vary within both dates and entities.
    let mut exposures: Vec<_> = (0..n_factors)
        .map(|j| {
            samples(n_rows, 1000 + j as u64, 0., 0.04)
                .into_iter()
                .map(Some)
                .collect::<Vec<_>>()
        })
        .collect();

    for (obs, date) in dates.iter().enumerate() {
        for name in 0..n_entities {
            let idx = obs * n_entities + name;
            let missing = idx % 20 == 19;
            values.push((!missing).then_some(returns[idx]));
            levels.push((!missing).then_some(prices[idx]));
            other.push((!missing).then_some(other_raw[idx]));
            volatility.push((!missing).then_some(vols[idx]));
            entity.push(entity_ids[name].clone());
            order.push(date.clone());
            time_key.push(date.clone());
            groups.push(group_ids[name % HOT_GROUPS].clone());
            if missing {
                for column in &mut exposures {
                    column[idx] = None;
                }
            }
        }
    }

    FeaturePanel {
        values,
        levels,
        other,
        volatility,
        entity,
        order,
        time_key,
        groups,
        exposures,
        n_rows,
    }
}

impl FeaturePanel {
    /// The exposure columns under the names `f0`, `f1` and so on.
    #[must_use]
    pub fn factors(&self) -> Vec<PanelTransformColumn> {
        let named = |(at, values): (usize, &Vec<Option<f64>>)| PanelTransformColumn {
            name: format!("f{at}"),
            values: values.clone(),
        };
        self.exposures.iter().enumerate().map(named).collect()
    }
}

// NumPy least squares with intercept on the first entity's first two
// complete windows. The absolute tolerance covers double precision SVD noise.
pub fn check_residuals(panel: &FeaturePanel, params: &Value, controls: [(usize, f64); 2]) {
    let fit = finstack_quant_features::rolling_regression(
        &panel.values,
        &panel.factors(),
        &panel.entity,
        &panel.order,
        Some(params),
    )
    .expect("rolling regression");
    let actual = fit.get_column("residual").expect("residual column");
    assert_eq!(actual.len(), panel.n_rows);
    for (idx, target) in controls {
        assert!((actual[idx].expect("full rank window") - target).abs() < 1e-12);
    }
}

/// Default 100 × 252 panel with three exposure columns.
#[must_use]
pub fn hot_panel() -> FeaturePanel {
    feature_panel(HOT_ENTITIES, HOT_OBS, HOT_FACTORS, 42)
}

/// JSON `{ "window": w, "min_periods": w }`.
#[must_use]
pub fn window_params(window: usize) -> Value {
    json!({ "window": window, "min_periods": window })
}

/// JSON `{ "span": span }` for pandas-span EWMA ops.
#[must_use]
pub fn span_params(span: f64) -> Value {
    json!({ "span": span })
}
