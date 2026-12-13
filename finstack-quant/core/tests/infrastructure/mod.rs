//! Infrastructure module integration tests.
//!
//! This test suite verifies:
//! - Configuration extensions (FinstackConfig, ToleranceConfig)
//! - Explainability infrastructure (ExplainOpts, ExplanationTrace)
//! - ResultsMeta stamping and configuration
//!
//! # Test Organization
//!
//! - [`config`]: Configuration extensions (FinstackConfig, ToleranceConfig)
//! - [`explain`]: Explainability infrastructure (ExplainOpts, ExplanationTrace)
//! - [`metadata`]: ResultsMeta stamping and configuration

mod config;

mod explain;

mod metadata;
