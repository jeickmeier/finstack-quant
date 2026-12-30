//! Multi-regional physical satellite accounts, demand experiments and polar attribution.
//! See [pymrio's account equations](https://pymrio.readthedocs.io/en/latest/math.html).
use super::{
    input_output::{baseline, check_row},
    regional::{aggregate, aggregate_matrix},
};
use crate::{RegionalTable, check_names, check_work, check_workspace, ensure_finite_computation};
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum},
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Signed physical flows for one indicator, such as emissions net of removals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Satellite {
    /// Unique indicator label, also used for matching years.
    pub name: String,
    /// Physical unit shared by production and direct final uses of this indicator.
    pub unit: String,
    /// Production flows in sector order. Inactive sectors require zero flows.
    pub production: Vec<f64>,
    /// Direct final-use flows in use-column order, excluded from production.
    pub direct: Vec<f64>,
}

/// Later monetary accounts and physical indicators for the same production network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FootprintPeriod {
    /// Later balanced table with comparable units, valuation and labels.
    pub table: RegionalTable,
    /// Same named indicators in matching physical units. Order may differ.
    pub satellites: Vec<Satellite>,
}

/// Switchable determinants of embodied production flows.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FootprintFactor {
    /// Physical flows per unit of producing sector output.
    Intensity,
    /// Leontief requirements per unit of final sales.
    Technology,
    /// Switch total demand and its allocation across suppliers and uses together.
    FinalDemand,
    /// Total final expenditure, replacing final demand with mix and destination.
    Level,
    /// Switch suppliers’ expenditure shares within each final-use column.
    Mix,
    /// Allocation of total expenditure to final uses.
    Destination,
}

/// Monetary accounts and physical flows for a footprint study.
/// Supply physical totals on the original axes. The solver aggregates
/// both sets of flows before dividing by production or expenditure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FootprintSpec {
    /// Base monetary accounts. Use the sector and final-use key order here
    /// for all base indicators and for both axes of the optional demand shock.
    pub table: RegionalTable,
    /// One or more signed indicators, each measured in its own physical unit.
    pub satellites: Vec<Satellite>,
    /// Optional additive monetary changes by supplier and final use in original order.
    /// Final demand must remain nonnegative. Direct physical use stays fixed.
    pub demand_shock: Option<Vec<Vec<f64>>>,
    /// Optional later year for additive polar decomposition. Use the same
    /// geographic scope, monetary unit and valuation as in the base year.
    pub current: Option<FootprintPeriod>,
    /// Map producer and destination regions in both periods before computing
    /// intensities. Omission and unlisted keys preserve original region labels.
    pub region_map: Option<BTreeMap<String, String>>,
    /// Combine industries on both production axes and sum their physical
    /// flows. Omission and unlisted keys preserve original industries.
    pub industry_map: Option<BTreeMap<String, String>>,
    /// Ordered polar switches for a period comparison only. The default order
    /// is intensity, technology, final demand.
    /// Replace final demand with level, mix and destination for positive use totals.
    pub factors: Option<Vec<FootprintFactor>>,
}

/// Additive attribution by base-period final use in the indicator's physical unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FootprintChange {
    /// Calendar year of the later table used to compute this change.
    pub year: i32,
    /// Order of the forward path. The second path reverses it.
    pub factors: Vec<FootprintFactor>,
    /// Later consumption less baseline consumption, including direct use.
    pub change: Vec<f64>,
    /// Polar-average embodied contributions by factor row and final-use column.
    pub effects: Vec<Vec<f64>>,
    /// Global embodied contribution of each factor.
    pub totals: Vec<f64>,
    /// Additive direct final-use changes, outside the production chain.
    pub direct: Vec<f64>,
    /// Change less embodied factor contributions and direct changes by use.
    pub residual: Vec<f64>,
}

