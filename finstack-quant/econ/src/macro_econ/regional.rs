//! Multi-region input-output accounts, aggregation and bilateral flows.
//! Mappings act on the original keys before coefficient estimation. Trade
//! totals omit domestic sales even though the regional blocks retain them.

use crate::{
    Extraction, ExtractionMode, FinalUse, IoFit, IoSector, RegionalTable, check_names, check_work,
    check_workspace, leontief,
};
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Extraction of productive sectors in one or more regions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionExtraction {
    /// Distinct region labels after aggregation. Each must have positive output.
    pub regions: Vec<String>,
    /// Direction of intermediate links affected and treatment of final sales.
    pub mode: ExtractionMode,
    /// Fraction removed in (0, 1]. Complete removal requires one.
    pub share: f64,
}

/// Region-by-industry accounts in a common monetary unit.
/// Maps combine monetary flows before the national and regional solves.
/// Keep both maps absent to retain the exact original sector keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionalSpec {
    /// Supplier rows, intermediate purchasers and destination-by-category final demand.
    pub table: RegionalTable,
    /// Optional original region to group label, applied once to both producers and users.
    /// Unmapped labels remain unchanged. Unknown sources and blank targets fail.
    pub region_map: Option<BTreeMap<String, String>>,
    /// Optional original industry to group label, applied once across all regions.
    /// Unmapped labels remain unchanged. Unknown sources and blank targets fail.
    pub industry_map: Option<BTreeMap<String, String>>,
    /// Optional extraction experiment on the mapped production regions.
    /// The remaining outputs describe the original mapped economy.
    pub extraction: Option<RegionExtraction>,
}

/// Submatrices for one ordered region pair, including domestic transactions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionalBlock {
    /// Origin of production and supplying industries.
    pub source: String,
    /// Purchasing region for industry inputs and final consumption.
    pub destination: String,
    /// Supplier row indexes into the returned table's sectors.
    pub supplier_indices: Vec<usize>,
    /// Purchaser column indexes into the returned table's sectors.
    pub purchaser_indices: Vec<usize>,
    /// Final-use column indexes into the returned table's uses.
    pub use_indices: Vec<usize>,
    /// Intermediate sales by supplier and purchaser, in table units.
    pub transactions: Vec<Vec<f64>>,
    /// Final sales by supplier and destination category, in table units.
    pub demand: Vec<Vec<f64>>,
    /// Intermediate inputs per unit of each purchasing industry's gross output.
    pub technical: Vec<Vec<f64>>,
    /// Intermediate sales per unit of each supplying industry's gross output.
    pub allocation: Vec<Vec<f64>>,
    /// Requirements block of the global Leontief inverse, including indirect paths via other regions.
    pub leontief_inverse: Vec<Vec<f64>>,
    /// Allocation block of the global Ghosh inverse in the same axis order.
    pub ghosh_inverse: Vec<Vec<f64>>,
}

/// Balanced regional flows and their production implications.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionalFit {
    /// Flow table after both mappings, preserving first occurrence of each distinct label pair.
    pub table: RegionalTable,
    /// Order of the trade axes and totals, from first occurrence among producers.
    pub regions: Vec<String>,
    /// Global system in returned sector order, including any extraction losses.
    pub accounts: IoFit,
    /// All ordered region pairs in source-major order, with domestic blocks included.
    pub blocks: Vec<RegionalBlock>,
    /// Intermediate exports from each row region to each column region, zero diagonal.
    pub intermediate_trade: Vec<Vec<f64>>,
    /// Final exports from each row region to each column region, zero diagonal.
    pub final_trade: Vec<Vec<f64>>,
    /// Combined bilateral exports, excluding domestic sales.
    pub trade: Vec<Vec<f64>>,
    /// Foreign sales of each producing region, in table monetary units.
    pub exports: Vec<f64>,
    /// Foreign purchases of each using region, in table monetary units.
    pub imports: Vec<f64>,
}

pub(crate) struct Aggregation {
    pub(crate) table: RegionalTable,
    pub(crate) sector_index: Vec<usize>,
    pub(crate) use_index: Vec<usize>,
}

