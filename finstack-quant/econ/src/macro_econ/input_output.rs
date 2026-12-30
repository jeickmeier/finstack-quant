//! National input-output accounts in supplier-by-purchaser orientation.
//!
//! References: [UN handbook on supply, use and input-output tables](https://digitallibrary.un.org/record/3899713)
//! and Miller & Blair, *Input-Output Analysis*, 3rd edition, chapters 2, 6 and 7.
//! All monetary quantities share the table's unit and valuation basis.

use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Provenance and valuation of national or multi-region accounts.
/// Every text field must contain at least one non-whitespace character.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoMetadata {
    /// Geographical coverage, matched exactly when comparing periods.
    pub region: String,
    /// Calendar year of the reported transactions, independent of publication date.
    pub year: i32,
    /// Unit of all monetary flows, for example "million CAD".
    pub unit: String,
    /// Valuation convention, for example "basic prices".
    pub valuation: String,
    /// Source and release of the accounts, retained for provenance.
    pub source: String,
    /// Source label for the total sales to final users.
    pub final_demand_label: String,
    /// Source label for the primary costs outside the intermediate matrix.
    pub primary_input_label: String,
}

impl IoMetadata {
    pub(crate) fn validate(&self) -> Result<()> {
        if [
            &self.region,
            &self.unit,
            &self.valuation,
            &self.source,
            &self.final_demand_label,
            &self.primary_input_label,
        ]
        .iter()
        .any(|v| v.trim().is_empty())
        {
            return Err(Error::Validation(
                "Accounts require nonempty provenance, units and aggregate labels".into(),
            ));
        }
        Ok(())
    }
}

/// Which links to attenuate when measuring hypothetical extraction losses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtractionMode {
    /// Remove both sales and purchases and all selected final demand.
    Complete,
    /// Reduce selected sectors' intermediate purchases only.
    Backward,
    /// Reduce selected sectors' sales to both industries and final users.
    Forward,
    /// Reduce both sales and purchases, including selected final demand.
    Partial,
}

/// Counterfactual applied to the baseline, independently of demand and price shocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Extraction {
    /// Unique labels of one or more sectors in the table.
    pub sectors: Vec<String>,
    /// Directed links and final sales affected.
    pub mode: ExtractionMode,
    /// Fraction removed in (0, 1]. Complete extraction requires one.
    pub share: f64,
}

/// National table, exogenous changes and optional household and extraction scenarios.
/// Use one monetary scale and valuation basis throughout. Omit all shocks
/// for a baseline solve. Household closure affects only the closed multipliers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoSpec {
    /// Unique, nonempty labels in the order of every sector vector and both matrix axes.
    pub sectors: Vec<String>,
    /// Square nonnegative intermediate flows. Row i supplies column j, in table units.
    pub transactions: Vec<Vec<f64>>,
    /// Nonnegative final sales by supplier in the same units as intermediate flows.
    pub final_demand: Vec<f64>,
    /// Provenance and units when available. All text fields must contain
    /// a non-whitespace character when metadata is supplied.
    pub metadata: Option<IoMetadata>,
    /// Reported gross output by sector. Defaults to intermediate plus final sales.
    pub output: Option<Vec<f64>>,
    /// Reported primary inputs. Defaults to output less intermediate purchases.
    pub value_added: Option<Vec<f64>>,
    /// Final sale changes in table units. Omit for zero or when using named changes.
    pub demand_shock: Option<Vec<f64>>,
    /// Monetary changes keyed by exact sector label. Unlisted sectors retain
    /// their final sales. Do not combine with the dense demand shock.
    pub named_demand_shock: Option<BTreeMap<String, f64>>,
    /// Fixed gross output changes by sector in table units. These replace the
    /// corresponding demand equations. Supply no demand shock for fixed sectors.
    /// Must be at least `-output[i]` (fractional change `< -1.0` is rejected).
    pub fixed_output_change: Option<BTreeMap<String, f64>>,
    /// Sector changes in primary cost per unit output, in decimals relative
    /// to unit prices. Omission leaves primary costs unchanged.
    /// Combined `cost_shock + tax_shock < -1.0` is permitted and implies negative
    /// unit prices (net subsidy exceeding 100%).
    pub cost_shock: Option<Vec<f64>>,
    /// One additive tax wedge per sector in decimal price units. Omission means zero.
    /// Combined `cost_shock + tax_shock < -1.0` is permitted and implies negative
    /// unit prices (net subsidy exceeding 100%).
    pub tax_shock: Option<Vec<f64>>,
    /// Nonnegative labor payments per sector, bounded by its primary inputs.
    /// Omit to skip income multipliers and household closure.
    pub income: Option<Vec<f64>>,
    /// Job counts by sector. Omit to skip employment multipliers.
    pub employment: Option<Vec<f64>>,
    /// Nonnegative household purchases by supplier, capped at that supplier’s
    /// final sales. Positive labor income must cover total purchases, and
    /// some final demand must remain outside the household sector.
    /// Supply with income to request closed multipliers alongside the open results.
    /// Omission leaves households outside the production system.
    pub household_consumption: Option<Vec<f64>>,
    /// Optional experiment on baseline industry connections.
    pub extraction: Option<Extraction>,
}

