//! Published econometric specifications, results and examples.
//!
//! [`ARTIFACTS`] lists the root JSON documents exchanged with hosts. Look up
//! the requested type by schema ID or relative path. The artifact's `kind`
//! distinguishes inputs from outputs. Nested types such as
//! [`Covariance`](crate::Covariance) appear in the document's `$defs`.
//!
//! For example, [`linear`](crate::linear()) takes the design and response as
//! separate arguments. Its `linear_spec` example contains just the settings.
//! The `linear_fit` document describes the returned [`crate::LinearFit`].
//! Generating a document also builds its examples, which can involve running
//! the estimator. Use the artifact metadata alone to browse the catalogue.
//!
//! # Examples
//!
//! Read an example request from the same registry used to publish the schemas.
//!
//! ```
//! use finstack_quant_core::schema::find_schema_artifact;
//! use finstack_quant_econ::{LinearSpec, schema::ARTIFACTS};
//!
//! let input = find_schema_artifact(ARTIFACTS, "linear_spec.schema.json")?;
//! let schema = input.generate()?;
//! let spec: LinearSpec = serde_json::from_value(schema["examples"][0].clone())?;
//! assert_eq!(spec.names, ["x"]);
//! let output = find_schema_artifact(ARTIFACTS, "linear_fit.schema.json")?;
//! assert_eq!(output.title, "LinearFit");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod accounts;
mod adoption;
mod archive;
mod baskets;
pub(crate) mod causal;
mod choice;
mod citations;
mod comparisons;
pub(crate) mod credit;
mod custom;
mod datasets;
mod diagnostics;
pub(crate) mod evaluation;
mod exhibits;
mod expectations;
pub(crate) mod finance;
mod footprint;
pub(crate) mod forecast;
mod generators;
mod incidence;
mod instruments;
mod io_reader;
mod limited;
mod macro_econ;
mod model_search;
mod moments;
mod network;
mod numerics;
mod panel_ardl;
mod panel_choice;
mod panel_errors;
mod preparation;
mod providers;
mod published;
mod regional;
mod reporting;
mod resistant;
mod sandwich;
mod smooth;
mod sparse_io;
mod static_panel;
mod system_gmm;
mod systems;
mod value_chain;

mod accuracy;
mod bayesian_var;
mod bubbles;
mod calendar;
mod coint;
mod components;
mod conditional_covariance;
mod conditional_variance;
mod constraints;
mod counterfactual;
mod defaults;
mod distributed;
mod distribution;
mod dynamics;
mod equilibrium;
mod estimation;
mod factor_models;
mod factor_var;
mod filters;
mod fractional;
mod frequency;
mod generalized_factors;
mod generations;
mod hank;
mod household;
mod identification;
mod information;
mod latent;
mod linear_states;
mod markov;
mod matching;
mod mixed_frequency;
mod model;
mod panel_roots;
mod panel_var;
mod particles;
mod perturb;
mod policy;
mod posterior;
mod projections;
mod realization;
mod recovery;
mod reduced;
mod regimes;
mod registry;
pub(crate) mod regression;
mod roots;
mod seasonal;
mod seasonal_arima;
mod separation;
pub(crate) mod series;
mod shocks;
mod stability;
mod structural;
mod svarma;
mod time_series;
mod tvp_var;
mod utility;
mod vintages;

pub use registry::ARTIFACTS;
