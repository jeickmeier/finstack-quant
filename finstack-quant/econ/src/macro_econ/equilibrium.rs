//! Constant-returns CES production networks with one representative household.
//! Calibrate cost shares after separating benchmark profits. The household
//! receives profits and factor income under a fixed nominal GDP numeraire.

use super::{
    ces,
    input_output::{accounts, check_row},
};
use crate::{IoSpec, check_names, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{elementary::exp, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

/// How to split benchmark primary costs after removing profits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum NetworkFactors {
    /// Apply the same distribution across factor categories to each industry.
    Categories {
        /// Unique labels for the primary factors.
        names: Vec<String>,
        /// Nonnegative payment shares in factor order, summing to one within `1e-12`.
        shares: Vec<f64>,
    },
    /// Use observed payments in the table's monetary units.
    Payments {
        /// Unique factor labels in payment-column order, also used for endowment shocks.
        names: Vec<String>,
        /// One row per industry, one nonnegative payment per factor, excluding
        /// profits. Payments plus intermediate purchases must match production
        /// cost within a relative tolerance of `1e-11`.
        values: Vec<Vec<f64>>,
    },
}

/// Method for solving the inner system of log unit costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NetworkSolver {
    /// Sparse Newton updates using current intermediate cost shares.
    #[default]
    Newton,
    /// Damped cost iteration with weight 0.8 on the new log prices.
    FixedPoint,
}

/// CES calibration and simultaneous technology, supply and wedge shocks.
/// Benchmark sales divided by the gross markup give each industry’s costs.
/// Intermediate purchases are deducted before assigning the remaining cost
/// to primary factors. Every factor needs positive aggregate payments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkSpec {
    /// Balanced monetary accounts with positive sector outputs and total
    /// final expenditure. Leave demand, output-change, price, extraction
    /// and household-consumption scenarios unset.
    pub table: IoSpec,
    /// Nonnegative substitution elasticities in sector order. The default
    /// of one gives Cobb–Douglas shares.
    pub elasticity: Option<Vec<f64>>,
    /// Optional nonnegative elasticities within each industry's intermediate
    /// bundle. If omitted, intermediates and factors enter one common CES.
    pub intermediate_elasticity: Option<Vec<f64>>,
    /// Finite nonnegative elasticity of substitution among final goods.
    /// The default of one fixes household expenditure shares.
    #[serde(default = "unit")]
    pub household_elasticity: f64,
    /// Benchmark gross price over cost by sector, at least one. Default one.
    pub markups: Option<Vec<f64>>,
    /// Primary cost allocation. Omit for one economy-wide factor.
    pub factors: Option<NetworkFactors>,
    /// Natural log of shocked over benchmark productivity for each sector.
    /// Omission leaves all technologies at benchmark.
    pub productivity: Option<Vec<f64>>,
    /// Natural log changes in factor supplies, one per factor in allocation
    /// order. Omit for unchanged supplies.
    pub endowments: Option<Vec<f64>>,
    /// Natural log changes in gross markups by sector. Omit for benchmark
    /// markups. Counterfactual price-to-cost ratios below one imply subsidies.
    pub markup_shocks: Option<Vec<f64>>,
    /// Inner price method. Defaults to sparse Newton.
    #[serde(default)]
    pub solver: NetworkSolver,
    /// Maximum log market error, positive and at most 1e-4. Default 1e-10.
    #[serde(default = "tolerance")]
    pub tolerance: f64,
    /// Separate positive iteration limit for each loop. Default 200.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
    /// Set negative transactions and final sales to zero before calibration.
    /// Report every change. Reported totals must still balance. Default false.
    #[serde(default)]
    pub adjust_negative: bool,
}
fn unit() -> f64 {
    1.
}
fn tolerance() -> f64 {
    1e-10
}
fn iterations() -> usize {
    200
}

impl Default for NetworkSpec {
    fn default() -> Self {
        Self {
            table: IoSpec::default(),
            elasticity: None,
            intermediate_elasticity: None,
            household_elasticity: unit(),
            markups: None,
            factors: None,
            productivity: None,
            endowments: None,
            markup_shocks: None,
            solver: NetworkSolver::Newton,
            tolerance: tolerance(),
            max_iterations: iterations(),
            adjust_negative: false,
        }
    }
}

/// Negative input flow removed by explicit request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkAdjustment {
    /// Supplier label identifying the row of the removed negative flow.
    pub supplier: String,
    /// Intermediate user, absent for a final sale.
    pub purchaser: Option<String>,
    /// Signed original flow in benchmark monetary units, replaced by zero.
    pub original: f64,
}

