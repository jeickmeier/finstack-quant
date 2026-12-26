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
//! Bucket aggregation, cell/sector rates, within-cell shares, and all
//! attribution effects are evaluated in exact `BigRational` arithmetic with
//! verified exact rational closure (`total_curve + total_sector +
//! total_selection == active_return`) before each published output is
//! projected once to finite `f64`. Any discrepancy between summed projected
//! `f64` components and projected totals is solely binary64 projection
//! rounding. `crate::carino::check_net_weight` still rejects any present
//! bucket whose net weight satisfies `|net weight| <= 1e-6 * gross weight`,
//! because a near-zero net weight makes the per-unit bucket rate economically
//! meaningless or explosive.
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
//! - Each side's exact decimal weights must sum to `1`.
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

use crate::carino::{
    CarinoExactPeriod, carino_link_totals_exact, check_net_weight, checked_size,
    decimal_to_rational, exact_f64, project_f64, validate_contiguous_periods,
    validate_period_config,
};
use crate::error::{Error, Result};
use crate::fi_attribution::FiReportingBasis;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::wire::{DateWire, DecimalWire};
use indexmap::IndexMap;
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Opening valuation dates, reporting currency, and basis for one grid period.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridAttributionConfig {
    /// Opening valuation date of the period.
    #[schemars(with = "DateWire")]
    pub start: Date,
    /// Closing valuation date strictly after [`start`](Self::start).
    #[schemars(with = "DateWire")]
    pub end: Date,
    /// Reporting currency for returns and weights.
    pub currency: Currency,
    /// Declared common observation, valuation, FX, and fee basis.
    pub basis: FiReportingBasis,
}

/// One position (or pre-aggregated bucket) in a duration-cell x sector grid,
/// for one period and one side (portfolio or benchmark).
///
/// Exact opening decimal weights must sum to `1` across all positions on each
/// side. Returns are decimals (`0.02` = 2%).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridPosition {
    /// Duration-cell label, such as `"5.0-5.5"` for a duration bucket.
    /// Any string key is accepted independently of how cells were built.
    pub cell: String,
    /// Sector bucket label within the cell.
    pub sector: String,
    /// Exact opening weight as a fraction of the whole side at period start.
    pub weight: DecimalWire,
    /// Realized total return for the period (decimal).
    pub total_return: f64,
}

/// Source inputs retained alongside a checked [`GridAttributionResult`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridAttributionSource {
    /// Reporting window, currency, and methodology basis.
    pub config: GridAttributionConfig,
    /// Portfolio positions/buckets.
    pub portfolio: Vec<GridPosition>,
    /// Benchmark positions/buckets.
    pub benchmark: Vec<GridPosition>,
}

/// Per-cell curve (duration-cell positioning) effect.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
/// Replays [`source`](Self::source) during deserialization and rejects tampered
/// or inconsistent results.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct GridAttributionResult {
    /// Validated configuration and raw side positions for replay checks.
    pub source: GridAttributionSource,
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

impl Serialize for GridAttributionResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for GridAttributionResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let stored = Self::deserialize(deserializer)?;
        let (replayed, _) = calculate_grid(
            &stored.source.portfolio,
            &stored.source.benchmark,
            &stored.source.config,
        )
        .map_err(serde::de::Error::custom)?;
        if replayed != stored {
            return Err(serde::de::Error::custom(
                "Grid attribution result disagrees with its source observations",
            ));
        }
        Ok(replayed)
    }
}

#[derive(Clone, Default)]
struct BucketAgg {
    weight: BigRational,
    abs_weight: BigRational,
    weighted_return: BigRational,
}

impl BucketAgg {
    fn add(&mut self, weight: &BigRational, total_return: &BigRational) -> Result<()> {
        self.weight += weight;
        self.abs_weight += weight.abs();
        self.weighted_return += weight * total_return;
        checked_size(&self.weight, "Grid")?;
        checked_size(&self.abs_weight, "Grid")?;
        checked_size(&self.weighted_return, "Grid")?;
        Ok(())
    }