fn check_map(map: Option<&BTreeMap<String, String>>, labels: BTreeSet<&str>) -> Result<()> {
    if let Some(map) = map {
        for (source, target) in map {
            if !labels.contains(source.as_str())
                || target.trim().is_empty()
                || target.trim() != target
            {
                return Err(Error::Validation(format!(
                    "invalid regional map entry {source:?} to {target:?}"
                )));
            }
        }
    }
    Ok(())
}

fn group<'a>(name: &'a str, map: Option<&'a BTreeMap<String, String>>) -> &'a str {
    map.and_then(|m| m.get(name)).map_or(name, String::as_str)
}

fn extent(index: &[usize]) -> Result<usize> {
    match index.iter().max() {
        Some(&last) if last < index.len() => Ok(last + 1),
        _ => Err(Error::Validation(
            "invalid regional aggregation index".into(),
        )),
    }
}

fn totals(sums: &[NeumaierAccumulator]) -> Result<Vec<f64>> {
    sums.iter().map(NeumaierAccumulator::get_total).collect()
}

pub(crate) fn aggregate_matrix(
    data: &[Vec<f64>],
    row_index: &[usize],
    col_index: &[usize],
) -> Result<Vec<Vec<f64>>> {
    if data.len() != row_index.len() || data.iter().any(|row| row.len() != col_index.len()) {
        return Err(Error::Validation(
            "regional flow and aggregation dimensions disagree".into(),
        ));
    }
    let n = extent(row_index)?;
    let m = extent(col_index)?;
    check_workspace(
        n.saturating_mul(m)
            .saturating_add(row_index.len().saturating_mul(10))
            .saturating_add(m.saturating_mul(4)),
    )?;
    // Keep only a single destination row of compensated sums live at once.
    let mut sources = vec![Vec::new(); n];
    for (row, &i) in data.iter().zip(row_index) {
        sources[i].push(row);
    }
    let mut result = Vec::with_capacity(n);
    for rows in sources {
        let mut sums = vec![NeumaierAccumulator::new(); m];
        for row in rows {
            for (&amount, &j) in row.iter().zip(col_index) {
                sums[j].add(amount)?;
            }
        }
        result.push(totals(&sums)?);
    }
    Ok(result)
}

fn aggregate_margin(values: Option<&[f64]>, index: &[usize]) -> Result<Option<Vec<f64>>> {
    let Some(values) = values else {
        return Ok(None);
    };
    if values.len() != index.len() {
        return Err(Error::Validation("regional margin has wrong length".into()));
    }
    let mut sums = vec![NeumaierAccumulator::new(); extent(index)?];
    for (&x, &i) in values.iter().zip(index) {
        sums[i].add(x)?;
    }
    totals(&sums).map(Some)
}

pub(crate) fn aggregate(
    table: &RegionalTable,
    region_map: Option<&BTreeMap<String, String>>,
    industry_map: Option<&BTreeMap<String, String>>,
) -> Result<Aggregation> {
    // Validate both sector margins before opposite imbalances could cancel.
    let crate::IoSpec {
        output,
        value_added,
        ..
    } = table.national()?;
    let mut grouped = aggregate_raw(table, region_map, industry_map)?;
    if table.output.is_none() {
        grouped.table.output = aggregate_margin(output.as_deref(), &grouped.sector_index)?;
    }
    if table.value_added.is_none() {
        grouped.table.value_added =
            aggregate_margin(value_added.as_deref(), &grouped.sector_index)?;
    }
    Ok(grouped)
}

