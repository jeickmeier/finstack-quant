//! Cross-method integration checks for econometric workflows.
#[path = "series/adf.rs"]
mod adf;
mod applied_coverage;
#[path = "series/arima.rs"]
mod arima;
#[path = "macro_econ/balance.rs"]
mod balance;
#[path = "macro_econ/bellman.rs"]
mod bellman;
#[path = "forecast/blend.rs"]
mod blend;
#[path = "forecast/borrower_inputs.rs"]
mod borrower_inputs;
mod cointegration;
#[path = "series/correlogram.rs"]
mod correlogram;
mod coverage;
#[path = "panel/dependence.rs"]
mod dependence;
mod diagnostic;
#[path = "causal/did.rs"]
mod did;
mod fit;
#[path = "forecast/forecast_inference.rs"]
mod forecast_inference;
#[path = "causal/gmm.rs"]
mod gmm;
mod hac;
#[path = "macro_econ/input_output.rs"]
mod io;
#[path = "causal/iv.rs"]
mod iv;
mod joint;
#[path = "regression/linear.rs"]
mod linear;
#[path = "regression/logit.rs"]
mod logit;
#[path = "series/metric.rs"]
mod metric;
#[path = "panel/panel.rs"]
mod panel;
#[path = "series/pca.rs"]
mod pca;
mod persistence;
mod qualification;
#[path = "regression/quantile.rs"]
mod quantile;
#[path = "forecast/quarterly_borrower.rs"]
mod quarterly_borrower;
#[path = "causal/rd.rs"]
mod rd;
#[path = "series/reversion.rs"]
mod reversion;
mod risk;
#[path = "regression/robust.rs"]
mod robust;
#[path = "forecast/scenario_draws.rs"]
mod scenario_draws;
mod selection;
#[path = "series/sharpe.rs"]
mod sharpe;
mod signals;
#[path = "series/state_space.rs"]
mod state_space;
#[path = "macro_econ/structural.rs"]
mod structural;
#[path = "series/transform.rs"]
mod transform;
#[path = "series/var.rs"]
mod var;
mod volatility;
