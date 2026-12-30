//! Joint quarterly driver paths and Gaussian scenario conditioning.
//!
//! The bridge supplies one joint distribution through the decision quarter.
//! VAR innovations enter only after that quarter. The scenario update uses
//! the same fitted coefficients, innovation covariance and unrestricted path.

use crate::{
    KalmanSpec, VarSpec, check_names, check_workspace, kalman, select_lags,
    series::var::{ROOT_LIMIT, reduced_form},
};
use finstack_quant_core::{
    Error, Result,
    math::{linalg::validate_covariance_matrix, summation::scaled_dot_pairs},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Joint Gaussian prior moments for pending quarterly driver coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InitialMoments {
    /// Joint mean vector in `(quarter, driver)` order from the first pending quarter through `current`.
    pub mean: Vec<f64>,
    /// Joint covariance flattened by row, in products of the two driver units.
    /// Both axes follow `mean` and have length `mean.len()`.
    pub covariance: Vec<f64>,
}

fn default_max_lags() -> usize {
    1
}

/// Inputs for unconditional and scenario-conditioned quarterly VAR paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionalVarSpec {
    /// Distinct nonblank driver labels in the column order of every history row.
    pub names: Vec<String>,
    /// Consecutive released quarterly driver rows paired as `(period, values)`.
    pub history: Vec<(i32, Vec<f64>)>,
    /// Required joint moments from the first quarter after `history` through
    /// `current` when releases are pending. Omit if `history` reaches `current`.
    #[serde(default)]
    pub initial: Option<InitialMoments>,
    /// Decision quarter ordinal anchoring horizon zero of scenario restrictions.
    pub current: i32,
    /// Inclusive final fiscal quarter ordinal (`end >= current`).
    pub end: i32,
    /// Positive upper bound for common-window Schwarz BIC lag selection. Defaults to one.
    #[serde(default = "default_max_lags")]
    pub max_lags: usize,
    /// Each named set conditions the same baseline independently. Restrictions
    /// within a set apply jointly. An empty list returns only the baseline.
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
}

/// Baseline and successfully conditioned quarterly VAR scenario paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConditionalVarFit {
    /// Baseline `"base"` path followed by successfully conditioned scenario paths.
    pub paths: Vec<MacroPath>,
    /// Diagnostic messages for scenario restriction sets that could not be conditioned.
    pub warnings: Vec<String>,
}

/// A named set of simultaneous restrictions on quarterly driver coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Nonblank unique scenario key. The unrestricted path reserves "base".
    pub name: String,
    /// Nonempty restrictions with distinct driver and horizon pairs within
    /// this scenario. Guidance errors are independent across coordinates.
    pub restrictions: Vec<Restriction>,
}

/// Hard or noisy guidance for one driver and fiscal quarter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Restriction {
    /// Exact driver label in the quarterly system.
    pub driver: String,
    /// Number of fiscal quarters from the decision quarter, zero for the current quarter.
    pub horizon: u32,
    /// Same unit as the underlying series, such as decimal annual rate.
    pub unit: String,
    /// Absolute level or additive change in driver units. For a decimal rate, 200 bp is 0.02.
    pub value: f64,
    /// If true, add the value to the unrestricted mean at this coordinate.
    pub relative: bool,
    /// Independent guidance noise variance in squared driver units. Zero fixes the coordinate.
    pub variance: f64,
}

/// Realized restriction, including the absolute target and the remaining discrepancy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestrictionResult {
    /// Input assumption with its unit, horizon, interpretation and uncertainty.
    pub restriction: Restriction,
    /// Fiscal quarter ordinal at which the restriction applies to the named driver.
    pub period: i32,
    /// Unrestricted driver mean in original units before applying any scenario guidance.
    pub base: f64,
    /// Absolute restricted value after resolving any additive change.
    pub target: f64,
    /// Conditional driver mean after applying all restrictions jointly.
    pub conditioned: f64,
    /// Conditional mean minus the absolute target in driver units.
    pub residual: f64,
}

/// Joint quarterly moments at fixed fitted parameters for a base or scenario path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MacroPath {
    /// Scenario key, with "base" identifying the unrestricted moments.
    pub name: String,
    /// Driver labels in the same order within each quarter.
    pub names: Vec<String>,
    /// First fiscal quarter ordinal. Includes all pending quarters through the decision quarter.
    pub first: i32,
    /// Driver means in original units, by ascending quarter and then driver,
    /// through the last requested forecast quarter. Later restrictions affect
    /// the joint moments but only their diagnostics extend past this axis.
    pub mean: Vec<f64>,
    /// Joint row-major covariance on the two stacked mean axes, in products of driver units.
    pub covariance: Vec<f64>,
    /// Lag order selected by common-window Schwarz BIC.
    pub lags: usize,
    /// Largest absolute companion root, strictly less than one.
    pub spectral_radius: f64,
    /// Equation rows, each with an intercept then driver slopes from lag one onward.
    pub coefficients: Vec<f64>,
    /// Row-major covariance of one quarterly innovation, using the ML divisor.
    pub innovation_covariance: Vec<f64>,
    /// Fitted innovations, oldest quarter first then driver, through the last common release.
    pub innovations: Vec<f64>,
    /// Number of fitted innovation rows after losing the initial lags.
    pub n_obs: usize,
    /// Jointly applied restrictions in input order. Empty for the base case.
    pub restrictions: Vec<RestrictionResult>,
    /// True because forecast uncertainty excludes parameter estimation error.
    pub fixed_parameters: bool,
}

