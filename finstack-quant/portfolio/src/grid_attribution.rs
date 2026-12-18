//! Hierarchical duration-cell x sector grid attribution (Dynkin, Hyman &
//! Vankudre 1998, Appendix A).
//!
//! Lehman's grid attribution splits benchmark-relative fixed-income
//! performance into a two-level hierarchy: coarse duration cells (the
//! "curve" axis) crossed with sectors *within* each cell (the "sector" axis),
//! plus a security-selection residual. Unlike [`crate::fi_attribution`]
//! (which decomposes *component* returns — carry/treasury/spread/selection —
//! within a flat sector grouping), this module decomposes the *positioning*
//! of weight across a two-level cell x sector grid using only weights and
//! total returns.
//!
//! # Notation
//!
//! For cell `t` and sector `s` within it, on side `k ∈ {P, B}` (portfolio /
//! benchmark):
//!
//! ```text
//! x_t^k   = cell weight            = Σ_s y_st^k
//! y_st^k  = (cell, sector) weight  = Σ_j w_j   (positions in cell t, sector s)
//! z_st^k  = within-cell share      = y_st^k / x_t^k
//! r_st^k  = (cell, sector) return  = (Σ_j w_j r_j) / y_st^k
//! r_t^k   = cell return            = Σ_s z_st^k r_st^k = (Σ_s y_st^k r_st^k) / x_t^k
//! r^k     = side return            = Σ_t x_t^k r_t^k
//! ```
//!
//! # Formulas
//!
//! ```text
//! e^curve_t     = (x_t^P − x_t^B)(r_t^B − r^B)
//! e^sector_st   = x_t^P (z_st^P − z_st^B)(r_st^B − r_t^B)
//! e^security_st = y_st^P (r_st^P − r_st^B)
//! Σ_t e^curve_t + Σ_st e^sector_st + Σ_st e^security_st ≡ r^P − r^B
//! ```
//!
//! # Telescoping identity
//!
//! The three sums telescope to the active return, given per-side weight
//! normalization (`Σ_t x_t^k = 1`), within-cell share normalization (`Σ_s
//! z_st^k = 1` for every cell present on side `k`), and every present
//! bucket's net weight clearing the fail-closed check below:
//!
//! ```text
//! Σ_st e^security_st = Σ_st y_st^P r_st^P − Σ_st y_st^P r_st^B
//!                     = r^P − Σ_st y_st^P r_st^B
//! Σ_st e^sector_st    = Σ_st y_st^P r_st^B − Σ_t x_t^P r_t^B      (Σ_s z_st^P = Σ_s z_st^B = 1)
//! Σ_t  e^curve_t      = Σ_t x_t^P r_t^B − r^B                    (Σ_t x_t^P = Σ_t x_t^B = 1)
//! ------------------------------------------------------------------------
//! Sum                 = r^P − r^B
//! ```
//!
//! This is *not* a universal exactness guarantee: the identity holds to
//! floating-point precision **only for well-conditioned inputs**, and
//! degrades continuously and measurably as any bucket's net weight
//! approaches the fail-closed guard's own boundary — the guard bounds how
//! explosive a bucket's rate can become, it does not bound how much
//! numerical noise that rate injects into the reconstructed sum. Measured on
//! a fixture with a ~1% return spread (a bucket netting to `eps` relative to
//! its own gross weight, `eps` decreasing toward the guard's `1e-6`
//! boundary):
//!
//! ```text
//! eps = 1e-3  ->  reconciliation residual ~  1.1e-13   (float noise floor)
//! eps = 1e-4  ->  reconciliation residual ~ -7.1e-12
//! eps = 1e-5  ->  reconciliation residual ~  5.7e-10
//! eps = 1e-6  ->  reconciliation residual ~ -5.7e-08   (just inside the guard)
//! ```
//!
//! A wider return spread amplifies the same effect: the same `eps = 1e-6`
//! bucket against a ~100% return spread measured a residual around `-8.6e-6`
//! — roughly 150x worse than the ~1% case, because the residual scales with
//! both the near-cancellation amplification *and* the magnitude of the
//! return differences it amplifies. So a caller relying on this module's
//! output tying out to a tight (sub-`1e-9`) tolerance must itself check how
//! close its own buckets' net weights sit to zero, not just that
//! [`grid_attribution()`] returned `Ok`; the fixtures in this module's own
//! tests all use net weights well clear of the guard's boundary (or are
//! adversarial in other ways, not in near-cancellation), and their tight
//! tolerances (`1e-12`, `1e-15`) hold *for those specific fixtures*, not as a
//! bound on every valid input.
//!
//! The per-side weight-sum validation, within-cell share normalization, and
//! near-zero-net-weight rejection enforced by [`grid_attribution()`] are
//! therefore not cosmetic input checks — without them the identity does not
//! hold even approximately — but clearing them is necessary, not sufficient,
//! for a *tight* reconciliation; see `NET_WEIGHT_RELATIVE_TOLERANCE`'s own
//! doc comment for why that bound was deliberately not tightened further to
//! close this gap.
//!
//! # Out-of-benchmark fallbacks
//!
//! A bucket with portfolio positions but no benchmark counterpart has an
//! undefined per-unit benchmark rate. Lehman's convention assigns it a
//! return "typical of the sector" — the portfolio's own rate — with zero
//! benchmark weight, so its selection effect collapses to zero and the whole
//! effect flows to the coarser level:
//!
//! - **Cell absent from the benchmark** (`x_t^B = 0`, i.e. no benchmark
//!   positions in the cell at all): `r_t^B := r_t^P`, and every sector's
//!   benchmark share/return within the cell falls back to the portfolio's
//!   (`z_st^B := z_st^P`, `r_st^B := r_st^P`). Both `e^sector_st` and
//!   `e^security_st` collapse to zero for every sector in the cell; the
//!   entire effect surfaces as `e^curve_t = x_t^P (r_t^P − r^B)`.
//! - **(Cell, sector) absent from the benchmark but the cell is present**
//!   (`x_t^B ≠ 0`, `y_st^B = 0`): `z_st^B` is naturally `0` (no fallback
//!   needed there), but `r_st^B` has no data, so `r_st^B := r_st^P`.
//!   `e^security_st` collapses to zero; the effect surfaces as
//!   `e^sector_st = x_t^P z_st^P (r_st^P − r_t^B)`.
//!
//! A bucket with *no* portfolio positions needs no fallback at all: every
//! term above carries a portfolio-side weight factor (`x_t^P` or `y_st^P`)
//! that is already zero.
//!
//! # Fail-closed validation
//!
//! - Each side's weights must sum to `1.0` within `±1e-6`.
//! - A bucket (cell, or cell+sector) that has positions on a side but nets to
//!   zero, or to a weight smaller than an internal relative tolerance
//!   (1e-6 of its own gross weight; e.g. a long/short pair in the same
//!   bucket that nearly, or exactly, offsets), has an undefined-or-explosive
//!   per-unit rate: at exact cancellation the rate `weighted_return / weight`
//!   is `0 / 0`; arbitrarily close to it, the rate is finite but grows
//!   without bound as the net weight shrinks, so a check that only rejects
//!   the exact-zero case still lets a bucket's rate — and every effect
//!   derived from it — blow up into a numerically meaningless value while
//!   reporting no error. Rather than silently zeroing its effects (which
//!   would leave its non-zero contribution to the side return unexplained
//!   and break the telescoping identity) or only catching the exact-zero
//!   case, [`grid_attribution()`] rejects any bucket whose net weight fails
//!   the relative bound, naming the bucket and the side.
//! - A bucket that nets to a weight *outside* that near-zero band (including
//!   negative / net-short) is ordinary input and is attributed normally by
//!   dividing through the net weight, not the gross weight.
//!
//! # Ordering
//!
//! Cells and, within each cell, sectors are emitted in first-appearance
//! order: portfolio positions are scanned before benchmark positions, so
//! portfolio-seen buckets sort first, followed by benchmark-only buckets
//! ([`indexmap::IndexMap`] preserves insertion order deterministically).
//!
//! # References
//!
//! * Dynkin, L., Hyman, J., & Vankudre, P. (1998). "Attribution of Portfolio
//!   Performance Relative to an Index." Lehman Brothers Fixed Income
//!   Research, March 1998, Appendix A — source of the curve/sector/selection
//!   grid decomposition and the out-of-benchmark fallback convention used
//!   above. `docs/REFERENCES.md#dynkin-hyman-vankudre-1998`