/// Diagnostics for each accepted outer iterate including the initial wages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkIteration {
    /// Price updates used at these wages.
    pub price_iterations: usize,
    /// Maximum absolute log price equation discrepancy.
    pub price_error: f64,
    /// Maximum absolute log supply relative to factor demand.
    pub factor_error: f64,
    /// Maximum goods-market discrepancy relative to sector sales.
    pub goods_error: f64,
    /// Fraction of the proposed log wage update, zero at initialization.
    pub step: f64,
}

/// Market clearing results with nominal GDP fixed at benchmark final expenditure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NetworkFit {
    /// Industry order for all sector vectors.
    pub sectors: Vec<String>,
    /// Factor order for supplies, wages and aggregate payments.
    pub factors: Vec<String>,
    /// Gross output prices relative to unit benchmark prices.
    pub prices: Vec<f64>,
    /// Factor prices relative to unit benchmark wages.
    pub wages: Vec<f64>,
    /// Real gross output by sector, measured at benchmark prices.
    pub quantities: Vec<f64>,
    /// Sector revenues at counterfactual prices, in table monetary units.
    pub sales: Vec<f64>,
    /// Sales less total costs by industry, rebated to the household.
    pub profits: Vec<f64>,
    /// Sector price divided by unit cost after applying markup shocks.
    pub markups: Vec<f64>,
    /// Each industry's unit-cost shares, suppliers first and then factors.
    pub cost_shares: Vec<Vec<f64>>,
    /// Decimal shares of household spending by sector at the solved prices.
    pub household_shares: Vec<f64>,
    /// Total factor payments across industries in table units.
    pub factor_payments: Vec<f64>,
    /// Counterfactual supplies measured at benchmark wages.
    pub endowments: Vec<f64>,
    /// Nominal GDP fixed at benchmark final expenditure in table units.
    pub nominal_gdp: f64,
    /// Final demand deflator relative to the benchmark.
    pub price_index: f64,
    /// Real GDP in benchmark monetary units.
    pub real_gdp: f64,
    /// Final log supply over demand by factor.
    pub residuals: Vec<f64>,
    /// Accepted wage steps with market errors.
    pub history: Vec<NetworkIteration>,
    /// All requested replacements of negative flows.
    pub adjustments: Vec<NetworkAdjustment>,
}

pub(crate) struct Calibration {
    /// Cumulative element operations across all scenarios of this calibration.
    pub(super) work: Cell<usize>,
    /// Workspace in f64 units including one fit and its label copies.
    pub(super) workspace: usize,
    /// Additional label storage in f64 units for each retained fit.
    pub(super) fit_labels: usize,
    pub(super) sectors: Vec<String>,
    pub(super) factors: Vec<String>,
    pub(super) supplies: Vec<f64>,
    pub(super) gdp: f64,
    pub(super) weights: Vec<Vec<f64>>,
    pub(super) household: Vec<f64>,
    pub(super) theta: f64,
    pub(super) elasticity: Vec<f64>,
    pub(super) inside: Option<Vec<f64>>,
    pub(super) markups: Vec<f64>,
    pub(super) adjustments: Vec<NetworkAdjustment>,
}

pub(super) fn vector(
    x: &Option<Vec<f64>>,
    n: usize,
    default: f64,
    label: &str,
) -> Result<Vec<f64>> {
    if let Some(v) = x {
        check_row(v, n, label, true)?;
        Ok(v.clone())
    } else {
        Ok(vec![default; n])
    }
}

fn invalid() -> Error {
    Error::Validation("Invalid CES calibration: check active sectors, positive GDP, elasticities, benchmark markups and primary costs".into())
}

fn preflight(spec: &NetworkSpec, factors: &[String]) -> Result<(usize, usize, usize)> {
    let t = &spec.table;
    let n = t.sectors.len();
    if t.transactions.len() != n
        || t.transactions.iter().any(|row| row.len() != n)
        || t.final_demand.len() != n
        || [&t.output, &t.value_added, &t.income, &t.employment]
            .into_iter()
            .flatten()
            .any(|v| v.len() != n)
        || t.demand_shock.is_some()
        || t.named_demand_shock.is_some()
        || t.cost_shock.is_some()
        || t.tax_shock.is_some()
        || t.fixed_output_change.is_some()
        || t.extraction.is_some()
        || t.household_consumption.is_some()
    {
        return Err(Error::Validation(
            "CES requires a square benchmark with no attached linear scenarios".into(),
        ));
    }
    let width = n.saturating_add(factors.len());
    let numeric = width.saturating_pow(2).saturating_mul(32);
    check_workspace(numeric)?;
    // The serialized adjustment repeats the actual supplier and purchaser
    // strings at every negative cell. Measure before cloning the table or
    // allocating any records. Include record layout and allocator overhead.
    let mut bytes = t.sectors.iter().chain(factors).fold(0_usize, |sum, label| {
        sum.saturating_add(48).saturating_add(label.len())
    });
    let mut count = 0;
    if spec.adjust_negative {
        for (i, row) in t.transactions.iter().enumerate() {
            for (j, &flow) in row.iter().chain([&t.final_demand[i]]).enumerate() {
                if flow < 0. && flow.is_finite() {
                    count += 1;
                    bytes = bytes
                        .saturating_add(96)
                        .saturating_add(t.sectors[i].len())
                        .saturating_add(t.sectors.get(j).map_or(0, String::len));
                }
            }
        }
    }
    let fit_labels = bytes.div_ceil(size_of::<f64>());
    // Live calibration, returned fit and host copy.
    let workspace = numeric.saturating_add(fit_labels.saturating_mul(3));
    check_workspace(workspace)?;
    Ok((workspace, fit_labels, count))
}