    fn merge(&mut self, other: &Self) -> Result<()> {
        self.weight += &other.weight;
        self.abs_weight += &other.abs_weight;
        self.weighted_return += &other.weighted_return;
        checked_size(&self.weight, "Grid")?;
        checked_size(&self.abs_weight, "Grid")?;
        checked_size(&self.weighted_return, "Grid")?;
        Ok(())
    }

    fn check(&self, kind: &str, name: &str, side_name: &str) -> Result<()> {
        check_net_weight(
            kind,
            name,
            self.weight.to_f64().unwrap_or(0.0),
            self.abs_weight.to_f64().unwrap_or(f64::INFINITY),
            side_name,
        )
    }

    fn rate(&self) -> BigRational {
        if self.weight.is_zero() {
            BigRational::zero()
        } else {
            &self.weighted_return / &self.weight
        }
    }
}

type SectorMap<'a> = IndexMap<&'a str, (BucketAgg, BucketAgg)>;

fn aggregate_side<'a>(
    positions: &'a [GridPosition],
    cells: &mut IndexMap<&'a str, SectorMap<'a>>,
    is_portfolio: bool,
) -> Result<BigRational> {
    let (side, side_name) = if is_portfolio {
        ("portfolio", "Portfolio")
    } else {
        ("benchmark", "Benchmark")
    };
    let mut sum_w = Decimal::ZERO;
    let mut sum_r = BigRational::zero();

    for p in positions {
        if !p.total_return.is_finite() {
            return Err(Error::invalid_input(format!(
                "Grid attribution {side} input 'total_return' for cell '{}' sector '{}' must be finite (got {})",
                p.cell, p.sector, p.total_return
            )));
        }
        sum_w = sum_w
            .checked_add(p.weight.0)
            .ok_or_else(|| Error::invalid_input(format!("{side_name} weights overflow Decimal")))?;
        let w = decimal_to_rational(p.weight.0);
        let r = exact_f64(p.total_return, "Grid", "total_return")?;
        sum_r += &w * &r;
        checked_size(&sum_r, "Grid")?;

        let sector_map = cells.entry(&p.cell).or_default();
        let entry = sector_map.entry(&p.sector).or_default();
        let agg = if is_portfolio {
            &mut entry.0
        } else {
            &mut entry.1
        };
        agg.add(&w, &r)?;
    }

    if sum_w != Decimal::ONE {
        return Err(Error::invalid_input(format!(
            "{side_name} weights must sum exactly to 1 (got {sum_w})"
        )));
    }
    Ok(sum_r)
}

struct ExactGridResult {
    portfolio_return: BigRational,
    benchmark_return: BigRational,
    totals: [BigRational; 3],
}