/// Effects of one additional table unit of exogenous final demand by sector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoMultipliers {
    /// Economy-wide gross output per unit of demand.
    pub output: Vec<f64>,
    /// Economy-wide labor payments per unit of demand when income is available.
    pub income: Option<Vec<f64>>,
    /// Jobs per unit of demand when employment is available.
    pub employment: Option<Vec<f64>>,
}

/// Position relative to the mean backward and forward linkage among active sectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Linkage {
    /// Both linkages exceed their respective averages.
    Key,
    /// Only the intermediate purchasing linkage exceeds its average.
    Backward,
    /// Only the supplying linkage exceeds its average.
    Forward,
    /// Active sector with neither linkage above the corresponding average.
    Independent,
    /// No gross output in the baseline.
    Inactive,
}

/// Interindustry linkage statistics with zero scores for inactive sectors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoNetwork {
    /// Mean-normalized column sums of the Leontief inverse.
    pub backward: Vec<f64>,
    /// Mean-normalized row sums of the Ghosh inverse.
    pub forward: Vec<f64>,
    /// Mean-normalized row sums of the Leontief inverse.
    pub leontief_forward: Vec<f64>,
    /// Rasmussen quadrants with Ghosh forward linkages.
    pub classification: Vec<Linkage>,
    /// Rasmussen quadrants with Leontief forward linkages.
    pub leontief_classification: Vec<Linkage>,
    /// Herfindahl concentration of shares in aggregate gross output.
    pub concentration: f64,
    /// Gross output divided by economy-wide value added, in sector order.
    pub domar_weights: Vec<f64>,
    /// Sum of squared Domar weights. Can exceed one because gross output
    /// includes intermediate sales while the denominator excludes them.
    pub domar_concentration: f64,
    /// Population standard deviation of open output multipliers across active sectors.
    pub multiplier_dispersion: f64,
    /// Number of distinct other suppliers to each sector.
    pub in_degree: Vec<usize>,
    /// Number of distinct other customers of each sector.
    pub out_degree: Vec<usize>,
    /// Ghosh row sums measuring distance from final demand.
    pub upstreamness: Vec<f64>,
    /// Leontief column sums measuring distance from primary inputs.
    /// Equal to open output multipliers, with zero for inactive sectors.
    pub downstreamness: Vec<f64>,
    /// Average steps along intermediate paths, excluding the zero-step identity.
    /// A missing cell denotes no path from the row to the column.
    pub propagation_lengths: Vec<Vec<Option<f64>>>,
}

/// Losses from extraction, measured against the original table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExtractionLoss {
    /// Gross output displaced in each sector, in table units.
    pub sector_loss: Vec<f64>,
    /// Total gross output displaced across sectors, in table units.
    pub total_loss: f64,
    /// Gross loss divided by baseline aggregate gross output, as a fraction.
    pub output_share: f64,
    /// Gross output loss divided by baseline total value added, as a fraction.
    pub output_to_value_added: f64,
}

