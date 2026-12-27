//! Brinson-Fachler three-way performance attribution with Carino linking.
//!
//! Single-period group decomposition delegates to the canonical exact engine in
//! [`finstack_quant_attribution::brinson_fachler_exact`], and multi-period linking
//! delegates to `carino::carino_link_exact`. Both operate in widened
//! rational arithmetic before projecting each published output once to binary64.
//!
//! # References
//!
//! * Brinson, G. P., & Fachler, N. (1985). "Measuring Non-US Equity
//!   Portfolio Performance." *Journal of Portfolio Management*, 11(3). `docs/REFERENCES.md#brinson-fachler-1985`
//! * Brinson, G. P., Hood, L. R., & Beebower, G. L. (1986). "Determinants
//!   of Portfolio Performance." *Financial Analysts Journal*, 42(4) — the
//!   contrasting non-centred allocation form, *not* implemented here.
//! * Carino, D. (1999). "Combining Attribution Effects over Time."
//!   *Journal of Performance Measurement*, 3(4), 5–14. `docs/REFERENCES.md#carino-1999`

use crate::carino::{
    CarinoExactPeriod, carino_link_exact, validate_contiguous_periods, validate_period_config,
};
use crate::error::{Error, Result};
use crate::fi_attribution::FiReportingBasis;
use finstack_quant_attribution::{
    BrinsonGroupInput, BrinsonPartitionExact, brinson_fachler_exact, project_rational,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::wire::{DateWire, DecimalWire};
use serde::{Deserialize, Serialize};

/// Opening valuation dates, reporting currency, and basis for one Brinson period.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrinsonPeriodConfig {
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

/// Per-sector portfolio and benchmark weights and returns for a single period.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SectorPeriod {
    /// Unique, nonblank sector identifier (text and order preserved).
    pub sector: String,
    /// Exact opening portfolio weight summing to `1` across the partition.
    pub portfolio_weight: DecimalWire,
    /// Exact opening benchmark weight summing to `1` across the partition.
    pub benchmark_weight: DecimalWire,
    /// Realized portfolio return for the sector; required when `portfolio_weight != 0`
    /// and omitted (`None`) when `portfolio_weight == 0`.
    #[serde(default)]
    pub portfolio_return: Option<f64>,
    /// Realized benchmark return for the sector; required when `benchmark_weight != 0`
    /// and omitted (`None`) when `benchmark_weight == 0`.
    #[serde(default)]
    pub benchmark_return: Option<f64>,
}

/// Source inputs retained alongside a checked [`BrinsonPeriodResult`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrinsonAttributionSource {
    /// Reporting window, currency, and methodology basis.
    pub config: BrinsonPeriodConfig,
    /// Ordered sector partition inputs.
    pub sectors: Vec<SectorPeriod>,
}

/// Per-sector attribution effects (Brinson-Fachler three-way split).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// Sum of the three effects — equal to the sector's contribution to active return.
    pub total: f64,
}

/// Single-period Brinson-Fachler result.
///
/// Replays [`source`](Self::source) during deserialization and rejects tampered
/// or inconsistent results.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct BrinsonPeriodResult {
    /// Validated configuration and raw sector observations for replay checks.
    pub source: BrinsonAttributionSource,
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
    pub total_excess_return: f64,
}

impl Serialize for BrinsonPeriodResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for BrinsonPeriodResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let stored = Self::deserialize(deserializer)?;
        let (replayed, _) = calculate_brinson(&stored.source.sectors, &stored.source.config)
            .map_err(serde::de::Error::custom)?;
        if replayed != stored {
            return Err(serde::de::Error::custom(
                "Brinson period result disagrees with its source observations",
            ));
        }
        Ok(replayed)
    }
}