fn calculate_grid(
    portfolio: &[GridPosition],
    benchmark: &[GridPosition],
    config: &GridAttributionConfig,
) -> Result<(GridAttributionResult, ExactGridResult)> {
    validate_period_config("Grid", config.start, config.end, &config.basis)?;

    let mut cells = IndexMap::new();
    let portfolio_return = aggregate_side(portfolio, &mut cells, true)?;
    let benchmark_return = aggregate_side(benchmark, &mut cells, false)?;
    let active_return = &portfolio_return - &benchmark_return;

    let mut cell_totals = Vec::with_capacity(cells.len());
    for (&cell, sector_map) in &cells {
        let mut p = BucketAgg::default();
        let mut b = BucketAgg::default();
        for (sp, sb) in sector_map.values() {
            p.merge(sp)?;
            b.merge(sb)?;
        }
        p.check("bucket", cell, "Portfolio")?;
        b.check("bucket", cell, "Benchmark")?;
        cell_totals.push((p, b));
    }
    for (cell, sector_map) in &cells {
        for (sector, (sp, sb)) in sector_map {
            let bucket = format!("{cell}/{sector}");
            sp.check("bucket", &bucket, "Portfolio")?;
            sb.check("bucket", &bucket, "Benchmark")?;
        }
    }

    let mut total_curve = BigRational::zero();
    let mut total_sector = BigRational::zero();
    let mut total_selection = BigRational::zero();
    let mut curve_effects = Vec::with_capacity(cell_totals.len());
    let mut sector_effects = Vec::with_capacity(cells.values().map(IndexMap::len).sum());

    for ((cell, sector_map), (p, b)) in cells.into_iter().zip(cell_totals) {
        let x_p = &p.weight;
        let x_b = &b.weight;
        let cell_absent_from_benchmark = x_b.is_zero();

        let r_t_p = p.rate();
        let r_t_b = if cell_absent_from_benchmark {
            r_t_p
        } else {
            b.rate()
        };

        let curve_effect = (x_p - x_b) * (&r_t_b - &benchmark_return);
        checked_size(&curve_effect, "Grid")?;
        total_curve += &curve_effect;
        checked_size(&total_curve, "Grid")?;

        curve_effects.push(GridCellEffect {
            cell: cell.to_owned(),
            portfolio_weight: project_f64(x_p, "Grid")?,
            benchmark_weight: project_f64(x_b, "Grid")?,
            benchmark_cell_return: project_f64(&r_t_b, "Grid")?,
            curve_effect: project_f64(&curve_effect, "Grid")?,
        });

        for (sector, (sp, sb)) in sector_map {
            let z_p = if !x_p.is_zero() {
                &sp.weight / x_p
            } else {
                BigRational::zero()
            };
            let r_st_p = sp.rate();

            let (z_b, r_st_b) = if cell_absent_from_benchmark {
                (z_p.clone(), r_st_p.clone())
            } else if sb.weight.is_zero() {
                (BigRational::zero(), r_st_p.clone())
            } else {
                (&sb.weight / x_b, sb.rate())
            };

            let allocation_effect = x_p * (&z_p - &z_b) * (&r_st_b - &r_t_b);
            let selection_effect = &sp.weight * (&r_st_p - &r_st_b);
            checked_size(&allocation_effect, "Grid")?;
            checked_size(&selection_effect, "Grid")?;

            total_sector += &allocation_effect;
            total_selection += &selection_effect;
            checked_size(&total_sector, "Grid")?;
            checked_size(&total_selection, "Grid")?;

            sector_effects.push(GridSectorEffect {
                cell: cell.to_owned(),
                sector: sector.to_owned(),
                allocation_effect: project_f64(&allocation_effect, "Grid")?,
                selection_effect: project_f64(&selection_effect, "Grid")?,
            });
        }
    }

    if &total_curve + &total_sector + &total_selection != active_return {
        return Err(Error::invalid_input(
            "Grid attribution exact effects failed closure against active return",
        ));
    }

    let projected = GridAttributionResult {
        source: GridAttributionSource {
            config: config.clone(),
            portfolio: portfolio.to_vec(),
            benchmark: benchmark.to_vec(),
        },
        portfolio_return: project_f64(&portfolio_return, "Grid")?,
        benchmark_return: project_f64(&benchmark_return, "Grid")?,
        active_return: project_f64(&active_return, "Grid")?,
        curve_effects,
        sector_effects,
        total_curve: project_f64(&total_curve, "Grid")?,
        total_sector: project_f64(&total_sector, "Grid")?,
        total_selection: project_f64(&total_selection, "Grid")?,
    };
    Ok((
        projected,
        ExactGridResult {
            portfolio_return,
            benchmark_return,
            totals: [total_curve, total_sector, total_selection],
        },
    ))
}