/// Balanced accounts, production requirements and independent demand and price results.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IoFit {
    /// Labels shared by all vectors and both matrix axes.
    pub sectors: Vec<String>,
    /// Provenance copied from the input table, absent when none was supplied.
    pub metadata: Option<IoMetadata>,
    /// Baseline output in table units. Zero indicates an inactive industry.
    pub output: Vec<f64>,
    /// Baseline value added by sector in table units.
    pub value_added: Vec<f64>,
    /// Inputs per unit of purchasing-sector output, by supplier and purchaser.
    pub technical: Vec<Vec<f64>>,
    /// Fraction of supplier sales allocated to each intermediate purchaser.
    pub allocation: Vec<Vec<f64>>,
    /// Total requirements per unit of exogenous demand, including direct output.
    pub leontief_inverse: Vec<Vec<f64>>,
    /// Supply allocation inverse, related by output scaling on the active sectors.
    pub ghosh_inverse: Vec<Vec<f64>>,
    /// Open multipliers. Output multipliers also measure downstreamness.
    pub open: IoMultipliers,
    /// Multipliers with endogenous household demand if requested.
    pub closed: Option<IoMultipliers>,
    /// Output responses to the demand experiment in table units.
    pub output_change: Vec<f64>,
    /// Final demand changes including implied sales of fixed-output industries.
    pub demand_change: Vec<f64>,
    /// Sector value-added responses at unchanged primary-input coefficients.
    pub value_added_change: Vec<f64>,
    /// Leontief cost pass-through, expressed as changes from unit prices.
    pub leontief_price_change: Vec<f64>,
    /// Descriptive allocation-based price response `G c` in decimal units,
    /// where `c` combines cost and tax wedges per unit of sector output.
    pub ghosh_price_change: Vec<f64>,
    /// Ghosh value-added cost pass-through in output-value units `G^T (x ⊙ c)`,
    /// equal by Dietzenbacher duality to `x ⊙ (L^T c)`.
    pub ghosh_value_change: Vec<f64>,
    /// Sector linkages and distances based on the open table.
    pub network: IoNetwork,
    /// Baseline extraction losses, absent unless an extraction was specified.
    pub extraction: Option<ExtractionLoss>,
}

/// Compute demand effects, price pass-through and network statistics.
///
/// Supplier rows and purchaser columns must balance and solved baseline
/// output must reproduce each sector's gross output to a relative tolerance
/// of 1e-10. Sector units are never converted. A zero-output sector must
/// have no flows or shocks. Its diagonal remains one in both inverses, but
/// its multipliers are zero and it is excluded from network averages.
/// Demand, price and extraction scenarios are independent. The optional
/// household closure applies only to the reported closed multipliers.
///
/// # Arguments
///
/// * `spec` - [`crate::IoSpec`] supplies n distinct sector labels, an n × n
///   matrix of nonnegative intermediate sales by supplier row and
///   purchaser column, and n nonnegative final sales in the same monetary
///   unit and valuation basis. Report output and primary inputs for
///   reconciliation or omit them to derive both margins. Specify final
///   sales changes by vector or by label, leaving demand unchanged for
///   sectors with fixed output changes. Cost and tax changes are decimals
///   per unit of output. Omitted shocks are zero. Supply labor income
///   with household purchases to add closed multipliers.
///
/// # Returns
///
/// An [`IoFit`] in sector order. The open multipliers and network describe
/// the baseline. Output and value-added changes use table units, while price
/// changes are decimal deviations from unit prices. The closed multipliers
/// and extraction losses are absent unless requested.
///
/// # References
///
/// Miller and Blair (2022), [Input–Output Analysis: Foundations and
/// Extensions](https://doi.org/10.1017/9781108676212), third edition,
/// for total requirements, multipliers and price propagation. The fixed-output
/// scenario here replaces selected demand equations.
///
/// # Errors
///
/// Returns a validation error for invalid labels, dimensions, nonfinite
/// data, negative baseline flows, contradictory shocks, unbalanced margins,
/// an unproductive system, nonpositive aggregate value added or an excessive
/// workspace. Numerical overflow, inverse residuals exceeding an unscaled
/// absolute tolerance of `1e-9` on
/// `(I - A)L - I` or `(I - B)G - I`, or inaccurate scenario solves (relative
/// tolerance `1e-10`) return a computation error.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{IoSpec, leontief};
///
/// let fit = leontief(&IoSpec {
///     sectors: vec!["A".into(), "B".into()],
///     transactions: vec![vec![20., 5.], vec![20., 0.]],
///     final_demand: vec![75., 30.],
///     demand_shock: Some(vec![1., 0.]),
///     ..Default::default()
/// })?;
/// assert_eq!(fit.output, [100., 50.]);
/// assert_eq!(fit.output_change.len(), 2);
/// assert!(fit.closed.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn leontief(spec: &IoSpec) -> Result<IoFit> {
    let n = spec.sectors.len();
    // Dense factors, solves, matrix products, row-major exports, optional
    // propagation lengths, and all linear scratch/metadata containers.
    crate::check_workspace(n.saturating_mul(n.saturating_mul(16).saturating_add(128)))?;
    let Baseline {
        output,
        value_added,
        technical,
        system,
        lu,
        inverse,
    } = baseline(spec)?;
    let (demand, fixed, costs) = shocks(spec, &output)?;
    let allocation = DMatrix::from_fn(n, n, |i, j| rate(spec.transactions[i][j], output[i]));
    // A and B are similar on the active block. This recovers the second
    // inverse without a second factorization. Keep the isolated identity.
    let ghosh = DMatrix::from_fn(n, n, |i, j| {
        if i == j || inverse[(i, j)] == 0.0 {
            inverse[(i, j)]
        } else {
            let ratio = output[j] / output[i];
            if ratio.is_finite() && ratio >= f64::MIN_POSITIVE {
                inverse[(i, j)] * ratio
            } else {
                // A subnormal requirement can still represent a material
                // allocation, even if the output ratio alone overflows.
                (inverse[(i, j)] * output[j]) / output[i]
            }
        }
    });
    let ghosh_system = DMatrix::identity(n, n) - &allocation;
    check_inverse(&ghosh_system, &ghosh)?;
    let (output_change, demand_change) = demand_response(&system, &lu, demand, &fixed)?;
    let value_added_change = output_change
        .iter()
        .enumerate()
        .map(|(i, dx)| {
            crate::ensure_finite_computation(dx * rate(value_added[i], output[i]), FINITE_ERROR)
        })
        .collect::<Result<_>>()?;
    let leontief_price_change = checked_values(solve_transpose(&system, &lu, &costs)?)?;
    let prices = &ghosh * &costs;
    check_solution(&ghosh_system, &prices, &costs, false)?;
    let ghosh_price_change = checked_values(prices)?;
    let value_shock = DVector::from(checked_values(DVector::from_iterator(
        n,
        output.iter().zip(costs.iter()).map(|(&x, &c)| x * c),
    ))?);
    let values = ghosh.tr_mul(&value_shock);
    check_solution(&ghosh_system, &values, &value_shock, true)?;
    let ghosh_value_change = checked_values(values)?;
    let open = multipliers(spec, &output, &inverse)?;
    let closed = closure(spec, &output, &technical)?;
    let network = network(
        &output,
        &value_added,
        &technical,
        &inverse,
        &ghosh,
        &open.output,
    )?;
    let extraction = spec
        .extraction
        .as_ref()
        .map(|request| extract(spec, request, &technical, &output, &value_added))
        .transpose()?;

    Ok(IoFit {
        sectors: spec.sectors.clone(),
        metadata: spec.metadata.clone(),
        output,
        value_added,
        technical: rows(&technical),
        allocation: rows(&allocation),
        leontief_inverse: rows(&inverse),
        ghosh_inverse: rows(&ghosh),
        open,
        closed,
        output_change,
        demand_change,
        value_added_change,
        leontief_price_change,
        ghosh_price_change,
        ghosh_value_change,
        network,
        extraction,
    })
}