fn calculate_brinson(
    sectors: &[SectorPeriod],
    config: &BrinsonPeriodConfig,
) -> Result<(BrinsonPeriodResult, BrinsonPartitionExact)> {
    validate_period_config("Brinson", config.start, config.end, &config.basis)?;
    let inputs: Vec<BrinsonGroupInput> = sectors
        .iter()
        .map(|s| BrinsonGroupInput {
            label: s.sector.clone(),
            portfolio_weight: s.portfolio_weight.0,
            benchmark_weight: s.benchmark_weight.0,
            portfolio_return: s.portfolio_return,
            benchmark_return: s.benchmark_return,
        })
        .collect();
    let exact = brinson_fachler_exact(&inputs).map_err(|err| match err.kind() {
        finstack_quant_core::ErrorKind::Validation => Error::invalid_input(err.to_string()),
        _ => Error::Core(err),
    })?;

    let mut projected_sectors = Vec::with_capacity(exact.groups.len());
    for g in &exact.groups {
        projected_sectors.push(SectorEffect {
            sector: g.label.clone(),
            allocation: project_rational(&g.allocation, "Brinson allocation")?,
            selection: project_rational(&g.selection, "Brinson selection")?,
            interaction: project_rational(&g.interaction, "Brinson interaction")?,
            total: project_rational(&g.total, "Brinson sector total")?,
        });
    }

    let result = BrinsonPeriodResult {
        source: BrinsonAttributionSource {
            config: config.clone(),
            sectors: sectors.to_vec(),
        },
        sectors: projected_sectors,
        total_allocation: project_rational(&exact.total_allocation, "Brinson total_allocation")?,
        total_selection: project_rational(&exact.total_selection, "Brinson total_selection")?,
        total_interaction: project_rational(&exact.total_interaction, "Brinson total_interaction")?,
        portfolio_return: project_rational(&exact.portfolio_return, "Brinson portfolio_return")?,
        benchmark_return: project_rational(&exact.benchmark_return, "Brinson benchmark_return")?,
        total_excess_return: project_rational(&exact.active_return, "Brinson total_excess_return")?,
    };
    Ok((result, exact))
}

/// Compute a single-period Brinson-Fachler attribution over exact decimal weights.
///
/// Portfolio and benchmark weights must each sum exactly to `1` across unique,
/// nonblank sector labels. Active sides require a finite return and zero-weight
/// sides must omit their return (`None`). Single-period arithmetic admits
/// finite returns at or below `-1.0`.
///
/// # Arguments
///
/// * `sectors` - Ordered sector weights and active-side returns.
/// * `config` - Period dates (`start < end`), reporting currency, and nonblank basis.
///
/// # Errors
///
/// Returns a validation error ([`Error::invalid_input`]) if `config` has invalid dates or blank basis
/// fields, `sectors` is empty or has blank/duplicate labels, weights fail exact
/// `1` sums, return presence disagrees with zero/nonzero weights, or any output
/// cannot be projected to finite binary64.
pub fn brinson_fachler(
    sectors: &[SectorPeriod],
    config: &BrinsonPeriodConfig,
) -> Result<BrinsonPeriodResult> {
    calculate_brinson(sectors, config).map(|(result, _)| result)
}

/// Compounded portfolio vs. benchmark return and Carino-linked effects across multiple periods.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct CarinoLinkedAttribution {
    /// Per-period decompositions in chronological order.
    pub periods: Vec<BrinsonPeriodResult>,
    /// Geometrically compounded portfolio return `∏_t (1 + r_p,t) − 1`.
    pub portfolio_return_compounded: f64,
    /// Geometrically compounded benchmark return `∏_t (1 + r_b,t) − 1`.
    pub benchmark_return_compounded: f64,
    /// Independently compounded active return `G_p − G_b`.
    pub active_return_compounded: f64,
    /// Per-sector Carino-smoothed effects summed across periods.
    pub linked_sectors: Vec<SectorEffect>,
    /// Sum of per-sector linked allocation effects.
    pub linked_allocation: f64,
    /// Sum of per-sector linked selection effects.
    pub linked_selection: f64,
    /// Sum of per-sector linked interaction effects.
    pub linked_interaction: f64,
}

