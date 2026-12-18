//! Brinson-Fachler three-way performance attribution with Carino linking.
//!
//! # Single-period decomposition
//!
//! Given per-sector portfolio and benchmark weights and returns, the
//! classical Brinson-Fachler (Brinson & Fachler 1985) decomposition splits
//! the portfolio's active return into three components per sector `i`.
//! (Brinson, Hood & Beebower 1986 is the *contrasting* form: its allocation
//! term `(w_p,i − w_b,i) · r_b,i` omits the `− r_b` centring used here, so a
//! BHB overweight in any positive-return sector scores positive allocation
//! even when that sector underperformed the benchmark overall. This module
//! implements the Brinson-Fachler centred form throughout.)
//!
//! ```text
//! Allocation_i  = (w_p,i − w_b,i) · (r_b,i − r_b)      // sector weighting bet
//! Selection_i   = w_b,i · (r_p,i − r_b,i)              // within-sector picks
//! Interaction_i = (w_p,i − w_b,i) · (r_p,i − r_b,i)    // joint effect
//! ```
//!
//! where:
//!
//! * `w_p,i`, `w_b,i` — portfolio / benchmark weight in sector `i`
//! * `r_p,i`, `r_b,i` — portfolio / benchmark return in sector `i`
//! * `r_b = Σ_i w_b,i · r_b,i` — benchmark total return
//!
//! Summed across sectors, the three effects reconstruct the active return
//! `r_p − r_b` exactly: `Σ_i (Allocation_i + Selection_i + Interaction_i)
//! = r_p − r_b`.
//!
//! # Multi-period Carino linking
//!
//! Arithmetic effects do *not* compound — a +1 % allocation effect in
//! period `t₁` and a +1 % allocation effect in period `t₂` do not
//! produce exactly a +2.01 % linked effect because portfolio and
//! benchmark compound at different rates. Carino (1999) gives a
//! smoothing coefficient
//!
//! ```text
//! k_t = ln(1 + r_{p,t}) − ln(1 + r_{b,t})
//!       ─────────────────────────────────────   if r_{p,t} ≠ r_{b,t}
//!              r_{p,t} − r_{b,t}
//!
//! k_t = 1 / (1 + r_{p,t})                        if r_{p,t} = r_{b,t}
//!
//! K   = (ln(1 + R_p) − ln(1 + R_b)) / (R_p − R_b)  if R_p ≠ R_b
//!       else 1 / (1 + R_p)
//! ```
//!
//! where `R_p = ∏_t (1 + r_{p,t}) − 1` is the geometrically compounded
//! portfolio return. The Carino-linked effect per sector is
//!
//! ```text
//! linked_effect_i = Σ_t (k_t / K) · period_effect_{t,i}
//! ```
//!
//! After summing sectors, `linked_allocation + linked_selection +
//! linked_interaction = R_p − R_b` exactly — the arithmetic effects are
//! rescaled so they reconstruct the *geometric* active return.
//!
//! # References
//!
//! * Brinson, G. P., & Fachler, N. (1985). "Measuring Non-US Equity
//!   Portfolio Performance." *Journal of Portfolio Management*, 11(3). `docs/REFERENCES.md#brinson-fachler-1985`
//!
//! * Brinson, G. P., Hood, L. R., & Beebower, G. L. (1986). "Determinants
//!   of Portfolio Performance." *Financial Analysts Journal*, 42(4) — the
//!   contrasting non-centred allocation form, *not* implemented here.
//! * Carino, D. (1999). "Combining Attribution Effects over Time."
//!   *Journal of Performance Measurement*, 3(4), 5–14. `docs/REFERENCES.md#carino-1999`
//!
//! * Grinold, R. C., & Kahn, R. N. (2000). *Active Portfolio Management*
//!   (2nd ed.), Chapter 17. `docs/REFERENCES.md#grinoldKahn1999ActivePortfolio`
//!
//! Factor-based attribution already exists in [`crate::attribution`];
//! this module adds the classical Brinson-Fachler decomposition that
//! benchmark-relative reporting requires.

use crate::error::{Error, Result};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use serde::{Deserialize, Serialize};

/// Per-sector portfolio and benchmark weights and returns for a single
/// attribution period.
///
/// Weights should be expressed as fractions summing to 1.0 within each
/// of portfolio and benchmark. Returns are the period arithmetic returns
/// for each sector (e.g. `0.015` = +1.5 %).
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SectorPeriod {
    /// Sector identifier (industry / country / any grouping).
    pub sector: String,
    /// Portfolio weight in the sector at period start.
    pub portfolio_weight: f64,
    /// Benchmark weight in the sector at period start.
    pub benchmark_weight: f64,
    /// Portfolio return for the sector over the period.
    ///
    /// Ignored when [`portfolio_weight`](Self::portfolio_weight) is zero:
    /// [`brinson_fachler`] substitutes the sector's benchmark return, so an
    /// unheld sector has no selection or interaction effect and any
    /// placeholder value is harmless.
    pub portfolio_return: f64,
    /// Benchmark return for the sector over the period.
    ///
    /// Ignored when [`benchmark_weight`](Self::benchmark_weight) is zero:
    /// [`brinson_fachler`] substitutes the benchmark total `r_b` (Campisi
    /// off-benchmark convention).
    pub benchmark_return: f64,
}

/// Per-sector attribution effects (Brinson-Fachler three-way split).
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SectorEffect {
    /// Sector identifier (mirrors [`SectorPeriod::sector`]).
    pub sector: String,
    /// Allocation effect `(w_p − w_b) · (r_b,i − r_b)`.
    pub allocation: f64,
    /// Selection effect `w_b · (r_p,i − r_b,i)`.
    pub selection: f64,
    /// Interaction effect `(w_p − w_b) · (r_p,i − r_b,i)`.
    pub interaction: f64,
    /// Sum of the three effects — equal to the sector's contribution to
    /// active return.
    pub total: f64,
}

/// Single-period Brinson-Fachler result.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrinsonPeriodResult {
    /// Per-sector effects, in the order supplied.
    pub sectors: Vec<SectorEffect>,
    /// Sum of allocation effects across sectors.
    pub total_allocation: f64,
    /// Sum of selection effects across sectors.
    pub total_selection: f64,
    /// Sum of interaction effects across sectors.
    pub total_interaction: f64,
    /// Portfolio total return for the period, `Σ_i w_p,i · r_p,i`.
    pub portfolio_return: f64,
    /// Benchmark total return for the period, `Σ_i w_b,i · r_b,i`.
    pub benchmark_return: f64,
    /// Active return, `portfolio_return − benchmark_return`.
    /// Equals `total_allocation + total_selection + total_interaction`.
    pub total_excess_return: f64,
}

