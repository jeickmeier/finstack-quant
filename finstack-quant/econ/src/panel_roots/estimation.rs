//! Balanced panel unit-root and stationarity tests with finite-sample
//! calibration. The test statistic and the null simulation use the same
//! transformations, augmentation order, panel shape and factor count.

use super::{factors, statistics};

use crate::{
    AdfRegression, AdfTest, check_finite, check_names, check_work, check_workspace,
    ensure_finite_computation, max_abs, scale::power_of_two_scale,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        stats::{mean, std_dev},
        summation::scaled_dot,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Test used to pool evidence across a balanced panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelRootMethod {
    /// Levin–Lin–Chu pooled t after partialling out deterministic terms and lags.
    Llc,
    /// Im–Pesaran–Shin average ADF t statistic.
    Ips,
    /// Breitung weighted score, with forward orthogonal deviations under a trend.
    Breitung,
    /// Fisher combination of individual MacKinnon ADF probabilities.
    Fisher,
    /// Hadri average of heteroskedasticity-robust unit KPSS statistics.
    Hadri,
    /// Pesaran cross-sectionally augmented IPS average, without truncation.
    Cips,
    /// Moon–Perron Model B defactored pooled t-b with an incidental intercept.
    MoonPerron,
    /// Bai–Ng PANIC standardized Fisher combination on recumulated idiosyncratic errors.
    Panic,
}

/// Hypothesis being tested. Rejection need not establish a common alternative for every unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelRootNull {
    /// Every level series has a unit root.
    UnitRoots,
    /// All members are stationary about the specified deterministic terms.
    Stationarity,
    /// Each idiosyncratic component has a unit root after removing common variation.
    IdiosyncraticUnitRoots,
}

/// Direction of the rejection region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelRootTail {
    /// Reject for raw statistics strictly below the empirical cutoff.
    Lower,
    /// Reject for raw statistics strictly above the empirical cutoff.
    Upper,
}

/// Innovation law used to obtain the finite-sample reference distribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PanelRootReference {
    /// Independent standard Gaussian stationary levels for the Hadri null.
    IndependentLevels,
    /// Independent standard Gaussian increments from zero initial levels.
    IndependentWalks,
    /// Gaussian walks with the sample covariance of centered changes, using divisor T−1.
    CorrelatedWalks,
}

/// Balanced panel and explicit settings for a fixed-order specification test.
///
/// Use at least two varying units and four consecutive dates. For T dates
/// and p lags, CIPS needs `T − 1 − p > d + 3 + 2p` to leave positive residual
/// degrees of freedom, where d is one for a constant and two with a trend.
/// Other regressions must also have more effective dates than fitted terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelRootSpec {
    /// Unique nonempty unit labels in the row order of `levels`.
    pub names: Vec<String>,
    /// Common, consecutive, strictly increasing integer date ordinals.
    pub periods: Vec<i32>,
    /// Finite levels by unit then period, in comparable units for averages or factor extraction.
    pub levels: Vec<Vec<f64>>,
    /// Statistic determining the null, rejection direction and simulation law.
    pub method: PanelRootMethod,
    /// Individual intercepts, intercepts with trends, or no deterministic terms.
    /// Hadri and CIPS require intercepts. Factor tests require intercepts without trend.
    pub regression: AdfRegression,
    /// Fixed lagged differences. For Hadri and Moon–Perron this is instead the
    /// maximum Bartlett lag. Require `lags < T` for T dates. Moon–Perron
    /// requires `lags < T − 1`, the transition count. No lag search is performed.
    pub lags: usize,
    /// For Moon–Perron and PANIC use positive rank strictly below `min(N, T − 1)`
    /// for N units and T dates. All other tests require zero.
    pub factors: usize,
    /// Number of null panels simulated, at least 19 for a 5% rank cutoff.
    pub replications: usize,
    /// Seed of the PCG64 null simulation on stream zero.
    pub seed: u32,
}

/// Reproducible empirical reference distribution for one panel statistic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelRootCalibration {
    /// Gaussian innovation model used for the simulated statistics.
    pub reference: PanelRootReference,
    /// PCG64 seed used to reproduce this reference sample on stream zero.
    pub seed: u32,
    /// Number of simulated statistics, without discarding failed draws.
    pub replications: usize,
    /// Number of simulated statistics at least as extreme as the observation.
    pub exceedances: usize,
    /// Smallest attainable simulated tail probability, 1/(replications+1).
    pub resolution: f64,
    /// True if the observed statistic lies beyond the empirical tail.
    pub at_floor: bool,
    /// Empirical 5% cutoff in raw statistic units. Reject strictly beyond it.
    pub critical_5pct: f64,
    /// Mean of the simulated raw statistics.
    pub null_mean: f64,
    /// Sample standard deviation of the simulated raw statistics.
    pub null_std: f64,
}