impl Serialize for CarinoLinkedAttribution {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for CarinoLinkedAttribution {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let stored = Self::deserialize(deserializer)?;
        let replayed = carino_link(&stored.periods).map_err(serde::de::Error::custom)?;
        if replayed != stored {
            return Err(serde::de::Error::custom(
                "Brinson Carino linked result disagrees with its source periods",
            ));
        }
        Ok(replayed)
    }
}

fn exact_period_from_partition(exact: BrinsonPartitionExact) -> CarinoExactPeriod<3> {
    CarinoExactPeriod {
        portfolio_return: exact.portfolio_return,
        benchmark_return: exact.benchmark_return,
        rows: exact
            .groups
            .into_iter()
            .map(|g| [g.allocation, g.selection, g.interaction])
            .collect(),
    }
}

fn validate_matching_sector_order(
    first_sectors: &[&str],
    period: &BrinsonPeriodResult,
    index: usize,
) -> Result<()> {
    let labels = period.source.sectors.iter().map(|s| s.sector.as_str());
    if !labels.eq(first_sectors.iter().copied()) {
        return Err(Error::invalid_input(format!(
            "Brinson Carino linking requires identical sector ordering across all periods (period {index} differs from period 0)"
        )));
    }
    Ok(())
}

fn assemble_carino_linked(
    periods: Vec<BrinsonPeriodResult>,
    exact_periods: &[CarinoExactPeriod<3>],
) -> Result<CarinoLinkedAttribution> {
    let Some(first) = periods.first() else {
        return Err(Error::invalid_input(
            "Brinson Carino linking requires at least one period",
        ));
    };
    let linked = carino_link_exact("Brinson", exact_periods)?;
    let linked_sectors: Vec<SectorEffect> = first
        .source
        .sectors
        .iter()
        .zip(linked.rows)
        .map(|(sector, row)| {
            let [allocation, selection, interaction] = row.effects;
            SectorEffect {
                sector: sector.sector.clone(),
                allocation,
                selection,
                interaction,
                total: row.total,
            }
        })
        .collect();

    Ok(CarinoLinkedAttribution {
        periods,
        portfolio_return_compounded: linked.portfolio_return_compounded,
        benchmark_return_compounded: linked.benchmark_return_compounded,
        active_return_compounded: linked.active_return_compounded,
        linked_sectors,
        linked_allocation: linked.totals[0],
        linked_selection: linked.totals[1],
        linked_interaction: linked.totals[2],
    })
}

/// Apply exact Carino (1999) smoothing to a chronological, contiguous sequence
/// of single-period Brinson-Fachler results.
///
/// Replays every period's retained source observations into exact rational
/// arithmetic before linking, verifying matching dates, series/basis, ordered
/// sector taxonomy, and positive interval growth on both sides.
///
/// # Arguments
///
/// * `periods` - Nonempty chronological, contiguous sequence of [`BrinsonPeriodResult`]
///   with matching currency, basis, and ordered sector labels.
///
/// # Errors
///
/// Returns a validation or arithmetic error if `periods` is empty, dates have gaps or
/// overlaps, currency or basis changes across periods, sector ordering differs,
/// any stored period disagrees with its source replay, any interval has
/// nonpositive growth (`r <= -1.0`), or outputs cannot be represented/reconciled.
pub fn carino_link(periods: &[BrinsonPeriodResult]) -> Result<CarinoLinkedAttribution> {
    validate_contiguous_periods(
        "Brinson",
        periods
            .iter()
            .map(|p| &p.source.config)
            .map(|c| (c.start, c.end, c.currency, &c.basis)),
    )?;
    let Some(first) = periods.first() else {
        return Err(Error::invalid_input(
            "Brinson Carino linking requires at least one period",
        ));
    };
    let first_sectors: Vec<&str> = first
        .source
        .sectors
        .iter()
        .map(|s| s.sector.as_str())
        .collect();
    let mut exact_periods = Vec::with_capacity(periods.len());

    for (index, period) in periods.iter().enumerate() {
        validate_matching_sector_order(&first_sectors, period, index)?;
        let (replayed, exact) = calculate_brinson(&period.source.sectors, &period.source.config)?;
        if &replayed != period {
            return Err(Error::invalid_input(format!(
                "Brinson period {index} result disagrees with its source observations"
            )));
        }
        exact_periods.push(exact_period_from_partition(exact));
    }

    assemble_carino_linked(periods.to_vec(), &exact_periods)
}