/// Compute a single-period Brinson-Fachler attribution.
///
/// Portfolio and benchmark weights within each respective universe must
/// sum to 1.0 (within `1e-6` tolerance). A sector missing from either side
/// should still be supplied with a zero weight on that side so the
/// decomposition stays complete.
///
/// # Conventions
///
/// For a sector with **zero benchmark weight**, this function applies the
/// same off-benchmark convention as
/// [`crate::fi_attribution::campisi_attribution`]: `r_b,i` is replaced by
/// the benchmark total `r_b` before the three-way split. Allocation is then
/// identically zero (`(w_p,i − 0)(r_b − r_b)`) and the sector's active
/// contribution flows through the interaction term
/// `(w_p,i)(r_p,i − r_b)`. The supplied
/// [`SectorPeriod::benchmark_return`] for that sector is ignored — it never
/// entered `r_b` (its weight is zero there) and is no longer used to pick
/// an alternate split.
///
/// The telescoping identity is unchanged: every `r_b,i` term in the summed
/// effects carries coefficient `−w_b,i = 0` for these sectors.
///
/// For a sector with **zero portfolio weight**, `r_p,i` is replaced by the
/// sector's benchmark return (after the substitution above), so selection
/// and interaction are zero and the sector's whole effect is allocation
/// `−w_b,i(r_b,i − r_b)`. The supplied [`SectorPeriod::portfolio_return`] for
/// that sector is ignored; it never entered `r_p`.
///
/// # Errors
///
/// * `Error::InvalidInput` if weights don't sum to 1.0 or any return is
///   non-finite.
///
/// # Arguments
///
/// * `sectors` - Sector-level portfolio and benchmark weights and returns;
///   weights on each side must sum to one, including zero-weight sectors.
pub fn brinson_fachler(sectors: &[SectorPeriod]) -> Result<BrinsonPeriodResult> {
    if sectors.is_empty() {
        return Err(Error::invalid_input(
            "Brinson-Fachler attribution requires at least one sector",
        ));
    }

    let mut sum_wp = NeumaierAccumulator::new();
    let mut sum_wb = NeumaierAccumulator::new();
    let mut sum_rp = NeumaierAccumulator::new();
    let mut sum_rb = NeumaierAccumulator::new();
    for s in sectors {
        for (name, value) in [
            ("portfolio_weight", s.portfolio_weight),
            ("benchmark_weight", s.benchmark_weight),
            ("portfolio_return", s.portfolio_return),
            ("benchmark_return", s.benchmark_return),
        ] {
            if !value.is_finite() {
                return Err(Error::invalid_input(format!(
                    "Brinson input '{name}' for sector '{}' must be finite (got {value})",
                    s.sector
                )));
            }
        }
        sum_wp.add(s.portfolio_weight)?;
        sum_wb.add(s.benchmark_weight)?;
        sum_rp.add(s.portfolio_weight * s.portfolio_return)?;
        sum_rb.add(s.benchmark_weight * s.benchmark_return)?;
    }

    let total_wp = sum_wp.get_total()?;
    let total_wb = sum_wb.get_total()?;
    check_weights_sum("Portfolio", total_wp)?;
    check_weights_sum("Benchmark", total_wb)?;

    let portfolio_return = sum_rp.get_total()?;
    let benchmark_return = sum_rb.get_total()?;

    let mut allocation = NeumaierAccumulator::new();
    let mut selection = NeumaierAccumulator::new();
    let mut interaction = NeumaierAccumulator::new();
    let mut sector_effects: Vec<SectorEffect> = Vec::with_capacity(sectors.len());

    for s in sectors {
        // Campisi off-benchmark convention: a sector absent from the
        // benchmark inherits the benchmark total return so allocation is
        // zero and the active contribution sits in interaction.
        let sector_benchmark_return = if s.benchmark_weight == 0.0 {
            benchmark_return
        } else {
            s.benchmark_return
        };
        let alloc = (s.portfolio_weight - s.benchmark_weight)
            * (sector_benchmark_return - benchmark_return);
        // A sector the portfolio does not hold has no portfolio return:
        // r_p,i := r_b,i, so it carries no selection or interaction and the
        // caller's placeholder `portfolio_return` never enters an effect.
        let sector_portfolio_return = if s.portfolio_weight == 0.0 {
            sector_benchmark_return
        } else {
            s.portfolio_return
        };
        let sel = s.benchmark_weight * (sector_portfolio_return - sector_benchmark_return);
        let inter = (s.portfolio_weight - s.benchmark_weight)
            * (sector_portfolio_return - sector_benchmark_return);

        allocation.add(alloc)?;
        selection.add(sel)?;
        interaction.add(inter)?;

        sector_effects.push(SectorEffect {
            sector: s.sector.clone(),
            allocation: alloc,
            selection: sel,
            interaction: inter,
            total: alloc + sel + inter,
        });
    }

    let total_allocation = allocation.get_total()?;
    let total_selection = selection.get_total()?;
    let total_interaction = interaction.get_total()?;

    Ok(BrinsonPeriodResult {
        sectors: sector_effects,
        total_allocation,
        total_selection,
        total_interaction,
        portfolio_return,
        benchmark_return,
        total_excess_return: portfolio_return - benchmark_return,
    })
}

/// Compounded portfolio vs. benchmark return and Carino-linked effects
/// across multiple periods.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CarinoLinkedAttribution {
    /// Per-period decompositions in chronological order.
    pub periods: Vec<BrinsonPeriodResult>,
    /// Geometrically compounded portfolio return,
    /// `∏_t (1 + r_p,t) − 1`.
    pub portfolio_return_compounded: f64,
    /// Geometrically compounded benchmark return.
    pub benchmark_return_compounded: f64,
    /// Per-sector Carino-smoothed effects summed across periods.
    /// `sum(linked_allocation + linked_selection + linked_interaction)`
    /// reconstructs the active compounded return exactly.
    pub linked_sectors: Vec<SectorEffect>,
    /// Sum of per-sector linked allocation effects.
    pub linked_allocation: f64,
    /// Sum of per-sector linked selection effects.
    pub linked_selection: f64,
    /// Sum of per-sector linked interaction effects.
    pub linked_interaction: f64,
}