/// Fit a quarterly VAR by BIC and condition the baseline path on optional driver scenarios.
///
/// # Arguments
///
/// * `spec` - [`crate::ConditionalVarSpec`] pairs consecutive fiscal quarter ordinals
///   with finite driver rows in `names` order. For history ending before `current`,
///   supply joint bridge moments for every missing quarter through `current`. Omit them
///   when that quarter is observed. Specify an inclusive `end` at or after `current`, a
///   positive BIC lag cap (default one) and any named restrictions with horizons
///   measured from `current`.
///
/// # Returns
///
/// The unrestricted `base` path followed by successfully conditioned paths
/// and separate warnings for failed scenarios. Each path stacks quarters
/// then drivers on both covariance axes. Restrictions beyond `end` can
/// change earlier moments without extending the reported mean vector.
///
/// # Errors
///
/// Rejects invalid driver labels, duplicate or gapped history periods, nonfinite entries,
/// mismatched initial bridge moments, an unstable VAR or excessive workspace usage.
/// Individual scenario conditioning failures are collected in `warnings`.
///
/// # References
///
/// Waggoner and Zha (1998), [Conditional forecasts in dynamic multivariate models](https://fraser.stlouisfed.org/title/working-papers-federal-reserve-bank-atlanta-8586/conditional-forecasts-dynamic-multivariate-models-656664/fulltext),
/// motivate conditioning a path on restrictions. This function freezes the VAR
/// parameters and treats errors in noisy guidance as independent.
pub fn conditional_var(spec: &ConditionalVarSpec) -> Result<ConditionalVarFit> {
    check_names(&spec.names, false)?;
    let k = spec.names.len();
    check_workspace(
        spec.history
            .len()
            .saturating_mul(k.saturating_add(4))
            .saturating_add(spec.initial.as_ref().map_or(0, |init| {
                init.covariance.len().saturating_add(init.mean.len())
            })),
    )?;
    let mut history = BTreeMap::new();
    for (period, row) in &spec.history {
        if row.len() != k || row.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "VAR history rows must match names and contain only finite values".into(),
            ));
        }
        if history.insert(*period, row.clone()).is_some() {
            return Err(Error::Validation("Duplicate VAR history period".into()));
        }
    }
    if let Some(init) = &spec.initial
        && (init.mean.iter().any(|v| !v.is_finite())
            || init.covariance.iter().any(|v| !v.is_finite())
            || init.covariance.len() != init.mean.len().saturating_mul(init.mean.len()))
    {
        return Err(Error::Validation(
            "Initial bridge moments require finite mean vector and square covariance matrix".into(),
        ));
    }
    let (paths, warnings) = macro_paths(
        &history,
        &spec.names,
        spec.initial
            .as_ref()
            .map(|init| (init.mean.as_slice(), init.covariance.as_slice())),
        spec.current,
        spec.end,
        spec.max_lags,
        &spec.scenarios,
    )?;
    Ok(ConditionalVarFit { paths, warnings })
}

/// Validate scenario definitions independently of model availability.
///
/// # Arguments
///
/// * `scenarios` - Joint guidance sets with unique names and no duplicate
///   driver/horizon coordinates within a set. Empty selects the base path alone.
/// * `names` - All permitted quarterly driver labels, matched exactly.
pub(crate) fn validate_scenarios(scenarios: &[Scenario], names: &[String]) -> Result<()> {
    let mut labels = BTreeSet::from(["base"]);
    for scenario in scenarios {
        if scenario.name.trim().is_empty()
            || !labels.insert(&scenario.name)
            || scenario.restrictions.is_empty()
        {
            return Err(Error::Validation(
                "Scenarios need distinct names other than base and at least one restriction".into(),
            ));
        }
        let mut coordinates = BTreeSet::new();
        for r in &scenario.restrictions {
            if !names.contains(&r.driver)
                || r.unit.trim().is_empty()
                || !r.value.is_finite()
                || !(r.variance >= 0.0 && r.variance.is_finite())
                || !coordinates.insert((r.horizon, &r.driver))
            {
                return Err(Error::Validation(format!(
                    "Invalid or repeated restriction on {} at +{} in scenario {}",
                    r.driver, r.horizon, scenario.name
                )));
            }
        }
    }
    Ok(())
}