/// Production, consumption and scenario results for one physical indicator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SatelliteFit {
    /// Indicator key used to match physical flows across the two periods.
    pub name: String,
    /// Physical unit for all flows, effects and totals.
    pub unit: String,
    /// Territorial production flows in sector order.
    pub production: Vec<f64>,
    /// Direct physical flows by final use.
    pub direct: Vec<f64>,
    /// Production flows per monetary unit of gross output. Zero for inactive sectors.
    pub intensities: Vec<f64>,
    /// Direct use per monetary unit of each use column, absent for zero expenditure.
    pub direct_intensities: Vec<Option<f64>>,
    /// Production flows along the full supply chain per monetary unit of final product.
    pub multipliers: Vec<f64>,
    /// Producing sector by final use, excluding direct final consumption.
    pub embodied: Vec<Vec<f64>>,
    /// Purchased product sector by final use, including upstream requirements.
    pub by_product: Vec<Vec<f64>>,
    /// Direct plus embodied consumption for each use column.
    pub consumption_by_use: Vec<f64>,
    /// Production by industry, excluding direct final use.
    pub production_by_industry: Vec<f64>,
    /// Embodied consumption by final product industry, excluding direct use.
    pub consumption_by_industry: Vec<f64>,
    /// Production plus local direct use by region.
    pub territorial: Vec<f64>,
    /// Embodied purchases plus direct use by consuming region.
    pub consumption: Vec<f64>,
    /// Worldwide indicator flows from production only.
    pub production_total: f64,
    /// Worldwide direct final use, measured separately from production flows.
    pub direct_total: f64,
    /// Worldwide consumption including direct final use.
    pub consumption_total: f64,
    /// Net physical response at fixed direct use. Absent without a demand shock.
    pub impact: Option<f64>,
    /// Physical contributions by final-use column, absent without a demand shock.
    pub impact_by_use: Option<Vec<f64>>,
    /// Physical contributions by producing sector, absent without a demand shock.
    pub impact_by_sector: Option<Vec<f64>>,
    /// Two-period decomposition, absent when the later account is omitted.
    pub change: Option<FootprintChange>,
}

/// Labelled results on the recomputed monetary and physical axes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FootprintFit {
    /// Aggregated table, including units and the sector and final-use axes.
    pub table: RegionalTable,
    /// Regional totals follow the first occurrence of each region among aggregated producers.
    pub regions: Vec<String>,
    /// Distinct industries in first production appearance order.
    pub industries: Vec<String>,
    /// Independent accounts in caller-supplied indicator order.
    pub accounts: Vec<SatelliteFit>,
}

fn invalid(reason: &str) -> Error {
    Error::Validation(reason.into())
}
fn total(row: &[f64]) -> Result<f64> {
    neumaier_sum(row.iter().copied())
}
fn grouped(x: &[f64], index: &[usize], n: usize) -> Result<Vec<f64>> {
    let mut cells = vec![NeumaierAccumulator::new(); n];
    for (&v, &i) in x.iter().zip(index) {
        cells[i].add(v)?;
    }
    cells.iter().map(NeumaierAccumulator::get_total).collect()
}
fn verify(target: f64, parts: &[f64], scale: f64) -> Result<f64> {
    let residual = neumaier_sum(std::iter::once(target).chain(parts.iter().map(|v| -v)))?;
    let bound = scale.max(target.abs()).max(crate::max_abs(parts));
    if residual.abs() > 1e-9 * bound {
        return Err(Error::Computation(
            "satellite account did not reconcile".into(),
        ));
    }
    Ok(residual)
}

struct Period {
    table: RegionalTable,
    satellites: Vec<Satellite>,
    output: Vec<f64>,
    inverse: DMatrix<f64>,
    shock: Option<Vec<Vec<f64>>>,
}