use crate::brinson::{
    CarinoPeriod, LinkPeriod, carino_link_effects, check_net_weight, check_weights_sum,
    validate_link_period,
};
use crate::error::{Error, Result};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// One position (or pre-aggregated bucket) in a duration-cell x sector grid,
/// for one period and one side (portfolio or benchmark).
///
/// Weights are fractions of the whole side and must sum to `1.0` (within
/// `WEIGHT_TOLERANCE`) across all positions on that side. Returns are
/// decimals (`0.02` = 2 %).
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridPosition {
    /// Duration-cell label, such as `"5.0-5.5"` for a duration bucket.
    /// Any string key is accepted independently of how cells were built.
    pub cell: String,
    /// Sector bucket label within the cell.
    pub sector: String,
    /// Weight as a fraction of the whole side at period start (decimal).
    pub weight: f64,
    /// Realized total return for the period (decimal).
    pub total_return: f64,
}

/// Per-cell curve (duration-cell positioning) effect.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridCellEffect {
    /// Duration-cell label.
    pub cell: String,
    /// Portfolio net weight in the cell, `x_t^P`.
    pub portfolio_weight: f64,
    /// Benchmark net weight in the cell, `x_t^B`.
    pub benchmark_weight: f64,
    /// Benchmark cell return, `r_t^B`. For a cell absent from the benchmark
    /// this is the out-of-benchmark fallback (`r_t^P`); see the module docs.
    pub benchmark_cell_return: f64,
    /// Curve effect `(x_t^P − x_t^B)(r_t^B − r^B)`.
    pub curve_effect: f64,
}