/// Apply Carino smoothing to a sequence of per-period Brinson-Fachler
/// decompositions so the arithmetic effects reconstruct the *geometrically
/// compounded* active return exactly.
///
/// # Errors
///
/// * `Error::InvalidInput` if `periods` is empty, has inconsistent sector
///   ordering across periods, or any per-period return is non-finite.
///
/// # Arguments
///
/// * `periods` - Chronologically ordered Brinson-Fachler period results with
///   identical sector ordering for every observation.
pub fn carino_link(periods: &[BrinsonPeriodResult]) -> Result<CarinoLinkedAttribution> {
    if periods.is_empty() {
        return Err(Error::invalid_input(
            "Carino linking requires at least one period",
        ));
    }

    check_identical_rows(
        "Brinson",
        periods
            .iter()
            .map(|p| p.sectors.iter().map(|e| e.sector.as_str())),
    )?;
    for (index, p) in periods.iter().enumerate() {
        validate_link_period(&LinkPeriod {
            method: "Brinson",
            index,
            portfolio_return: p.portfolio_return,
            benchmark_return: p.benchmark_return,
            active_return: p.total_excess_return,
            totals: [
                ("total_allocation", p.total_allocation),
                ("total_selection", p.total_selection),
                ("total_interaction", p.total_interaction),
            ],
            rows: p
                .sectors
                .iter()
                .map(|e| {
                    (
                        e.sector.as_str(),
                        [e.allocation, e.selection, e.interaction],
                        e.total,
                    )
                })
                .collect(),
            effect_names: ["allocation", "selection", "interaction"],
            row_total_name: "total",
        })?;
    }

    let effect_periods: Vec<CarinoPeriod<3>> = periods
        .iter()
        .map(|p| CarinoPeriod {
            portfolio_return: p.portfolio_return,
            benchmark_return: p.benchmark_return,
            rows: p
                .sectors
                .iter()
                .map(|e| [e.allocation, e.selection, e.interaction])
                .collect(),
        })
        .collect();
    let linked = carino_link_effects(&effect_periods)?;
    let sector_names: Vec<String> = periods[0]
        .sectors
        .iter()
        .map(|e| e.sector.clone())
        .collect();

    let mut linked_sectors = Vec::with_capacity(sector_names.len());
    let mut sum_alloc = NeumaierAccumulator::new();
    let mut sum_sel = NeumaierAccumulator::new();
    let mut sum_inter = NeumaierAccumulator::new();
    for (name, [alloc, sel, inter]) in sector_names.into_iter().zip(linked.rows) {
        sum_alloc.add(alloc)?;
        sum_sel.add(sel)?;
        sum_inter.add(inter)?;
        linked_sectors.push(SectorEffect {
            sector: name,
            allocation: alloc,
            selection: sel,
            interaction: inter,
            total: alloc + sel + inter,
        });
    }

    Ok(CarinoLinkedAttribution {
        periods: periods.to_vec(),
        portfolio_return_compounded: linked.portfolio_return_compounded,
        benchmark_return_compounded: linked.benchmark_return_compounded,
        linked_sectors,
        linked_allocation: sum_alloc.get_total()?,
        linked_selection: sum_sel.get_total()?,
        linked_interaction: sum_inter.get_total()?,
    })
}