// Reader-only path for pre-balance source rows. A parent destination may
// already have the consolidated label before producer codes are mapped.
pub(crate) fn aggregate_raw(
    table: &RegionalTable,
    region_map: Option<&BTreeMap<String, String>>,
    industry_map: Option<&BTreeMap<String, String>>,
) -> Result<Aggregation> {
    let n = table.sectors.len();
    let m = table.uses.len();
    // One mapped name may be replicated across many distinct keys. Reserve
    // its bytes before cloning any axes, including escaped sector labels.
    let label_bytes = table
        .sectors
        .iter()
        .map(|s| {
            group(&s.region, region_map)
                .len()
                .saturating_add(group(&s.industry, industry_map).len())
        })
        .chain(table.uses.iter().map(|u| {
            group(&u.region, region_map)
                .len()
                .saturating_add(u.category.len())
        }))
        .fold(0usize, usize::saturating_add);
    check_work(
        n.saturating_mul(n.saturating_add(m)),
        "regional aggregation",
    )?;
    check_workspace(
        n.saturating_mul(n.saturating_add(m))
            .saturating_mul(2)
            .saturating_add(n.saturating_add(m).saturating_mul(64))
            .saturating_add(label_bytes),
    )?;
    check_map(
        region_map,
        table
            .sectors
            .iter()
            .map(|s| s.region.as_str())
            .chain(table.uses.iter().map(|u| u.region.as_str()))
            .collect(),
    )?;
    check_map(
        industry_map,
        table.sectors.iter().map(|s| s.industry.as_str()).collect(),
    )?;

    let mut sector_keys = BTreeMap::new();
    let mut sectors = Vec::new();
    let mut sector_index = Vec::with_capacity(n);
    for s in &table.sectors {
        let region = group(&s.region, region_map);
        let industry = group(&s.industry, industry_map);
        let i = sector_keys.entry((region, industry)).or_insert_with(|| {
            sectors.push(IoSector {
                region: region.into(),
                industry: industry.into(),
            });
            sectors.len() - 1
        });
        sector_index.push(*i);
    }
    let mut use_keys = BTreeMap::new();
    let mut uses = Vec::new();
    let mut use_index = Vec::with_capacity(m);
    for u in &table.uses {
        let region = group(&u.region, region_map);
        let category = u.category.as_str();
        let j = use_keys.entry((region, category)).or_insert_with(|| {
            uses.push(FinalUse {
                region: region.into(),
                category: category.into(),
            });
            uses.len() - 1
        });
        use_index.push(*j);
    }
    let result = RegionalTable {
        sectors,
        uses,
        transactions: aggregate_matrix(&table.transactions, &sector_index, &sector_index)?,
        demand: aggregate_matrix(&table.demand, &sector_index, &use_index)?,
        output: aggregate_margin(table.output.as_deref(), &sector_index)?,
        value_added: aggregate_margin(table.value_added.as_deref(), &sector_index)?,
        metadata: table.metadata.clone(),
    };
    Ok(Aggregation {
        table: result,
        sector_index,
        use_index,
    })
}

fn extraction(
    request: &RegionExtraction,
    table: &RegionalTable,
    national: &crate::IoSpec,
) -> Result<Extraction> {
    check_names(&request.regions, false)?;
    let mut sectors = Vec::new();
    for region in &request.regions {
        let start = sectors.len();
        for (i, s) in table.sectors.iter().enumerate() {
            if s.region == *region
                && (national.final_demand[i] > 0. || table.transactions[i].iter().any(|v| *v > 0.))
            {
                sectors.push(national.sectors[i].clone());
            }
        }
        if start == sectors.len() {
            return Err(Error::Validation(format!(
                "unknown or inactive extraction region {region:?}"
            )));
        }
    }
    Ok(Extraction {
        sectors,
        mode: request.mode,
        share: request.share,
    })
}

fn submatrix(x: &[Vec<f64>], rows: &[usize], cols: &[usize]) -> Vec<Vec<f64>> {
    rows.iter()
        .map(|&i| cols.iter().map(|&j| x[i][j]).collect())
        .collect()
}

