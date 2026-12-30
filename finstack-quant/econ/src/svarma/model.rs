//! Public strong VARMA specifications, validation and regime search.
use super::{
    estimation,
    filter::{Ordered, companion},
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Strong structural vector ARMA estimation method.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SvarmaMethod {
    /// Evaluate the supplied system and all its spectral factors without estimation.
    Filter,
    /// Long autoregression, 2SLS pilot and higher-order independent shock moments.
    TwoStageGmm {
        /// Positive pilot lag order at least as large as the sum of the AR and MA orders.
        first_stage_lags: usize,
    },
    /// Full independent unit-variance Student likelihood with specified degrees of freedom.
    MaximumLikelihood,
    /// Independent unit-variance logistic pseudo-likelihood.
    PseudoLikelihood,
}

/// Strong structural model y(t) = Σ A(j)y(t−j) + u(t) + Σ B(j)u(t−j), u(t) = H ε(t).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvarmaSpec {
    /// Complete centered observations, chronological rows by variable. No implicit deterministic terms.
    pub y: Vec<Vec<f64>>,
    /// AR matrices by increasing lag starting at one, equation rows by variable. Empty for VMA.
    pub ar: Vec<Vec<Vec<f64>>>,
    /// Nonempty MA matrices in increasing lag order, equation rows by reduced shock.
    pub ma: Vec<Vec<Vec<f64>>>,
    /// Nonsingular contemporaneous loading of independent unit-variance shocks, variable by shock.
    pub impact: Vec<Vec<f64>>,
    /// Fit method. AR and MA supply orders only for GMM, starting coefficients for likelihood.
    pub method: SvarmaMethod,
    /// Common Student degrees of freedom above two, also used for ancillary Student scores.
    pub degrees_of_freedom: f64,
    /// Positive exclusion band below one on the distance of companion moduli from unity.
    pub root_tolerance: f64,
    /// Positive upper bound on the number of root subsets, counting conjugate pairs once.
    pub max_regimes: usize,
    /// Rows discarded at each endpoint after conditioning on initial AR lags.
    pub trim: usize,
}

/// Invertibility category in terms of MA inverse-filter companion eigenvalues.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SvarmaClass {
    /// No explosive directions.
    Fundamental,
    /// Stable and explosive directions coexist.
    Mixed,
    /// All directions are explosive.
    NonFundamental,
}

/// Estimated representation reached from one specific subset of root flips.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvarmaRegime {
    /// Zero-based real Schur block indices flipped in the pilot, with complex pairs indivisible.
    pub flipped_blocks: Vec<usize>,
    /// Estimated classification based on the final MA roots.
    pub regime: SvarmaClass,
    /// Number of explosive directions, counting conjugate pairs twice.
    pub unstable: usize,
    /// Moduli of inverse-filter eigenvalues, reciprocals of finite MA zero moduli.
    pub companion_moduli: Vec<f64>,
    /// AR coefficient matrices with lags in increasing order.
    pub ar: Vec<Vec<Vec<f64>>>,
    /// MA coefficients with positive sign and unit contemporaneous term.
    pub ma: Vec<Vec<Vec<f64>>>,
    /// Structural impact matrix in input units per unit shock.
    pub impact: Vec<Vec<f64>>,
    /// Reduced innovation covariance HHᵀ.
    pub covariance: Vec<Vec<f64>>,
    /// Autocovariances of the AR-filtered process at lags zero through q, current variables in rows.
    pub autocovariances: Vec<Vec<Vec<f64>>>,
    /// Structural shocks by retained time then component. Sign and order depend on the supplied orientation.
    pub shocks: Vec<Vec<f64>>,
    /// Total log likelihood with the two-sided Jacobian. Logistic for pseudo-likelihood, Student otherwise.
    pub log_likelihood: f64,
    /// Mean negative log likelihood or squared norm of the GMM moment means.
    pub objective: f64,
    /// BFGS updates, zero for fixed parameters.
    pub iterations: usize,
}

/// Full regime search result without imposing Gaussian observational identification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SvarmaFit {
    /// Rows used for each score, after AR conditioning and endpoint trimming.
    pub n_obs: usize,
    /// Total number of spectral-factor starts evaluated.
    pub regime_count: usize,
    /// All estimated systems, in binary mask order with the supplied or estimated pilot first.
    pub regimes: Vec<SvarmaRegime>,
    /// Index of the lowest objective, retaining the first exact tie. This is a score ranking only.
    pub selected: usize,
}

#[derive(Clone)]
pub(super) struct System {
    pub(super) ar: Vec<DMatrix<f64>>,
    pub(super) ma: Vec<DMatrix<f64>>,
    pub(super) impact: DMatrix<f64>,
}