/// Attribute each period with [`brinson_fachler`] and Carino-link the results.
///
/// This is the multi-period Brinson-Fachler report in one call: the returned
/// [`CarinoLinkedAttribution`] carries every period's sector allocation,
/// selection and interaction (`periods`), the linked effects by sector
/// (`linked_sectors`) and by effect (`linked_allocation`, `linked_selection`,
/// `linked_interaction`), and the geometrically compounded portfolio and
/// benchmark returns. The linked effects sum to the compounded active return
/// `R_p − R_b`. The result is identical to calling [`carino_link`] on the
/// [`brinson_fachler`] result of each period.
///
/// # Arguments
///
/// * `periods` - Chronologically ordered periods, each a list of
///   [`SectorPeriod`] rows: weights at period start as decimal fractions
///   summing to one on each side, and period arithmetic returns as decimals
///   (`0.015` = +1.5 %). Every period lists the same sectors in the same
///   order; a sector absent on one side keeps a zero weight. A zero benchmark
///   weight takes the off-benchmark convention of [`brinson_fachler`].
///
/// # Errors
///
/// * `Error::InvalidInput` if `periods` is empty; if a period fails
///   [`brinson_fachler`] (no sectors, a non-finite input, or weights not
///   summing to one), with the zero-based period index in the message; if the
///   sector ordering differs between periods; or if a period return is at or
///   below −100 %.
///
/// # Examples
///
/// ```
/// use finstack_quant_portfolio::brinson::{brinson_linked, SectorPeriod};
///
/// let row = |sector: &str, wp: f64, wb: f64, rp: f64, rb: f64| SectorPeriod {
///     sector: sector.into(),
///     portfolio_weight: wp,
///     benchmark_weight: wb,
///     portfolio_return: rp,
///     benchmark_return: rb,
/// };
/// let periods = vec![
///     vec![row("Tech", 0.7, 0.5, 0.10, 0.06), row("Energy", 0.3, 0.5, 0.04, 0.05)],
///     vec![row("Tech", 0.6, 0.5, 0.02, 0.03), row("Energy", 0.4, 0.5, -0.01, 0.00)],
/// ];
/// let report = brinson_linked(&periods)?;
/// assert!((report.portfolio_return_compounded - 0.090656).abs() < 1e-12);
/// assert!((report.benchmark_return_compounded - 0.070825).abs() < 1e-12);
/// assert!((report.linked_allocation - 0.00522824515863638).abs() < 1e-12);
/// assert!((report.linked_selection - 0.00448794261921051).abs() < 1e-12);
/// assert!((report.linked_interaction - 0.0101148122221531).abs() < 1e-12);
/// assert_eq!(report.periods.len(), 2);
/// # Ok::<(), finstack_quant_portfolio::Error>(())
/// ```
pub fn brinson_linked(periods: &[Vec<SectorPeriod>]) -> Result<CarinoLinkedAttribution> {
    let results = periods
        .iter()
        .enumerate()
        .map(|(index, sectors)| {
            brinson_fachler(sectors).map_err(|err| match err {
                Error::InvalidInput(msg) => Error::invalid_input(format!("period {index}: {msg}")),
                other => other,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    carino_link(&results)
}

/// Attribute and link sector rows carrying explicit period identifiers.
///
/// Groups periods in order of first appearance and retains the order of the
/// sector rows within each period.
///
/// # Arguments
///
/// * `rows` - Flat sector observations paired with their period identifier.
///   The same identifier groups observations from the same period.
///
/// # Errors
///
/// Returns the period, sector-order, and return validation errors from
/// [`brinson_linked`].
pub fn brinson_linked_from_rows(
    rows: Vec<(String, SectorPeriod)>,
) -> Result<CarinoLinkedAttribution> {
    let mut grouped = indexmap::IndexMap::<_, Vec<_>>::new();
    for (period, sector) in rows {
        grouped.entry(period).or_default().push(sector);
    }
    let periods: Vec<_> = grouped.into_values().collect();
    brinson_linked(&periods)
}

/// One period's returns and per-row effect vector for Carino linking.
///
/// `rows` is one `[f64; N]` effect vector per attribution row (sector, or a
/// single portfolio-level row); every period must carry the same row count.
pub(crate) struct CarinoPeriod<const N: usize> {
    /// Period portfolio return (decimal).
    pub(crate) portfolio_return: f64,
    /// Period benchmark return (decimal).
    pub(crate) benchmark_return: f64,
    /// Per-row effects in the same row order for every period.
    pub(crate) rows: Vec<[f64; N]>,
}

/// Carino-linked effects for one horizon.
pub(crate) struct CarinoLinkedEffects<const N: usize> {
    /// Geometrically compounded portfolio return.
    pub(crate) portfolio_return_compounded: f64,
    /// Geometrically compounded benchmark return.
    pub(crate) benchmark_return_compounded: f64,
    /// Linked effects per row, in the input row order.
    pub(crate) rows: Vec<[f64; N]>,
}

/// Carino-link per-period effect vectors across the horizon.
///
/// Compounds the period returns, computes the horizon coefficient `K` and each
/// period coefficient `k_t`, and accumulates `k_t / K * effect` into one
/// Neumaier accumulator per `(row, effect)` in period order. This is the single
/// implementation behind [`carino_link`],
/// [`crate::fi_attribution::campisi_carino_link`] and
/// [`crate::grid_attribution::grid_carino_link`].
///
/// # Arguments
///
/// * `periods` - Chronologically ordered periods; callers validate effect
///   finiteness and row ordering before linking.
///
/// # Errors
///
/// Returns `Error::InvalidInput` if `periods` is empty, a period return is
/// non-finite, row counts differ across periods, or a return is at or below
/// −100 % (see [`carino_coefficient`]).
pub(crate) fn carino_link_effects<const N: usize>(
    periods: &[CarinoPeriod<N>],
) -> Result<CarinoLinkedEffects<N>> {
    let Some(first) = periods.first() else {
        return Err(Error::invalid_input(
            "Carino linking requires at least one period",
        ));
    };
    let row_count = first.rows.len();

    let mut compounded_p = 1.0_f64;
    let mut compounded_b = 1.0_f64;
    for (index, p) in periods.iter().enumerate() {
        if !p.portfolio_return.is_finite() || !p.benchmark_return.is_finite() {
            return Err(Error::invalid_input(format!(
                "Carino linking requires finite period returns, got portfolio_return = {}, benchmark_return = {}",
                p.portfolio_return, p.benchmark_return
            )));
        }
        if p.rows.len() != row_count {
            return Err(Error::invalid_input(format!(
                "Carino linking requires the same row count in every period (period {index} has {} rows, period 0 has {row_count})",
                p.rows.len()
            )));
        }
        compounded_p *= 1.0 + p.portfolio_return;
        compounded_b *= 1.0 + p.benchmark_return;
    }
    let r_p_total = compounded_p - 1.0;
    let r_b_total = compounded_b - 1.0;
    let big_k = carino_coefficient(r_p_total, r_b_total)?;

    let mut acc: Vec<[NeumaierAccumulator; N]> = vec![[NeumaierAccumulator::new(); N]; row_count];
    for period in periods {
        let k_t = carino_coefficient(period.portfolio_return, period.benchmark_return)?;
        let scale = k_t / big_k;
        for (row_acc, row) in acc.iter_mut().zip(period.rows.iter()) {
            for (effect_acc, value) in row_acc.iter_mut().zip(row.iter()) {
                effect_acc.add(scale * value)?;
            }
        }
    }

    let mut rows = Vec::with_capacity(row_count);
    for row_acc in acc {
        let mut row = [0.0; N];
        for (dst, value) in row.iter_mut().zip(row_acc.iter()) {
            *dst = value.get_total()?;
        }
        rows.push(row);
    }

    Ok(CarinoLinkedEffects {
        portfolio_return_compounded: r_p_total,
        benchmark_return_compounded: r_b_total,
        rows,
    })
}

/// Carino smoothing coefficient for a single period or the horizon.
///
/// Formula:
///
/// ```text
/// k = (ln(1 + r_p) − ln(1 + r_b)) / (r_p − r_b)   if r_p ≠ r_b
/// k = 1 / (1 + r_p)                                if r_p = r_b
/// ```
///
/// This is the limit-preserving form from Carino (1999) §4, which keeps
/// the smoothing continuous as `r_p` and `r_b` converge.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] when either return is at or below
/// −100 % (`1 + r ≤ 0`). The Carino formula uses `ln(1 + r)`, which is
/// undefined in that regime, and silently substituting unity would mask a
/// genuine modeling error in the upstream period returns.
pub(crate) fn carino_coefficient(r_p: f64, r_b: f64) -> Result<f64> {
    if !r_p.is_finite() || !r_b.is_finite() {
        return Err(Error::invalid_input(format!(
            "Carino coefficient requires finite returns (got r_p = {r_p}, r_b = {r_b})"
        )));
    }
    let one_plus_rp = 1.0 + r_p;
    let one_plus_rb = 1.0 + r_b;
    if one_plus_rp <= 0.0 || one_plus_rb <= 0.0 {
        return Err(Error::invalid_input(format!(
            "Carino coefficient is undefined for returns ≤ -100% \
             (got r_p = {r_p}, r_b = {r_b}); upstream period returns \
             likely contain a modeling error"
        )));
    }
    let diff = r_p - r_b;
    if diff.abs() < 1e-12 {
        Ok(1.0 / one_plus_rp)
    } else {
        Ok((diff / one_plus_rb).ln_1p() / diff)
    }
}

/// Tolerance for the requirement that weights sum to 1.0 on each side.
pub(crate) const WEIGHT_TOLERANCE: f64 = 1e-6;

/// Require one side's weights to sum to 1.0 within [`WEIGHT_TOLERANCE`].
///
/// Shared by every attribution module in this crate so the fully-invested
/// requirement has one tolerance and one error message.
pub(crate) fn check_weights_sum(side_name: &str, total: f64) -> Result<()> {
    if (total - 1.0).abs() > WEIGHT_TOLERANCE {
        return Err(Error::invalid_input(format!(
            "{side_name} weights must sum to 1.0 (got {total})"
        )));
    }
    Ok(())
}

/// Relative tolerance on the ratio `|net weight| / gross weight` below which a
/// bucket's per-unit rate is treated as too poorly conditioned to attribute,
/// in [`check_net_weight`].
///
/// A bucket's rate is `weighted contribution / weight`. At exact cancellation
/// (`weight == 0.0` with `abs_weight > 0.0`) that rate is undefined;
/// arbitrarily close to exact cancellation it is *defined* but numerically
/// explosive — as `weight -> 0` for a roughly fixed contribution, the rate,
/// and every allocation/curve/sector/selection effect derived from it, grows
/// without bound. An exact-equality-only guard misses this: a benchmark bucket
/// of `+0.40 @ 3%` and `-(0.40 - 1e-8) @ 0.5%` nets to `1e-8`, not `0.0`, yet
/// produces an allocation on the order of `3e5` against an active return of
/// `-81 bp`.
///
/// # What this bound does, and does not, guarantee
///
/// It caps how *explosive* an accepted bucket's rate can become; it is not a
/// promise that the reconstructed effects reconcile to `active_return` within
/// any particular tolerance — see the "Telescoping identity" section of
/// [`crate::grid_attribution::grid_attribution`] for measured residuals as large as `~5.7e-8`
/// (on a ~1% return spread) for an accepted bucket sitting right at this
/// tolerance. Reaching a `1e-12`-tight reconciliation guarantee across
/// realistic return spreads would require a bound near `1e-3`, which would
/// reject a bucket netting to 0.1% of its own gross weight — a plausible
/// near-hedge in a long/short credit portfolio. `1e-6` is therefore a
/// deliberate trade-off that reuses [`WEIGHT_TOLERANCE`]'s precision floor: a
/// net weight smaller than a millionth of its own gross weight is treated as
/// indistinguishable from exact cancellation.
pub(crate) const NET_WEIGHT_RELATIVE_TOLERANCE: f64 = 1e-6;

/// Fail closed on a bucket that is present on a side but nets to zero, or to a
/// weight that is numerically near zero *relative to its own gross weight* (a
/// long/short pair, a CDS hedge against a cash bond in the same bucket, a
/// fully- or nearly-fully-hedged sector).
///
/// Such a bucket still contributes `Σ_j w_j r_j ≠ 0` to the side total. At
/// exact cancellation its per-unit rate is undefined (`0 / 0`); at
/// near-cancellation the rate is defined but grows without bound as the net
/// weight shrinks, so every effect built from it can blow up to a numerically
/// meaningless magnitude while `active_return` still ties out and no `NaN` or
/// infinity appears for a finiteness check to catch. The comparison is the
/// ratio `|weight| / abs_weight` against [`NET_WEIGHT_RELATIVE_TOLERANCE`] — a
/// relative bound, so rescaling all weights uniformly (percent vs. decimal)
/// does not change whether it fires.
///
/// # Arguments
///
/// * `kind` - Noun for the bucket in the error message (`"sector"`, `"bucket"`).
/// * `name` - Bucket label reported to the caller.
/// * `weight` - Net (signed) weight of the bucket on this side.
/// * `abs_weight` - Gross weight: the sum of absolute position weights.
/// * `side_name` - `"Portfolio"` or `"Benchmark"`.
pub(crate) fn check_net_weight(
    kind: &str,
    name: &str,
    weight: f64,
    abs_weight: f64,
    side_name: &str,
) -> Result<()> {
    if abs_weight > 0.0 && weight.abs() <= NET_WEIGHT_RELATIVE_TOLERANCE * abs_weight {
        return Err(Error::invalid_input(format!(
            "{side_name} {kind} '{name}' has offsetting positions netting to a weight \
             ({weight}) that is zero, or numerically near zero, relative to its gross weight \
             ({abs_weight}): a {kind} whose |net weight| does not exceed \
             {NET_WEIGHT_RELATIVE_TOLERANCE} times its gross weight cannot be attributed \
             because its per-unit rate (weighted contribution / weight) is undefined or \
             numerically explosive. Split the offsetting positions into distinct {kind}s, or \
             net them into a single position with a net weight well clear of that relative \
             bound."
        )));
    }
    Ok(())
}

/// Relative reconciliation tolerance for inbound linked-period effects.
///
/// The floor is `1e-10` in ordinary return space. For near-cancelling,
/// long/short-generated effects whose gross magnitude is much larger than
/// their net active return, [`ScaledL1Norm`] scales it with an overflow-safe
/// L1 effect norm so valid single-period outputs are not rejected solely
/// because cancellation amplified floating-point noise.
const LINK_RECONCILIATION_RELATIVE_TOLERANCE: f64 = 1e-10;
/// One single-period attribution result, viewed for Carino-link validation.
///
/// Brinson, Campisi and grid linking all check an inbound period the same
/// way before [`carino_link_effects`] scales it; only the effect names and
/// whether per-row effects are linked differ.
pub(crate) struct LinkPeriod<'a, const N: usize> {
    /// Method label used in error messages (`"Brinson"`, `"Campisi"`, `"Grid"`).
    pub(crate) method: &'a str,
    /// Zero-based period index in the linked sequence.
    pub(crate) index: usize,
    /// Period portfolio return (decimal).
    pub(crate) portfolio_return: f64,
    /// Period benchmark return (decimal).
    pub(crate) benchmark_return: f64,
    /// Declared active return; must equal `portfolio_return - benchmark_return`.
    pub(crate) active_return: f64,
    /// Declared top-level effect totals, named for error messages.
    pub(crate) totals: [(&'a str, f64); N],
    /// Per-row `(label, effects, declared row total)`; empty when only the
    /// top-level totals are linked.
    pub(crate) rows: Vec<(&'a str, [f64; N], f64)>,
    /// Per-row effect names, in the order of each row's effects array.
    pub(crate) effect_names: [&'a str; N],
    /// Field name of each row's declared total (`"total"`, `"total_active"`).
    pub(crate) row_total_name: &'a str,
}

/// Validate one inbound period before Carino linking.
///
/// Checks that every consumed value is finite, the declared active return
/// matches the return difference, each row's effects reconcile to its declared
/// total, per-effect row sums reconcile to the declared totals, and the totals
/// reconcile to the active return, all within the overflow-safe scale-aware
/// tolerance of [`ScaledL1Norm`].
///
/// # Errors
///
/// [`Error::InvalidInput`] naming the failing period, row and field.
pub(crate) fn validate_link_period<const N: usize>(period: &LinkPeriod<'_, N>) -> Result<()> {
    let LinkPeriod { method, index, .. } = *period;
    for (name, value) in [
        ("portfolio_return", period.portfolio_return),
        ("benchmark_return", period.benchmark_return),
        ("active_return", period.active_return),
    ] {
        if !value.is_finite() {
            return Err(Error::invalid_input(format!(
                "{method} Carino linking requires finite period returns: \
                 period[{index}].{name} must be finite (got {value})"
            )));
        }
    }
    for (name, value) in period.totals {
        if !value.is_finite() {
            return Err(Error::invalid_input(format!(
                "{method} Carino period[{index}].{name} must be finite (got {value})"
            )));
        }
    }
    check_active_return_identity(
        method,
        index,
        period.portfolio_return,
        period.benchmark_return,
        period.active_return,
    )?;

    let mut effect_l1 = ScaledL1Norm::default();
    let mut row_totals = [Some(NeumaierAccumulator::new()); N];
    for (row_index, (label, effects, declared_total)) in period.rows.iter().enumerate() {
        let total_name = period.row_total_name;
        if !declared_total.is_finite() {
            return Err(Error::invalid_input(format!(
                "{method} Carino period[{index}].rows[{row_index}] '{label}' field \
                 {total_name} must be finite (got {declared_total})"
            )));
        }
        let mut row_sum = NeumaierAccumulator::new();
        let mut row_l1 = ScaledL1Norm::default();
        for ((name, value), total) in period.effect_names.iter().zip(effects).zip(&mut row_totals) {
            if !value.is_finite() {
                return Err(Error::invalid_input(format!(
                    "{method} Carino period[{index}].rows[{row_index}] '{label}' field {name} \
                     must be finite (got {value})"
                )));
            }
            if let Some(acc) = total
                && acc.add(*value).is_err()
            {
                *total = None;
            }
            if row_sum.add(*value).is_err() {
                return Err(Error::invalid_input(format!(
                    "{method} Carino period[{index}].rows[{row_index}] '{label}' {total_name} \
                     reconciliation residual must be finite"
                )));
            }
            row_l1.add(*value);
            effect_l1.add(*value);
        }
        let Ok(actual) = row_sum.get_total() else {
            return Err(Error::invalid_input(format!(
                "{method} Carino period[{index}].rows[{row_index}] '{label}' {total_name} \
                 reconciliation residual must be finite"
            )));
        };
        let residual = actual - declared_total;
        let row_tolerance = row_l1.tolerance();
        if !residual.is_finite() {
            return Err(Error::invalid_input(format!(
                "{method} Carino period[{index}].rows[{row_index}] '{label}' {total_name} \
                 reconciliation residual must be finite"
            )));
        }
        if residual.abs() > row_tolerance {
            return Err(Error::invalid_input(format!(
                "{method} Carino period[{index}].rows[{row_index}] '{label}' {total_name} \
                 {declared_total} does not reconcile to its {N} effects sum {actual} within \
                 scale-aware tolerance {row_tolerance}"
            )));
        }
    }
    if period.rows.is_empty() {
        for (_, value) in period.totals {
            effect_l1.add(value);
        }
    }
    let tolerance = effect_l1.tolerance();

    let mut declared_sum = Some(NeumaierAccumulator::new());
    for (index_in_totals, (name, declared)) in period.totals.into_iter().enumerate() {
        if !period.rows.is_empty() {
            let Some(actual) = row_totals[index_in_totals].and_then(|acc| acc.get_total().ok())
            else {
                return Err(Error::invalid_input(format!(
                    "{method} Carino period[{index}] {name} reconciliation residual must be finite"
                )));
            };
            let residual = actual - declared;
            if !residual.is_finite() {
                return Err(Error::invalid_input(format!(
                    "{method} Carino period[{index}] {name} reconciliation residual must be finite"
                )));
            }
            if residual.abs() > tolerance {
                return Err(Error::invalid_input(format!(
                    "{method} Carino period[{index}] row effects sum to {actual} for {name}, \
                     which does not reconcile to the declared total {declared} within \
                     scale-aware tolerance {tolerance} (scaled L1 effect scale {}, normalized \
                     L1 sum {})",
                    effect_l1.scale, effect_l1.normalized_sum
                )));
            }
        }
        if let Some(acc) = &mut declared_sum
            && acc.add(declared).is_err()
        {
            declared_sum = None;
        }
    }

    let Some(effect_total) = declared_sum.and_then(|acc| acc.get_total().ok()) else {
        return Err(Error::invalid_input(format!(
            "{method} Carino period[{index}] effect reconciliation residual must be finite"
        )));
    };
    let residual = effect_total - period.active_return;
    if !residual.is_finite() {
        return Err(Error::invalid_input(format!(
            "{method} Carino period[{index}] effect reconciliation residual must be finite"
        )));
    }
    if residual.abs() > tolerance {
        return Err(Error::invalid_input(format!(
            "{method} Carino period[{index}] effect totals sum to {effect_total}, which does \
             not reconcile to active_return {} within scale-aware tolerance {tolerance} \
             (scaled L1 effect scale {}, normalized L1 sum {})",
            period.active_return, effect_l1.scale, effect_l1.normalized_sum
        )));
    }
    Ok(())
}

/// Require every period to carry the same row labels in the same order, so
/// summing per-row effects across periods is well-defined.
///
/// # Errors
///
/// [`Error::InvalidInput`] naming the first period whose labels differ from period 0.
pub(crate) fn check_identical_rows<'a, I, L>(method: &str, periods: I) -> Result<()>
where
    I: IntoIterator<Item = L>,
    L: IntoIterator<Item = &'a str>,
{
    let mut periods = periods.into_iter();
    let Some(first) = periods.next() else {
        return Ok(());
    };
    let first: Vec<&str> = first.into_iter().collect();
    for (offset, labels) in periods.enumerate() {
        if !labels.into_iter().eq(first.iter().copied()) {
            return Err(Error::invalid_input(format!(
                "{method} Carino linking requires identical sector ordering across all periods \
                 (period {} differs from period 0)",
                offset + 1
            )));
        }
    }
    Ok(())
}

/// Streaming L1 scale that avoids summing absolute values at their original
/// magnitude.
#[derive(Default)]
pub(crate) struct ScaledL1Norm {
    /// Largest absolute value seen so far.
    pub(crate) scale: f64,
    /// Sum of absolute values divided by `scale`.
    pub(crate) normalized_sum: f64,
}

impl ScaledL1Norm {
    /// Fold one effect value into the norm.
    pub(crate) fn add(&mut self, value: f64) {
        let magnitude = value.abs();
        if magnitude > self.scale {
            self.normalized_sum = if self.scale == 0.0 {
                1.0
            } else {
                self.normalized_sum * (self.scale / magnitude) + 1.0
            };
            self.scale = magnitude;
        } else if self.scale > 0.0 {
            self.normalized_sum += magnitude / self.scale;
        }
    }

    /// Reconciliation tolerance: the relative tolerance times the L1 norm,
    /// floored at the relative tolerance and saturating at `f64::MAX`.
    pub(crate) fn tolerance(&self) -> f64 {
        if self.scale == 0.0 {
            return LINK_RECONCILIATION_RELATIVE_TOLERANCE;
        }
        let scaled_relative = LINK_RECONCILIATION_RELATIVE_TOLERANCE * self.scale;
        if self.normalized_sum > f64::MAX / scaled_relative {
            f64::MAX
        } else {
            (scaled_relative * self.normalized_sum).max(LINK_RECONCILIATION_RELATIVE_TOLERANCE)
        }
    }
}

/// Require a period's declared `active_return` to equal
/// `portfolio_return - benchmark_return` within a `1e-12` return-scale
/// tolerance before it is Carino-linked.
///
/// # Arguments
///
/// * `label` - Attribution family named in the error (`"Campisi"`, `"Grid"`).
/// * `index` - Zero-based period index reported in the error.
/// * `portfolio_return` - Finite period portfolio return, decimal.
/// * `benchmark_return` - Finite period benchmark return, decimal.
/// * `active_return` - Declared active return to reconcile, decimal.
pub(crate) fn check_active_return_identity(
    label: &str,
    index: usize,
    portfolio_return: f64,
    benchmark_return: f64,
    active_return: f64,
) -> Result<()> {
    let expected_active = portfolio_return - benchmark_return;
    if !expected_active.is_finite() {
        return Err(Error::invalid_input(format!(
            "{label} Carino period[{index}] portfolio_return - benchmark_return must be finite"
        )));
    }
    let return_scale = portfolio_return
        .abs()
        .max(benchmark_return.abs())
        .max(active_return.abs())
        .max(1.0);
    let return_tolerance = 1e-12 * return_scale;
    let active_residual = active_return - expected_active;
    if !active_residual.is_finite() {
        return Err(Error::invalid_input(format!(
            "{label} Carino period[{index}] active-return residual must be finite"
        )));
    }
    if active_residual.abs() > return_tolerance {
        return Err(Error::invalid_input(format!(
            "{label} Carino period[{index}].active_return ({active_return}) does not agree with \
             portfolio_return - benchmark_return ({expected_active}) within return-scale \
             tolerance {return_tolerance}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn period_two_sector(
        [wp_a, wp_b]: [f64; 2],
        [wb_a, wb_b]: [f64; 2],
        rp_a: f64,
        rb_a: f64,
        rp_b: f64,
        rb_b: f64,
    ) -> Vec<SectorPeriod> {
        vec![
            SectorPeriod {
                sector: "A".into(),
                portfolio_weight: wp_a,
                benchmark_weight: wb_a,
                portfolio_return: rp_a,
                benchmark_return: rb_a,
            },
            SectorPeriod {
                sector: "B".into(),
                portfolio_weight: wp_b,
                benchmark_weight: wb_b,
                portfolio_return: rp_b,
                benchmark_return: rb_b,
            },
        ]
    }

    /// S17 (F5-1, D7). A sector the portfolio does not hold has no portfolio
    /// return; the caller's placeholder (here 0) must not reach selection or
    /// interaction. With r_p,i := r_b,i for that sector:
    /// - r_b = 0.7·4% + 0.3·10% = 5.8%, r_p = 1.0·5% = 5%.
    /// - A (wp 1, wb 0.7, rp 5%, rb 4%): alloc 0.3·(4% − 5.8%) = −0.54%,
    ///   sel 0.7·(5% − 4%) = +0.70%, inter 0.3·(5% − 4%) = +0.30%.
    /// - B (wp 0, wb 0.3, rb 10%): alloc −0.3·(10% − 5.8%) = −1.26%, sel 0,
    ///   inter 0.
    /// - Totals: allocation −1.80%, selection +0.70%, interaction +0.30%,
    ///   active −0.80%.
    ///
    /// (With the placeholder: selection −2.30%, interaction +3.30%.)
    #[test]
    fn unheld_sector_contributes_no_selection_or_interaction() {
        let result = brinson_fachler(&period_two_sector(
            [1.0, 0.0],
            [0.7, 0.3],
            0.05,
            0.04,
            0.0,
            0.10,
        ))
        .expect("attribution");
        let close = |actual: f64, expected: f64| {
            assert!((actual - expected).abs() < 1e-15, "{actual} != {expected}");
        };
        close(result.sectors[0].allocation, -0.0054);
        close(result.sectors[0].selection, 0.007);
        close(result.sectors[0].interaction, 0.003);
        close(result.sectors[1].allocation, -0.0126);
        close(result.sectors[1].selection, 0.0);
        close(result.sectors[1].interaction, 0.0);
        close(result.total_allocation, -0.018);
        close(result.total_selection, 0.007);
        close(result.total_interaction, 0.003);
        close(result.total_excess_return, -0.008);
    }

    /// The three Brinson-Fachler effects must sum to the active return
    /// exactly — this is the definitional invariant that separates a
    /// correct BF implementation from a drift-prone one.
    #[test]
    fn carino_rejects_unreconciled_supplied_effects() {
        let mut period = BrinsonPeriodResult {
            sectors: vec![SectorEffect {
                sector: "A".to_string(),
                allocation: 1.0,
                selection: 0.0,
                interaction: 0.0,
                total: 1.0,
            }],
            total_allocation: 1.0,
            total_selection: 0.0,
            total_interaction: 0.0,
            portfolio_return: 0.0,
            benchmark_return: 0.0,
            total_excess_return: 0.0,
        };
        assert!(carino_link(&[period.clone()]).is_err());
        period.portfolio_return = 1.0;
        period.total_excess_return = 1.0;
        assert!(carino_link(&[period.clone()]).is_ok());
        period.sectors[0].selection = f64::INFINITY;
        assert!(carino_link(&[period]).is_err());
    }

    #[test]
    fn brinson_effects_reconstruct_active_return() {
        let sectors = period_two_sector([0.60, 0.40], [0.40, 0.60], 0.08, 0.06, 0.01, 0.03);
        let r = brinson_fachler(&sectors).expect("valid BF inputs");

        // A 20 point overweight in A and 2 point opposing sector spreads.
        assert!((r.total_allocation - 0.006).abs() < 1e-12);
        assert!((r.total_selection + 0.004).abs() < 1e-12);
        assert!((r.total_interaction - 0.008).abs() < 1e-12);
        assert!((r.total_excess_return - 0.010).abs() < 1e-12);
    }

    /// Rejecting malformed weights is part of the production-robustness
    /// contract — Brinson attribution is meaningless if the weights
    /// don't form a convex combination.
    #[test]
    fn brinson_rejects_weights_that_do_not_sum_to_one() {
        let mut sectors = period_two_sector([0.60, 0.40], [0.40, 0.60], 0.08, 0.06, 0.01, 0.03);
        sectors[1].portfolio_weight = 0.30; // portfolio totals 0.90, not 1.0

        let err = brinson_fachler(&sectors).expect_err("weights must sum to 1");
        assert!(
            err.to_string().contains("Portfolio weights"),
            "error should name the malformed side: {err}"
        );
    }

    /// Active-return reconstruction still holds with zero benchmark
    /// exposure in a sector — the manager's overweight bet must flow
    /// through Allocation and Interaction without artifacts.
    #[test]
    fn brinson_handles_zero_benchmark_weight_sector() {
        let sectors = vec![
            SectorPeriod {
                sector: "CORE".into(),
                portfolio_weight: 0.80,
                benchmark_weight: 1.00,
                portfolio_return: 0.05,
                benchmark_return: 0.05,
            },
            SectorPeriod {
                sector: "EXTRA".into(),
                portfolio_weight: 0.20,
                benchmark_weight: 0.00,
                portfolio_return: 0.12,
                // Overridden to r_b when w_b = 0 (Campisi off-benchmark).
                benchmark_return: 0.00,
            },
        ];
        let r = brinson_fachler(&sectors).expect("valid BF inputs");
        assert!(r.total_allocation.abs() < 1e-12);
        assert!(r.total_selection.abs() < 1e-12);
        assert!((r.total_interaction - 0.014).abs() < 1e-12);
        assert!((r.total_excess_return - 0.014).abs() < 1e-12);
    }

    /// Pins the Campisi off-benchmark default: when `w_b,i = 0`, `r_b,i`
    /// is replaced by `r_b` regardless of the supplied sector benchmark
    /// return. Allocation is then zero and the active contribution sits
    /// in interaction.
    ///
    /// Fixture: CORE (w_p 0.8, w_b 1.0, r 0.05/0.05), EXTRA (w_p 0.2,
    /// w_b 0.0, r_p 0.12). `r_b = 0.05`, `r_p = 0.064`, active = 0.014.
    /// EXTRA allocation `= 0.2·(0.05 − 0.05) = 0`, interaction
    /// `= 0.2·(0.12 − 0.05) = 0.014`.
    #[test]
    fn zero_benchmark_weight_uses_benchmark_total_return() {
        let build = |extra_benchmark_return: f64| {
            brinson_fachler(&[
                SectorPeriod {
                    sector: "CORE".into(),
                    portfolio_weight: 0.80,
                    benchmark_weight: 1.00,
                    portfolio_return: 0.05,
                    benchmark_return: 0.05,
                },
                SectorPeriod {
                    sector: "EXTRA".into(),
                    portfolio_weight: 0.20,
                    benchmark_weight: 0.00,
                    portfolio_return: 0.12,
                    benchmark_return: extra_benchmark_return,
                },
            ])
            .expect("valid BF inputs")
        };

        for supplied in [0.05, 0.0, 0.99] {
            let result = build(supplied);
            let extra = &result.sectors[1];
            assert!(
                extra.allocation.abs() < 1e-15,
                "supplied r_b,i = {supplied} must be overridden to r_b: allocation {}",
                extra.allocation
            );
            assert!(
                (extra.interaction - 0.014).abs() < 1e-15,
                "supplied r_b,i = {supplied} must be overridden to r_b: interaction {}",
                extra.interaction
            );
            assert!(result.total_allocation.abs() < 1e-15);
            assert!(result.total_selection.abs() < 1e-15);
            assert!((result.total_interaction - 0.014).abs() < 1e-15);
            assert!((result.total_excess_return - 0.014).abs() < 1e-15);
        }
    }

    /// Carino linking must rescale the arithmetic effects so the linked
    /// totals reconstruct the *geometric* compounded active return, not
    /// the arithmetic sum of period active returns.
    #[test]
    fn carino_linking_matches_compounded_active_return() {
        // Two periods, simple two-sector portfolios.
        let p1 = brinson_fachler(&period_two_sector(
            [0.70, 0.30],
            [0.50, 0.50],
            0.10,
            0.06,
            0.04,
            0.05,
        ))
        .expect("period 1");
        let p2 = brinson_fachler(&period_two_sector(
            [0.60, 0.40],
            [0.50, 0.50],
            0.02,
            0.03,
            -0.01,
            0.00,
        ))
        .expect("period 2");

        // Independent log-link worksheet. P/B decimal returns by period
        // are .082/.055 and .008/.015. Use 1e-12 for log rounding.
        assert!((p1.total_excess_return - 0.027).abs() < 1e-12);
        assert!((p2.total_excess_return + 0.007).abs() < 1e-12);
        let linked = carino_link(&[p1, p2]).expect("carino");
        assert!((linked.portfolio_return_compounded - 0.090656).abs() < 1e-12);
        assert!((linked.benchmark_return_compounded - 0.070825).abs() < 1e-12);
        assert!((linked.linked_allocation - 0.00522824515863638).abs() < 1e-12);
        assert!((linked.linked_selection - 0.00448794261921051).abs() < 1e-12);
        assert!((linked.linked_interaction - 0.0101148122221531).abs() < 1e-12);
        assert!((linked.linked_sectors[0].total - 0.02452503137293544).abs() < 1e-12);
        assert!((linked.linked_sectors[1].total + 0.004694031372935435).abs() < 1e-12);
    }

    /// `brinson_linked` attributes raw sector periods and links them in one
    /// call: the linked effects sum to the compounded active return, by
    /// sector and by effect, and the result is bit-identical to linking the
    /// per-period `brinson_fachler` results with `carino_link`.
    #[test]
    fn brinson_linked_matches_compounded_active_return() {
        let periods = vec![
            period_two_sector([0.70, 0.30], [0.50, 0.50], 0.10, 0.06, 0.04, 0.05),
            period_two_sector([0.60, 0.40], [0.50, 0.50], 0.02, 0.03, -0.01, 0.00),
            period_two_sector([0.40, 0.60], [0.55, 0.45], -0.03, -0.02, 0.05, 0.01),
        ];
        let report = brinson_linked(&periods).expect("brinson_linked");

        // Third period adds 1.8% portfolio and -0.65% benchmark return
        // to the two-period log-link worksheet.
        assert!((report.portfolio_return_compounded - 0.110287808).abs() < 1e-15);
        assert!((report.benchmark_return_compounded - 0.0638646375).abs() < 1e-15);
        assert!((report.linked_allocation - 0.01012162035619977).abs() < 1e-12);
        assert!((report.linked_selection - 0.01802307363298166).abs() < 1e-12);
        assert!((report.linked_interaction - 0.01827847651081857).abs() < 1e-12);
        assert!((report.linked_sectors[0].total - 0.02253126721058768).abs() < 1e-12);
        assert!((report.linked_sectors[1].total - 0.02389190328941231).abs() < 1e-12);
        for (p, b, k) in [
            (0.082, 0.055, 0.9359412406022207),
            (0.008, 0.015, 0.9886346920819686),
            (0.018, -0.0065, 0.9943320456570005),
        ] {
            assert!((carino_coefficient(p, b).expect("period") - k).abs() < 1e-12);
        }
        assert_eq!(report.periods.len(), 3);
        assert_eq!(report.linked_sectors.len(), 2);
    }

    #[test]
    fn brinson_linked_rejects_empty_input_and_names_the_failing_period() {
        let err = brinson_linked(&[]).expect_err("no periods");
        assert!(err.to_string().contains("at least one period"), "{err}");

        let err = brinson_linked(&[Vec::new()]).expect_err("empty period");
        assert!(err.to_string().contains("period 0"), "{err}");

        let mut bad = period_two_sector([0.60, 0.40], [0.50, 0.50], 0.02, 0.03, -0.01, 0.00);
        bad[0].portfolio_weight = 0.9;
        let err = brinson_linked(&[
            period_two_sector([0.70, 0.30], [0.50, 0.50], 0.10, 0.06, 0.04, 0.05),
            bad,
        ])
        .expect_err("weights must sum to one");
        assert!(err.to_string().contains("period 1"), "{err}");
        assert!(err.to_string().contains("weights must sum to 1.0"), "{err}");

        let mut renamed = period_two_sector([0.60, 0.40], [0.50, 0.50], 0.02, 0.03, -0.01, 0.00);
        renamed[1].sector = "C".into();
        let err = brinson_linked(&[
            period_two_sector([0.70, 0.30], [0.50, 0.50], 0.10, 0.06, 0.04, 0.05),
            renamed,
        ])
        .expect_err("sector ordering must match");
        assert!(err.to_string().contains("sector ordering"), "{err}");
    }

    /// The Carino coefficient is numerically well-defined even when
    /// portfolio and benchmark periods have the same return — the
    /// limit `k = 1 / (1 + r)` must be used instead of the `0/0` ratio
    /// form.
    #[test]
    fn carino_coefficient_handles_equal_returns() {
        let k = carino_coefficient(0.05, 0.05).expect("equal returns must yield 1 / (1 + r)");
        assert!(
            (k - 0.9523809523809523).abs() < 1e-12,
            "k(0.05, 0.05) must be 1/1.05, got {k}"
        );
    }

    /// Returns at or below −100 % violate the domain of `ln(1 + r)`. The
    /// coefficient must surface this as an error rather than silently
    /// returning unity, which would produce meaningless attribution weights.
    #[test]
    fn carino_coefficient_rejects_negative_unity_or_below() {
        assert!(carino_coefficient(-1.0, 0.05).is_err());
        assert!(carino_coefficient(0.05, -1.5).is_err());
    }

    #[test]
    fn carino_linking_rejects_non_finite_period_returns() {
        let mut p = brinson_fachler(&period_two_sector(
            [0.6, 0.4],
            [0.5, 0.5],
            0.03,
            0.02,
            0.01,
            0.01,
        ))
        .expect("valid period");
        p.portfolio_return = f64::NAN;

        let err = carino_link(&[p]).expect_err("M-16 non-finite returns must fail");
        assert!(err.to_string().contains("finite"));
    }

    #[test]
    fn carino_linking_rejects_inconsistent_sector_ordering() {
        let p1 = brinson_fachler(&period_two_sector(
            [0.60, 0.40],
            [0.50, 0.50],
            0.08,
            0.06,
            0.02,
            0.03,
        ))
        .expect("period 1");
        let mut p2 = brinson_fachler(&period_two_sector(
            [0.60, 0.40],
            [0.50, 0.50],
            0.08,
            0.06,
            0.02,
            0.03,
        ))
        .expect("period 2");
        // Rename the first sector so the sector ordering differs.
        p2.sectors[0].sector = "DIFFERENT".into();

        let err = carino_link(&[p1, p2]).expect_err("must reject inconsistent sectors");
        assert!(
            err.to_string().contains("sector ordering"),
            "expected sector-ordering error: {err}"
        );
    }
}