/// Panel specification test and the diagnostics needed to interpret its finite-sample law.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelRootFit {
    /// Statistic family calibrated against the reported null.
    pub method: PanelRootMethod,
    /// Stationarity, unit roots in levels, or idiosyncratic unit roots.
    pub null: PanelRootNull,
    /// Rejection direction used to count simulated exceedances.
    pub tail: PanelRootTail,
    /// Deterministic specification applied separately to each unit.
    pub regression: AdfRegression,
    /// Fixed augmentation order or Bartlett bandwidth from the specification.
    pub lags: usize,
    /// Number of retained factors, zero for tests without explicit factor extraction.
    pub factors: usize,
    /// Input unit labels indexing unit statistics and loading rows when available.
    pub names: Vec<String>,
    /// Effective dates in each unit after differences, lags and any forward transformation.
    pub periods: Vec<i32>,
    /// Number of retained dates per unit.
    pub n_obs: usize,
    /// Raw panel statistic before simulation centering and scaling.
    pub statistic: f64,
    /// Raw statistic minus simulated null mean, divided by simulated standard deviation.
    pub standardized: f64,
    /// Tail probability using inclusive exceedances and the plus-one correction.
    pub p_value: f64,
    /// Unit ADF t, CADF t or KPSS statistics in name order for IPS, Fisher,
    /// PANIC, CIPS or Hadri. Empty for pooled regression and score tests.
    pub unit_statistics: Vec<f64>,
    /// Orthonormal loading directions by unit then factor, empty for nonfactor tests.
    pub loadings: Vec<Vec<f64>>,
    /// ADF tests of recumulated common scores for PANIC only. These use an intercept
    /// and univariate MacKinnon reference laws, conditional on the estimated axes.
    pub factor_tests: Vec<AdfTest>,
    /// Companion t-a statistic for Moon–Perron only. Inference applies to t-b.
    pub moon_perron_ta: Option<f64>,
    /// Null simulation law, rank cutoff and reproducibility metadata.
    pub calibration: PanelRootCalibration,
}

#[derive(Default)]
pub(super) struct Raw {
    pub(super) statistic: f64,
    pub(super) unit_statistics: Vec<f64>,
    pub(super) loadings: Vec<Vec<f64>>,
    pub(super) factor_tests: Vec<AdfTest>,
    pub(super) moon_perron_ta: Option<f64>,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}
pub(super) fn average(values: &[f64]) -> Result<f64> {
    mean(values)?.ok_or_else(|| invalid("empty panel statistic sample"))
}

impl PanelRootSpec {
    fn dates(&self) -> Result<&[i32]> {
        use PanelRootMethod::*;
        let n = self.names.len();
        let t = self.periods.len();
        let p = self.lags;
        let factor_test = matches!(self.method, MoonPerron | Panic);
        if n < 2
            || t < 4
            || self.levels.len() != n
            || self.levels.iter().any(|unit| unit.len() != t)
            || self
                .periods
                .windows(2)
                .any(|w| w[0].checked_add(1) != Some(w[1]))
        {
            return Err(invalid(
                "panel roots require at least two complete series and four consecutive dates",
            ));
        }
        if self.replications < 19
            || p >= t
            || self.factors >= n.min(t - 1)
            || factor_test != (self.factors > 0)
        {
            return Err(invalid(
                "invalid panel root simulation count, lag or factor rank",
            ));
        }
        if (matches!(self.method, Hadri | Cips) && self.regression == AdfRegression::None)
            || (factor_test && self.regression != AdfRegression::Constant)
        {
            return Err(invalid(
                "unsupported deterministic terms for this panel root method",
            ));
        }
        let trend = self.regression == AdfRegression::Trend;
        let start = match self.method {
            Hadri => 0,
            MoonPerron if p >= t - 1 => {
                return Err(invalid(
                    "Moon–Perron bandwidth must be below the transition count",
                ));
            }
            MoonPerron => 1,
            Panic => p + 2,
            _ => p + 1,
        };
        let end = t - usize::from(self.method == Breitung && trend);
        let det = usize::from(self.regression != AdfRegression::None) + usize::from(trend);
        let width = match self.method {
            Hadri | MoonPerron => det,
            Cips => det + 3 + 2 * p,
            _ => det + 1 + p,
        };
        if end.saturating_sub(start) <= width {
            return Err(invalid(
                "panel root order leaves insufficient effective dates",
            ));
        }
        let cells = n.saturating_mul(t);
        let mut cost = width.saturating_mul(width);
        if factor_test || self.method == Cips {
            cost = cost.saturating_add(n.min(t));
        }
        if matches!(self.method, Hadri | MoonPerron) {
            cost = cost.saturating_add(p);
        }
        check_work(
            cells
                .saturating_mul(cost)
                .saturating_mul(self.replications.saturating_add(1)),
            "panel root simulation",
        )?;
        check_workspace(cells.saturating_mul(32).saturating_add(self.replications))?;
        check_names(&self.names, false)?;
        check_finite(self.levels.iter().flatten())?;
        Ok(&self.periods[start..end])
    }