fn prepare(
    spec: &FootprintSpec,
    table: &RegionalTable,
    satellites: &[Satellite],
    shock: Option<&[Vec<f64>]>,
) -> Result<Period> {
    let n = table.sectors.len();
    let m = table.uses.len();
    let k = satellites.len();
    if n == 0 || m == 0 || k == 0 {
        return Err(invalid(
            "footprint needs sectors, final uses and satellite accounts",
        ));
    }
    let labels = satellites
        .iter()
        .map(|s| s.name.len().saturating_add(s.unit.len()))
        .fold(0usize, usize::saturating_add);
    let cells = n.saturating_mul(m);
    check_workspace(
        cells
            .saturating_mul(k.saturating_mul(10).saturating_add(24))
            .saturating_add(labels)
            .saturating_add(n.saturating_pow(2).saturating_mul(24))
            .saturating_add(n.saturating_add(m).saturating_mul(k).saturating_mul(72)),
    )?;
    check_names(
        &satellites
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>(),
        false,
    )?;
    let agg = aggregate(table, spec.region_map.as_ref(), spec.industry_map.as_ref())?;
    let size = agg.table.sectors.len();
    let columns = agg.table.uses.len();
    // Charge dense solves on the reduced axes only, allowing many-to-one maps.
    check_work(
        size.saturating_pow(2)
            .saturating_mul(
                size.saturating_add(columns.saturating_mul(2))
                    .saturating_add(k.saturating_mul(14)),
            )
            .saturating_add(
                size.saturating_mul(columns)
                    .saturating_mul(k)
                    .saturating_mul(48),
            ),
        "footprint tables",
    )?;
    let fit = baseline(&agg.table.national()?)?;
    let mut accounts = Vec::with_capacity(k);
    let active = table
        .transactions
        .iter()
        .zip(&table.demand)
        .map(|(row, d)| row.iter().chain(d).any(|&v| v > 0.))
        .collect::<Vec<_>>();
    for sat in satellites {
        check_row(&sat.production, n, "production flow", true)?;
        check_row(&sat.direct, m, "direct final-use flow", true)?;
        if sat.unit.trim().is_empty()
            || sat
                .production
                .iter()
                .zip(&active)
                .any(|(v, on)| !*on && *v != 0.)
        {
            return Err(invalid(
                "satellite accounts require units and zero production flows for inactive sectors",
            ));
        }
        accounts.push(Satellite {
            name: sat.name.clone(),
            unit: sat.unit.clone(),
            production: grouped(&sat.production, &agg.sector_index, size)?,
            direct: grouped(&sat.direct, &agg.use_index, columns)?,
        });
    }
    let shock = if let Some(rows) = shock {
        if rows.len() != n {
            return Err(invalid(
                "demand shock must match the original demand matrix",
            ));
        }
        for ((row, old), on) in rows.iter().zip(&table.demand).zip(active) {
            check_row(row, m, "demand shock", true)?;
            if row
                .iter()
                .zip(old)
                .any(|(d, x)| (!on && *d != 0.) || x + d < 0. || !(x + d).is_finite())
            {
                return Err(invalid(
                    "demand changes require active suppliers and finite nonnegative final purchases",
                ));
            }
        }
        Some(aggregate_matrix(rows, &agg.sector_index, &agg.use_index)?)
    } else {
        None
    };
    Ok(Period {
        table: agg.table,
        satellites: accounts,
        output: fit.output,
        inverse: fit.inverse,
        shock,
    })
}

fn permutation<K: Ord>(reference: &[K], keys: &[K]) -> Result<Vec<usize>> {
    if reference.len() != keys.len() {
        return Err(invalid("footprint comparison axes differ"));
    }
    let lookup = keys
        .iter()
        .enumerate()
        .map(|(i, v)| (v, i))
        .collect::<BTreeMap<_, _>>();
    reference
        .iter()
        .map(|label| {
            lookup
                .get(label)
                .copied()
                .ok_or_else(|| invalid("missing comparable sector, use or indicator and unit"))
        })
        .collect()
}

fn indicator_keys(period: &Period) -> Vec<(&str, &str)> {
    period
        .satellites
        .iter()
        .map(|s| (s.name.as_str(), s.unit.as_str()))
        .collect()
}

fn align(base: &Period, later: &mut Period) -> Result<()> {
    let a = &base.table.metadata;
    let b = &later.table.metadata;
    if a.year >= b.year
        || a.unit != b.unit
        || a.valuation != b.valuation
        || a.region != b.region
        || a.final_demand_label != b.final_demand_label
        || a.primary_input_label != b.primary_input_label
    {
        return Err(invalid(
            "footprint comparison needs ordered years and matching monetary accounts",
        ));
    }
    let rows = permutation(&base.table.sectors, &later.table.sectors)?;
    let cols = permutation(&base.table.uses, &later.table.uses)?;
    let names = permutation(&indicator_keys(base), &indicator_keys(later))?;
    later.output = rows.iter().map(|&i| later.output[i]).collect();
    later.inverse = DMatrix::from_fn(rows.len(), rows.len(), |i, j| {
        later.inverse[(rows[i], rows[j])]
    });
    later.table.demand = rows
        .iter()
        .map(|&i| cols.iter().map(|&j| later.table.demand[i][j]).collect())
        .collect();
    later.satellites = names
        .iter()
        .map(|&i| {
            let sat = &later.satellites[i];
            Satellite {
                name: sat.name.clone(),
                unit: sat.unit.clone(),
                production: rows.iter().map(|&r| sat.production[r]).collect(),
                direct: cols.iter().map(|&j| sat.direct[j]).collect(),
            }
        })
        .collect();
    Ok(())
}