/// Allocation and selection effects for one (cell, sector).
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridSectorEffect {
    /// Duration-cell label.
    pub cell: String,
    /// Sector label within the cell.
    pub sector: String,
    /// Allocation effect `x_t^P (z_st^P − z_st^B)(r_st^B − r_t^B)`.
    pub allocation_effect: f64,
    /// Selection effect `y_st^P (r_st^P − r_st^B)`.
    pub selection_effect: f64,
}
/// Single-period hierarchical grid attribution result.
///
/// This type is *input-reachable*: multi-period linking (Task 5) consumes a
/// slice of these, and the Python/WASM bindings deserialize them from JSON.
/// It therefore denies unknown fields, like the other inbound types in this
/// module, so a misspelled or stale key fails closed instead of being
/// silently dropped.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridAttributionResult {
    /// Portfolio total return `r^P = Σ_t x_t^P r_t^P`.
    pub portfolio_return: f64,
    /// Benchmark total return `r^B = Σ_t x_t^B r_t^B`.
    pub benchmark_return: f64,
    /// Active return `r^P − r^B`.
    pub active_return: f64,
    /// Per-cell curve effects, in first-appearance order.
    pub curve_effects: Vec<GridCellEffect>,
    /// Per-(cell, sector) allocation and selection effects, in first-appearance order
    /// (cells, then sectors within each cell).
    pub sector_effects: Vec<GridSectorEffect>,
    /// Sum of the curve effects.
    pub total_curve: f64,
    /// Sum of the sector allocation effects.
    pub total_sector: f64,
    /// Sum of the selection effects.
    pub total_selection: f64,
}

/// Net/gross weight plus weighted-return accumulation for one bucket (a cell,
/// or a (cell, sector) pair) on one side.
///
/// `weight` is the *net* bucket weight (long minus short) and `abs_weight`
/// the gross weight; the pair distinguishes "bucket absent from this side"
/// (`abs_weight == 0`) from "bucket present with offsetting positions"
/// (`abs_weight > 0`, `weight` zero or, per `NET_WEIGHT_RELATIVE_TOLERANCE`,
/// numerically near zero relative to `abs_weight`), which
/// [`check_net_weight`] rejects.
#[derive(Clone, Copy, Default)]
struct BucketAgg {
    weight: f64,
    abs_weight: f64,
    weighted_return: f64,
}

