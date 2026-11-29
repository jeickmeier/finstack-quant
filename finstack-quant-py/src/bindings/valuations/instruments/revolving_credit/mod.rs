//! Typed `RevolvingCredit` instrument surface: the facility class, its
//! fluent builder and the per-path Monte Carlo result.
//!
//! Mirrors the `PyTermLoan` pattern in `instruments.rs`: every public Rust
//! field is a getter, `price` / `metric` share the `price_instrument`
//! pipeline, and the nested specs (`rate`, `fees`,
//! `draw_repay_spec`) stay in their serde dict shape per the nested-spec rule.
//! `price_with_paths` retains each simulated path, and `raw_cashflow_schedule`
//! exposes the facility's `CashflowScheduleSource` implementation.

mod facility;
mod results;

use pyo3::prelude::*;

pub(crate) use facility::{PyRevolvingCredit, PyRevolvingCreditBuilder};
pub(crate) use results::PyEnhancedMonteCarloResult;

/// Register related classes and functions on the instruments submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyEnhancedMonteCarloResult>()?;
    Ok(())
}

/// Names this module contributes to `finstack_quant.valuations.instruments.__all__`.
pub(crate) const EXPORTS: &[&str] = &["EnhancedMonteCarloResult"];