fn intensity(sat: &Satellite, period: &Period) -> Result<Vec<f64>> {
    sat.production
        .iter()
        .zip(&period.output)
        .map(|(&v, &x)| {
            if x == 0. {
                if v != 0. {
                    return Err(invalid("nonzero satellite flow on inactive output"));
                }
                return Ok(0.);
            }
            ensure_finite_computation(v / x, "nonfinite production intensity")
        })
        .collect()
}

fn multiplier(rate: &[f64], p: &Period) -> Result<Vec<f64>> {
    (0..rate.len())
        .map(|j| neumaier_sum(rate.iter().enumerate().map(|(i, v)| v * p.inverse[(i, j)])))
        .collect()
}

fn columns(matrix: &[Vec<f64>]) -> Result<Vec<f64>> {
    (0..matrix[0].len())
        .map(|j| neumaier_sum(matrix.iter().map(|row| row[j])))
        .collect()
}

fn path(
    base: &Period,
    later: &Period,
    index: usize,
    changed: &[FootprintFactor],
) -> Result<Vec<f64>> {
    use FootprintFactor::*;
    let select = |factor| {
        if changed.contains(&factor) {
            later
        } else {
            base
        }
    };
    let s = select(Intensity);
    let rates = intensity(&s.satellites[index], s)?;
    let mult = multiplier(&rates, select(Technology))?;
    if !changed
        .iter()
        .any(|f| matches!(f, Level | Destination | Mix))
    {
        let demand = &select(FinalDemand).table.demand;
        return (0..demand[0].len())
            .map(|j| neumaier_sum(demand.iter().zip(&mult).map(|(row, c)| row[j] * c)))
            .collect();
    }
    let mix = &select(Mix).table.demand;
    let mix_totals = columns(mix)?;
    let destination = columns(&select(Destination).table.demand)?;
    let spending = total(&columns(&select(Level).table.demand)?)?;
    let overall = total(&destination)?;
    if mix_totals.contains(&0.) || destination.contains(&0.) {
        return Err(invalid(
            "splitting demand requires positive expenditure in each use",
        ));
    }
    (0..destination.len())
        .map(|j| {
            let amount = spending * (destination[j] / overall);
            neumaier_sum(
                mix.iter()
                    .zip(&mult)
                    .map(|(row, c)| c * (row[j] / mix_totals[j]) * amount),
            )
        })
        .collect()
}

fn attribute(
    base: &Period,
    later: &Period,
    index: usize,
    factors: &[FootprintFactor],
) -> Result<FootprintChange> {
    let start = path(base, later, index, &[])?;
    let m = start.len();
    let mut effects = vec![vec![0.; m]; factors.len()];
    let end = path(later, later, index, &[])?;
    for reverse in [false, true] {
        let mut prior = start.clone();
        let mut switched = vec![];
        for i in 0..factors.len() {
            let pos = if reverse { factors.len() - 1 - i } else { i };
            switched.push(factors[pos]);
            let next = path(base, later, index, &switched)?;
            for ((v, &x), &y) in effects[pos].iter_mut().zip(&prior).zip(&next) {
                *v += 0.5 * (y - x);
            }
            prior = next;
        }
    }
    let totals = effects
        .iter()
        .map(|r| total(r))
        .collect::<Result<Vec<_>>>()?;
    let direct = later.satellites[index]
        .direct
        .iter()
        .zip(&base.satellites[index].direct)
        .map(|(y, x)| y - x)
        .collect::<Vec<_>>();
    let mut change = vec![];
    let mut residual = vec![];
    for j in 0..m {
        let d = neumaier_sum([end[j], -start[j], direct[j]])?;
        let mut parts = effects.iter().map(|v| v[j]).collect::<Vec<_>>();
        parts.push(direct[j]);
        residual.push(verify(d, &parts, start[j].abs().max(end[j].abs()))?);
        change.push(d);
    }
    Ok(FootprintChange {
        year: later.table.metadata.year,
        factors: factors.to_vec(),
        change,
        effects,
        totals,
        direct,
        residual,
    })
}

