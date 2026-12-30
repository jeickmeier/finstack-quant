//! Koopman, Wang and Wei (2012), gross-export decomposition, equation (36).
//! Use separate global and domestic requirements to distinguish foreign
//! content, returned value and repeated border crossings.

use super::input_output::{Baseline, baseline};
use crate::{IoMetadata, IoSpec, RegionalTable, check_work, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A balanced multi-region production network and one exporting economy.
/// Include domestic and cross-border transactions in the same table.
/// The selected producer region defines home for tracking value that
/// returns through intermediate purchases or foreign final goods.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueChainSpec {
    /// Supplier rows, purchaser columns and final sales by destination and use.
    pub table: RegionalTable,
    /// Exact production region label. A region with zero exports is allowed.
    pub exporter: String,
}

/// Contributions in table units for a single exporting industry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueChainSector {
    /// Industry label within the selected exporting region.
    pub industry: String,
    /// Industry sales to foreign producers and foreign final users combined.
    pub gross_exports: f64,
    /// Foreign content of these exports, including foreign double counting.
    pub vs: f64,
    /// Home value first crossing the border here and embodied in foreign exports.
    pub vs1: f64,
    /// Domestic content including returned and repeated domestic value.
    pub domestic_content: f64,
    /// Home value added ultimately absorbed abroad, excluding returned value.
    pub dva: f64,
    /// Domestic value added returned for home absorption.
    pub rdv: f64,
    /// Foreign value added excluding foreign double counting.
    pub fva: f64,
    /// Domestic and foreign pure double counting.
    pub pdc: f64,
    /// Contributions to the nine terms in the order of [`ValueChainFit::terms`].
    pub terms: [f64; 9],
}

/// Vertical specialization and the nine-term decomposition of gross exports.
/// Values are in table units. Shares are decimal fractions or absent for zero exports.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueChainFit {
    /// Exporting region selected by the caller.
    pub exporter: String,
    /// Table units, valuation basis, source and reporting year.
    pub metadata: IoMetadata,
    /// Intermediate and final exports of this region.
    pub gross_exports: f64,
    /// Cross-border sales summed over all regions.
    pub world_exports: f64,
    /// Backward vertical specialization, foreign content including term nine.
    pub vs: f64,
    /// Forward specialization, domestic content embodied in other regions' exports.
    pub vs1: f64,
    /// Domestic content of exports, including returned value and term six.
    pub domestic_content: f64,
    /// Foreign content per unit of exporter gross sales abroad, absent for zero exports.
    pub vs_share: Option<f64>,
    /// Forward specialization divided by exporter gross exports, absent for zero exports.
    pub vs1_share: Option<f64>,
    /// Domestic share of exporter gross exports, absent for zero exports.
    pub dc_share: Option<f64>,
    /// Sum of the two specialization shares. Can exceed one and is absent for zero exports.
    pub participation: Option<f64>,
    /// Domestic value absorbed abroad, terms one through three.
    pub dva: f64,
    /// Domestic value returning for local absorption, terms four and five.
    pub rdv: f64,
    /// Foreign value added, terms seven and eight.
    pub fva: f64,
    /// Pure double counting, terms six and nine.
    pub pdc: f64,
    /// Domestic value absorbed abroad relative to exporter gross exports, absent at zero.
    pub vax_ratio: Option<f64>,
    /// KWW terms in equation (36) order. Domestic exports of finals, inputs
    /// absorbed by the importer and inputs absorbed by third regions, then
    /// domestic content returning via final and intermediate imports, domestic
    /// double counting, foreign value in final and intermediate exports, and
    /// foreign double counting.
    pub terms: [f64; 9],
    /// Export industries in input order. Each row reconciles to sector exports.
    pub by_sector: Vec<ValueChainSector>,
}

// Independent domestic production systems discard imported inputs, which
// consequently enter primary costs. Cross-border sales are exogenous uses.
struct Domestic {
    absorbed: DVector<f64>,
    exported: DVector<f64>,
    first: DVector<f64>,
    repeated: DVector<f64>,
}