pub(super) fn matrix(m: &DMatrix<f64>) -> Vec<Vec<f64>> {
    m.row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

fn checked(spec: &SvarmaSpec) -> Result<(System, DMatrix<f64>)> {
    let k = spec.impact.len();
    let p = spec.ar.len();
    let q = spec.ma.len();
    let n = spec.y.len();
    let width = k.saturating_mul(q);
    if k == 0
        || q == 0
        || spec.max_regimes == 0
        || n <= p.saturating_add(spec.trim.saturating_mul(2))
        || !(spec.root_tolerance > 0. && spec.root_tolerance < 1.)
        || !spec.degrees_of_freedom.is_finite()
        || spec.degrees_of_freedom <= 2.
    {
        return Err(Error::Validation(
            "invalid SVARMA orders, trim, regime cap, tolerance or degrees of freedom".into(),
        ));
    }
    let order = width.max(k.saturating_mul(p));
    check_work(order.saturating_pow(3), "SVARMA companion")?;
    check_workspace(
        order
            .saturating_pow(2)
            .saturating_mul(16)
            .saturating_add(n.saturating_mul(width).saturating_mul(8)),
    )?;
    if spec.y.iter().any(|r| r.len() != k) {
        return Err(Error::Validation(
            "SVARMA outcome rows must match the impact dimension".into(),
        ));
    }
    check_finite(spec.y.iter().flatten())?;
    let square = |rows: &Vec<Vec<f64>>| -> Result<DMatrix<f64>> {
        if rows.len() != k || rows.iter().any(|r| r.len() != k) {
            return Err(Error::Validation(
                "SVARMA matrices must be square and aligned".into(),
            ));
        }
        check_finite(rows.iter().flatten())?;
        Ok(DMatrix::from_fn(k, k, |i, j| rows[i][j]))
    };
    let input = System {
        ar: spec.ar.iter().map(square).collect::<Result<_>>()?,
        ma: spec.ma.iter().map(square).collect::<Result<_>>()?,
        impact: square(&spec.impact)?,
    };
    let y = DMatrix::from_fn(k, n, |i, j| spec.y[j][i]);
    Ok((input, y))
}

/// Enumerate real Blaschke factors and fit strong structural VARMA regimes.
///
/// Stable inverse coordinates start at zero. Explosive coordinates end at
/// zero. The likelihood uses the large-sample Jacobian correction. The
/// result depends on the supplied impact orientation and finite sample
/// boundaries, so compare multiple starts and endpoint trims.
///
/// # Arguments
/// * `spec` - Centered time rows, lag matrices, contemporaneous impact,
///   estimation method, innovation law and explicit search and trimming limits.
///
/// # Errors
/// Rejects malformed inputs, unstable AR dynamics, near-unit roots, degenerate
/// factors, excessive resources and nonconvergent optimization. No failed
/// regime is silently discarded.
pub fn svarma(spec: &SvarmaSpec) -> Result<SvarmaFit> {
    let (input, y) = checked(spec)?;
    let k = y.nrows();
    let n = y.ncols();
    let p = input.ar.len();
    let q = input.ma.len();
    let d = k * q;
    let parameters = (1 + p + q) * k * k;
    let estimating = !matches!(spec.method, SvarmaMethod::Filter);
    let n_obs = n - p - 2 * spec.trim;
    if estimating && (parameters > crate::optimize::MAX_PARAMETERS || n_obs <= parameters / k) {
        return Err(Error::Validation("SVARMA estimation needs more rows than equation parameters and at most 32 total parameters".into()));
    }
    let pilot = if let SvarmaMethod::TwoStageGmm { first_stage_lags } = spec.method {
        estimation::pilot(&input, &y, first_stage_lags)?
    } else {
        input
    };
    let ordered = Ordered::new(companion(&pilot.ma, -1.), spec.root_tolerance)?;
    let eligible = ordered.flips();
    let regime_count = 1usize
        .checked_shl(eligible.len() as u32)
        .ok_or_else(|| Error::Validation("SVARMA regime count overflows".into()))?;
    if regime_count > spec.max_regimes {
        return Err(Error::Validation(
            "SVARMA root subsets exceed max_regimes".into(),
        ));
    }
    let per = n
        .saturating_mul(k)
        .saturating_add(parameters.saturating_mul(4));
    check_workspace(
        per.saturating_mul(regime_count)
            .saturating_add(d.saturating_pow(4).saturating_mul(3)),
    )?;
    let calls = if estimating { 600 * parameters } else { 1 };
    let evaluation = n
        .saturating_mul(d.saturating_pow(2).saturating_add(parameters))
        .saturating_add((k * p).saturating_pow(3))
        .saturating_add(d.saturating_pow(3));
    check_work(
        regime_count.saturating_mul(
            d.saturating_pow(6)
                .saturating_add(evaluation.saturating_mul(calls)),
        ),
        "SVARMA regime search",
    )?;
    let mut regimes = Vec::with_capacity(regime_count);
    for mask in 0..regime_count {
        let selected = eligible
            .iter()
            .enumerate()
            .filter_map(|(j, &id)| ((mask & (1 << j)) != 0).then_some(id))
            .collect::<Vec<_>>();
        let start = ordered.flip(&pilot, &selected)?;
        let mut fit = estimation::estimate(&start, &y, spec)?;
        fit.flipped_blocks = selected;
        regimes.push(fit);
    }
    let selected = regimes
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.objective.total_cmp(&b.objective))
        .map(|(i, _)| i)
        .ok_or_else(|| Error::Computation("empty SVARMA search".into()))?;
    Ok(SvarmaFit {
        n_obs,
        regime_count,
        regimes,
        selected,
    })
}
