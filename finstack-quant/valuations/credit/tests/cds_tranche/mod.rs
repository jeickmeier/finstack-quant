//! Comprehensive unit tests for CDS Tranche instrument.
//!
//! Test organization:
//! - `helpers`: Shared test fixtures and utilities
//! - `params_tests`: Copula and tranche parameter validation
//! - `pool_loss`: Finite homogeneous pool loss without a tranche
//! - `student_t_price`: Four-name Student-t price against an independent integral
//! - `pricing_tests`: Core pricing functionality (PV, legs, schedules)
//! - `risk_metrics_tests`: Risk sensitivities (CS01, correlation delta, JTD)
//! - `expected_loss_tests`: Expected loss calculations (homogeneous & heterogeneous)
//! - `numerical_stability_tests`: Boundary conditions and extreme values
//! - `market_standards_tests`: Market convention and methodology validation
//! - `metrics_calculator_tests`: Metric framework integration tests

mod params_tests;
mod pool_loss;
mod student_t_price;