fn domestic(
    spec: &ValueChainSpec,
    global: &Baseline,
    demand: &DVector<f64>,
    exports: &DVector<f64>,
    content: &DVector<f64>,
) -> Result<Domestic> {
    let table = &spec.table;
    let n = table.sectors.len();
    let mut result = Domestic {
        absorbed: DVector::zeros(n),
        exported: DVector::zeros(n),
        first: DVector::zeros(n),
        repeated: DVector::zeros(n),
    };
    for region in table.regions() {
        let ids: Vec<_> = (0..n)
            .filter(|&i| table.sectors[i].region == region && global.output[i] > 0.)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let local = IoSpec {
            sectors: ids
                .iter()
                .map(|&i| table.sectors[i].industry.clone())
                .collect(),
            transactions: ids
                .iter()
                .map(|&i| ids.iter().map(|&j| table.transactions[i][j]).collect())
                .collect(),
            final_demand: ids.iter().map(|&i| demand[i] + exports[i]).collect(),
            output: Some(ids.iter().map(|&i| global.output[i]).collect()),
            ..Default::default()
        };
        let l = baseline(&local)?.inverse;
        let vector =
            |v: &DVector<f64>| DVector::from_iterator(ids.len(), ids.iter().map(|&i| v[i]));
        let absorbed = &l * vector(demand);
        let exported = &l * vector(exports);
        for (j, &i) in ids.iter().enumerate() {
            result.absorbed[i] = absorbed[j];
            result.exported[i] = exported[j];
        }
        if region == spec.exporter {
            // v_s L_ss is domestic content before any border crossing.
            // v_s B_sf A_fs L_ss measures content that has already crossed.
            let rates = DVector::from_iterator(
                ids.len(),
                ids.iter()
                    .map(|&i| global.value_added[i] / global.output[i]),
            );
            let mut returned = DVector::zeros(ids.len());
            for (j, &i) in ids.iter().enumerate() {
                returned[j] = neumaier_sum(
                    (0..n)
                        .filter(|&k| table.sectors[k].region != region)
                        .map(|k| content[k] * global.technical[(k, i)]),
                )?;
            }
            let first = l.tr_mul(&rates);
            let repeated = l.tr_mul(&returned);
            for (j, &i) in ids.iter().enumerate() {
                result.first[i] = first[j];
                result.repeated[i] = repeated[j];
            }
        }
    }
    Ok(result)
}

fn reconcile(expected: f64, actual: f64) -> Result<()> {
    if !expected.is_finite()
        || !actual.is_finite()
        || (expected - actual).abs() > 1e-9 * expected.abs().max(actual.abs())
    {
        return Err(Error::Computation(format!(
            "Value-chain accounts do not reconcile: {expected} versus {actual}"
        )));
    }
    Ok(())
}

// The first five columns of demand isolate disjoint final destinations.
// The sixth collects foreign gross exports for the forward linkage.
struct Flows {
    demand: DMatrix<f64>,
    exports: DVector<f64>,
    local: DVector<f64>,
}

fn flows(spec: &ValueChainSpec) -> Result<Flows> {
    let table = &spec.table;
    let n = table.sectors.len();
    let mut demand = DMatrix::zeros(n, 6);
    let mut exports = DVector::zeros(n);
    let mut local = DVector::zeros(n);
    for (i, sector) in table.sectors.iter().enumerate() {
        let home = sector.region == spec.exporter;
        for (sale, destination) in table.demand[i].iter().zip(&table.uses) {
            let col = match (
                home,
                destination.region == sector.region,
                destination.region == spec.exporter,
            ) {
                (true, true, _) => 4,
                (true, false, _) => 0,
                (false, true, _) => 1,
                (false, false, true) => 3,
                (false, false, false) => 2,
            };
            demand[(i, col)] += *sale;
        }
        local[i] = demand[(i, if home { 4 } else { 1 })];
        let final_exports = if home {
            demand[(i, 0)]
        } else {
            demand[(i, 2)] + demand[(i, 3)]
        };
        exports[i] = neumaier_sum(
            table.transactions[i]
                .iter()
                .zip(&table.sectors)
                .filter(|(_, buyer)| buyer.region != sector.region)
                .map(|(z, _)| *z)
                .chain([final_exports]),
        )?;
        if !home {
            demand[(i, 5)] = exports[i];
        }
    }
    Ok(Flows {
        demand,
        exports,
        local,
    })
}

fn contributions(
    spec: &ValueChainSpec,
    global: &Baseline,
    flows: &Flows,
) -> Result<Vec<ValueChainSector>> {
    let table = &spec.table;
    let n = table.sectors.len();
    let mut home = DVector::zeros(n);
    let mut foreign = DVector::zeros(n);
    let mut partners = Vec::new();
    for (i, sector) in table.sectors.iter().enumerate() {
        let rate = if global.output[i] > 0. {
            global.value_added[i] / global.output[i]
        } else {
            0.
        };
        if sector.region == spec.exporter {
            home[i] = rate;
        } else {
            foreign[i] = rate;
            partners.push(i);
        }
    }
    let h = global.inverse.tr_mul(&home);
    let f = global.inverse.tr_mul(&foreign);
    let local = domestic(spec, global, &flows.local, &flows.exports, &h)?;
    let output = &global.inverse * &flows.demand;
    let mut rows = Vec::new();
    for (i, sector) in table
        .sectors
        .iter()
        .enumerate()
        .filter(|(_, s)| s.region == spec.exporter)
    {
        let exported = flows.exports[i];
        // B_sf = L_ss A_sf B_ff. Allocate domestic value by the first
        // exporting industry, including the initial crossing of content
        // that returns before a final export. A repeat crossing is T6.
        let input =
            |v: &[f64]| neumaier_sum(partners.iter().map(|&j| global.technical[(i, j)] * v[j]));
        let first = |col: usize| -> Result<f64> {
            Ok(local.first[i] * (flows.demand[(i, col)] + input(output.column(col).as_slice())?))
        };
        let terms = [
            first(0)?,
            first(1)?,
            first(2)?,
            first(3)?,
            local.first[i] * input(output.column(4).as_slice())?,
            local.repeated[i] * exported,
            f[i] * flows.demand[(i, 0)],
            f[i] * input(local.absorbed.as_slice())?,
            f[i] * input(local.exported.as_slice())?,
        ];
        let dva = neumaier_sum(terms[..3].iter().copied())?;
        let rdv = terms[3] + terms[4];
        let fva = terms[6] + terms[7];
        let pdc = terms[5] + terms[8];
        let domestic_content = h[i] * exported;
        let vs = f[i] * exported;
        let vs1 = first(5)?;
        reconcile(domestic_content, dva + rdv + terms[5])?;
        reconcile(vs, fva + terms[8])?;
        reconcile(exported, dva + rdv + fva + pdc)?;
        rows.push(ValueChainSector {
            industry: sector.industry.clone(),
            gross_exports: exported,
            vs,
            vs1,
            domestic_content,
            dva,
            rdv,
            fva,
            pdc,
            terms,
        });
    }
    let forward = neumaier_sum(partners.iter().map(|&i| h[i] * flows.exports[i]))?;
    reconcile(forward, neumaier_sum(rows.iter().map(|row| row.vs1))?)?;
    Ok(rows)
}