/// Aggregate industrial flows, solve the global system and partition it by trading partner.
///
/// Apply mappings to original labels exactly once. Collapse identical region-industry
/// pairs and identical destination-category pairs before computing coefficients.
/// Each cross-border sale appears once in exports and once in imports. Domestic
/// flows remain visible in the diagonal blocks. Extraction removes producer links
/// and final sales by origin under the national extraction convention.
///
/// # Arguments
///
/// * `spec` - [`crate::RegionalSpec`] uses one ordered list of region–industry
///   pairs on both axes of the square transaction matrix. Give each supplier
///   one final-sales amount per destination–category pair in the same
///   monetary units. Optional region and industry maps combine flows once
///   before calculating coefficients. Unlisted labels stay unchanged.
///   For extraction, name producing regions after mapping, choose which
///   links to remove and express the removal share as a fraction in (0, 1].
///
/// # Returns
///
/// A [`RegionalFit`] with the mapped table, global accounts and one block
/// for every ordered region pair. The rows of each trade matrix are origins.
/// The diagonal is zero even when the corresponding domestic block has flows.
///
/// # References
///
/// Miller and Blair (2022), [Input–Output Analysis: Foundations and
/// Extensions](https://doi.org/10.1017/9781108676212), third edition,
/// for interregional requirements and the propagation of final demand
/// across producing regions.
///
/// # Errors
///
/// Rejects inconsistent margins or labels, invalid maps, missing or inactive
/// extraction regions, unsupported removal shares, unproductive systems,
/// oversized allocations and nonfinite results.
pub fn regional(spec: &RegionalSpec) -> Result<RegionalFit> {
    let table = aggregate(
        &spec.table,
        spec.region_map.as_ref(),
        spec.industry_map.as_ref(),
    )?
    .table;
    let regions = table.regions();
    let r = regions.len();
    let n = table.sectors.len();
    let m = table.uses.len();
    let labels = regions
        .iter()
        .fold(0usize, |count, name| count.saturating_add(name.len()));
    check_workspace(
        n.saturating_mul(n.saturating_add(m))
            .saturating_mul(40)
            .saturating_add(n.saturating_add(m).saturating_mul(128))
            .saturating_add(r.saturating_mul(r).saturating_mul(96))
            .saturating_add(r.saturating_mul(labels)),
    )?;
    check_work(n.saturating_pow(3), "regional production model")?;
    let mut national = table.national()?;
    national.extraction = spec
        .extraction
        .as_ref()
        .map(|x| extraction(x, &table, &national))
        .transpose()?;
    let accounts = leontief(&national)?;
    let sectors: Vec<Vec<usize>> = regions
        .iter()
        .map(|name| {
            table
                .sectors
                .iter()
                .enumerate()
                .filter_map(|(i, s)| (&s.region == name).then_some(i))
                .collect()
        })
        .collect();
    let uses: Vec<Vec<usize>> = regions
        .iter()
        .map(|name| {
            table
                .uses
                .iter()
                .enumerate()
                .filter_map(|(i, u)| (&u.region == name).then_some(i))
                .collect()
        })
        .collect();
    let mut intermediate_trade = vec![vec![0.; r]; r];
    let mut final_trade = intermediate_trade.clone();
    let mut trade = intermediate_trade.clone();
    let mut blocks = Vec::with_capacity(r * r);
    for (i, rows) in sectors.iter().enumerate() {
        for (j, cols) in sectors.iter().enumerate() {
            let transactions = submatrix(&table.transactions, rows, cols);
            let demand = submatrix(&table.demand, rows, &uses[j]);
            if i != j {
                intermediate_trade[i][j] = neumaier_sum(transactions.iter().flatten().copied())?;
                final_trade[i][j] = neumaier_sum(demand.iter().flatten().copied())?;
                trade[i][j] = neumaier_sum([intermediate_trade[i][j], final_trade[i][j]])?;
            }
            blocks.push(RegionalBlock {
                source: regions[i].clone(),
                destination: regions[j].clone(),
                supplier_indices: rows.clone(),
                purchaser_indices: cols.clone(),
                use_indices: uses[j].clone(),
                transactions,
                demand,
                technical: submatrix(&accounts.technical, rows, cols),
                allocation: submatrix(&accounts.allocation, rows, cols),
                leontief_inverse: submatrix(&accounts.leontief_inverse, rows, cols),
                ghosh_inverse: submatrix(&accounts.ghosh_inverse, rows, cols),
            });
        }
    }
    let exports = trade
        .iter()
        .map(|row| neumaier_sum(row.iter().copied()))
        .collect::<Result<_>>()?;
    let imports = (0..r)
        .map(|j| neumaier_sum(trade.iter().map(|row| row[j])))
        .collect::<Result<_>>()?;
    Ok(RegionalFit {
        table,
        regions,
        accounts,
        blocks,
        intermediate_trade,
        final_trade,
        trade,
        exports,
        imports,
    })
}
