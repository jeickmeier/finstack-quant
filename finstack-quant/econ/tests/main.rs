//! Cross-method integration checks for econometric workflows.
mod accuracy;
#[path = "series/adf.rs"]
mod adf;
mod adoption;
mod applied_coverage;
mod bayesian_var;
mod bubbles;
mod calendar;
mod choice;
mod coint;
mod comparisons;
mod components;
mod conditional_covariance;
mod conditional_variance;
mod custom;
mod dated;
mod diagnostics;
mod distributed;
mod equilibrium;
mod factor_models;
mod factor_selection;
mod factor_var;
mod filters;
mod fractional;
mod frequency;
mod generalized_factors;
mod identification;
mod instruments;
mod limited;
mod linear_states;
mod markov;
mod mixed_frequency;
mod model_search;
mod moments;
mod panel_ardl;
mod panel_choice;
mod panel_errors;
mod panel_roots;
mod panel_var;
mod posterior;
mod projections;
mod reduced;
mod regimes;
mod resistant;
mod roots;
mod sandwich;
mod seasonal;
mod seasonal_arima;
mod seasonal_seats;
mod separation;
mod shared;
mod shocks;
mod smooth;
mod stability;
mod static_panel;
mod svarma;
mod system_gmm;
mod systems;
mod tvp_var;
mod vintages;

#[path = "macro_econ/accounts.rs"]
mod accounts;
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
#[path = "macro_econ/footprint.rs"]
mod footprint;
#[path = "forecast/forecast_inference.rs"]
mod forecast_inference;
#[path = "causal/gmm.rs"]
mod gmm;
mod hac;
#[path = "series/hp.rs"]
mod hp;
#[path = "macro_econ/incidence.rs"]
mod incidence;
#[path = "macro_econ/input_output.rs"]
mod io;
#[path = "macro_econ/io_reader.rs"]
mod io_reader;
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
#[path = "macro_econ/equilibrium.rs"]
mod network;
#[path = "forecast/nowcast_workflows.rs"]
mod nowcast_workflows;
#[path = "panel/panel.rs"]
mod panel;
#[path = "series/pca.rs"]
mod pca;
mod persistence;
#[path = "macro_econ/providers.rs"]
mod providers;
mod qualification;
#[path = "regression/quantile.rs"]
mod quantile;
#[path = "causal/rd.rs"]
mod rd;
#[path = "macro_econ/regional.rs"]
mod regional;
mod relative_value;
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
#[path = "macro_econ/sparse_io.rs"]
mod sparse_io;
#[path = "series/spectrum.rs"]
mod spectrum;
#[path = "series/state_space.rs"]
mod state_space;
#[path = "macro_econ/structural.rs"]
mod structural;
#[path = "series/transform.rs"]
mod transform;
#[path = "macro_econ/value_chain.rs"]
mod value_chain;
#[path = "series/var.rs"]
mod var;
mod volatility;
#[path = "regression/wild.rs"]
mod wild;
#[path = "macro_econ/wiod.rs"]
mod wiod;

#[path = "structural/model.rs"]
mod structural_model;

#[path = "structural/policy.rs"]
mod structural_policy;

#[path = "structural/dynamics.rs"]
mod structural_dynamics;

#[path = "structural/recovery.rs"]
mod structural_recovery;

#[path = "structural/perturb.rs"]
mod structural_perturb;

#[path = "structural/utility.rs"]
mod structural_utility;

#[path = "structural/constraints.rs"]
mod structural_constraints;

#[path = "structural/defaults.rs"]
mod structural_defaults;

#[path = "structural/estimation.rs"]
mod structural_estimation;

#[path = "structural/matching.rs"]
mod structural_matching;

#[path = "structural/particles.rs"]
mod structural_particles;

#[path = "structural/household.rs"]
mod structural_household;

#[path = "structural/generations.rs"]
mod structural_generations;

#[path = "structural/information.rs"]
mod structural_information;

#[path = "structural/counterfactual.rs"]
mod structural_counterfactual;

#[path = "structural/realization.rs"]
mod structural_realization;

#[path = "structural/distribution.rs"]
mod structural_distribution;

#[path = "structural/hank.rs"]
mod structural_hank;

#[path = "structural/likelihood.rs"]
mod structural_likelihood;