type Factors = nalgebra::linalg::LU<f64, nalgebra::Dyn, nalgebra::Dyn>;

// Structural decomposition only needs the baseline. Keep the scenario
// solves, Ghosh inverse and network statistics out of both period fits.
pub(crate) struct Baseline {
    pub(crate) output: Vec<f64>,
    pub(crate) inverse: DMatrix<f64>,
    pub(crate) value_added: Vec<f64>,
    pub(crate) technical: DMatrix<f64>,
    system: DMatrix<f64>,
    lu: Factors,
}

pub(crate) fn baseline(spec: &IoSpec) -> Result<Baseline> {
    let (output, value_added) = accounts(spec)?;
    let n = output.len();
    let technical = DMatrix::from_fn(n, n, |i, j| rate(spec.transactions[i][j], output[j]));
    let system = DMatrix::identity(n, n) - &technical;
    let lu = system.clone().lu();
    let inverse = productive_inverse(&system, &lu)?;
    // A small accounting imbalance can give a large output discrepancy
    // when a sector consumes nearly its entire output. Check the levels
    // used in both scenario and decomposition results in each sector's units.
    let implied = solve(
        &system,
        &lu,
        &DVector::from_column_slice(&spec.final_demand),
    )?;
    for (i, &x) in output.iter().enumerate() {
        if !implied[i].is_finite() || (x - implied[i]).abs() > 1e-10 * x.max(implied[i]) {
            return Err(Error::Validation(format!(
                "Inconsistent baseline output in sector {}: reported {x}, solved {}",
                spec.sectors[i], implied[i]
            )));
        }
    }
    Ok(Baseline {
        output,
        value_added,
        technical,
        system,
        lu,
        inverse,
    })
}

const FINITE_ERROR: &str = "Input-output calculation overflowed";

fn checked_values(values: DVector<f64>) -> Result<Vec<f64>> {
    values
        .iter()
        .copied()
        .map(|x| crate::ensure_finite_computation(x, FINITE_ERROR))
        .collect()
}

