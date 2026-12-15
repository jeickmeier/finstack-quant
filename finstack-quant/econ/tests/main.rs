//! Cross-method integration checks for econometric workflows.
mod applied_coverage;
#[path = "series/arima.rs"]
mod arima;
#[path = "macro_econ/balance.rs"]
mod balance;
#[path = "macro_econ/bellman.rs"]
mod bellman;
#[path = "series/correlogram.rs"]
mod correlogram;
mod coverage;
#[path = "panel/dependence.rs"]
mod dependence;
#[path = "causal/did.rs"]
mod did;
#[path = "forecast/forecast_inference.rs"]
mod forecast_inference;
#[path = "causal/gmm.rs"]
mod gmm;
#[path = "macro_econ/input_output.rs"]
mod io;
#[path = "causal/iv.rs"]
mod iv;
#[path = "regression/linear.rs"]
mod linear;
#[path = "regression/logit.rs"]
mod logit;
#[path = "panel/panel.rs"]
mod panel;
#[path = "series/pca.rs"]
mod pca;
#[path = "regression/quantile.rs"]
mod quantile;
#[path = "forecast/quarterly_borrower.rs"]
mod quarterly_borrower;
#[path = "causal/rd.rs"]
mod rd;
#[path = "regression/robust.rs"]
mod robust;
#[path = "series/state_space.rs"]
mod state_space;
#[path = "macro_econ/structural.rs"]
mod structural;
#[path = "series/transform.rs"]
mod transform;
#[path = "series/var.rs"]
mod var;
