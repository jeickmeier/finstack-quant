//! Biproportional balancing and output decomposition.
//!
//! Signed updates follow [Lenzen, Wood and Gallego (2007)](https://doi.org/10.1080/09535310701698613)
//! and [Temurshoev, Miller and Bouwmeester (2013)](https://doi.org/10.1080/09535314.2012.746645).
//! Polar switching follows [Dietzenbacher and Los (1998)](https://research.rug.nl/en/publications/structural-decomposition-techniques-sense-and-sensitivity/).

use crate::IoSpec;
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Row and column scaling rules that preserve structural zeros in the prior.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BalanceMethod {
    /// Conventional RAS for nonnegative priors and targets.
    #[default]
    Ras,
    /// Generalized RAS. Every nonzero prior retains its sign.
    Gras,
}

/// Fixed margins of a square industry table in a common monetary unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BalanceAccounts {
    /// Nonnegative gross outputs shared by both axes in sector order.
    pub output: Vec<f64>,
    /// Final uses, subtracted from gross output to set intermediate sales.
    /// Negative entries require GRAS.
    pub final_demand: Vec<f64>,
    /// Primary inputs, subtracted from gross output to set intermediate purchases.
    /// Negative entries require GRAS.
    pub value_added: Vec<f64>,
}

/// Prior transaction matrix and either direct margins or fixed national accounts.
/// The direct margins can describe a rectangular matrix, but their totals
/// must agree. A row or column of structural zeros requires a zero target.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BalanceSpec {
    /// Distinct supplier labels in matrix row order.
    pub sectors: Vec<String>,
    /// Distinct purchaser labels. Omit to reuse the supplier order.
    pub columns: Option<Vec<String>>,
    /// Prior flows with supplier rows and purchaser columns. All zeros are structural.
    pub transactions: Vec<Vec<f64>>,
    /// Intermediate sales totals in row order. Omit when supplying accounts.
    #[serde(default)]
    pub row_targets: Vec<f64>,
    /// Intermediate purchase totals in column order. Omit when supplying accounts.
    #[serde(default)]
    pub column_targets: Vec<f64>,
    /// Fixed accounts require a square table in one common sector order.
    /// Leave both target vectors empty when deriving margins this way.
    pub accounts: Option<BalanceAccounts>,
    /// Scaling rule. Defaults to nonnegative RAS.
    #[serde(default)]
    pub method: BalanceMethod,
    /// Relative margin tolerance in (0, 1), default 1e-10.
    pub tolerance: Option<f64>,
    /// Positive limit on complete row and column sweeps, default 1,000.
    /// Cumulative work cannot exceed one billion matrix cells across sweeps.
    pub max_iterations: Option<usize>,
}

/// Balanced flows and evidence of convergence in the supplied order and units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BalanceFit {
    /// Supplier labels in row order for both the fitted matrix and cell adjustments.
    pub sectors: Vec<String>,
    /// Purchaser labels in column order, defaulting to the supplier axis.
    pub columns: Vec<String>,
    /// Scaling rule used for both row and column sweeps.
    pub method: BalanceMethod,
    /// Balanced matrix with unchanged structural zeros.
    pub transactions: Vec<Vec<f64>>,
    /// Repaired national table when fixed accounts were supplied. Uses the
    /// original margins and no scenario or provenance fields. Signed GRAS
    /// tables are available for audit. Leontief requires nonnegative flows
    /// and independently checks account and solved-output precision.
    pub table: Option<IoSpec>,
    /// Difference between balanced and prior flow in each cell.
    pub adjustments: Vec<Vec<f64>>,
    /// Required sales totals, including those derived from accounts.
    pub row_targets: Vec<f64>,
    /// Required purchases, including those derived from accounts.
    pub column_targets: Vec<f64>,
    /// Cumulative row factors, inverted on negative flows under GRAS.
    pub row_factors: Vec<f64>,
    /// Cumulative column factors, inverted on negative flows under GRAS.
    pub column_factors: Vec<f64>,
    /// Achieved sales less targeted sales in table units.
    pub row_residuals: Vec<f64>,
    /// Achieved purchases less targeted purchases in table units.
    pub column_residuals: Vec<f64>,
    /// Largest absolute residual scaled by the larger of gross flows and absolute target.
    pub max_error: f64,
    /// Completed sweeps. Zero indicates the prior already satisfied both margins.
    pub iterations: usize,
}