// A lag equation uses the most recent quarter first, preserving driver order
// within a quarter. Older known observations have zero covariance with all paths.
fn lag_sum(
    coefficients: &[f64],
    width: usize,
    prefix: &[f64],
    history: &[f64],
    offset: f64,
) -> Result<f64> {
    // The mean includes released history. For covariance, the omitted
    // earlier lags are known constants and contribute zero.
    let active = coefficients.len().min(history.len() + prefix.len());
    let lags = history
        .chunks_exact(width)
        .rev()
        .chain(prefix.chunks_exact(width).rev())
        .flatten()
        .copied();
    let terms = coefficients[..active].iter().copied().zip(lags);
    scaled_dot_pairs(std::iter::once((offset, 1.)).chain(terms))
}

fn propagate(
    prefix: &[f64],
    initial: (&[f64], &[f64]),
    width: usize,
    steps: usize,
    coefficients: &[f64],
    innovation: &[f64],
) -> Result<(Vec<f64>, Vec<f64>)> {
    let (seed, prior) = initial;
    let start = seed.len();
    validate_covariance_matrix(prior, start)?;
    let d = start + steps * width;
    let mut mean = Vec::with_capacity(d);
    mean.extend_from_slice(seed);
    let mut cov = vec![0.0; d * d];
    for (row, source) in cov.chunks_exact_mut(d).zip(prior.chunks_exact(start)) {
        row[..start].copy_from_slice(source);
    }
    let equations = coefficients.chunks_exact(coefficients.len() / width);
    for t in (start..d).step_by(width) {
        // Cov(x_t, x_s) = sum_l A_l Cov(x_{t-l}, x_s) for s < t.
        for (i, equation) in equations.clone().enumerate() {
            let next = lag_sum(&equation[1..], width, prefix, &mean[..t], equation[0])?;
            mean.push(next);
            for j in 0..t {
                let c = lag_sum(&equation[1..], width, &[], &cov[j * d..j * d + t], 0.0)?;
                cov[(t + i) * d + j] = c;
                cov[j * d + t + i] = c;
            }
        }
        // Use those cross-date blocks to form the new variance and add
        // exactly one independent shock, never a second bridge innovation.
        for (i, equation) in equations.clone().enumerate() {
            for j in 0..=i {
                let begin = (t + j) * d;
                let c = lag_sum(
                    &equation[1..],
                    width,
                    &[],
                    &cov[begin..begin + t],
                    innovation[i * width + j],
                )?;
                cov[(t + i) * d + t + j] = c;
                cov[(t + j) * d + t + i] = c;
            }
        }
    }
    validate_covariance_matrix(&cov, d)?;
    Ok((mean, cov))
}