fn rows(matrix: &DMatrix<f64>) -> Vec<Vec<f64>> {
    matrix
        .row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

fn rate(amount: f64, output: f64) -> f64 {
    if output > 0.0 { amount / output } else { 0.0 }
}

pub(crate) fn check_row(v: &[f64], n: usize, name: &str, signed: bool) -> Result<()> {
    if v.len() != n || v.iter().any(|x| !x.is_finite() || (!signed && *x < 0.0)) {
        return Err(Error::Validation(format!(
            "{name} requires {n} finite {}values in sector order",
            if signed { "" } else { "nonnegative " }
        )));
    }
    Ok(())
}

fn margin(observed: f64, expected: f64, name: &str) -> Result<()> {
    if !expected.is_finite() || (observed - expected).abs() > 1e-10 * observed.max(expected) {
        return Err(Error::Validation(format!(
            "Unbalanced sector {name}: reported output {observed} versus flows {expected}"
        )));
    }
    Ok(())
}

pub(crate) fn accounts(spec: &IoSpec) -> Result<(Vec<f64>, Vec<f64>)> {
    let n = spec.sectors.len();
    if n == 0 || spec.transactions.len() != n {
        return Err(Error::Validation(
            "One transaction row is required per sector in a nonempty table".into(),
        ));
    }
    crate::check_names(&spec.sectors, false)?;
    if let Some(md) = &spec.metadata {
        md.validate()?;
    }
    for row in &spec.transactions {
        check_row(row, n, "Transaction row", false)?;
    }
    check_row(&spec.final_demand, n, "Final demand", false)?;
    for (column, label, signed) in [
        (&spec.output, "Output", false),
        (&spec.value_added, "Value added", false),
        (&spec.income, "Labor income", false),
        (&spec.employment, "Employment", false),
        (&spec.household_consumption, "Household consumption", false),
        (&spec.demand_shock, "Demand change", true),
        (&spec.cost_shock, "Primary cost change", true),
        (&spec.tax_shock, "Tax change", true),
    ] {
        if let Some(v) = column {
            check_row(v, n, label, signed)?;
        }
    }
    let mut output = Vec::with_capacity(n);
    let mut value_added = Vec::with_capacity(n);
    for (i, name) in spec.sectors.iter().enumerate() {
        let sales = neumaier_sum(
            spec.transactions[i]
                .iter()
                .copied()
                .chain([spec.final_demand[i]]),
        )?;
        let purchases = neumaier_sum(spec.transactions.iter().map(|row| row[i]))?;
        let gross = spec.output.as_ref().map_or(sales, |v| v[i]);
        margin(gross, sales, name)?;
        let primary = spec
            .value_added
            .as_ref()
            .map_or((gross - purchases).max(0.0), |v| v[i]);
        margin(gross, purchases + primary, name)?;
        if spec.income.as_ref().is_some_and(|v| v[i] > primary)
            || spec
                .household_consumption
                .as_ref()
                .is_some_and(|v| v[i] > spec.final_demand[i])
            || (gross == 0.0 && spec.employment.as_ref().is_some_and(|v| v[i] > 0.0))
        {
            return Err(Error::Validation(format!(
                "Inconsistent labor or household totals in sector {name}"
            )));
        }
        output.push(gross);
        value_added.push(primary);
    }
    if output.iter().all(|&x| x == 0.0) {
        return Err(Error::Validation(
            "Input-output table has no active sectors".into(),
        ));
    }
    Ok((output, value_added))
}

fn sector(spec: &IoSpec, name: &str) -> Result<usize> {
    spec.sectors
        .iter()
        .position(|x| x == name)
        .ok_or_else(|| Error::Validation(format!("Unknown sector {name}")))
}

type ShockVectors = (DVector<f64>, Vec<Option<f64>>, DVector<f64>);

fn shocks(spec: &IoSpec, output: &[f64]) -> Result<ShockVectors> {
    let n = output.len();
    let mut demand = DVector::zeros(n);
    if let Some(values) = &spec.demand_shock {
        if spec.named_demand_shock.is_some() {
            return Err(Error::Validation(
                "Specify either vector or named demand changes".into(),
            ));
        }
        demand.copy_from_slice(values);
    } else if let Some(named) = &spec.named_demand_shock {
        for (name, &amount) in named {
            demand[sector(spec, name)?] = amount;
        }
    }
    let mut fixed = vec![None; n];
    if let Some(changes) = &spec.fixed_output_change {
        for (name, &dx) in changes {
            let i = sector(spec, name)?;
            if !dx.is_finite() || output[i] == 0.0 || dx < -output[i] || demand[i] != 0.0 {
                return Err(Error::Validation(format!(
                    "Invalid or conflicting fixed output change in sector {name}"
                )));
            }
            fixed[i] = Some(dx);
        }
    }
    let mut costs = DVector::zeros(n);
    for i in 0..n {
        let cost = spec.cost_shock.as_ref().map_or(0.0, |v| v[i]);
        let tax = spec.tax_shock.as_ref().map_or(0.0, |v| v[i]);
        if !demand[i].is_finite()
            || (output[i] == 0.0 && (demand[i] != 0.0 || cost != 0.0 || tax != 0.0))
        {
            return Err(Error::Validation(format!(
                "Invalid shock for sector {}",
                spec.sectors[i]
            )));
        }
        costs[i] = crate::ensure_finite_computation(cost + tax, FINITE_ERROR)?;
    }
    Ok((demand, fixed, costs))
}

const RHS_BLOCK: usize = 32;

fn productive_inverse(system: &DMatrix<f64>, lu: &Factors) -> Result<DMatrix<f64>> {
    // For nonnegative technical coefficients, a nonnegative inverse of
    // I - A is equivalent to a spectral radius strictly below one.
    let n = system.nrows();
    let mut inverse = DMatrix::identity(n, n);
    for first in (0..n).step_by(RHS_BLOCK) {
        let width = RHS_BLOCK.min(n - first);
        if !lu.solve_mut(&mut inverse.columns_mut(first, width)) {
            return Err(Error::Validation("Singular input-output system".into()));
        }
    }
    if inverse.iter().any(|&entry| entry < 0.0) {
        return Err(Error::Validation(
            "Nonproductive input-output system".into(),
        ));
    }
    // A unit perturbation at coefficient precision can erase a leakage
    // smaller than machine epsilon. A household closure with no leakage
    // can otherwise appear invertible after rounding the cost shares.
    if inverse.amax() * f64::EPSILON >= 1.0 {
        return Err(Error::Computation(
            "Numerically singular input-output system".into(),
        ));
    }
    check_inverse(system, &inverse)?;
    Ok(inverse)
}

fn check_inverse(system: &DMatrix<f64>, inverse: &DMatrix<f64>) -> Result<()> {
    let n = system.nrows();
    for first in (0..n).step_by(RHS_BLOCK) {
        let width = RHS_BLOCK.min(n - first);
        let block = system * inverse.columns(first, width);
        for (j, column) in block.column_iter().enumerate() {
            for (i, &value) in column.iter().enumerate() {
                if !value.is_finite() || (value - f64::from(i == first + j)).abs() > 1e-9 {
                    return Err(Error::Computation(
                        "Unreliable input-output inverse residual".into(),
                    ));
                }
            }
        }
    }
    Ok(())
}

fn solve(system: &DMatrix<f64>, lu: &Factors, rhs: &DVector<f64>) -> Result<DVector<f64>> {
    let result = lu
        .solve(rhs)
        .ok_or_else(|| Error::Validation("Singular input-output scenario".into()))?;
    check_solution(system, &result, rhs, false)?;
    Ok(result)
}

fn solve_transpose(
    system: &DMatrix<f64>,
    lu: &Factors,
    rhs: &DVector<f64>,
) -> Result<DVector<f64>> {
    let mut result = rhs.clone();
    if rhs.iter().all(|&x| x == 0.0) {
        return Ok(result);
    }
    // P S = L U, hence Sᵀ = Uᵀ Lᵀ P for the same pivot sequence.
    if !lu.u().tr_solve_upper_triangular_mut(&mut result)
        || !lu.l().tr_solve_lower_triangular_mut(&mut result)
    {
        return Err(Error::Validation(
            "Singular input-output price system".into(),
        ));
    }
    lu.p().inv_permute_rows(&mut result);
    check_solution(system, &result, rhs, true)?;
    Ok(result)
}

fn check_solution(
    system: &DMatrix<f64>,
    result: &DVector<f64>,
    rhs: &DVector<f64>,
    transpose: bool,
) -> Result<()> {
    let residual = if transpose {
        system.tr_mul(result)
    } else {
        system * result
    } - rhs;
    for (i, &error) in residual.iter().enumerate() {
        let scale = neumaier_sum(
            result
                .iter()
                .enumerate()
                .map(|(j, x)| {
                    let a = if transpose {
                        system[(j, i)]
                    } else {
                        system[(i, j)]
                    };
                    (a * x).abs()
                })
                .chain([rhs[i].abs()]),
        )?;
        if !error.is_finite() || error.abs() > 1e-10 * scale {
            return Err(Error::Computation(
                "Unreliable input-output shock residual".into(),
            ));
        }
    }
    Ok(())
}

fn demand_response(
    system: &DMatrix<f64>,
    lu: &Factors,
    mut demand: DVector<f64>,
    fixed: &[Option<f64>],
) -> Result<(Vec<f64>, Vec<f64>)> {
    let response = if fixed.iter().any(Option::is_some) {
        let mut mixed = system.clone();
        for (i, constraint) in fixed.iter().enumerate() {
            if let Some(value) = constraint {
                mixed.row_mut(i).fill(0.0);
                mixed[(i, i)] = 1.0;
                demand[i] = *value;
            }
        }
        let dx = solve(&mixed, &mixed.clone().lu(), &demand)?;
        let implied = system * &dx;
        for (i, constraint) in fixed.iter().enumerate() {
            if constraint.is_some() {
                demand[i] = implied[i];
            }
        }
        dx
    } else {
        solve(system, lu, &demand)?
    };
    Ok((checked_values(response)?, checked_values(demand)?))
}

fn multipliers(spec: &IoSpec, output: &[f64], inverse: &DMatrix<f64>) -> Result<IoMultipliers> {
    let impact = |totals: &[f64]| -> Result<Vec<f64>> {
        let weights = DVector::from_iterator(
            output.len(),
            totals.iter().zip(output).map(|(&v, &x)| rate(v, x)),
        );
        checked_values(inverse.tr_mul(&weights))
    };
    Ok(IoMultipliers {
        output: inverse
            .column_iter()
            .enumerate()
            .map(|(i, c)| {
                if output[i] == 0.0 {
                    Ok(0.0)
                } else {
                    neumaier_sum(c.iter().copied())
                }
            })
            .collect::<Result<_>>()?,
        income: spec.income.as_deref().map(impact).transpose()?,
        employment: spec.employment.as_deref().map(impact).transpose()?,
    })
}

fn closure(
    spec: &IoSpec,
    output: &[f64],
    technical: &DMatrix<f64>,
) -> Result<Option<IoMultipliers>> {
    let Some(purchases) = &spec.household_consumption else {
        return Ok(None);
    };
    let income = spec.income.as_ref().ok_or_else(|| {
        Error::Validation("Household closure requires sector labor income".into())
    })?;
    let total = neumaier_sum(income.iter().copied())?;
    if total <= 0.0 || neumaier_sum(purchases.iter().copied())? > total {
        return Err(Error::Validation(
            "Household closure requires positive income covering consumption".into(),
        ));
    }
    // When households absorb all final sales the closed system maps
    // baseline gross output to zero, even if rounding masks singularity.
    if purchases == &spec.final_demand {
        return Err(Error::Validation(
            "Household closure leaves no exogenous final demand".into(),
        ));
    }
    let n = output.len();
    // Eliminate the household row analytically. Consumption per income unit
    // times wages per output unit adds one rank to intermediate demand.
    let system = DMatrix::from_fn(n, n, |i, j| {
        f64::from(i == j) - technical[(i, j)] - (purchases[i] / total) * rate(income[j], output[j])
    });
    let inverse = productive_inverse(&system, &system.clone().lu())?;
    Ok(Some(multipliers(spec, output, &inverse)?))
}

fn normalize(values: &[f64], active: usize) -> Result<Vec<f64>> {
    let mean = neumaier_sum(values.iter().copied())? / active as f64;
    values
        .iter()
        .map(|v| crate::ensure_finite_computation(v / mean, FINITE_ERROR))
        .collect()
}

fn classify(backward: &[f64], forward: &[f64]) -> Vec<Linkage> {
    backward
        .iter()
        .zip(forward)
        .map(|(&b, &f)| {
            if b == 0.0 {
                Linkage::Inactive
            } else {
                match (b > 1.0, f > 1.0) {
                    (true, true) => Linkage::Key,
                    (true, false) => Linkage::Backward,
                    (false, true) => Linkage::Forward,
                    (false, false) => Linkage::Independent,
                }
            }
        })
        .collect()
}

fn network(
    output: &[f64],
    value_added: &[f64],
    technical: &DMatrix<f64>,
    inverse: &DMatrix<f64>,
    ghosh: &DMatrix<f64>,
    downstreamness: &[f64],
) -> Result<IoNetwork> {
    let n = output.len();
    let total = neumaier_sum(output.iter().copied())?;
    let gdp = neumaier_sum(value_added.iter().copied())?;
    if gdp <= 0.0 {
        return Err(Error::Validation(
            "Domar weights require positive aggregate value added".into(),
        ));
    }
    let domar_weights = output
        .iter()
        .map(|x| crate::ensure_finite_computation(x / gdp, FINITE_ERROR))
        .collect::<Result<Vec<_>>>()?;
    let active: Vec<_> = downstreamness
        .iter()
        .copied()
        .filter(|v| *v > 0.0)
        .collect();
    let row_sums = |matrix: &DMatrix<f64>| {
        matrix
            .row_iter()
            .enumerate()
            .map(|(i, row)| {
                if output[i] == 0.0 {
                    Ok(0.0)
                } else {
                    neumaier_sum(row.iter().copied())
                }
            })
            .collect::<Result<Vec<_>>>()
    };
    let upstreamness = row_sums(ghosh)?;
    let backward = normalize(downstreamness, active.len())?;
    let forward = normalize(&upstreamness, active.len())?;
    let leontief_forward = normalize(&row_sums(inverse)?, active.len())?;
    // A L = L - I, computed without diagonal cancellation. L A L
    // weights each nonzero path by the number of intermediate steps.
    let paths = technical * inverse;
    let weighted = inverse * &paths;
    let mut propagation_lengths = vec![vec![None; n]; n];
    for (i, row) in propagation_lengths.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            if paths[(i, j)] > 0.0 {
                *cell = Some(crate::ensure_finite_computation(
                    weighted[(i, j)] / paths[(i, j)],
                    FINITE_ERROR,
                )?);
            }
        }
    }
    Ok(IoNetwork {
        classification: classify(&backward, &forward),
        leontief_classification: classify(&backward, &leontief_forward),
        backward,
        forward,
        leontief_forward,
        concentration: neumaier_sum(output.iter().map(|x| elementary::powi(x / total, 2)))?,
        domar_concentration: neumaier_sum(domar_weights.iter().map(|&x| elementary::powi(x, 2)))?,
        domar_weights,
        multiplier_dispersion: finstack_quant_core::math::stats::population_std(&active)?
            .unwrap_or_default(),
        in_degree: (0..n)
            .map(|j| {
                (0..n)
                    .filter(|&i| i != j && technical[(i, j)] > 0.0)
                    .count()
            })
            .collect(),
        out_degree: (0..n)
            .map(|i| {
                (0..n)
                    .filter(|&j| i != j && technical[(i, j)] > 0.0)
                    .count()
            })
            .collect(),
        upstreamness,
        downstreamness: downstreamness.to_vec(),
        propagation_lengths,
    })
}