/// How to combine polar paths and interpret the units of each sector contribution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OutputDecomposition {
    /// Mean of forward and reverse contribution paths in output units.
    #[default]
    Additive,
    /// Geometric means of the two polar ratios for technology and unsplit
    /// demand. Every intermediate switch must yield positive sector outputs.
    Multiplicative,
}

/// Determinants switched between the two years in the requested sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OutputFactor {
    /// Switch the Leontief inverse while holding current path demand fixed.
    Technology,
    /// Switch the entire final-sales vector, including composition and scale.
    FinalDemand,
    /// Switch total final expenditure while holding expenditure shares fixed.
    Level,
    /// Product shares overall or within each destination.
    Mix,
    /// Allocation of demand across final-use categories.
    Destination,
}

/// Final demand by use category for splitting destination and product effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DemandBreakdown {
    /// Distinct final-use labels defining the shared column order of both
    /// matrices. Each row must reproduce that sector’s reported final sales.
    pub destinations: Vec<String>,
    /// Base-period sector rows by destination, summing to base final demand.
    pub base: Vec<Vec<f64>>,
    /// Current-period sector rows in current order, summing to current final demand.
    pub current: Vec<Vec<f64>>,
}

/// Two independently balanced tables and the requested polar decomposition.
/// Each table uses its own sector order. Current values are matched by label
/// before switching. When supplied, metadata must identify increasing years
/// and agree on region, monetary unit and valuation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecompositionSpec {
    /// Earlier period in the desired output order. Only baseline accounts enter effects.
    pub base: IoSpec,
    /// Later period, with the same sector set, unit, valuation and region.
    pub current: IoSpec,
    /// Additive by default. Ratios require exactly technology and unsplit demand.
    #[serde(default)]
    pub method: OutputDecomposition,
    /// Switching order. Defaults to technology and final demand. For additive
    /// effects, replace final demand with level and mix, plus destination if supplied.
    pub factors: Option<Vec<OutputFactor>>,
    /// Required exactly when splitting demand by destination.
    pub breakdown: Option<DemandBreakdown>,
}

/// Attribution in base-period sector order. Ratios use one for no change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecompositionFit {
    /// Sector order for both years and all effects, taken from the base table.
    pub sectors: Vec<String>,
    /// Additive effects have neutral value zero and multiplicative effects one.
    pub method: OutputDecomposition,
    /// Forward switching order, reversed for the second path.
    pub factors: Vec<OutputFactor>,
    /// Earlier gross output in table units.
    pub base_output: Vec<f64>,
    /// Later gross output matched to base labels.
    pub current_output: Vec<f64>,
    /// Later output less earlier output, or later divided by earlier for ratios.
    pub change: Vec<f64>,
    /// Sector contributions of changing the total requirements matrix alone.
    pub technology: Vec<f64>,
    /// Combined final-demand contribution, including any split effects.
    pub final_demand: Vec<f64>,
    /// Aggregate demand effect when split, in table units.
    pub level: Option<Vec<f64>>,
    /// Product mix effect when split, in table units.
    pub mix: Option<Vec<f64>>,
    /// Category mix effect when split, in table units.
    pub destination: Option<Vec<f64>>,
    /// Reported change less the sum or product of the two main contributions.
    pub residual: Vec<f64>,
}