impl BucketAgg {
    /// Fold one position's weight/return into this bucket.
    fn add(&mut self, weight: f64, total_return: f64) {
        self.weight += weight;
        self.abs_weight += weight.abs();
        self.weighted_return += weight * total_return;
    }

    /// Weighted-average return `weighted_return / weight`.
    ///
    /// Returns `0.0` only when the bucket carries no net weight, i.e. it is
    /// either absent from this side or was rejected by
    /// [`check_net_weight`] before this is ever consulted for a real
    /// contribution. The bare (non-`.abs()`) comparison against `weight`
    /// elsewhere in this module is intentional: net-short buckets
    /// (`weight < 0`) are legal and must still divide through.
    fn rate(&self) -> f64 {
        if self.weight != 0.0 {
            self.weighted_return / self.weight
        } else {
            0.0
        }
    }
}

/// Per-(cell, sector) aggregates for both sides, keyed by sector within a
/// cell, in first-appearance order.
type SectorMap<'a> = IndexMap<&'a str, (BucketAgg, BucketAgg)>;

/// Validate finiteness of a position's numeric fields.
fn validate_position(p: &GridPosition, side: &str) -> Result<()> {
    for (name, value) in [("weight", p.weight), ("total_return", p.total_return)] {
        if !value.is_finite() {
            return Err(Error::invalid_input(format!(
                "Grid attribution {side} input '{name}' for cell '{}' sector '{}' must be \
                 finite (got {value})",
                p.cell, p.sector
            )));
        }
    }
    Ok(())
}

/// Accumulate one side's positions into the cell x sector grid.
///
/// Returns the side's total return `Σ_j w_j r_j` and validates that the
/// side's weights sum to `1.0` within `WEIGHT_TOLERANCE`.
fn aggregate_side<'a>(
    positions: &'a [GridPosition],
    cells: &mut IndexMap<&'a str, SectorMap<'a>>,
    is_portfolio: bool,
) -> Result<f64> {
    let (side, side_name) = if is_portfolio {
        ("portfolio", "Portfolio")
    } else {
        ("benchmark", "Benchmark")
    };
    let mut sum_w = NeumaierAccumulator::new();
    let mut sum_r = NeumaierAccumulator::new();

    for p in positions {
        validate_position(p, side)?;
        sum_w.add(p.weight)?;
        sum_r.add(p.weight * p.total_return)?;

        let sector_map = cells.entry(&p.cell).or_default();
        let entry = sector_map.entry(&p.sector).or_default();
        let agg = if is_portfolio {
            &mut entry.0
        } else {
            &mut entry.1
        };
        agg.add(p.weight, p.total_return);
    }

    let total_w = sum_w.get_total()?;
    check_weights_sum(side_name, total_w)?;

    Ok(sum_r.get_total()?)
}