/// Attribute each period source with [`brinson_fachler`] and Carino-link the results.
///
/// # Arguments
///
/// * `periods` - Nonempty chronological, contiguous sequence of [`BrinsonAttributionSource`].
///
/// # Errors
///
/// Returns single-period validation errors (naming the zero-based failing period)
/// or [`carino_link`] errors on gaps, taxonomy mismatch, or nonpositive growth.
pub fn brinson_linked(periods: &[BrinsonAttributionSource]) -> Result<CarinoLinkedAttribution> {
    if periods.is_empty() {
        return Err(Error::invalid_input(
            "Carino linking requires at least one period",
        ));
    }
    let mut results = Vec::with_capacity(periods.len());
    let mut exact_periods = Vec::with_capacity(periods.len());
    for (index, source) in periods.iter().enumerate() {
        let (result, exact) = calculate_brinson(&source.sectors, &source.config)
            .map_err(|err| Error::invalid_input(format!("period {index}: {err}")))?;
        results.push(result);
        exact_periods.push(exact_period_from_partition(exact));
    }

    validate_contiguous_periods(
        "Brinson",
        results
            .iter()
            .map(|p| &p.source.config)
            .map(|c| (c.start, c.end, c.currency, &c.basis)),
    )?;
    if let Some(first) = results.first() {
        let first_sectors: Vec<&str> = first
            .source
            .sectors
            .iter()
            .map(|s| s.sector.as_str())
            .collect();
        for (index, period) in results.iter().enumerate().skip(1) {
            validate_matching_sector_order(&first_sectors, period, index)?;
        }
    }

    assemble_carino_linked(results, &exact_periods)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use time::macros::date;

    fn test_basis() -> FiReportingBasis {
        FiReportingBasis {
            portfolio_series_id: "PORT".into(),
            benchmark_series_id: "BENCH".into(),
            return_policy: "total_return".into(),
            valuation: "eod".into(),
            fx: "USD".into(),
            fees: "gross".into(),
        }
    }

    fn cfg(start: Date, end: Date) -> BrinsonPeriodConfig {
        BrinsonPeriodConfig {
            start,
            end,
            currency: Currency::USD,
            basis: test_basis(),
        }
    }

    fn row(
        sector: &str,
        wp: Decimal,
        wb: Decimal,
        rp: Option<f64>,
        rb: Option<f64>,
    ) -> SectorPeriod {
        SectorPeriod {
            sector: sector.into(),
            portfolio_weight: DecimalWire(wp),
            benchmark_weight: DecimalWire(wb),
            portfolio_return: rp,
            benchmark_return: rb,
        }
    }

    #[test]
    fn reference_110_bp_decomposes_into_minus_10_minus_160_plus_60_bp() {
        let sectors = [
            row(
                "Eq",
                Decimal::new(7, 1),
                Decimal::new(5, 1),
                Some(0.044),
                Some(0.045),
            ),
            row(
                "Fi",
                Decimal::new(3, 1),
                Decimal::new(5, 1),
                Some(0.019),
                Some(0.050),
            ),
        ];
        let res = brinson_fachler(&sectors, &cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01)))
            .expect("reference");
        assert!((res.total_allocation - (-0.0010)).abs() < 1e-15);
        assert!((res.total_selection - (-0.0160)).abs() < 1e-15);
        assert!((res.total_interaction - 0.0060).abs() < 1e-15);
        assert!((res.total_excess_return - (-0.0110)).abs() < 1e-15);
    }

    #[test]
    fn rejects_approximate_weight_1_0000005() {
        let err = brinson_fachler(
            &[row(
                "A",
                Decimal::new(10_000_005, 7),
                Decimal::ONE,
                Some(0.20),
                Some(0.20),
            )],
            &cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
        )
        .expect_err("1.0000005 rejected");
        assert!(err.to_string().contains("sum"), "{err}");
    }

    #[test]
    fn single_period_admits_minus_100pct_and_signed_or_absent_sectors_while_linking_rejects_nonpositive()
     {
        let c1 = cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01));
        let sectors = [
            row(
                "Core",
                Decimal::new(12, 1),
                Decimal::ONE,
                Some(-1.2),
                Some(0.02),
            ),
            row(
                "Short",
                Decimal::new(-2, 1),
                Decimal::ZERO,
                Some(0.10),
                None,
            ),
        ];
        let single = brinson_fachler(&sectors, &c1).expect("single period allows <= -1");
        assert!(single.portfolio_return < -1.0);
        assert!(carino_link(&[single]).is_err());
    }

    #[test]
    fn carino_equal_growth_preserves_ln2_offsetting_effects() {
        // Period 1: P=2 (rP=1.0 via interaction on out-of-benchmark "A"), B=1 (rB=0.0 on "B")
        //   -> k_1 = ln 2, interaction = +1.0 -> linked_interaction = +ln 2.
        // Period 2: "A" absent on both sides, "B" rP=-0.5, rB=0.0
        //   -> k_2 = 2 ln 2, selection = -0.5 -> linked_selection = -ln 2.
        // Horizon: G_P = 2 * 0.5 = 1, G_B = 1 -> K = 1, active_return_compounded = 0.
        let p1 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
            sectors: vec![
                row("A", Decimal::ONE, Decimal::ZERO, Some(1.0), None),
                row("B", Decimal::ZERO, Decimal::ONE, None, Some(0.0)),
            ],
        };
        let p2 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 01), date!(2025 - 03 - 01)),
            sectors: vec![
                row("A", Decimal::ZERO, Decimal::ZERO, None, None),
                row("B", Decimal::ONE, Decimal::ONE, Some(-0.5), Some(0.0)),
            ],
        };
        let linked = brinson_linked(&[p1, p2]).expect("equal growth preserves offsetting effects");
        assert_eq!(linked.active_return_compounded, 0.0);
        assert!((linked.linked_interaction - std::f64::consts::LN_2).abs() < 1e-14);
        assert!((linked.linked_selection + std::f64::consts::LN_2).abs() < 1e-14);
        assert!(linked.linked_allocation.abs() < 1e-15);
    }

    #[test]
    fn carino_retains_active_minus_two_pow_minus_106_despite_displayed_minus_one_sides() {
        // Construct positive-growth periods whose compounded G_p and G_b both
        // display as r_p = -1.0 and r_b = -1.0 in f64 while active = -2^-106.
        // Choose g_b = 2^-105 (so 1 + (g_b - 1) = -1.0 in f64) and g_p = 2^-106:
        // Wait: factor 2^-53 per period across 2 periods:
        // Let period 1: r_p = 2^-53 - 1? No, in binary64, r_p = -1.0 + 2^-52 (g_p = 2^-52 = 2.22e-16),
        // Wait: 1 + (-1.0 + 2^-53) == 2^-53! Let's use 2^-53 and 2^-53 * (1 + ...)?
        // Or two periods:
        // p1: r_b = -1.0 + 2^-52, r_p = -1.0 + 2^-53 (wait ratio g_p/g_b = 0.5)
        // p2: r_b = -1.0 + 2^-52, r_p = -1.0 + 2^-52 -> G_b = 2^-104, G_p = 2^-105 => G_p - G_b = -2^-105!
        // Half again: p1 r_b = -1.0 + 2^-53, r_p = -1.0 + 2^-53 => Wait: g_1 = 2^-53, g_2 = 2^-53 => G = 2^-106!
        // Let g_p1 = 2^-53, g_p2 = 2^-53 -> G_p = 2^-106!
        // Let g_b1 = 2^-52, g_b2 = 2^-53 -> G_b = 2^-105 = 2 * 2^-106!
        // Then G_p - G_b = -2^-106!
        // Both (2^-106 - 1) and (2^-105 - 1) round to -1.0 in binary64!
        let r_m53 = -1.0 + 2.0_f64.powi(-53);
        let r_m52 = -1.0 + 2.0_f64.powi(-52);
        let s1 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
            sectors: vec![row(
                "A",
                Decimal::ONE,
                Decimal::ONE,
                Some(r_m53),
                Some(r_m52),
            )],
        };
        let s2 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 01), date!(2025 - 03 - 01)),
            sectors: vec![row(
                "A",
                Decimal::ONE,
                Decimal::ONE,
                Some(r_m53),
                Some(r_m53),
            )],
        };
        let linked = brinson_linked(&[s1, s2]).expect("positive growth near-loss links cleanly");
        assert_eq!(linked.portfolio_return_compounded, -1.0);
        assert_eq!(linked.benchmark_return_compounded, -1.0);
        assert_eq!(linked.active_return_compounded, -2.0_f64.powi(-106));
        let sum = linked.linked_allocation + linked.linked_selection + linked.linked_interaction;
        assert!(
            (sum - linked.active_return_compounded).abs()
                <= 64.0 * f64::EPSILON * linked.active_return_compounded.abs(),
            "sum={sum}, active={}",
            linked.active_return_compounded
        );
    }

    #[test]
    fn carino_rejects_gaps_mismatch_and_tampered_period_replay() {
        let s1 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
            sectors: vec![row("A", Decimal::ONE, Decimal::ONE, Some(0.05), Some(0.03))],
        };
        let s2_gap = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 02), date!(2025 - 03 - 01)),
            sectors: vec![row("A", Decimal::ONE, Decimal::ONE, Some(0.02), Some(0.01))],
        };
        assert!(brinson_linked(&[s1.clone(), s2_gap]).is_err());

        let mut p1 = brinson_fachler(&s1.sectors, &s1.config).expect("valid");
        p1.total_selection += 1e-6;
        assert!(carino_link(&[p1]).is_err());

        // Serialization replay also rejects tampered JSON.
        let p_ok = brinson_fachler(&s1.sectors, &s1.config).expect("valid");
        let wire = serde_json::to_string(&p_ok).expect("serialize");
        let tampered = wire.replace(&format!("{}", p_ok.total_selection), "999.0");
        assert!(serde_json::from_str::<BrinsonPeriodResult>(&tampered).is_err());
    }

    #[test]
    fn carino_linked_sector_total_projects_exact_rational_sum_under_cancellation() {
        // Per period: R_p = 1e-20, R_b = 0, selection_A = 1, interaction_A = -1 + 1e-20.
        // Over 2 periods: per-period Carino scale = 1 + 0.5e-20 (2 * scale = 2 + 1e-20),
        // so linked selection_A = 2 + 1e-20 (-> 2.0) and linked interaction_A =
        // -2 + 1e-20 + 1e-40 (-> -2.0). A post-projection f64 sum collapses to 0.0,
        // whereas the exact BigRational sum is 2e-20 + 1e-40 (-> 2e-20).
        let w_tiny = Decimal::from_str_exact("0.00000000000000000001").expect("1e-20");
        let w_rest = Decimal::from_str_exact("0.99999999999999999999").expect("1 - 1e-20");
        let sectors = vec![
            row("A", w_tiny, Decimal::ONE, Some(1.0), Some(0.0)),
            row("B", w_rest, Decimal::ZERO, Some(0.0), None),
        ];
        let s1 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
            sectors: sectors.clone(),
        };
        let s2 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 01), date!(2025 - 03 - 01)),
            sectors,
        };

        let linked = brinson_linked(&[s1, s2]).expect("exact cancellation links cleanly");
        let sector_a = &linked.linked_sectors[0];
        assert_eq!(sector_a.sector, "A");
        assert_eq!(sector_a.allocation, 0.0);
        assert_eq!(sector_a.selection, 2.0);
        assert_eq!(sector_a.interaction, -2.0);
        assert_eq!(sector_a.total, 2e-20);
        assert_eq!(linked.active_return_compounded, 2e-20);

        let wire = serde_json::to_string(&linked).expect("serialize linked");
        let restored: CarinoLinkedAttribution =
            serde_json::from_str(&wire).expect("deserialize linked");
        assert_eq!(restored, linked);
    }

    #[test]
    fn brinson_linked_matches_carino_link_and_preserves_error_precedence() {
        let s1 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
            sectors: vec![
                row(
                    "Tech",
                    Decimal::new(6, 1),
                    Decimal::new(4, 1),
                    Some(0.05),
                    Some(0.03),
                ),
                row(
                    "Energy",
                    Decimal::new(4, 1),
                    Decimal::new(6, 1),
                    Some(-0.01),
                    Some(0.02),
                ),
                row("Cash", Decimal::ZERO, Decimal::ZERO, None, None),
            ],
        };
        let s2 = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 01), date!(2025 - 03 - 01)),
            sectors: vec![
                row(
                    "Tech",
                    Decimal::new(5, 1),
                    Decimal::new(5, 1),
                    Some(0.04),
                    Some(0.02),
                ),
                row(
                    "Energy",
                    Decimal::new(3, 1),
                    Decimal::new(5, 1),
                    Some(0.01),
                    Some(-0.01),
                ),
                row("Cash", Decimal::new(2, 1), Decimal::ZERO, Some(0.005), None),
            ],
        };

        let direct = brinson_linked(&[s1.clone(), s2.clone()]).expect("direct linked");
        let p1 = brinson_fachler(&s1.sectors, &s1.config).expect("p1");
        let p2 = brinson_fachler(&s2.sectors, &s2.config).expect("p2");
        let via_carino = carino_link(&[p1, p2]).expect("via carino_link");
        assert_eq!(direct, via_carino);

        // Empty slice error message preserved.
        let empty_err = brinson_linked(&[]).expect_err("empty slice must fail");
        assert!(matches!(empty_err, Error::InvalidInput(_)));
        assert!(
            empty_err.to_string().contains("at least one period"),
            "{empty_err}"
        );

        // Single-period validation error (with zero-based index) takes precedence
        // over contiguity errors on period 1.
        let s2_bad_weights_and_gap = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 05), date!(2025 - 03 - 01)),
            sectors: vec![row(
                "Tech",
                Decimal::new(5, 1),
                Decimal::ONE,
                Some(0.01),
                Some(0.01),
            )],
        };
        let weight_err = brinson_linked(&[s1.clone(), s2_bad_weights_and_gap])
            .expect_err("bad period 1 weights must fail");
        assert!(matches!(weight_err, Error::InvalidInput(_)));
        assert!(weight_err.to_string().contains("period 1:"), "{weight_err}");

        // Sector-order mismatch on valid contiguous periods fails with sector ordering error.
        let s2_reordered = BrinsonAttributionSource {
            config: cfg(date!(2025 - 02 - 01), date!(2025 - 03 - 01)),
            sectors: vec![
                row(
                    "Energy",
                    Decimal::new(5, 1),
                    Decimal::new(5, 1),
                    Some(0.01),
                    Some(0.01),
                ),
                row(
                    "Tech",
                    Decimal::new(5, 1),
                    Decimal::new(5, 1),
                    Some(0.02),
                    Some(0.02),
                ),
                row("Cash", Decimal::ZERO, Decimal::ZERO, None, None),
            ],
        };
        let order_err =
            brinson_linked(&[s1, s2_reordered]).expect_err("reordered sectors must fail");
        assert!(matches!(order_err, Error::InvalidInput(_)));
        let order_msg = order_err.to_string();
        assert!(
            order_msg.contains("identical sector ordering") && order_msg.contains("period 1"),
            "{order_msg}"
        );
    }
}