/// Balance a labelled rectangular matrix or the intermediate block of a national table.
///
/// Structural zeros remain zero. RAS can eliminate positive cells on zero
/// margins. GRAS scales positive flows directly and negative flows inversely,
/// preserving strict signs even when a mixed margin has a zero target.
/// Disconnected blocks must balance separately. For nonnegative flows
/// each margin must fit within its neighbours' combined targets. More
/// complex support constraints can still prevent convergence.
///
/// # Arguments
///
/// * `spec` - [`crate::BalanceSpec`] sets a prior matrix of flows in one unit, with
///   one row per supplier and one column per purchaser. Supply intermediate
///   sales targets by row and purchase targets by column, or leave both
///   vectors empty and supply fixed accounts for a square industry table.
///   Use GRAS for signed entries. The default RAS requires nonnegative
///   flows and targets. The default sweep limit is 1,000 and the default
///   relative tolerance is `1e-10`. Each margin error is divided by the
///   larger of the absolute target and the sum of absolute flows on that
///   margin. Empty zero margins are exact.
///
/// # Returns
///
/// A [`BalanceFit`] containing balanced transactions, adjustments and
/// residuals against both sets of targets. The number of iterations counts
/// complete sweeps. Only a request with fixed accounts returns a national
/// table. Signed flows require separate review before a Leontief solve.
///
/// # References
///
/// * Robinson, Cattaneo and El-Said (2001), [Updating and Estimating a Social
///   Accounting Matrix Using Cross Entropy Methods](https://doi.org/10.1080/09535310120026247),
///   for their description of RAS scaling.
/// * Lenzen, Wood and Gallego (2007), [Some Comments on the GRAS
///   Method](https://doi.org/10.1080/09535310701698613), for signed prior flows.
/// * Temurshoev, Miller and Bouwmeester (2013), [A Note on the GRAS
///   Method](https://doi.org/10.1080/09535314.2012.746645), for rows or columns
///   containing entries of only one sign.
///
/// # Errors
///
/// Returns a validation error for invalid shapes, signs, totals, unsupported
/// margins or excessive cumulative work. Nonrepresentable updates and failure
/// to converge within the supplied budget produce a computation error without
/// returning a partial fit.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{balance, BalanceSpec};
///
/// let fit = balance(&BalanceSpec {
///     sectors: vec!["A".into(), "B".into()],
///     transactions: vec![vec![1., 0.], vec![1., 1.]],
///     row_targets: vec![2., 4.],
///     column_targets: vec![4., 2.],
///     ..Default::default()
/// })?;
/// assert_eq!(fit.transactions[0][1], 0.0);
/// assert!(fit.table.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn balance(spec: &BalanceSpec) -> Result<BalanceFit> {
    let columns = spec.columns.as_ref().unwrap_or(&spec.sectors);
    let m = spec.sectors.len();
    let n = columns.len();
    let tolerance = spec.tolerance.unwrap_or(1e-10);
    let limit = spec.max_iterations.unwrap_or(1000);
    if m == 0
        || n == 0
        || spec.transactions.len() != m
        || !(tolerance > 0.0 && tolerance < 1.0)
        || limit == 0
    {
        return Err(Error::Validation("Balancing needs a nonempty labelled matrix, tolerance in (0, 1) and positive sweep budget".into()));
    }
    crate::check_workspace(
        m.saturating_mul(n)
            .saturating_mul(if spec.accounts.is_some() { 4 } else { 3 })
            .saturating_add(m.saturating_add(n).saturating_mul(24)),
    )?;
    crate::check_names(&spec.sectors, false)?;
    crate::check_names(columns, false)?;
    let signed = spec.method == BalanceMethod::Gras;
    for row in &spec.transactions {
        crate::macro_econ::input_output::check_row(row, n, "Prior transaction row", signed)?;
    }
    let (row_targets, column_targets) = targets(spec, columns)?;
    crate::macro_econ::input_output::check_row(&row_targets, m, "Sales margins", signed)?;
    crate::macro_econ::input_output::check_row(&column_targets, n, "Purchase margins", signed)?;
    let row_total = neumaier_sum(row_targets.iter().copied())?;
    let column_total = neumaier_sum(column_targets.iter().copied())?;
    let scale = neumaier_sum(row_targets.iter().map(|x| x.abs()))?
        .max(neumaier_sum(column_targets.iter().map(|x| x.abs()))?);
    if (row_total - column_total).abs() > 64.0 * f64::EPSILON * scale {
        return Err(Error::Validation(format!(
            "Inconsistent row and column totals {row_total} and {column_total}"
        )));
    }

    check_support(&spec.transactions, &row_targets, &column_targets, signed)?;
    let mut fit = BalanceFit {
        sectors: spec.sectors.clone(),
        columns: columns.clone(),
        method: spec.method,
        transactions: spec.transactions.clone(),
        table: None,
        adjustments: Vec::new(),
        row_targets,
        column_targets,
        row_factors: vec![1.0; m],
        column_factors: vec![1.0; n],
        row_residuals: vec![0.0; m],
        column_residuals: vec![0.0; n],
        max_error: 0.0,
        iterations: 0,
    };
    loop {
        fit.measure()?;
        if fit.max_error <= tolerance {
            fit.adjustments = fit
                .transactions
                .iter()
                .zip(&spec.transactions)
                .map(|(row, prior)| row.iter().zip(prior).map(|(x, y)| x - y).collect())
                .collect();
            fit.table = spec.accounts.as_ref().map(|accounts| IoSpec {
                sectors: fit.sectors.clone(),
                transactions: fit.transactions.clone(),
                final_demand: accounts.final_demand.clone(),
                output: Some(accounts.output.clone()),
                value_added: Some(accounts.value_added.clone()),
                ..IoSpec::default()
            });
            return Ok(fit);
        }
        if fit.iterations == limit {
            return Err(Error::Computation(format!(
                "Input-output balancing failed after {limit} sweeps, relative margin error {}",
                fit.max_error
            )));
        }
        crate::check_work(
            m.saturating_mul(n).saturating_mul(fit.iterations + 1),
            "Input-output balancing",
        )?;
        for (i, row) in fit.transactions.iter_mut().enumerate() {
            let factor = multiplier(
                row.iter().copied(),
                fit.row_targets[i],
                signed,
                &fit.sectors[i],
            )?;
            fit.row_factors[i] = scaled(fit.row_factors[i], factor)?;
            for value in row {
                *value = scaled(*value, factor)?;
            }
        }
        for (j, label) in columns.iter().enumerate() {
            let factor = multiplier(
                fit.transactions.iter().map(|row| row[j]),
                fit.column_targets[j],
                signed,
                label,
            )?;
            fit.column_factors[j] = scaled(fit.column_factors[j], factor)?;
            for row in &mut fit.transactions {
                row[j] = scaled(row[j], factor)?;
            }
        }
        fit.iterations += 1;
    }
}