fn requirements(p: &Period, demand: &[Vec<f64>]) -> Result<Vec<Vec<f64>>> {
    let (n, m) = (demand.len(), demand[0].len());
    (0..n)
        .map(|i| {
            (0..m)
                .map(|j| {
                    neumaier_sum(
                        demand
                            .iter()
                            .enumerate()
                            .map(|(k, row)| p.inverse[(i, k)] * row[j]),
                    )
                })
                .collect()
        })
        .collect()
}

struct Axes {
    sectors: Vec<usize>,
    uses: Vec<usize>,
    industries: Vec<usize>,
    regions: Vec<String>,
    labels: Vec<String>,
}

fn axes(t: &RegionalTable) -> Result<Axes> {
    let regions = t.regions();
    let map = regions
        .iter()
        .enumerate()
        .map(|(i, r)| (r, i))
        .collect::<BTreeMap<_, _>>();
    let find = |r: &String| {
        map.get(r)
            .copied()
            .ok_or_else(|| invalid("unknown final-use region"))
    };
    let sectors = t
        .sectors
        .iter()
        .map(|s| find(&s.region))
        .collect::<Result<_>>()?;
    let uses = t
        .uses
        .iter()
        .map(|s| find(&s.region))
        .collect::<Result<_>>()?;
    let mut labels = vec![];
    let mut unique = BTreeMap::new();
    let industries = t
        .sectors
        .iter()
        .map(|s| {
            *unique.entry(&s.industry).or_insert_with(|| {
                labels.push(s.industry.clone());
                labels.len() - 1
            })
        })
        .collect();
    Ok(Axes {
        sectors,
        uses,
        industries,
        regions,
        labels,
    })
}

fn account(
    p: &Period,
    a: &Axes,
    sat: &Satellite,
    required: &[Vec<f64>],
    response: Option<&[Vec<f64>]>,
) -> Result<SatelliteFit> {
    let intensities = intensity(sat, p)?;
    let multipliers = multiplier(&intensities, p)?;
    let direct_intensities = columns(&p.table.demand)?
        .iter()
        .zip(&sat.direct)
        .map(|(&x, &v)| {
            if x == 0. {
                Ok(None)
            } else {
                ensure_finite_computation(v / x, "nonfinite direct intensity").map(Some)
            }
        })
        .collect::<Result<_>>()?;
    let scaled = |rates: &[f64], matrix: &[Vec<f64>]| -> Result<Vec<Vec<f64>>> {
        matrix
            .iter()
            .zip(rates)
            .map(|(row, c)| {
                row.iter()
                    .map(|v| ensure_finite_computation(c * v, "nonfinite embodied flow"))
                    .collect()
            })
            .collect()
    };
    let embodied = scaled(&intensities, required)?;
    let by_product = scaled(&multipliers, &p.table.demand)?;
    let scale = crate::max_abs(&sat.production).max(crate::max_abs(&sat.direct));
    for (&value, row) in sat.production.iter().zip(&embodied) {
        verify(value, row, scale)?;
    }
    let mut consumption_by_use = columns(&embodied)?;
    for ((v, alternative), direct) in consumption_by_use
        .iter_mut()
        .zip(columns(&by_product)?)
        .zip(&sat.direct)
    {
        verify(*v, &[alternative], scale)?;
        *v += direct;
    }
    let industry = by_product
        .iter()
        .map(|row| total(row))
        .collect::<Result<Vec<_>>>()?;
    let consumption_by_industry = grouped(&industry, &a.industries, a.labels.len())?;
    let production_by_industry = grouped(&sat.production, &a.industries, a.labels.len())?;
    let r = a.regions.len();
    let mut territorial = grouped(&sat.production, &a.sectors, r)?;
    for (v, direct) in territorial
        .iter_mut()
        .zip(grouped(&sat.direct, &a.uses, r)?)
    {
        *v += direct;
    }
    let consumption = grouped(&consumption_by_use, &a.uses, r)?;
    let production_total = total(&sat.production)?;
    let direct_total = total(&sat.direct)?;
    let consumption_total = total(&consumption)?;
    verify(consumption_total, &[production_total, direct_total], scale)?;
    verify(consumption_total, &territorial, scale)?;
    let (impact, impact_by_use, impact_by_sector) = if let Some(matrix) = response {
        let flows = scaled(&intensities, matrix)?;
        let by_use = columns(&flows)?;
        let by_sector = flows.iter().map(|r| total(r)).collect::<Result<Vec<_>>>()?;
        let change = total(&by_use)?;
        verify(change, &by_sector, crate::max_abs(&by_use))?;
        (Some(change), Some(by_use), Some(by_sector))
    } else {
        (None, None, None)
    };
    Ok(SatelliteFit {
        name: sat.name.clone(),
        unit: sat.unit.clone(),
        production: sat.production.clone(),
        direct: sat.direct.clone(),
        intensities,
        direct_intensities,
        multipliers,
        embodied,
        by_product,
        consumption_by_use,
        production_by_industry,
        consumption_by_industry,
        territorial,
        consumption,
        production_total,
        direct_total,
        consumption_total,
        impact,
        impact_by_use,
        impact_by_sector,
        change: None,
    })
}