fn condition(
    base: &MacroPath,
    current: i32,
    scenario: &Scenario,
    prefix: &[f64],
    initial: (&[f64], &[f64]),
) -> Result<MacroPath> {
    // Solve only this scenario's extra quarters. The unrestricted forecast and
    // all other scenarios keep their original axes, including the RNG dimension.
    let horizon = scenario
        .restrictions
        .iter()
        .map(|r| r.horizon)
        .max()
        .unwrap_or(0);
    current
        .checked_add_unsigned(horizon)
        .ok_or_else(|| Error::Validation("Restricted fiscal quarter overflow".into()))?;
    let steps = horizon as usize;
    let width = base.names.len();
    let n = base.mean.len();
    let (mean, covariance) = if steps > (n - initial.0.len()) / width {
        let working = initial.0.len().saturating_add(steps.saturating_mul(width));
        check_workspace(working.saturating_mul(working).saturating_mul(40))?;
        propagate(
            prefix,
            initial,
            width,
            steps,
            &base.coefficients,
            &base.innovation_covariance,
        )?
    } else {
        (base.mean.clone(), base.covariance.clone())
    };
    let d = mean.len();
    let count = scenario.restrictions.len();
    if count > d {
        return Err(Error::Validation(
            "More restrictions than driver coordinates".into(),
        ));
    }
    let mut observation = vec![0.0; count * d];
    let mut noise = vec![0.0; count * count];
    let mut values = Vec::with_capacity(count);
    let mut selected = Vec::with_capacity(count);
    for (i, r) in scenario.restrictions.iter().enumerate() {
        let period = current
            .checked_add_unsigned(r.horizon)
            .ok_or_else(|| Error::Validation("Restricted fiscal quarter overflow".into()))?;
        let driver = base
            .names
            .iter()
            .position(|name| name == &r.driver)
            .ok_or_else(|| Error::Validation("Unknown restricted driver".into()))?;
        let row = usize::try_from(i64::from(period) - i64::from(base.first))
            .map_err(|_| Error::Validation("Restriction precedes the forecast horizon".into()))?;
        if row >= d / base.names.len() {
            return Err(Error::Validation(
                "Restriction beyond the forecast horizon".into(),
            ));
        }
        let index = row * base.names.len() + driver;
        let sd = covariance[index * d + index].sqrt();
        if sd == 0.0 {
            return Err(Error::Validation(format!(
                "Cannot restrict known {} in quarter {period}",
                r.driver
            )));
        }
        let target = if r.relative {
            mean[index] + r.value
        } else {
            r.value
        };
        if !target.is_finite() {
            return Err(Error::Validation(
                "Nonfinite resolved scenario target".into(),
            ));
        }
        values.push(Some(target));
        selected.push((index, period, target, mean[index], sd));
        observation[i * d + index] = 1.0;
        noise[i * count + i] = r.variance;
    }

    // Treat the entire stacked path as one Gaussian state. A single batch
    // update reuses the scaled, pivoted Core solve and Joseph covariance
    // from the Kalman filter. No transition or additional shock is applied.
    let updated = kalman(
        &values,
        &KalmanSpec {
            initial_mean: mean,
            initial_covariance: covariance,
            transition: vec![0.0; d * d],
            state_offset: vec![0.0; d],
            process_covariance: vec![0.0; d * d],
            observation,
            observation_offset: vec![0.0; count],
            measurement_covariance: noise,
            horizon: 0,
        },
    )?;
    let mut path = MacroPath {
        name: scenario.name.clone(),
        mean: updated.filtered_mean,
        covariance: updated.filtered_covariance,
        restrictions: Vec::with_capacity(count),
        ..base.clone()
    };
    for (r, (index, period, target, unrestricted, sd)) in scenario.restrictions.iter().zip(selected)
    {
        if r.variance == 0.0 {
            let scale = sd.max(target.abs()).max(unrestricted.abs());
            if (path.mean[index] - target).abs() > 1e-10 * scale
                || path.covariance[index * d + index].sqrt() > 1e-10 * sd
            {
                return Err(Error::Computation(
                    "Hard scenario restriction failed numerical verification".into(),
                ));
            }
            // Publish deterministic cells exactly, including in subsequent draws.
            path.mean[index] = target;
            for j in 0..d {
                path.covariance[index * d + j] = 0.0;
                path.covariance[j * d + index] = 0.0;
            }
        }
        let residual = path.mean[index] - target;
        if !residual.is_finite() {
            return Err(Error::Computation(
                "Scenario residual is not representable".into(),
            ));
        }
        path.restrictions.push(RestrictionResult {
            restriction: r.clone(),
            period,
            base: unrestricted,
            target,
            conditioned: path.mean[index],
            residual,
        });
    }
    validate_covariance_matrix(&path.covariance, d)?;
    // Marginalize after conditioning. A restriction beyond the projection can
    // still change earlier quarters via their cross-date covariances.
    if d > n {
        path.mean.truncate(n);
        path.mean.shrink_to_fit();
        let mut marginal = Vec::with_capacity(n * n);
        for row in path.covariance.chunks_exact(d).take(n) {
            marginal.extend_from_slice(&row[..n]);
        }
        path.covariance = marginal;
    }
    Ok(path)
}