// Structural zeros partition a table into independent margin systems.
// Check their totals at accounting precision even if the caller allows
// a much larger iterative residual. For nonnegative flows a margin also
// cannot exceed the entire capacity of its neighbours.
fn check_support(matrix: &[Vec<f64>], rows: &[f64], columns: &[f64], signed: bool) -> Result<()> {
    let m = rows.len();
    let n = columns.len();
    if !signed && matrix.iter().flatten().all(|&v| v > 0.0) {
        return Ok(());
    }
    let nonnegative = !signed || matrix.iter().flatten().all(|&v| v >= 0.0);
    let mut seen = vec![false; m + n];
    let mut pending = Vec::new();
    for start in 0..m + n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        pending.push(start);
        let mut sales = NeumaierAccumulator::new();
        let mut purchases = NeumaierAccumulator::new();
        let mut gross_sales = NeumaierAccumulator::new();
        let mut gross_purchases = NeumaierAccumulator::new();
        while let Some(node) = pending.pop() {
            let (target, neighbours) = if node < m {
                sales.add(rows[node])?;
                gross_sales.add(rows[node].abs())?;
                (rows[node], columns)
            } else {
                purchases.add(columns[node - m])?;
                gross_purchases.add(columns[node - m].abs())?;
                (columns[node - m], rows)
            };
            let mut capacity = NeumaierAccumulator::new();
            for (index, &limit) in neighbours.iter().enumerate() {
                let (flow, other) = if node < m {
                    (matrix[node][index], m + index)
                } else {
                    (matrix[index][node - m], index)
                };
                if flow == 0.0 || (!signed && (target == 0.0 || limit == 0.0)) {
                    continue;
                }
                if nonnegative {
                    capacity.add(limit)?;
                }
                if !seen[other] {
                    seen[other] = true;
                    pending.push(other);
                }
            }
            if nonnegative && target - capacity.get_total()? > 64.0 * f64::EPSILON * target {
                return Err(Error::Validation(
                    "Balancing margin exceeds the capacity of its nonzero support".into(),
                ));
            }
        }
        let scale = gross_sales.get_total()?.max(gross_purchases.get_total()?);
        if (sales.get_total()? - purchases.get_total()?).abs() > 64.0 * f64::EPSILON * scale {
            return Err(Error::Validation(
                "Inconsistent margin totals within a disconnected support block".into(),
            ));
        }
    }
    Ok(())
}