/// Compute a single-period hierarchical duration-cell x sector grid
/// attribution (Dynkin, Hyman & Vankudre 1998, Appendix A).
///
/// Decomposes the active return into a curve effect per duration cell, a
/// within-cell sector-allocation effect, and a security-selection residual
/// per (cell, sector) — see the module docs for the exact formulas, the
/// out-of-benchmark fallback convention, and a proof that the three sums
/// telescope to the active return for well-conditioned inputs (see the
/// module-level "Telescoping identity" section for how the reconciliation
/// degrades as a bucket's net weight approaches the fail-closed guard's own
/// boundary).
///
/// Dynkin, L., Hyman, J., & Vankudre, P. (1998). "Attribution of Portfolio
/// Performance Relative to an Index." Lehman Brothers Fixed Income Research,
/// March 1998, Appendix A.
///
/// # Arguments
///
/// * `portfolio` - Portfolio position/bucket snapshots; weights must sum to
///   `1.0` within `±1e-6`.
/// * `benchmark` - Benchmark snapshots; weights must sum to `1.0` within
///   `±1e-6`.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if any weight or return is non-finite,
/// either side's weights don't sum to `1.0` (±1e-6), or a (cell) or
/// (cell, sector) bucket has positions on a side but nets to a weight that
/// is zero, or numerically near zero (within 1e-6 relative to its own gross
/// weight).
///
/// # Examples
///
/// ```rust
/// use finstack_quant_portfolio::grid_attribution::{grid_attribution, GridPosition};
///
/// let pos = |cell: &str, sector: &str, weight: f64, total_return: f64| GridPosition {
///     cell: cell.into(),
///     sector: sector.into(),
///     weight,
///     total_return,
/// };
/// let portfolio = vec![
///     pos("0.0-3.0", "GOVT", 0.5, 0.012),
///     pos("0.0-3.0", "CORP", 0.5, 0.020),
/// ];
/// let benchmark = vec![
///     pos("0.0-3.0", "GOVT", 0.6, 0.010),
///     pos("0.0-3.0", "CORP", 0.4, 0.018),
/// ];
/// let result = grid_attribution(&portfolio, &benchmark)?;
/// assert!(result.total_curve.abs() < 1e-12);
/// assert!((result.total_sector - 0.0008).abs() < 1e-12);
/// assert!((result.total_selection - 0.002).abs() < 1e-12);
/// assert!((result.active_return - 0.0028).abs() < 1e-12);
/// # Ok::<(), finstack_quant_portfolio::Error>(())
/// ```
pub fn grid_attribution(
    portfolio: &[GridPosition],
    benchmark: &[GridPosition],
) -> Result<GridAttributionResult> {
    // Union of cells (and, within each, sectors) in first-appearance order:
    // portfolio positions are scanned before benchmark positions.
    let mut cells = IndexMap::new();
    let portfolio_return = aggregate_side(portfolio, &mut cells, true)?;
    let benchmark_return = aggregate_side(benchmark, &mut cells, false)?;
    let active_return = portfolio_return - benchmark_return;

    // Cell-level totals, derived by summing the per-sector aggregates within
    // each cell. Iteration order matches `cells` exactly, since it is built
    // by iterating `cells` itself.
    let mut cell_totals = Vec::with_capacity(cells.len());
    for (&cell, sector_map) in &cells {
        let mut p = BucketAgg::default();
        let mut b = BucketAgg::default();
        for (_, (sp, sb)) in sector_map {
            p.weight += sp.weight;
            p.abs_weight += sp.abs_weight;
            p.weighted_return += sp.weighted_return;
            b.weight += sb.weight;
            b.abs_weight += sb.abs_weight;
            b.weighted_return += sb.weighted_return;
        }
        cell_totals.push((p, b));
        check_net_weight("bucket", cell, p.weight, p.abs_weight, "Portfolio")?;
        check_net_weight("bucket", cell, b.weight, b.abs_weight, "Benchmark")?;
    }
    for (cell, sector_map) in &cells {
        for (sector, (sp, sb)) in sector_map {
            let bucket = format!("{cell}/{sector}");
            check_net_weight("bucket", &bucket, sp.weight, sp.abs_weight, "Portfolio")?;
            check_net_weight("bucket", &bucket, sb.weight, sb.abs_weight, "Benchmark")?;
        }
    }

    let mut total_curve = NeumaierAccumulator::new();
    let mut total_sector = NeumaierAccumulator::new();
    let mut total_selection = NeumaierAccumulator::new();
    let mut curve_effects = Vec::with_capacity(cell_totals.len());
    let mut sector_effects = Vec::with_capacity(cells.values().map(IndexMap::len).sum());

    for ((cell, sector_map), (p, b)) in cells.into_iter().zip(cell_totals) {
        let x_p = p.weight;
        let x_b = b.weight;
        // A cell absent from the benchmark has zero net *and* zero gross
        // weight there (the zero-net-weight check above already ruled out
        // "present but netting to zero"), so `x_b == 0.0` is exactly the
        // out-of-benchmark case from the module docs.
        let cell_absent_from_benchmark = x_b == 0.0;

        let r_t_p = p.rate();
        let r_t_b = if cell_absent_from_benchmark {
            r_t_p
        } else {
            b.rate()
        };

        let curve_effect = (x_p - x_b) * (r_t_b - benchmark_return);
        total_curve.add(curve_effect)?;
        curve_effects.push(GridCellEffect {
            cell: cell.to_owned(),
            portfolio_weight: x_p,
            benchmark_weight: x_b,
            benchmark_cell_return: r_t_b,
            curve_effect,
        });

        for (sector, (sp, sb)) in sector_map {
            let z_p = if x_p != 0.0 { sp.weight / x_p } else { 0.0 };
            let r_st_p = sp.rate();

            let (z_b, r_st_b) = if cell_absent_from_benchmark {
                (z_p, r_st_p)
            } else if sb.weight == 0.0 {
                // (cell, sector) absent from the benchmark, but the cell is
                // present: z_st^B = 0 is already correct (no fallback
                // needed there); only the return needs a fallback.
                (0.0, r_st_p)
            } else {
                (sb.weight / x_b, sb.rate())
            };

            let allocation_effect = x_p * (z_p - z_b) * (r_st_b - r_t_b);
            let selection_effect = sp.weight * (r_st_p - r_st_b);

            total_sector.add(allocation_effect)?;
            total_selection.add(selection_effect)?;

            sector_effects.push(GridSectorEffect {
                cell: cell.to_owned(),
                sector: sector.to_owned(),
                allocation_effect,
                selection_effect,
            });
        }
    }

    Ok(GridAttributionResult {
        portfolio_return,
        benchmark_return,
        active_return,
        curve_effects,
        sector_effects,
        total_curve: total_curve.get_total()?,
        total_sector: total_sector.get_total()?,
        total_selection: total_selection.get_total()?,
    })
}