/// Fit once on consecutive, released driver rows and apply all scenarios to that base.
///
/// # Arguments
///
/// * `history` - Complete released driver rows by consecutive fiscal quarter ordinal.
/// * `names` - Unique driver labels in the same order as every observation row.
/// * `initial` - Joint bridge mean and row-major covariance in quarter then driver
///   order, from the first missing quarter through the current one. Omit if current
///   is fully released. Known coordinates must have zero variance.
/// * `current` - Fiscal quarter ordinal of the decision, including updates.
/// * `end` - Inclusive last requested quarter. Later guidance is conditioned
///   jointly before marginalizing onto the requested path.
/// * `max_lags` - Positive upper bound for common-window BIC selection.
/// * `scenarios` - Guidance sets to apply separately to the unrestricted fit.
pub(crate) fn macro_paths(
    history: &BTreeMap<i32, Vec<f64>>,
    names: &[String],
    initial: Option<(&[f64], &[f64])>,
    current: i32,
    end: i32,
    max_lags: usize,
    scenarios: &[Scenario],
) -> Result<(Vec<MacroPath>, Vec<String>)> {
    validate_scenarios(scenarios, names)?;
    let k = names.len();
    let (&last, last_row) = history
        .last_key_value()
        .ok_or_else(|| Error::Validation("No common quarterly macro history".into()))?;
    if last > current
        || end < current
        || k == 0
        || max_lags == 0
        || history.values().any(|v| v.len() != k)
        || history
            .keys()
            .zip(history.keys().skip(1))
            .any(|(&a, &b)| a.checked_add(1) != Some(b))
    {
        return Err(Error::Validation("Macro paths require consecutive released rows, aligned drivers and valid quarterly horizons and lag limits".into()));
    }
    let first = last.saturating_add(1).min(current);
    let quarters = usize::try_from(i64::from(end) - i64::from(first) + 1)
        .map_err(|_| Error::Validation("Quarterly path is too long".into()))?;
    let d = quarters.saturating_mul(k);
    let copies = scenarios.len().saturating_add(1);
    let retained = history.len().saturating_mul(k).saturating_add(
        max_lags
            .saturating_add(2)
            .saturating_mul(k)
            .saturating_mul(k),
    );
    check_workspace(
        d.saturating_mul(d)
            .saturating_mul(copies.saturating_add(40))
            .saturating_add(retained.saturating_mul(copies.saturating_add(2))),
    )?;
    let steps = (i64::from(end) - i64::from(current)) as usize;
    let pending = (i64::from(current) - i64::from(last)) as usize;
    let known = vec![0.0; k * k];
    let (seed, prior) = match initial {
        None if pending == 0 => (last_row.as_slice(), known.as_slice()),
        Some((m, c))
            if pending > 0 && m.len() == pending * k && m.iter().all(|x| x.is_finite()) =>
        {
            (m, c)
        }
        _ => return Err(Error::Validation(
            "Supply joint bridge moments exactly for missing quarters through the decision quarter"
                .into(),
        )),
    };
    let released: Vec<_> = history.values().flatten().copied().collect();
    let mut spec = VarSpec {
        names: names.to_vec(),
        lags: max_lags,
        intercept: true,
        horizon: steps.max(1),
    };
    spec.lags = select_lags(&released, &spec)?.bic;
    let (fit, spectral_radius) = reduced_form(&released, &spec, false)?;
    if spectral_radius >= ROOT_LIMIT {
        return Err(Error::Validation("Unstable macro VAR".into()));
    }
    let previous = released.len() - if pending == 0 { k } else { 0 };
    let (mean, covariance) = propagate(
        &released[..previous],
        (seed, prior),
        k,
        steps,
        &fit.coefficients,
        &fit.covariance,
    )?;
    let base = MacroPath {
        name: "base".into(),
        names: names.to_vec(),
        first,
        mean,
        covariance,
        lags: spec.lags,
        spectral_radius,
        coefficients: fit.coefficients,
        innovation_covariance: fit.covariance,
        innovations: fit.innovations,
        n_obs: fit.nobs,
        restrictions: Vec::new(),
        fixed_parameters: true,
    };
    let mut paths = Vec::with_capacity(copies);
    paths.push(base);
    let mut warnings = Vec::new();
    for scenario in scenarios {
        // A singular set of views can fail even with a sound baseline VAR.
        // Never discard that baseline or other independent sets of views.
        match condition(
            &paths[0],
            current,
            scenario,
            &released[..previous],
            (seed, prior),
        ) {
            Ok(path) => paths.push(path),
            Err(e) => warnings.push(format!("Scenario {}: {e}", scenario.name)),
        }
    }
    Ok((paths, warnings))
}

/// Released driver rows followed by one macro path's projected means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DriverSpliceSpec {
    /// Driver labels in the output column order, such as a frozen ARDL fit's `spec.names`.
    /// Every label must appear in `path.names`.
    pub names: Vec<String>,
    /// Released driver rows paired as `(period, values)` in `names` order, strictly
    /// increasing and strictly before `path.first`. May be empty.
    #[serde(default)]
    pub drivers: Vec<(i32, Vec<f64>)>,
    /// Base or scenario path from [`conditional_var`]; its means fill the quarters
    /// from `path.first` through `end`.
    pub path: MacroPath,
    /// Inclusive last fiscal quarter ordinal, from `path.first` through the path's last quarter.
    pub end: i32,
}