/// Compute a single-period hierarchical duration-cell x sector grid
/// attribution (Dynkin, Hyman & Vankudre 1998, Appendix A).
///
/// Validates the reporting window and basis, enforces exact decimal weight
/// sums equal to `1` on each side, and computes curve, sector-allocation, and
/// security-selection effects in widened rational arithmetic before projecting
/// once to finite binary64.
///
/// # Arguments
///
/// * `portfolio` - Portfolio positions/buckets with exact decimal weights summing to `1`.
/// * `benchmark` - Benchmark positions/buckets with exact decimal weights summing to `1`.
/// * `config` - Period dates (`start < end`), reporting currency, and nonblank basis.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if `config` has invalid dates or blank
/// basis fields, any return is non-finite, weights do not sum to exact `1`, any
/// bucket nets to zero or near-zero relative to its gross weight, or outputs
/// exceed rational/binary64 bounds.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::wire::DecimalWire;
/// use finstack_quant_portfolio::fi_attribution::FiReportingBasis;
/// use finstack_quant_portfolio::grid_attribution::{
///     GridAttributionConfig, GridPosition, grid_attribution,
/// };
/// use rust_decimal::Decimal;
/// use time::macros::date;
///
/// let pos = |cell: &str, sector: &str, w: i64, total_return: f64| GridPosition {
///     cell: cell.into(),
///     sector: sector.into(),
///     weight: DecimalWire(Decimal::new(w, 1)),
///     total_return,
/// };
/// let config = GridAttributionConfig {
///     start: date!(2025 - 01 - 01),
///     end: date!(2025 - 04 - 01),
///     currency: Currency::USD,
///     basis: FiReportingBasis {
///         portfolio_series_id: "P".into(),
///         benchmark_series_id: "B".into(),
///         return_policy: "total_return".into(),
///         valuation: "eod".into(),
///         fx: "USD".into(),
///         fees: "gross".into(),
///     },
/// };
/// let result = grid_attribution(
///     &[pos("0.0-3.0", "GOVT", 5, 0.012), pos("0.0-3.0", "CORP", 5, 0.020)],
///     &[pos("0.0-3.0", "GOVT", 6, 0.010), pos("0.0-3.0", "CORP", 4, 0.018)],
///     &config,
/// )?;
/// let reconstructed = result.total_curve + result.total_sector + result.total_selection;
/// assert!((reconstructed - result.active_return).abs() < 1e-12);
/// # Ok::<(), finstack_quant_portfolio::Error>(())
/// ```
pub fn grid_attribution(
    portfolio: &[GridPosition],
    benchmark: &[GridPosition],
    config: &GridAttributionConfig,
) -> Result<GridAttributionResult> {
    calculate_grid(portfolio, benchmark, config).map(|(result, _)| result)
}

/// Multi-period Carino-linked hierarchical grid attribution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct GridCarinoLinkedResult {
    /// Per-period single-period grid attribution results, in chronological order.
    pub periods: Vec<GridAttributionResult>,
    /// Geometrically compounded portfolio return, `∏_t (1 + r_p,t) − 1`.
    pub portfolio_return_compounded: f64,
    /// Geometrically compounded benchmark return, `∏_t (1 + r_b,t) − 1`.
    pub benchmark_return_compounded: f64,
    /// Independently compounded active return `G_p − G_b`.
    pub active_return_compounded: f64,
    /// Sum of per-period Carino-scaled curve effects.
    pub linked_curve: f64,
    /// Sum of per-period Carino-scaled sector allocation effects.
    pub linked_sector: f64,
    /// Sum of per-period Carino-scaled selection effects.
    pub linked_selection: f64,
}

impl Serialize for GridCarinoLinkedResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for GridCarinoLinkedResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let stored = Self::deserialize(deserializer)?;
        let replayed = grid_carino_link(&stored.periods).map_err(serde::de::Error::custom)?;
        if replayed != stored {
            return Err(serde::de::Error::custom(
                "Grid Carino linked result disagrees with its source periods",
            ));
        }
        Ok(replayed)
    }
}