    fn reference(&self) -> PanelRootReference {
        match self.method {
            PanelRootMethod::Hadri => PanelRootReference::IndependentLevels,
            PanelRootMethod::Cips | PanelRootMethod::Panic | PanelRootMethod::MoonPerron => {
                PanelRootReference::CorrelatedWalks
            }
            _ => PanelRootReference::IndependentWalks,
        }
    }
}

fn simulate(
    spec: &PanelRootSpec,
    root: Option<&DMatrix<f64>>,
    rng: &mut Pcg64Rng,
) -> Result<Vec<Vec<f64>>> {
    let n = spec.names.len();
    let t = spec.periods.len();
    let stationary = spec.method == PanelRootMethod::Hadri;
    let mut levels = vec![vec![0.0; t]; n];
    let mut z = vec![0.0; root.map_or(n, DMatrix::nrows)];
    for j in usize::from(!stationary)..t {
        for draw in &mut z {
            *draw = rng.normal(0.0, 1.0)?;
        }
        for (i, series) in levels.iter_mut().enumerate() {
            let innovation = match root {
                Some(matrix) => scaled_dot(matrix.column(i).as_slice(), &z)?,
                None => z[i],
            };
            series[j] = if stationary {
                innovation
            } else {
                series[j - 1] + innovation
            };
        }
    }
    Ok(levels)
}

fn calibrate(
    spec: &PanelRootSpec,
    levels: &[Vec<f64>],
    statistic: f64,
    tail: PanelRootTail,
) -> Result<PanelRootCalibration> {
    let reference = spec.reference();
    let root = (reference == PanelRootReference::CorrelatedWalks)
        .then(|| factors::innovation_loadings(levels, spec.factors))
        .transpose()?;
    let mut rng = Pcg64Rng::new(spec.seed.into(), 0);
    let mut draws = Vec::with_capacity(spec.replications);
    for _ in 0..spec.replications {
        let simulated = simulate(spec, root.as_ref(), &mut rng)?;
        draws.push(statistics::compute(spec, &simulated)?.statistic);
    }
    let null_mean = average(&draws)?;
    let null_std = std_dev(&draws)?
        .filter(|&s| s > 0.0)
        .ok_or_else(|| invalid("unresolved dispersion of panel root null"))?;
    match tail {
        PanelRootTail::Lower => draws.sort_unstable_by(f64::total_cmp),
        PanelRootTail::Upper => draws.sort_unstable_by(|a, b| b.total_cmp(a)),
    }
    let exceedances = draws.partition_point(|&x| match tail {
        PanelRootTail::Lower => x <= statistic,
        PanelRootTail::Upper => x >= statistic,
    });
    let critical_5pct = draws[(spec.replications + 1) / 20 - 1];
    Ok(PanelRootCalibration {
        reference,
        seed: spec.seed,
        replications: spec.replications,
        exceedances,
        resolution: 1.0 / (spec.replications + 1) as f64,
        at_floor: exceedances == 0,
        critical_5pct,
        null_mean,
        null_std,
    })
}