/// Measure vertical specialization and reconcile all nine gross-export terms.
///
/// Uses exporter-specific global requirements and separate domestic solves.
/// The decomposition follows the Koopman, Wang and Wei working paper,
/// equation (36). Sector rows identify the exporting industry at the first
/// crossing for domestic value added and at the current crossing for repeated
/// domestic content and all foreign content.
///
/// # Arguments
///
/// * `spec` - [`crate::ValueChainSpec`] selects one exporter by its exact
///   production-region label in balanced multi-region accounts. Supply
///   a square matrix of nonnegative sales between producer pairs and one
///   final-sales column per destination and use category, all in one
///   monetary unit. Destination regions distinguish exports from home
///   sales. Keep inactive industries on both axes with zero flows.
///   An exporter with no foreign sales has levels but no export shares.
///
/// # Returns
///
/// A [`ValueChainFit`] with exporter totals and one row per exporting
/// industry, including inactive industries. The nine components reconcile
/// to gross exports. With no exports the level results remain available
/// and all ratios using gross exports as denominator are absent.
///
/// # References
///
/// Koopman, Wang and Wei (2012), [Tracing Value-Added and Double Counting
/// in Gross Exports](https://www.nber.org/papers/w18579). The nine terms
/// use equation (36) in NBER working paper 18579.
///
/// # Errors
///
/// Rejects invalid or unbalanced accounts, unknown exporters, oversized
/// systems, nonproductive technology or failed export reconciliation.
pub fn value_chain(spec: &ValueChainSpec) -> Result<ValueChainFit> {
    let n = spec.table.sectors.len();
    let k = spec.table.uses.len();
    check_workspace(
        n.saturating_mul(
            n.saturating_mul(18)
                .saturating_add(144)
                .saturating_add(k.saturating_mul(2)),
        ),
    )?;
    check_work(
        n.saturating_pow(3)
            .saturating_mul(2)
            .saturating_add(n.saturating_mul(k)),
        "Global value chain",
    )?;
    if !spec
        .table
        .sectors
        .iter()
        .any(|sector| sector.region == spec.exporter)
    {
        return Err(Error::Validation("Unknown exporting region".into()));
    }
    let global = baseline(&spec.table.national()?)?;
    let flows = flows(spec)?;
    let by_sector = contributions(spec, &global, &flows)?;
    let sum = |get: fn(&ValueChainSector) -> f64| neumaier_sum(by_sector.iter().map(get));
    let gross_exports = sum(|row| row.gross_exports)?;
    let world_exports = neumaier_sum(flows.exports.iter().copied())?;
    let vs = sum(|row| row.vs)?;
    let vs1 = sum(|row| row.vs1)?;
    let domestic_content = sum(|row| row.domestic_content)?;
    let dva = sum(|row| row.dva)?;
    let rdv = sum(|row| row.rdv)?;
    let fva = sum(|row| row.fva)?;
    let pdc = sum(|row| row.pdc)?;
    let mut terms = [0.; 9];
    for (j, total) in terms.iter_mut().enumerate() {
        *total = neumaier_sum(by_sector.iter().map(|row| row.terms[j]))?;
    }
    reconcile(gross_exports, neumaier_sum(terms)?)?;
    reconcile(gross_exports, vs + domestic_content)?;
    let share = |amount: f64| -> Result<Option<f64>> {
        if gross_exports == 0. {
            return Ok(None);
        }
        Ok(Some(crate::ensure_finite_computation(
            amount / gross_exports,
            "Export share overflowed",
        )?))
    };
    Ok(ValueChainFit {
        exporter: spec.exporter.clone(),
        metadata: spec.table.metadata.clone(),
        gross_exports,
        world_exports,
        vs,
        vs1,
        domestic_content,
        vs_share: share(vs)?,
        vs1_share: share(vs1)?,
        dc_share: share(domestic_content)?,
        participation: share(vs + vs1)?,
        dva,
        rdv,
        fva,
        pdc,
        vax_ratio: share(dva)?,
        terms,
        by_sector,
    })
}