fn extract(
    spec: &IoSpec,
    request: &Extraction,
    technical: &DMatrix<f64>,
    output: &[f64],
    value_added: &[f64],
) -> Result<ExtractionLoss> {
    let n = output.len();
    if request.sectors.is_empty()
        || !(request.share > 0.0 && request.share <= 1.0)
        || (request.mode == ExtractionMode::Complete && request.share < 1.0)
    {
        return Err(Error::Validation(
            "Extraction requires selected sectors and a valid removal share".into(),
        ));
    }
    let mut selected = vec![false; n];
    for name in &request.sectors {
        let i = sector(spec, name)?;
        if selected[i] || output[i] == 0.0 {
            return Err(Error::Validation(format!(
                "Duplicate or inactive sector in extraction: {name}"
            )));
        }
        selected[i] = true;
    }
    // Solve directly for the loss. Subtracting gross output levels would
    // lose small effects and attribute baseline rounding to the extraction.
    let mut displaced = DVector::zeros(n);
    let mut system = DMatrix::identity(n, n) - technical;
    for i in 0..n {
        let sales = selected[i] && request.mode != ExtractionMode::Backward;
        // (A - A_new) x equals the removed supplier-to-purchaser flows.
        // A self-input or a link between selected sectors enters once.
        let mut flows = NeumaierAccumulator::new();
        if sales {
            flows.add(spec.final_demand[i])?;
        }
        for j in 0..n {
            if sales || (selected[j] && request.mode != ExtractionMode::Forward) {
                system[(i, j)] = request.share.mul_add(technical[(i, j)], system[(i, j)]);
                flows.add(spec.transactions[i][j])?;
            }
        }
        displaced[i] = request.share * flows.get_total()?;
    }
    let sector_loss = checked_values(solve(&system, &system.clone().lu(), &displaced)?)?;
    let total_loss = neumaier_sum(sector_loss.iter().copied())?;
    Ok(ExtractionLoss {
        sector_loss,
        total_loss,
        output_share: crate::ensure_finite_computation(
            total_loss / neumaier_sum(output.iter().copied())?,
            FINITE_ERROR,
        )?,
        output_to_value_added: crate::ensure_finite_computation(
            total_loss / neumaier_sum(value_added.iter().copied())?,
            FINITE_ERROR,
        )?,
    })
}