fn adjusted(spec: &NetworkSpec, count: usize) -> (IoSpec, Vec<NetworkAdjustment>) {
    let t = &spec.table;
    let mut table = IoSpec {
        sectors: t.sectors.clone(),
        transactions: t.transactions.clone(),
        final_demand: t.final_demand.clone(),
        output: t.output.clone(),
        value_added: t.value_added.clone(),
        income: t.income.clone(),
        employment: t.employment.clone(),
        ..Default::default()
    };
    let mut changes = Vec::with_capacity(count);
    if spec.adjust_negative {
        for (i, row) in table.transactions.iter_mut().enumerate() {
            for (j, flow) in row
                .iter_mut()
                .chain([&mut table.final_demand[i]])
                .enumerate()
            {
                if *flow < 0. && flow.is_finite() {
                    changes.push(NetworkAdjustment {
                        supplier: t.sectors[i].clone(),
                        purchaser: t.sectors.get(j).cloned(),
                        original: *flow,
                    });
                    *flow = 0.;
                }
            }
        }
    }
    (table, changes)
}

impl Calibration {
    pub(crate) fn new(spec: &NetworkSpec) -> Result<Self> {
        let n = spec.table.sectors.len();
        let default = ["primary".to_owned()];
        let factors: &[String] = match &spec.factors {
            None => &default,
            Some(
                NetworkFactors::Categories { names, .. } | NetworkFactors::Payments { names, .. },
            ) => names,
        };
        let k = factors.len();
        if n == 0 || k == 0 {
            return Err(invalid());
        }
        let (workspace, fit_labels, count) = preflight(spec, factors)?;
        check_names(factors, false)?;
        let (table, adjustments) = adjusted(spec, count);
        let (output, _) = accounts(&table)?;
        let gdp = neumaier_sum(table.final_demand.iter().copied())?;
        let household = table.final_demand.iter().map(|x| x / gdp).collect();
        let elasticity = vector(&spec.elasticity, n, 1., "elasticity")?;
        let markups = vector(&spec.markups, n, 1., "markups")?;
        if let Some(inner) = &spec.intermediate_elasticity {
            check_row(inner, n, "inner elasticity", false)?;
        }
        if !(spec.household_elasticity >= 0. && spec.household_elasticity.is_finite())
            || elasticity.iter().any(|x| *x < 0.)
            || markups.iter().any(|x| *x < 1.)
            || output.iter().any(|x| *x <= 0.)
            || gdp <= 0.
        {
            return Err(invalid());
        }
        match &spec.factors {
            Some(NetworkFactors::Categories { shares, .. }) => {
                check_row(shares, k, "factor shares", false)?;
                if (neumaier_sum(shares.iter().copied())? - 1.).abs() > 1e-12 {
                    return Err(invalid());
                }
            }
            Some(NetworkFactors::Payments { values, .. }) => {
                if values.len() != n {
                    return Err(invalid());
                }
                for row in values {
                    check_row(row, k, "factor payments", false)?
                }
            }
            None => {}
        }
        let mut weights = Vec::with_capacity(n);
        let mut supplies = vec![0.; k];
        for (j, x) in output.iter().enumerate() {
            let cost = x / markups[j];
            let mut w: Vec<f64> = table.transactions.iter().map(|row| row[j]).collect();
            let primary = cost - neumaier_sum(w.iter().copied())?;
            if cost <= 0. || primary < 0. {
                return Err(invalid());
            }
            match &spec.factors {
                None => w.push(primary),
                Some(NetworkFactors::Categories { shares, .. }) => {
                    w.extend(shares.iter().map(|a| a * primary))
                }
                Some(NetworkFactors::Payments { values, .. }) => w.extend_from_slice(&values[j]),
            }
            let sum = neumaier_sum(w.iter().copied())?;
            if (cost - sum).abs() > 1e-11 * cost || sum <= 0. {
                return Err(invalid());
            }
            for (s, v) in supplies.iter_mut().zip(&w[n..]) {
                *s += v
            }
            for v in &mut w {
                *v /= sum
            }
            weights.push(w);
        }
        if supplies.iter().any(|x| !x.is_finite() || *x <= 0.) {
            return Err(invalid());
        }
        Ok(Self {
            work: Cell::new(n.saturating_mul(n + k)),
            workspace,
            fit_labels,
            sectors: table.sectors,
            factors: factors.to_vec(),
            supplies,
            gdp,
            weights,
            household,
            theta: spec.household_elasticity,
            elasticity,
            inside: spec.intermediate_elasticity.clone(),
            markups,
            adjustments,
        })
    }