/// Apply exact Carino (1999) smoothing to a chronological, contiguous sequence
/// of single-period hierarchical grid attribution results.
///
/// Replays every period's retained source observations into exact rational
/// arithmetic before linking, allowing cell/sector taxonomies to vary across
/// periods while enforcing contiguous windows, matching currency/basis, and
/// positive interval growth on both sides.
///
/// # Arguments
///
/// * `periods` - Chronologically ordered contiguous [`GridAttributionResult`] sequence.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] if `periods` is empty, dates have gaps or
/// overlaps, currency or basis differs across periods, any stored period
/// disagrees with its source replay, any interval has nonpositive growth, or
/// linked effects fail precision/reconciliation bounds.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::wire::DecimalWire;
/// use finstack_quant_portfolio::fi_attribution::FiReportingBasis;
/// use finstack_quant_portfolio::grid_attribution::{
///     GridAttributionConfig, GridPosition, grid_attribution, grid_carino_link,
/// };
/// use rust_decimal::Decimal;
/// use time::macros::date;
///
/// let pos = |cell: &str, sector: &str, total_return: f64| GridPosition {
///     cell: cell.into(),
///     sector: sector.into(),
///     weight: DecimalWire(Decimal::ONE),
///     total_return,
/// };
/// let basis = FiReportingBasis {
///     portfolio_series_id: "P".into(),
///     benchmark_series_id: "B".into(),
///     return_policy: "total_return".into(),
///     valuation: "eod".into(),
///     fx: "USD".into(),
///     fees: "gross".into(),
/// };
/// let p1 = grid_attribution(
///     &[pos("0.0-3.0", "GOVT", 0.012)],
///     &[pos("0.0-3.0", "GOVT", 0.010)],
///     &GridAttributionConfig { start: date!(2025-01-01), end: date!(2025-02-01), currency: Currency::USD, basis: basis.clone() },
/// )?;
/// let p2 = grid_attribution(
///     &[pos("0.0-3.0", "GOVT", 0.012)],
///     &[pos("0.0-3.0", "GOVT", 0.010)],
///     &GridAttributionConfig { start: date!(2025-02-01), end: date!(2025-03-01), currency: Currency::USD, basis },
/// )?;
/// let linked = grid_carino_link(&[p1, p2])?;
/// let sum = linked.linked_curve + linked.linked_sector + linked.linked_selection;
/// assert!((sum - linked.active_return_compounded).abs() < 1e-12);
/// # Ok::<(), finstack_quant_portfolio::Error>(())
/// ```
pub fn grid_carino_link(periods: &[GridAttributionResult]) -> Result<GridCarinoLinkedResult> {
    validate_contiguous_periods(
        "Grid",
        periods
            .iter()
            .map(|p| &p.source.config)
            .map(|c| (c.start, c.end, c.currency, &c.basis)),
    )?;

    let mut exact_periods = Vec::with_capacity(periods.len());
    for (index, period) in periods.iter().enumerate() {
        let (replayed, exact) = calculate_grid(
            &period.source.portfolio,
            &period.source.benchmark,
            &period.source.config,
        )?;
        if &replayed != period {
            return Err(Error::invalid_input(format!(
                "Grid period {index} result disagrees with its source observations"
            )));
        }
        exact_periods.push(CarinoExactPeriod {
            portfolio_return: exact.portfolio_return,
            benchmark_return: exact.benchmark_return,
            rows: vec![exact.totals],
        });
    }

    let linked = carino_link_totals_exact("Grid", &exact_periods)?;
    let [linked_curve, linked_sector, linked_selection] = linked.totals;

    Ok(GridCarinoLinkedResult {
        periods: periods.to_vec(),
        portfolio_return_compounded: linked.portfolio_return_compounded,
        benchmark_return_compounded: linked.benchmark_return_compounded,
        active_return_compounded: linked.active_return_compounded,
        linked_curve,
        linked_sector,
        linked_selection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn grid_carino_link_succeeds_on_subnormal_equal_growth_when_published_totals_are_representable()
    {
        // 23 contiguous daily periods with exact equal horizon growth:
        //   P0: curve = +0.5 (G_p = 3/2, G_b = 1)
        //   P1: sector = +0.25 (G_p = 5/4, G_b = 1)
        //   P2: selection = -0.875 (G_p = 1, G_b = 15/8)
        //   P3..P22 (20 periods): r_p = r_b = -1 + 2^-53 (growth = 2^-53 each)
        // Exact horizon growth: G_p = G_b = (15/8) * 2^-1060, so active == 0 exactly
        // and each published linked effect is a valid finite binary64 subnormal:
        //   linked_curve     = ln(3/2)  * G -> 12456 * 2^-1074 =  6.154081684598567e-320
        //   linked_sector    = ln(5/4)  * G ->  6855 * 2^-1074 =  3.386820002241745e-320
        //   linked_selection = -ln(15/8)* G -> -19311 * 2^-1074 = -9.540901686840312e-320
        // The 53-bit log1p rounding residue across the three effects sums to 3 * 2^-1115
        // (well inside the reconciliation envelope), which is never published by
        // GridCarinoLinkedResult and must not fail projection.
        let basis = FiReportingBasis {
            portfolio_series_id: "PORT".into(),
            benchmark_series_id: "BENCH".into(),
            return_policy: "total_return".into(),
            valuation: "eod".into(),
            fx: "USD".into(),
            fees: "gross".into(),
        };
        let pos = |cell: &str, sector: &str, total_return: f64| GridPosition {
            cell: cell.into(),
            sector: sector.into(),
            weight: DecimalWire(Decimal::ONE),
            total_return,
        };

        let mut start = date!(2025 - 01 - 01);
        let mut make_cfg = || {
            let end = start.next_day().expect("next day");
            let config = GridAttributionConfig {
                start,
                end,
                currency: Currency::USD,
                basis: basis.clone(),
            };
            start = end;
            config
        };

        let mut periods = Vec::with_capacity(23);
        periods.push(
            grid_attribution(
                &[pos("C1", "S1", 0.5)],
                &[pos("C2", "S1", 0.0)],
                &make_cfg(),
            )
            .expect("period 0"),
        );
        periods.push(
            grid_attribution(
                &[pos("C1", "S2", 0.25)],
                &[pos("C1", "S1", 0.0)],
                &make_cfg(),
            )
            .expect("period 1"),
        );
        periods.push(
            grid_attribution(
                &[pos("C1", "S1", 0.0)],
                &[pos("C1", "S1", 0.875)],
                &make_cfg(),
            )
            .expect("period 2"),
        );
        let tiny_growth_return = -1.0 + 2.0_f64.powi(-53);
        for _ in 0..20 {
            periods.push(
                grid_attribution(
                    &[pos("C1", "S1", tiny_growth_return)],
                    &[pos("C1", "S1", tiny_growth_return)],
                    &make_cfg(),
                )
                .expect("equal-growth scaling period"),
            );
        }

        let linked = grid_carino_link(&periods)
            .expect("grid_carino_link must succeed when all published fields are representable");
        assert_eq!(linked.portfolio_return_compounded, -1.0);
        assert_eq!(linked.benchmark_return_compounded, -1.0);
        assert_eq!(linked.active_return_compounded, 0.0);
        assert_eq!(linked.linked_curve, 6.154e-320_f64);
        assert_eq!(linked.linked_sector, 3.387e-320_f64);
        assert_eq!(linked.linked_selection, -9.541e-320_f64);

        let wire = serde_json::to_string(&linked).expect("serialize linked grid result");
        let restored: GridCarinoLinkedResult =
            serde_json::from_str(&wire).expect("deserialize linked grid result");
        assert_eq!(restored, linked);
    }
}