fn targets(spec: &BalanceSpec, columns: &[String]) -> Result<(Vec<f64>, Vec<f64>)> {
    let Some(accounts) = &spec.accounts else {
        if spec.row_targets.len() != spec.sectors.len()
            || spec.column_targets.len() != columns.len()
        {
            return Err(Error::Validation(
                "One target per row and column is required".into(),
            ));
        }
        return Ok((spec.row_targets.clone(), spec.column_targets.clone()));
    };
    if columns != spec.sectors || !spec.row_targets.is_empty() || !spec.column_targets.is_empty() {
        return Err(Error::Validation(
            "Fixed accounts require identical axes and no explicit margins".into(),
        ));
    }
    let n = columns.len();
    crate::macro_econ::input_output::check_row(&accounts.output, n, "Gross output", false)?;
    let signed = spec.method == BalanceMethod::Gras;
    crate::macro_econ::input_output::check_row(&accounts.final_demand, n, "Final sales", signed)?;
    crate::macro_econ::input_output::check_row(&accounts.value_added, n, "Primary inputs", signed)?;
    let intermediate = |v: &[f64]| accounts.output.iter().zip(v).map(|(x, y)| x - y).collect();
    Ok((
        intermediate(&accounts.final_demand),
        intermediate(&accounts.value_added),
    ))
}

fn multiplier(
    values: impl Iterator<Item = f64>,
    target: f64,
    signed: bool,
    label: &str,
) -> Result<f64> {
    let mut positive = NeumaierAccumulator::new();
    let mut negative = NeumaierAccumulator::new();
    for x in values {
        if x > 0.0 {
            positive.add(x)?;
        }
        if x < 0.0 {
            negative.add(-x)?;
        }
    }
    let (p, n) = (positive.get_total()?, negative.get_total()?);
    // Solve p*s - n/s = target. For negative targets rationalize the
    // quadratic root to avoid cancellation. Pure margins are linear.
    let factor = if p > 0.0 && n > 0.0 {
        let half = 0.5 * target.abs();
        let root = elementary::hypot(half, p.sqrt() * n.sqrt());
        if target >= 0.0 {
            root / p + half / p
        } else {
            (n / root) / (1.0 + half / root)
        }
    } else if p > 0.0 && (target > 0.0 || (!signed && target == 0.0)) {
        target / p
    } else if n > 0.0 && target < 0.0 {
        n / (-target)
    } else if p == 0.0 && n == 0.0 && target == 0.0 {
        1.0
    } else {
        return Err(Error::Validation(format!(
            "Target {target} is incompatible with the sign support of {label}"
        )));
    };
    if !factor.is_finite() || (factor == 0.0 && (signed || target != 0.0)) {
        return Err(Error::Computation(format!(
            "Unrepresentable scaling factor for {label}"
        )));
    }
    Ok(factor)
}

fn scaled(value: f64, factor: f64) -> Result<f64> {
    let result = if value < 0.0 {
        value / factor
    } else {
        value * factor
    };
    if !result.is_finite() || (result == 0.0 && value != 0.0 && factor != 0.0) {
        return Err(Error::Computation(
            "Unrepresentable balanced flow or cumulative multiplier".into(),
        ));
    }
    Ok(result)
}

fn discrepancy(values: impl Iterator<Item = f64>, target: f64, residual: &mut f64) -> Result<f64> {
    let mut sum = NeumaierAccumulator::new();
    let mut gross = NeumaierAccumulator::new();
    for x in values {
        sum.add(x)?;
        gross.add(x.abs())?;
    }
    let scale = gross.get_total()?.max(target.abs());
    *residual = sum.get_total()? - target;
    if !residual.is_finite() {
        return Err(Error::Computation("Margin residual overflow".into()));
    }
    Ok(if scale == 0.0 {
        0.0
    } else {
        residual.abs() / scale
    })
}

