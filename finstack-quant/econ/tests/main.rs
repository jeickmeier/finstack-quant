//! Cross-method integration checks for econometric workflows.
mod accuracy;
#[path = "series/adf.rs"]
mod adf;
mod adoption;
mod applied_coverage;
mod bubbles;
mod calendar;
mod choice;
mod coint;
mod comparisons;
mod custom;
mod dated;
mod diagnostics;
mod distributed;
mod equilibrium;
mod filters;
mod frequency;
mod identification;
mod instruments;
mod limited;
mod model_search;
mod moments;
mod panel_ardl;
mod panel_choice;
mod panel_errors;
mod panel_roots;
mod panel_var;
mod projections;
mod reduced;
mod resistant;
mod roots;
mod sandwich;
mod separation;
mod shocks;
mod smooth;
mod stability;
mod static_panel;
mod svarma;
mod system_gmm;
mod systems;

#[path = "series/arima.rs"]
mod arima;
#[path = "macro_econ/balance.rs"]
mod balance;
#[path = "macro_econ/bellman.rs"]
mod bellman;
#[path = "regression/bootstrap_profile.rs"]
mod bootstrap_profile;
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
#[path = "series/hp.rs"]
mod hp;
#[path = "macro_econ/input_output.rs"]
mod io;
#[path = "causal/iv.rs"]
mod iv;
mod joint;
#[path = "forecast/kernels.rs"]
mod kernels;
#[path = "regression/linear.rs"]
mod linear;
#[path = "regression/logit.rs"]
mod logit;
#[path = "series/metric.rs"]
mod metric;
#[path = "forecast/nowcast_workflows.rs"]
mod nowcast_workflows;
#[path = "panel/panel.rs"]
mod panel;
#[path = "series/pca.rs"]
mod pca;
mod persistence;
mod qualification;
#[path = "regression/quantile.rs"]
mod quantile;
#[path = "causal/rd.rs"]
mod rd;
#[path = "forecast/replay.rs"]
mod replay;
#[path = "series/reversion.rs"]
mod reversion;
mod risk;
#[path = "regression/robust.rs"]
mod robust;
mod selection;
#[path = "series/sharpe.rs"]
mod sharpe;
mod signals;
#[path = "series/spectrum.rs"]
mod spectrum;
#[path = "series/state_space.rs"]
mod state_space;
#[path = "macro_econ/structural.rs"]
mod structural;
#[path = "series/transform.rs"]
mod transform;
#[path = "series/var.rs"]
mod var;
mod volatility;
#[path = "regression/wild.rs"]
mod wild;