/// Multi-period Carino-linked hierarchical grid attribution.
///
/// Links only the three top-level effects (`total_curve`, `total_sector`,
/// `total_selection`) across periods, so their sum reconstructs the
/// geometrically compounded active return exactly. This is a deliberate
/// scope decision: per-cell / per-(cell, sector) multi-period linking is
/// deferred. Because the Carino scale `k_t / K` (see `carino_coefficient`)
/// is a single per-period scalar multiplier, extending this to link
/// `curve_effects` and `sector_effects` element-wise —
/// the way [`crate::fi_attribution::campisi_carino_link`] links its five
/// per-sector effects — is a mechanical extension if ever needed: it would
/// only require validating consistent cell/sector ordering across periods,
/// mirroring [`crate::brinson::carino_link`].
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GridCarinoLinkedResult {
    /// Per-period single-period grid attribution results, in chronological
    /// order.
    pub periods: Vec<GridAttributionResult>,
    /// Geometrically compounded portfolio return, `∏_t (1 + r_p,t) − 1`.
    pub portfolio_return_compounded: f64,
    /// Geometrically compounded benchmark return, `∏_t (1 + r_b,t) − 1`.
    pub benchmark_return_compounded: f64,
    /// Sum of per-period Carino-scaled curve effects.
    ///
    /// `linked_curve + linked_sector + linked_selection` reconstructs
    /// `portfolio_return_compounded − benchmark_return_compounded` exactly.
    pub linked_curve: f64,
    /// Sum of per-period Carino-scaled sector allocation effects.
    pub linked_sector: f64,
    /// Sum of per-period Carino-scaled selection effects.
    pub linked_selection: f64,
}