impl BalanceFit {
    fn measure(&mut self) -> Result<()> {
        self.max_error = 0.0;
        for (i, row) in self.transactions.iter().enumerate() {
            self.max_error = self.max_error.max(discrepancy(
                row.iter().copied(),
                self.row_targets[i],
                &mut self.row_residuals[i],
            )?);
        }
        for (j, &target) in self.column_targets.iter().enumerate() {
            self.max_error = self.max_error.max(discrepancy(
                self.transactions.iter().map(|row| row[j]),
                target,
                &mut self.column_residuals[j],
            )?);
        }
        Ok(())
    }
}

/// Attribute changes in sector output to production requirements and final demand.
///
/// Match current labels to the base period on both matrix axes. Switch the
/// requested determinants in order and then in reverse order. Average
/// contributions arithmetically for differences or geometrically for growth
/// ratios. With more than two determinants this average can depend on order.
/// Both periods must pass the sector-level baseline output check. Small
/// discrepancies from reported output enter the reconciliation residual.
/// A destination present in only one period retains its observed product
/// shares in both paths. Its entry or exit changes destination shares alone.
///
/// # Arguments
///
/// * `spec` - [`crate::DecompositionSpec`] pairs balanced accounts with matching
///   sector labels, monetary scale and valuation basis. The base table
///   determines sector order. Supply metadata for both periods or neither,
///   with strictly increasing years when present. The default additive
///   decomposition switches technology then demand. To separate destination
///   shares, supply category matrices for both years and include destination
///   in the factor order. Ratios require unsplit demand and positive outputs
///   at every switch. Scenario shocks do not enter attribution, though
///   `demand_shock`, `cost_shock` and `tax_shock` are still checked for
///   length and finiteness when loading each baseline account.
///
/// # Returns
///
/// A [`DecompositionFit`] ordered by the earlier table. Technology and
/// demand effects add in output units or multiply as ratios, depending on
/// the method. Split effects appear only for the chosen additive factors.
/// The residual measures any discrepancy with reported output changes.
///
/// # References
///
/// Dietzenbacher and Los (1998), [Structural Decomposition Techniques:
/// Sense and Sensitivity](https://doi.org/10.1080/09535319800000023), for
/// order dependence and averaging two opposite polar paths.
///
/// # Errors
///
/// Returns a validation error for incompatible accounts, incoherent factor
/// sets, unbalanced destination flows or nonpositive multiplicative paths.
/// Propagates numerical errors from the Leontief model and rejects effects
/// that fail to reconcile.
pub fn decompose(spec: &DecompositionSpec) -> Result<DecompositionFit> {
    let factors = factor_order(spec)?;
    let labels = &spec.base.sectors;
    let n = labels.len();
    let destinations = spec.breakdown.as_ref().map_or(1, |b| b.destinations.len());
    // Hold one matched account while the second dense national solve runs.
    crate::check_workspace(
        n.saturating_mul(
            n.saturating_mul(9)
                .saturating_add(destinations.saturating_mul(4))
                .saturating_add(180),
        ),
    )?;
    if n != spec.current.sectors.len() {
        return Err(Error::Validation(
            "Both periods require the same sectors".into(),
        ));
    }
    match (&spec.base.metadata, &spec.current.metadata) {
        (None, None) => {}
        (Some(a), Some(b))
            if a.region == b.region
                && a.unit == b.unit
                && a.valuation == b.valuation
                && a.final_demand_label == b.final_demand_label
                && a.primary_input_label == b.primary_input_label
                && a.year < b.year => {}
        _ => return Err(Error::Validation(
            "Periods require comparable accounts, valuation, region, unit and chronological years"
                .into(),
        )),
    }
    if let Some(split) = &spec.breakdown {
        if destinations == 0 {
            return Err(Error::Validation(
                "Demand splitting needs destination labels".into(),
            ));
        }
        crate::check_names(&split.destinations, false)?;
    }
    let split = factors.contains(&OutputFactor::Level);
    let mut base = Period::new(
        &spec.base,
        labels,
        split,
        destinations,
        spec.breakdown.as_ref().map(|b| b.base.as_slice()),
    )?;
    let mut current = Period::new(
        &spec.current,
        labels,
        split,
        destinations,
        spec.breakdown.as_ref().map(|b| b.current.as_slice()),
    )?;
    // With no sales a conditional product mix is unobserved. Hold it
    // constant so counterfactual shares still sum to one after a switch.
    for (j, (&before, &after)) in base.shares.iter().zip(&current.shares).enumerate() {
        if (before == 0.0) != (after == 0.0) {
            for (a, b) in base.mix.iter_mut().zip(&mut current.mix) {
                if before == 0.0 {
                    a[j] = b[j];
                } else {
                    b[j] = a[j];
                }
            }
        }
    }
    let ratios = spec.method == OutputDecomposition::Multiplicative;
    let mut effects = vec![vec![0.0; n]; factors.len()];
    // Use the same L f computation at the endpoints and each intermediate
    // switch. Small differences from reported output belong in the residual,
    // never in the contribution of an unchanged determinant.
    let start = counterfactual(&base, &current, &[])?;
    for reverse in [false, true] {
        let mut previous = start.clone();
        let mut switched = Vec::with_capacity(factors.len());
        for i in 0..factors.len() {
            let j = if reverse { factors.len() - 1 - i } else { i };
            switched.push(factors[j]);
            let next = counterfactual(&base, &current, &switched)?;
            for ((effect, &a), &b) in effects[j].iter_mut().zip(&previous).zip(&next) {
                if ratios && (a <= 0.0 || b <= 0.0) {
                    return Err(Error::Validation(
                        "Multiplicative decomposition requires positive output at every switch"
                            .into(),
                    ));
                }
                *effect += if ratios {
                    0.5 * finstack_quant_core::math::stable_positive_log_ratio(b, a)?
                } else {
                    0.5 * (b - a)
                };
            }
            previous = next;
        }
    }
    if ratios {
        for effect in effects.iter_mut().flatten() {
            *effect = elementary::exp(*effect);
            if !effect.is_finite() || *effect == 0.0 {
                return Err(Error::Computation(
                    "Decomposition ratio outside the finite positive range".into(),
                ));
            }
        }
    }
    let contribution = |target| {
        factors
            .iter()
            .position(|&f| f == target)
            .map(|index| effects[index].clone())
    };
    let technology = contribution(OutputFactor::Technology)
        .ok_or_else(|| Error::Validation("Missing technology effect".into()))?;
    let mut final_demand = Vec::with_capacity(n);
    let mut change = Vec::with_capacity(n);
    let mut residual = Vec::with_capacity(n);
    for (i, &tech) in technology.iter().enumerate() {
        let a = base.output[i];
        let b = current.output[i];
        let demand = neumaier_sum(
            factors
                .iter()
                .zip(&effects)
                .filter_map(|(&f, v)| (f != OutputFactor::Technology).then_some(v[i])),
        )?;
        let observed = if ratios { b / a } else { b - a };
        let explained = if ratios { tech * demand } else { tech + demand };
        let error = observed - explained;
        let scale = if ratios {
            observed
        } else {
            a.max(b).max(tech.abs()).max(demand.abs())
        };
        if !error.is_finite() || (ratios && observed == 0.0) || error.abs() > 1e-9 * scale {
            return Err(Error::Computation(format!(
                "Output effects fail to reconcile in sector {}",
                labels[i]
            )));
        }
        final_demand.push(demand);
        change.push(observed);
        residual.push(error);
    }
    Ok(DecompositionFit {
        sectors: labels.clone(),
        method: spec.method,
        level: contribution(OutputFactor::Level),
        mix: contribution(OutputFactor::Mix),
        destination: contribution(OutputFactor::Destination),
        factors,
        base_output: base.output,
        current_output: current.output,
        change,
        technology,
        final_demand,
        residual,
    })
}