/// Test a balanced panel for persistence using fixed lag and factor settings.
///
/// The statistic is calibrated against Gaussian null panels of matching
/// dimensions. Hadri simulates independent stationary levels. CIPS, PANIC
/// and Moon–Perron preserve estimated contemporaneous innovation covariance
/// and repeat factor extraction when applicable. All other methods simulate
/// independent walks. The simulation does not fit serial dependence in
/// innovations. The standardized statistic uses simulated null moments.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelRootSpec`] contains at least two varying series measured
///   on four or more consecutive dates. Supply one row of finite levels per
///   series, in comparable units for averages and factor extraction. Match
///   deterministic terms, fixed lag or bandwidth and factor rank to the chosen
///   test. Supply the simulation seed and at least 19 replications to resolve a
///   5% tail.
///
/// # Returns
///
/// A raw statistic, effective dates and a plus-one simulated probability in
/// the reported tail. Compare the raw statistic to
/// `calibration.critical_5pct`. At the simulation floor, more replications are
/// needed to resolve smaller probabilities. Factor and per-unit diagnostics
/// depend on the chosen method.
///
/// # Errors
///
/// Rejects gaps, constant units, unbalanced or nonfinite samples, unsupported deterministic
/// terms, excessive work, unidentified ranks and insufficient regression
/// support. Failed simulations abort the test.
///
/// # References
///
/// - Levin, Lin and Chu (2002). [Unit root tests in panel data: asymptotic and
///   finite-sample properties](https://doi.org/10.1016/S0304-4076(01)00098-7).
///   The pooled t statistic here uses simulated null centering and scaling.
/// - Im, Pesaran and Shin (2003). [Testing for unit roots in heterogeneous
///   panels](https://doi.org/10.1016/S0304-4076(03)00092-7). IPS averages
///   the unit statistics before simulation calibration.
/// - Breitung (2000). [The local power of some unit root tests for panel
///   data](https://doi.org/10.1016/S0731-9053(00)15006-6). The trend case
///   uses forward orthogonal deviations.
/// - Maddala and Wu (1999). [A Comparative Study of Unit Root Tests with Panel
///   Data and a New Simple Test](https://doi.org/10.1111/1468-0084.0610s1631).
///   The Fisher combination uses individual MacKinnon probabilities.
/// - Hadri (2000). [Testing for stationarity in heterogeneous panel
///   data](https://doi.org/10.1111/1368-423X.00043). The null reverses the
///   usual unit-root hypothesis.
/// - Pesaran (2007). [A simple panel unit root test in the presence of
///   cross-section dependence](https://doi.org/10.1002/jae.951). The CIPS option
///   averages untruncated statistics.
/// - Moon and Perron (2004). [Testing for a unit root in panels with dynamic
///   factors](https://doi.org/10.1016/j.jeconom.2003.10.020). The Model B
///   implementation calibrates t-b.
/// - Bai and Ng (2004). [A PANIC Attack on Unit Roots and
///   Cointegration](https://doi.org/10.1111/j.1468-0262.2004.00528.x). The PANIC
///   option separates common and idiosyncratic variation. The Gaussian
///   calibration here repeats factor extraction.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, PanelRootMethod, PanelRootNull, PanelRootSpec, panel_roots};
///
/// let fit = panel_roots(&PanelRootSpec {
///     names: vec!["A".into(), "B".into()],
///     periods: vec![1, 2, 3, 4, 5, 6, 7, 8],
///     levels: vec![vec![2., 3., 1., 2., 5., 4., 2., 1.],
///                  vec![3., 4., 2., 1., 2., 3., 5., 2.]],
///     method: PanelRootMethod::Hadri, regression: AdfRegression::Constant,
///     lags: 0, factors: 0, replications: 99, seed: 42,
/// })?;
/// assert_eq!(fit.null, PanelRootNull::Stationarity);
/// assert_eq!(fit.unit_statistics.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn panel_roots(spec: &PanelRootSpec) -> Result<PanelRootFit> {
    use PanelRootMethod::*;
    let periods = spec.dates()?;
    let largest = spec
        .levels
        .iter()
        .map(|x| max_abs(x))
        .fold(0.0_f64, f64::max);
    let scale = power_of_two_scale(largest)?;
    let mut levels = spec.levels.clone();
    for unit in &mut levels {
        if unit.iter().all(|x| (*x - unit[0]).abs() <= 0.0) {
            return Err(invalid("panel unit levels must vary"));
        }
        for x in unit {
            let scaled = *x / scale;
            if (scaled * scale).to_bits() != x.to_bits() {
                return Err(invalid("panel rescaling loses precision"));
            }
            *x = scaled;
        }
    }
    let raw = statistics::compute(spec, &levels)?;
    let null = match spec.method {
        Hadri => PanelRootNull::Stationarity,
        Panic => PanelRootNull::IdiosyncraticUnitRoots,
        _ => PanelRootNull::UnitRoots,
    };
    let tail = match spec.method {
        Hadri | Fisher | Panic => PanelRootTail::Upper,
        _ => PanelRootTail::Lower,
    };
    let calibration = calibrate(spec, &levels, raw.statistic, tail)?;
    let standardized = ensure_finite_computation(
        (raw.statistic - calibration.null_mean) / calibration.null_std,
        "unresolved standardized panel statistic",
    )?;
    let p_value = (calibration.exceedances + 1) as f64 / (calibration.replications + 1) as f64;
    Ok(PanelRootFit {
        method: spec.method,
        null,
        tail,
        regression: spec.regression,
        lags: spec.lags,
        factors: spec.factors,
        names: spec.names.clone(),
        periods: periods.to_vec(),
        n_obs: periods.len(),
        statistic: raw.statistic,
        standardized,
        p_value,
        unit_statistics: raw.unit_statistics,
        loadings: raw.loadings,
        factor_tests: raw.factor_tests,
        moon_perron_ta: raw.moon_perron_ta,
        calibration,
    })
}