    pub(super) fn charge(&self, ops: usize) -> Result<()> {
        self.work.set(self.work.get().saturating_add(ops));
        check_work(self.work.get(), "CES equilibrium")
    }

    pub(super) fn reserved(&self, spec: &NetworkSpec) -> usize {
        self.workspace
            .saturating_add(spec.max_iterations.saturating_add(1).saturating_mul(12))
    }

    pub(crate) fn solve(&self, spec: &NetworkSpec) -> Result<NetworkFit> {
        let n = self.sectors.len();
        let k = self.factors.len();
        if spec.max_iterations == 0 || !(spec.tolerance > 0. && spec.tolerance <= 1e-4) {
            return Err(Error::Validation("Invalid CES iteration controls".into()));
        }
        self.charge(n + k)?;
        check_workspace(self.reserved(spec))?;
        let productivity = vector(&spec.productivity, n, 0., "log productivity")?;
        let wedge = vector(&spec.markup_shocks, n, 0., "log markup shock")?;
        let supply = vector(&spec.endowments, k, 0., "log endowment shock")?;
        let markups: Vec<_> = self
            .markups
            .iter()
            .zip(&wedge)
            .map(|(m, v)| m * exp(*v))
            .collect();
        let endowments: Vec<_> = self
            .supplies
            .iter()
            .zip(supply)
            .map(|(e, v)| e * exp(v))
            .collect();
        if markups
            .iter()
            .chain(&endowments)
            .any(|x| !x.is_finite() || *x <= 0.)
        {
            return Err(invalid());
        }
        let intercept = wedge.iter().zip(productivity).map(|(m, a)| m - a).collect();
        ces::solve(self, spec, intercept, markups, endowments)
    }
}

/// Solve a CES economy with endogenous household spending shares and factor prices.
///
/// # Arguments
///
/// * `spec` - [`crate::NetworkSpec`] calibrates costs from a balanced supplier-by-purchaser
///   benchmark with positive output in every sector and positive
///   aggregate final demand. Leave linear scenarios and household closure
///   unset. Gross price-to-cost ratios must be at least one at benchmark.
///   Allocate costs after profits to one factor by default, shared factor
///   proportions or observed payments. Elasticities default to one. Apply
///   natural log changes to productivity and markups in sector order and
///   to supplies in factor order. Omitted shocks are zero. Nominal GDP
///   stays at initial final expenditure.
///
/// # Returns
///
/// A [`NetworkFit`] with clearing prices, quantities, payments and shares.
/// Compare `real_gdp` or `price_index` across scenarios because the nominal
/// total stays fixed. The history includes the starting wages and accepted
/// outer steps. Use [`crate::incidence()`] for local derivatives.
///
/// # References
///
/// Baqaee and Farhi (2017), [Productivity and Misallocation in General
/// Equilibrium](https://www.nber.org/papers/w24007),
/// for production networks with markups. This implementation specializes
/// to constant returns, CES cost and expenditure functions and one household.
///
/// # Errors
///
/// Rejects invalid accounts, unsupported shares, singular or unproductive
/// networks, inaccurate clearing, exhausted iteration limits and excessive work.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{network_equilibrium, IoSpec, NetworkSpec};
///
/// let fit = network_equilibrium(&NetworkSpec {
///     table: IoSpec {
///         sectors: vec!["A".into(), "B".into()],
///         transactions: vec![vec![20., 5.], vec![20., 0.]],
///         final_demand: vec![75., 30.],
///         ..Default::default()
///     },
///     productivity: Some(vec![0.078, 0.]),
///     ..Default::default()
/// })?;
/// assert_eq!(fit.prices.len(), 2);
/// assert_eq!(fit.wages.len(), 1);
/// assert!(fit.adjustments.is_empty());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn network_equilibrium(spec: &NetworkSpec) -> Result<NetworkFit> {
    Calibration::new(spec)?.solve(spec)
}