/// Calculate physical footprints and polar contributions on a multi-region table.
///
/// # Arguments
///
/// * `spec` - [`crate::FootprintSpec`] pairs a balanced monetary table with one
///   or more named physical indicators. For each indicator, give signed
///   production totals in supplier order and direct physical use in
///   final-use column order, both in the same physical unit. Optional
///   label maps aggregate flows before intensities are computed. Express
///   any demand shock as monetary changes in the original supplier-by-use
///   matrix. This leaves direct flows fixed. For attribution, supply a
///   later period with matching indicators and units, plus an optional
///   order for switching factors.
///
/// # Returns
///
/// A [`FootprintFit`] with the aggregated monetary table and one account
/// per satellite in request order. Each indicator keeps its own physical
/// unit. Demand impacts appear only for a supplied shock. Changes between
/// years require a later account and include a separate direct-use term.
///
/// # References
///
/// * Stadler (2021), [Pymrio – A Python Based Multi-Regional Input-Output
///   Analysis Toolbox](https://doi.org/10.5334/jors.251). See the
///   [account equations](https://pymrio.readthedocs.io/en/latest/math.html)
///   for production and consumption perspectives.
/// * Dietzenbacher and Los (1998), [Structural Decomposition Techniques:
///   Sense and Sensitivity](https://doi.org/10.1080/09535319800000023).
///   This application switches embodied factors in opposite orders and
///   records direct final-use changes separately.
///
/// # Errors
///
/// Rejects unbalanced monetary accounts, incompatible years or units, invalid
/// shapes, unsupported inactive flows and unreconciled or nonfinite results.
pub fn footprint(spec: &FootprintSpec) -> Result<FootprintFit> {
    use FootprintFactor::*;
    let factors = spec
        .factors
        .as_deref()
        .unwrap_or(&[Intensity, Technology, FinalDemand]);
    let selected = factors.iter().copied().collect::<BTreeSet<_>>();
    if (spec.current.is_none() && spec.factors.is_some())
        || selected.len() != factors.len()
        || (selected != BTreeSet::from([Intensity, Technology, FinalDemand])
            && selected != BTreeSet::from([Intensity, Technology, Level, Mix, Destination]))
    {
        return Err(invalid(
            "footprint factors require a comparison, intensity, technology and complete demand switches",
        ));
    }
    let base = prepare(
        spec,
        &spec.table,
        &spec.satellites,
        spec.demand_shock.as_deref(),
    )?;
    let axes = axes(&base.table)?;
    let current = if let Some(next) = &spec.current {
        let mut p = prepare(spec, &next.table, &next.satellites, None)?;
        align(&base, &mut p)?;
        Some(p)
    } else {
        None
    };
    let required = requirements(&base, &base.table.demand)?;
    let response = base
        .shock
        .as_ref()
        .map(|s| requirements(&base, s))
        .transpose()?;
    let mut accounts = Vec::with_capacity(base.satellites.len());
    for (i, sat) in base.satellites.iter().enumerate() {
        let mut fit = account(&base, &axes, sat, &required, response.as_deref())?;
        if let Some(later) = &current {
            fit.change = Some(attribute(&base, later, i, factors)?);
        }
        accounts.push(fit);
    }
    Ok(FootprintFit {
        table: base.table,
        regions: axes.regions,
        industries: axes.labels,
        accounts,
    })
}
