//! `CdsTranchePricer`, its numerical constants and the internal pool and
//! expected-loss row types.

use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_models::correlation::CopulaSpec;
use std::sync::{Arc, OnceLock};

// Pricing Model Constants
//
// Trade-level controls can tighten the single-integral resolution and
// constrain aggregate work in addition to the per-node ceilings below.

/// Absolute error budget for one capped pool expectation, in portfolio
/// fractions. Tail truncation and nested-factor quadrature each consume a
/// share of this budget. Student-t pricing also checks the difference between
/// its two scale rules against this budget.
pub(super) const INTEGRATION_TOLERANCE: f64 = 1e-10;

/// Maximum adaptive subdivisions per conditioning interval. The summed
/// absolute quadrature error must meet the total budget, or pricing fails.
pub(super) const INTEGRATION_MAX_DEPTH: usize = 20;

/// Total factor evaluations per capped integral, including nested
/// conditional normals, clipping atoms and both Student-t scale orders.
pub(super) const INTEGRATION_MAX_EVALS: usize = 1 << 22;

/// Grid step for the heterogeneous exact convolution (fraction of portfolio
/// notional). Grid error is separate from the factor integration tolerance.
pub(super) const GRID_STEP: f64 = 0.001;

/// Hard cap on convolution PMF points. Exceeding it returns an error;
/// an exact calculation never silently switches to an approximation.
pub(super) const MAX_GRID_POINTS: usize = 200_000;

/// Maximum conservative issuer × grid-point visits per conditional
/// convolution. This resource limit is not an approximation error budget and
/// does not bound the number of adaptive factor quadrature evaluations.
pub(super) const MAX_CONVOLUTION_WORK: usize = 5_000_000;

/// Tolerance for par spread solver convergence
pub(super) const PAR_SPREAD_TOLERANCE: f64 = 1e-6;

/// Copula-based pricing engine for CDS tranches.
///
/// Supports the Gaussian, Student-t, random-factor-loading and multi-factor
/// copulas selected through [`CopulaSpec`]. Recovery is the index (or
/// per-issuer) recovery rate.
///
/// Validate the family at construction and prepare each correlation once
/// per factor integral. Gaussian, RFL, and two-factor Gaussian expected
/// losses use adaptive integration over every conditioning factor with explicit
/// tail and convergence budgets. Student-t compares two shared-scale quadratures and rejects unresolved prices.
///
/// Settlement, accrued balances, numerical limits and quote basis are
/// explicit terms of the trade. Protection is projected at civil closes.
#[derive(Clone)]
pub struct CdsTranchePricer {
    pub(super) copula_spec: CopulaSpec,
    pub(super) fixed_correlation: Option<f64>,
    pub(super) budget: Option<super::work::ProjectionBudget>,
    #[cfg(test)]
    pub(super) conditional_pd_calls: Option<Arc<std::sync::atomic::AtomicUsize>>,
    /// Lazily prepared 32- and 64-node positive chi-squared scale rules.
    pub(super) student_t_rules: Arc<OnceLock<Result<StudentTScaleRules>>>,
}

/// Normalized mixing rules, in increasing order of accuracy.
pub(super) struct StudentTScaleRules {
    pub(super) coarse: Vec<(f64, f64)>,
    pub(super) fine: Vec<(f64, f64)>,
}

/// Which per-name exposure a capped pool expectation integrates over.
///
/// The copula machinery computes `E[min(Σᵢ wᵢ·eᵢ·Bᵢ, cap)]`; the exposure
/// `eᵢ` is either the loss given default (loss side, erodes the tranche from
/// the bottom) or the recovered notional (recovery side, amortizes the
/// detachment from the top).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PoolExposure {
    /// Per-name exposure `1 − Rᵢ` — expected tranche LOSS.
    Loss,
    /// Per-name exposure `Rᵢ` — expected capped RECOVERED notional.
    Recovery,
}

/// One point of the projected tranche erosion curve.
#[derive(Debug, Clone, Copy)]
pub(super) struct ElWdPoint {
    /// Cumulative expected LOSS as a fraction of tranche notional.
    pub(super) el_fraction: f64,
    /// Cumulative expected senior-side recovery WRITEDOWN as a fraction of
    /// tranche notional. `el_fraction + wd_fraction ≤ 1`.
    pub(super) wd_fraction: f64,
}

/// Signed contractual or modeled cashflow on the actual payment date.
#[derive(Debug, Clone)]
pub struct ProjectedDiscountedRow {
    /// Cashflow with exact booked Money or finalized model amount.
    pub cashflow: CashFlow,
    /// Signed raw holder amount before model reporting finalization.
    pub amount: f64,
    /// Recognition date for modeled defaults, independent of payment.
    pub erosion_day: Option<Date>,
    /// Original zero-based coupon slice for a modeled or earned row.
    pub period: Option<usize>,
    /// True for a fixed obligation excluded from the residual quote.
    pub confirmed: bool,
    /// Stable component identity.
    pub id: String,
    /// Earned unit-coupon basis at valuation, in native currency.
    pub elapsed: f64,
}
