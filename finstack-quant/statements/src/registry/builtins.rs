//! Built-in financial metrics.
//!
//! This module provides access to standard financial metrics that are
//! bundled with the crate. Metric JSON sources are embedded at compile time
//! from `data/metrics` and are exposed via a small helper that is used by
//! [`Registry::load_builtins()`](crate::registry::Registry::load_builtins).
//!
//! Metrics are organized into namespaces:
//! - `fin.*` - Standard financial ratios and multiples
//!   - `fin_credit.json` - Credit, cash-flow leverage, and working-capital metrics
//!   - `fin_margins.json` - Margin calculations
//!   - `fin_returns.json` - Return metrics (ROE, ROA, ROIC, etc.)
//!   - `fin_leverage.json` - Leverage ratios
//!
//! ## Inputs are taxonomy items
//!
//! A bundled metric reads unqualified model nodes (`revenue`, `ebitda`,
//! `total_debt`). Every one is an item of the `corporate`
//! [`Taxonomy`](crate::taxonomy::Taxonomy). The earnings subtotals
//! (`gross_profit`, `operating_income`, `ebit`, `ebitda`, `ebt`,
//! `net_income`) are items too, not metrics: a model reports them or its
//! taxonomy derives them.
//!
//! ## Reported-cost convention
//!
//! `cogs` and `opex` are reported costs, with their depreciation and
//! amortization included. `depreciation` and `amortization` are the D&A
//! included in those lines, added back once in EBITDA. The taxonomy derives:
//!
//! - `gross_profit = revenue - cogs`
//! - `operating_income = gross_profit - opex`
//! - `ebit = operating_income`
//! - `depreciation_amortization = depreciation + amortization`
//! - `ebitda = ebit + depreciation_amortization`
//! - `ebt = ebit - interest_expense`
//! - `net_income = ebt - tax_expense`
//!
//! The margins and cost ratios are `ratio(numerator, revenue)`, which is
//! unavailable when revenue is missing, zero or negative.
//!
//! ## Usage
//!
//! Built-in metrics are loaded via [`Registry::load_builtins()`](crate::registry::Registry::load_builtins)
//! from compile-time embedded JSON sources, so packaged binaries and WASM
//! builds do not require a runtime `data/metrics` directory.

/// Discover and load all bundled metric registry JSON files.
///
/// Built-in metrics are embedded at compile time for all targets so packaged
/// binaries do not depend on a source-tree `data/metrics` directory at runtime.
pub(crate) fn builtin_metric_sources() -> &'static [&'static str] {
    &[
        include_str!("../../data/metrics/fin_credit.json"),
        include_str!("../../data/metrics/fin_leverage.json"),
        include_str!("../../data/metrics/fin_margins.json"),
        include_str!("../../data/metrics/fin_returns.json"),
    ]
}