/// Apply Carino (1999) smoothing to a sequence of per-period hierarchical
/// grid attribution results ([`grid_attribution()`]) so the three top-level
/// arithmetic effects reconstruct the *geometrically compounded* active
/// return exactly, mirroring [`crate::brinson::carino_link`] and
/// [`crate::fi_attribution::campisi_carino_link`].
///
/// Each period contributes its three top-level effects (`total_curve`,
/// `total_sector`, `total_selection`) scaled by `k_t / K`, where `k_t` is the
/// single-period Carino coefficient and `K` is the coefficient for the
/// compounded portfolio/benchmark returns over the whole horizon (see
/// `carino_coefficient`). Mixed period lengths are inherent: there is no
/// `period_years` input, so periods of any duration or position-count may be
/// linked together.
///
/// Carino, D. R. (1999). "Combining Attribution Effects Over Time." *Journal
/// of Performance Measurement*, Winter 1999/2000, 5-14.
///
///
/// # Arguments
///
/// * `periods` - Chronologically ordered single-period grid attribution
///   results.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if `periods` is empty; any consumed return
/// or top-level effect is non-finite; a declared `active_return` does not
/// agree with `portfolio_return - benchmark_return`; the three effect totals
/// do not reconcile to `active_return` within an overflow-safe, scale-aware
/// L1 tolerance; any return identity or reconciliation residual is
/// non-finite; or any per-period or compounded return is at or below −100 %
/// (the Carino formula's domain; see `carino_coefficient`).
///
/// # Examples
///
/// ```rust
/// use finstack_quant_portfolio::grid_attribution::{
///     grid_attribution, grid_carino_link, GridPosition,
/// };
///
/// let pos = |cell: &str, sector: &str, weight: f64, total_return: f64| GridPosition {
///     cell: cell.into(),
///     sector: sector.into(),
///     weight,
///     total_return,
/// };
/// let portfolio = vec![pos("0.0-3.0", "GOVT", 1.0, 0.012)];
/// let benchmark = vec![pos("0.0-3.0", "GOVT", 1.0, 0.010)];
/// let period = grid_attribution(&portfolio, &benchmark)?;
///
/// let linked = grid_carino_link(&[period.clone(), period])?;
/// assert!(linked.linked_curve.abs() < 1e-12);
/// assert!(linked.linked_sector.abs() < 1e-12);
/// assert!((linked.linked_selection - 0.004044).abs() < 1e-12);
/// assert!((linked.portfolio_return_compounded - 0.024144).abs() < 1e-12);
/// assert!((linked.benchmark_return_compounded - 0.0201).abs() < 1e-12);
/// # Ok::<(), finstack_quant_portfolio::Error>(())
/// ```
pub fn grid_carino_link(periods: &[GridAttributionResult]) -> Result<GridCarinoLinkedResult> {
    if periods.is_empty() {
        return Err(Error::invalid_input(
            "Grid Carino linking requires at least one period",
        ));
    }

    for (index, p) in periods.iter().enumerate() {
        // Per-cell curve rows and per-(cell, sector) allocation/selection rows
        // must sum to the declared totals: an inbound period whose rows drift
        // from its totals is rejected, as Brinson links are.
        let sector_labels: Vec<String> = p
            .sector_effects
            .iter()
            .map(|row| format!("{}/{}", row.cell, row.sector))
            .collect();
        let rows = p
            .curve_effects
            .iter()
            .map(|row| {
                (
                    row.cell.as_str(),
                    [row.curve_effect, 0.0, 0.0],
                    row.curve_effect,
                )
            })
            .chain(
                p.sector_effects
                    .iter()
                    .zip(&sector_labels)
                    .map(|(row, label)| {
                        (
                            label.as_str(),
                            [0.0, row.allocation_effect, row.selection_effect],
                            row.allocation_effect + row.selection_effect,
                        )
                    }),
            )
            .collect();
        validate_link_period(&LinkPeriod {
            method: "Grid",
            index,
            portfolio_return: p.portfolio_return,
            benchmark_return: p.benchmark_return,
            active_return: p.active_return,
            totals: [
                ("total_curve", p.total_curve),
                ("total_sector", p.total_sector),
                ("total_selection", p.total_selection),
            ],
            rows,
            effect_names: ["curve", "sector", "selection"],
            row_total_name: "total",
        })?;
    }

    let effect_periods: Vec<CarinoPeriod<3>> = periods
        .iter()
        .map(|p| CarinoPeriod {
            portfolio_return: p.portfolio_return,
            benchmark_return: p.benchmark_return,
            rows: vec![[p.total_curve, p.total_sector, p.total_selection]],
        })
        .collect();
    let linked = carino_link_effects(&effect_periods)?;
    let [linked_curve, linked_sector, linked_selection] = linked.rows[0];

    Ok(GridCarinoLinkedResult {
        periods: periods.to_vec(),
        portfolio_return_compounded: linked.portfolio_return_compounded,
        benchmark_return_compounded: linked.benchmark_return_compounded,
        linked_curve,
        linked_sector,
        linked_selection,
    })
}
