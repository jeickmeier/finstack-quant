//! Peak heap and allocation counts of large `features_hot_paths` cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-features
//! ```

use finstack_quant_features::{
    PairwiseOp, neutralize, rolling_regression, transform_panel, transform_panel_json,
    transform_timeseries_pairwise,
};
use finstack_quant_test_utils::memory;

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/panel_requests.rs"]
mod panel_requests;

use fixtures::{
    HOT_FACTORS, HOT_OBS, HOT_WINDOW, check_residual_rows, feature_panel, span_params,
    window_params,
};
use panel_requests::{typed_request, wire};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "panel::rank_to_weights 2000x252",
        || typed_request(&feature_panel(2_000, HOT_OBS, HOT_FACTORS, 42)),
        |spec| transform_panel(spec).expect("rank to weights"),
    );
    memory::report(
        "panel_transport/native/1260/json",
        || {
            let panel = feature_panel(100, 1_260, HOT_FACTORS, 42);
            wire(&panel.values, &panel.time_key)
        },
        |request| transform_panel_json(request).expect("panel json"),
    );
    memory::report(
        "neutralize::groups+weights 500x252 k=3 g=10",
        || feature_panel(500, HOT_OBS, HOT_FACTORS, 42),
        |panel| {
            neutralize(
                &panel.values,
                &panel.time_key,
                &panel.exposures,
                None,
                Some(&panel.groups),
                Some(&panel.volatility),
            )
            .expect("neutralize groups")
        },
    );
    memory::report(
        "pairwise::ewma_corr 200x252 span=63",
        || {
            (
                feature_panel(200, HOT_OBS, HOT_FACTORS, 42),
                span_params(63.0),
            )
        },
        |(panel, params)| {
            transform_timeseries_pairwise(
                &panel.values,
                &panel.other,
                &panel.entity,
                &panel.order,
                PairwiseOp::EwmaCorr,
                Some(params),
            )
            .expect("pairwise")
        },
    );
    memory::report(
        "rolling_regression 60x126 w=63 k=3",
        || {
            let panel = feature_panel(60, 126, HOT_FACTORS, 42);
            let params = window_params(HOT_WINDOW);
            check_residual_rows(&panel, &params);
            let factors = panel.factors();
            (panel, factors, params)
        },
        |(panel, factors, params)| {
            rolling_regression(
                &panel.values,
                factors,
                &panel.entity,
                &panel.order,
                Some(params),
            )
            .expect("rolling regression")
        },
    );
}