fn factor_order(spec: &DecompositionSpec) -> Result<Vec<OutputFactor>> {
    use OutputFactor::{Destination, FinalDemand, Level, Mix, Technology};
    let expected = if spec.breakdown.is_some() {
        vec![Technology, Level, Mix, Destination]
    } else if spec
        .factors
        .as_ref()
        .is_some_and(|f| f.contains(&Level) || f.contains(&Mix))
    {
        vec![Technology, Level, Mix]
    } else {
        vec![Technology, FinalDemand]
    };
    if spec.method == OutputDecomposition::Multiplicative && expected.len() != 2 {
        return Err(Error::Validation(
            "Growth ratios require unsplit demand".into(),
        ));
    }
    if let Some(order) = &spec.factors {
        if order.len() != expected.len() || !expected.iter().all(|f| order.contains(f)) {
            return Err(Error::Validation(
                "Specify technology and either final demand or all demand components exactly once"
                    .into(),
            ));
        }
        Ok(order.clone())
    } else {
        Ok(expected)
    }
}

struct Period {
    output: Vec<f64>,
    requirements: Vec<Vec<f64>>,
    demand: Vec<f64>,
    level: f64,
    mix: Vec<Vec<f64>>,
    shares: Vec<f64>,
}

impl Period {
    fn new(
        spec: &IoSpec,
        labels: &[String],
        split: bool,
        width: usize,
        flows: Option<&[Vec<f64>]>,
    ) -> Result<Self> {
        let fit = crate::macro_econ::input_output::baseline(spec)?;
        let indices: Vec<_> = labels
            .iter()
            .map(|name| {
                spec.sectors
                    .iter()
                    .position(|x| x == name)
                    .ok_or_else(|| Error::Validation(format!("Current table lacks sector {name}")))
            })
            .collect::<Result<_>>()?;
        let output = indices.iter().map(|&i| fit.output[i]).collect();
        let requirements = indices
            .iter()
            .map(|&i| indices.iter().map(|&j| fit.inverse[(i, j)]).collect())
            .collect();
        let demand: Vec<_> = indices.iter().map(|&i| spec.final_demand[i]).collect();
        if !split {
            return Ok(Self {
                output,
                requirements,
                demand,
                level: 0.0,
                mix: Vec::new(),
                shares: Vec::new(),
            });
        }
        let level = neumaier_sum(demand.iter().copied())?;
        if level <= 0.0 {
            return Err(Error::Validation(
                "Demand mix requires positive total final demand".into(),
            ));
        }
        let mut mix: Vec<Vec<f64>> = if let Some(rows) = flows {
            if rows.len() != labels.len() {
                return Err(Error::Validation(
                    "Destination matrix requires one row per sector".into(),
                ));
            }
            for (row, &total) in rows.iter().zip(&spec.final_demand) {
                crate::macro_econ::input_output::check_row(
                    row,
                    width,
                    "Final uses by destination",
                    false,
                )?;
                if (neumaier_sum(row.iter().copied())? - total).abs() > 1e-10 * total {
                    return Err(Error::Validation(
                        "Destination flows do not add to final demand".into(),
                    ));
                }
            }
            indices.iter().map(|&i| rows[i].clone()).collect()
        } else {
            demand.iter().map(|&v| vec![v]).collect()
        };
        let mut shares = Vec::with_capacity(width);
        for j in 0..width {
            let volume = neumaier_sum(mix.iter().map(|row| row[j]))?;
            shares.push(volume / level);
            if volume > 0.0 {
                for row in &mut mix {
                    row[j] /= volume;
                }
            }
        }
        Ok(Self {
            output,
            requirements,
            demand,
            level,
            mix,
            shares,
        })
    }
}

fn counterfactual(base: &Period, current: &Period, switched: &[OutputFactor]) -> Result<Vec<f64>> {
    let at = |factor| {
        if switched.contains(&factor) {
            current
        } else {
            base
        }
    };
    let requirements = &at(OutputFactor::Technology).requirements;
    let demand = if base.mix.is_empty() {
        at(OutputFactor::FinalDemand).demand.clone()
    } else {
        let level = at(OutputFactor::Level).level;
        let shares = &at(OutputFactor::Destination).shares;
        at(OutputFactor::Mix)
            .mix
            .iter()
            .map(|row| neumaier_sum(row.iter().zip(shares).map(|(x, y)| x * (y * level))))
            .collect::<Result<Vec<_>>>()?
    };
    requirements
        .iter()
        .map(|row| scaled_dot(row, &demand))
        .collect()
}