/// Append one macro path's mean driver rows to the released rows.
///
/// The result is the `drivers` input of [`crate::predict_ardl`] for that scenario:
/// the released rows unchanged, then one row per quarter from `path.first` through
/// `end` holding the path's means for `names`, reordered from `path.names`.
///
/// # Arguments
///
/// * `spec` - [`crate::DriverSpliceSpec`] selects and orders columns from one macro
///   path by exact driver name. Supply released rows in increasing fiscal order,
///   already in the requested column order and strictly before `path.first`. Set `end`
///   to a quarter on the path, inclusive. Use consistent units across the splice.
///
/// # Returns
///
/// Chronological driver rows in `spec.names` order, ready for the frozen
/// borrower equation. The splice copies projected means only. For joint
/// predictive uncertainty use [`crate::simulate_ardl()`] with the original path.
///
/// # Errors
///
/// Rejects invalid or unknown labels, released rows of the wrong width, nonfinite
/// values, released periods that repeat, decrease or reach `path.first`, a path
/// mean that is not whole quarters, and an `end` outside the path.
pub fn splice_drivers(spec: &DriverSpliceSpec) -> Result<Vec<(i32, Vec<f64>)>> {
    check_names(&spec.names, false)?;
    check_names(&spec.path.names, false)?;
    let width = spec.path.names.len();
    let cols: Vec<usize> = spec
        .names
        .iter()
        .map(|name| {
            spec.path
                .names
                .iter()
                .position(|col| col == name)
                .ok_or_else(|| {
                    Error::Validation(format!("Macro path has no driver named {name:?}"))
                })
        })
        .collect::<Result<_>>()?;
    if spec.path.mean.is_empty()
        || !spec.path.mean.len().is_multiple_of(width)
        || spec.path.mean.iter().any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "Macro path mean must hold finite whole quarters of its drivers".into(),
        ));
    }
    let quarters = spec.path.mean.len() / width;
    let last = i64::from(spec.path.first) + quarters as i64 - 1;
    if spec.end < spec.path.first || i64::from(spec.end) > last {
        return Err(Error::Validation(format!(
            "end {} must lie within the macro path quarters {}..={last}",
            spec.end, spec.path.first
        )));
    }
    check_workspace(
        spec.drivers
            .len()
            .saturating_add(quarters)
            .saturating_mul(cols.len().saturating_add(2)),
    )?;
    let mut previous = None;
    for (period, row) in &spec.drivers {
        if row.len() != cols.len() || row.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "Released driver rows must match names and be finite".into(),
            ));
        }
        if previous.is_some_and(|p| p >= *period) || *period >= spec.path.first {
            return Err(Error::Validation(
                "Released driver periods must increase strictly and end before path.first".into(),
            ));
        }
        previous = Some(*period);
    }
    let mut rows = spec.drivers.clone();
    for (offset, period) in (spec.path.first..=spec.end).enumerate() {
        let quarter = &spec.path.mean[offset * width..(offset + 1) * width];
        rows.push((period, cols.iter().map(|&c| quarter[c]).collect()));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::var;
    use finstack_quant_test_utils::golden::load_suite_from_str;

    #[derive(Deserialize)]
    struct Case {
        known: bool,
        current: i32,
        end: i32,
        first: i32,
        history: Vec<f64>,
        initial: Vec<f64>,
        prior: Vec<f64>,
        p: usize,
        beta: Vec<f64>,
        sigma: Vec<f64>,
        innovations: Vec<f64>,
        base_mean: Vec<f64>,
        base_covariance: Vec<f64>,
        scenario_mean: Vec<f64>,
        scenario_covariance: Vec<f64>,
    }

    fn cases() -> Vec<Case> {
        load_suite_from_str::<Case>(include_str!("../../tests/golden/conditional.json"))
            .unwrap()
            .cases
    }

    fn history(values: &[f64]) -> BTreeMap<i32, Vec<f64>> {
        (1..)
            .zip(values.as_chunks::<2>().0.iter().map(|r| r.to_vec()))
            .collect()
    }

    fn scenario() -> Scenario {
        Scenario {
            name: "downside".into(),
            restrictions: vec![
                Restriction {
                    driver: "activity".into(),
                    horizon: 1,
                    unit: "decimal".into(),
                    relative: true,
                    value: -0.02,
                    variance: 0.0,
                },
                Restriction {
                    driver: "rate".into(),
                    horizon: 2,
                    unit: "decimal".into(),
                    relative: false,
                    value: 0.028,
                    variance: 0.000009,
                },
            ],
        }
    }

    fn compare(got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len());
        for (i, (a, b)) in got.iter().zip(want).enumerate() {
            assert!(
                (a - b).abs() <= 1e-10 + 1e-8 * b.abs(),
                "coordinate {i}: {a} vs {b}"
            );
        }
    }

    #[test]
    fn propagation_keeps_intercepts_when_large_lag_products_cancel() -> Result<()> {
        // Equal inputs cancel in both equations. The known initial state
        // leaves only the independent unit innovations in the next quarter.
        let (mean, cov) = propagate(
            &[],
            (&[f64::MAX, f64::MAX], &[0.; 4]),
            2,
            1,
            &[3., 2., -2., -4., 2., -2.],
            &[1., 0., 0., 1.],
        )?;
        assert_eq!(mean, [f64::MAX, f64::MAX, 3., -4.]);
        assert_eq!(cov[10], 1.);
        assert_eq!(cov[15], 1.);
        Ok(())
    }

    #[test]
    fn current_uncertainty_crosses_dates_without_a_second_shock() {
        let (m, c) = propagate(&[], (&[3.], &[4.]), 1, 2, &[0., 0.5], &[1.]).unwrap();
        compare(&m, &[3., 1.5, 0.75]);
        compare(&c, &[4., 2., 1., 2., 2., 1., 1., 1., 1.5]);
    }

    #[test]
    fn unit_root_with_innovations_withholds_the_macro_path() {
        let rows = [1., 6., 2., 0., 3., 17., 3., 17., 5., 5., 6., 22., 7., 16.];
        let names = ["growth".to_owned(), "rate".to_owned()];
        let result = macro_paths(&history(&rows), &names, None, 7, 7, 1, &[]);
        assert!(matches!(result, Err(Error::Validation(reason)) if reason == "Unstable macro VAR"));
    }

    #[test]
    fn simultaneous_hard_and_noisy_guidance_match_independent_dense_r_solve() {
        let names = ["activity".to_owned(), "rate".to_owned()];
        let cases = cases();
        assert_eq!(cases.len(), 2);
        for case in cases {
            let initial = (!case.known).then_some((case.initial.as_slice(), case.prior.as_slice()));
            let (paths, warnings) = macro_paths(
                &history(&case.history),
                &names,
                initial,
                case.current,
                case.end,
                2,
                &[scenario()],
            )
            .unwrap();
            assert!(warnings.is_empty());
            assert_eq!(paths.len(), 2);
            let base = &paths[0];
            let stress = &paths[1];
            assert_eq!((base.first, base.lags), (case.first, case.p));
            assert!(base.fixed_parameters && base.spectral_radius < 1.);
            assert_eq!(base.name, "base");
            assert_eq!(stress.name, "downside");
            assert_eq!(base.coefficients, stress.coefficients);
            compare(&base.coefficients, &case.beta);
            compare(&base.innovation_covariance, &case.sigma);
            compare(&base.innovations, &case.innovations);
            compare(&base.mean, &case.base_mean);
            compare(&base.covariance, &case.base_covariance);
            compare(&stress.mean, &case.scenario_mean);
            compare(&stress.covariance, &case.scenario_covariance);
            let r = &stress.restrictions[0];
            assert_eq!(r.period, case.current + 1);
            // R conditional.json records both the pre-guidance mean
            // and the exact activity restriction in original units.
            let activity = case.initial.len();
            compare(
                &[r.base, r.target],
                &[case.base_mean[activity], case.scenario_mean[activity]],
            );
            assert_eq!(r.residual, 0.0);
            assert!(stress.restrictions[1].residual.abs() > 0.);
            let d = base.mean.len();
            let hard = case.initial.len();
            for j in 0..d {
                assert_eq!(stress.covariance[hard * d + j], 0.);
                assert_eq!(stress.covariance[j * d + hard], 0.);
            }
            // Observed coordinates retain their released values even when
            // other bridge slots are correlated with the restriction.
            assert_eq!(base.mean[0], stress.mean[0]);
            if case.known {
                let fit = var(
                    &case.history,
                    &VarSpec {
                        names: names.to_vec(),
                        lags: case.p,
                        intercept: true,
                        horizon: 3,
                    },
                )
                .unwrap();
                assert!(fit.stable);
                assert_eq!(base.lags, fit.spec.lags);
                assert_eq!(base.spectral_radius, fit.spectral_radius);
                assert_eq!(base.n_obs, fit.n_obs);
                assert_eq!(base.coefficients, fit.coefficients);
                assert_eq!(base.innovations, fit.innovations);
                assert_eq!(base.innovation_covariance, fit.covariance);
                compare(&base.mean[2..], &fit.forecasts);
                for t in 1..=3 {
                    for i in 0..2 {
                        let pos = (t * 2 + i) * d + t * 2;
                        let reference = (t - 1) * 4 + i * 2;
                        compare(
                            &base.covariance[pos..pos + 2],
                            &fit.forecast_covariance[reference..reference + 2],
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn distant_guidance_preserves_the_conditioned_marginal_on_the_requested_dates() {
        let names = ["activity".to_owned(), "rate".to_owned()];
        for case in cases() {
            let initial = (!case.known).then_some((case.initial.as_slice(), case.prior.as_slice()));
            let restricted = |spec| {
                let (paths, warnings) = macro_paths(
                    &history(&case.history),
                    &names,
                    initial,
                    case.current,
                    case.current + 1,
                    2,
                    &[spec],
                )
                .unwrap();
                assert!(warnings.is_empty());
                paths
            };
            let paths = restricted(scenario());
            let stress = &paths[1];
            let n = case.initial.len() + names.len();
            compare(&stress.mean, &case.scenario_mean[..n]);
            assert_eq!(stress.covariance.len(), n * n);
            for (i, row) in stress.covariance.chunks_exact(n).enumerate() {
                let start = i * case.scenario_mean.len();
                compare(row, &case.scenario_covariance[start..start + n]);
            }
            assert_eq!(stress.restrictions[1].period, case.current + 2);
            let mut near_only = scenario();
            near_only.restrictions.truncate(1);
            let near = restricted(near_only);
            assert_eq!(paths[0], near[0]);
            assert!((stress.mean[n - 1] - near[1].mean[n - 1]).abs() > 1e-10);
        }
    }

    #[test]
    fn weak_guidance_limits_to_base_and_joint_hard_conditions_are_exact() {
        let case = &cases()[0];
        let names = ["activity".to_owned(), "rate".to_owned()];
        let mut weak = scenario();
        weak.name = "weak".into();
        for r in &mut weak.restrictions {
            r.variance = 1e12;
        }
        let mut hard = scenario();
        hard.restrictions[1].variance = 0.;
        let (paths, warnings) = macro_paths(
            &history(&case.history),
            &names,
            None,
            case.current,
            case.end,
            2,
            &[weak, hard],
        )
        .unwrap();
        assert!(warnings.is_empty());
        compare(&paths[0].mean, &paths[1].mean);
        compare(&paths[0].covariance, &paths[1].covariance);
        assert!(
            paths[2]
                .restrictions
                .iter()
                .all(|r| r.target == r.conditioned)
        );
    }

    #[test]
    fn malformed_or_unidentified_scenarios_cannot_modify_released_data() {
        let names = ["activity".to_owned(), "rate".to_owned()];
        let case = &cases()[0];
        let mut released = history(&case.history);
        let fit = |scenario: Scenario| macro_paths(&released, &names, None, 60, 63, 1, &[scenario]);
        let mut repeated = scenario();
        repeated.restrictions.push(repeated.restrictions[0].clone());
        assert!(fit(repeated).is_err());
        for horizon in [0, u32::MAX] {
            let mut outside = scenario();
            outside.restrictions[0].horizon = horizon;
            let (paths, warnings) = fit(outside).unwrap();
            assert_eq!(paths.len(), 1);
            assert_eq!(warnings.len(), 1);
        }
        let mut duplicate = scenario();
        duplicate.name = "base".into();
        assert!(fit(duplicate).is_err());
        let mut invalid = scenario();
        invalid.restrictions[1].variance = -1.;
        assert!(fit(invalid).is_err());
        let mut dependent = scenario();
        for r in &mut dependent.restrictions {
            r.horizon = 0;
            r.variance = 0.;
        }
        // The current bridge errors are identical. Two hard measurements
        // have a rank-one innovation matrix and cannot be solved jointly.
        let (paths, warnings) = macro_paths(
            &released,
            &names,
            Some((&[1., 1.], &[1.; 4])),
            61,
            62,
            1,
            &[dependent],
        )
        .unwrap();
        assert_eq!(paths[0].name, "base");
        assert_eq!(paths.len(), 1);
        assert_eq!(warnings.len(), 1);
        assert!(
            macro_paths(
                &released,
                &names,
                Some((&[1., 1.], &[1., 2., 2., 1.])),
                61,
                62,
                1,
                &[]
            )
            .is_err()
        );
        assert!(macro_paths(&released, &names, None, 61, 62, 1, &[]).is_err());
        assert!(macro_paths(&released, &names, None, 60, i32::MAX, 1, &[]).is_err());
        released.remove(&4);
        assert!(macro_paths(&released, &names, None, 60, 62, 1, &[]).is_err());
    }

    fn splice_path() -> MacroPath {
        MacroPath {
            name: "base".into(),
            names: vec!["rate".into(), "output".into()],
            first: 10,
            mean: vec![0.045, 0.007, 0.044, 0.004, 0.043, 0.005],
            covariance: vec![0.0; 36],
            lags: 1,
            spectral_radius: 0.5,
            coefficients: Vec::new(),
            innovation_covariance: Vec::new(),
            innovations: Vec::new(),
            n_obs: 0,
            restrictions: Vec::new(),
            fixed_parameters: true,
        }
    }

    fn splice_spec(end: i32) -> DriverSpliceSpec {
        DriverSpliceSpec {
            names: vec!["output".into(), "rate".into()],
            drivers: vec![(8, vec![0.010, 0.047]), (9, vec![0.009, 0.046])],
            path: splice_path(),
            end,
        }
    }

    #[test]
    fn splice_appends_path_means_in_requested_column_order() {
        let rows = splice_drivers(&splice_spec(11)).unwrap();
        assert_eq!(
            rows,
            vec![
                (8, vec![0.010, 0.047]),
                (9, vec![0.009, 0.046]),
                (10, vec![0.007, 0.045]),
                (11, vec![0.004, 0.044]),
            ]
        );
    }

    #[test]
    fn splice_rejects_end_outside_path_unknown_names_and_late_released_rows() {
        assert!(splice_drivers(&splice_spec(9)).is_err());
        assert!(splice_drivers(&splice_spec(13)).is_err());
        let mut unknown = splice_spec(11);
        unknown.names = vec!["output".into(), "cost".into()];
        assert!(splice_drivers(&unknown).is_err());
        let mut late = splice_spec(11);
        late.drivers.push((10, vec![0.0, 0.0]));
        assert!(splice_drivers(&late).is_err());
        let mut narrow = splice_spec(11);
        narrow.drivers[0].1.pop();
        assert!(splice_drivers(&narrow).is_err());
    }
}
