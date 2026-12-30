//! Training split, sweep schedule and complete-path stability selection.
//!
//! The first post-training response uses training observations as lag
//! history. Skipping an unstable draw does not roll back the chain.
use super::{
    innovations::Transitions,
    report::{Summary, analyze},
    states::{Data, State},
    types::{TvpDrift, TvpVarFit, TvpVarSpec},
};
use crate::{check_finite, check_work, check_workspace, series::var::reduced_form};
use finstack_quant_core::{Error, Result, math::random::Pcg64Rng};

fn invalid(msg: &str) -> Error {
    Error::Validation(format!("TVP VAR: {msg}"))
}

fn validate_drift(drift: TvpDrift) -> Result<()> {
    for sd in [drift.initial_sd, drift.innovation_sd] {
        if !(sd > 0. && (sd * sd).is_finite() && sd * sd > 0.) {
            return Err(invalid(
                "drift standard deviations must imply positive finite variances",
            ));
        }
    }
    Ok(())
}

fn validate_df(df: Option<usize>, dimension: usize, n: usize) -> Result<()> {
    if let Some(df) = df
        && (df <= dimension.saturating_add(1)
            || df.saturating_add(n) as f64
                > finstack_quant_core::math::distributions::MAX_CHI_SQUARED_DF)
    {
        return Err(invalid(
            "innovation degrees need a finite prior mean and supported posterior degrees",
        ));
    }
    Ok(())
}

fn validate(spec: &TvpVarSpec) -> Result<usize> {
    let model = &spec.model;
    let k = model.names.len();
    if k == 0
        || !spec.x.len().is_multiple_of(k)
        || spec.training >= spec.x.len() / k
        || model.lags == 0
        || model.lags >= spec.training
        || model.horizon == 0
    {
        return Err(invalid(
            "expected complete series rows, a nonempty post-training sample and positive supported lags and horizon",
        ));
    }
    check_finite(spec.x.iter())?;
    let dates = spec.x.len() / k;
    if spec
        .response_dates
        .windows(2)
        .any(|pair| pair[0] >= pair[1])
        || spec
            .response_dates
            .iter()
            .any(|&t| t < spec.training || t >= dates)
    {
        return Err(invalid(
            "response dates must increase strictly within the post-training sample",
        ));
    }
    if let Some(drift) = spec.coefficients {
        validate_drift(drift)?;
    }
    if let Some(vol) = spec.volatility {
        if !(vol.persistence.abs() < 1.
            && vol.sigma > 0.
            && (vol.sigma * vol.sigma).is_finite()
            && vol.sigma * vol.sigma > 0.)
        {
            return Err(invalid(
                "log variances require stationary persistence and positive finite shock variance",
            ));
        }
        if let Some(drift) = vol.loading_drift {
            if k < 2 {
                return Err(invalid(
                    "drifting contemporaneous loadings require multiple series",
                ));
            }
            validate_drift(drift)?;
        }
    }
    if spec.draws == 0 || spec.thin == 0 {
        return Err(invalid("draw count and thinning interval must be positive"));
    }
    let sweeps = spec
        .draws
        .checked_mul(spec.thin)
        .and_then(|draws| draws.checked_add(spec.burn_in))
        .ok_or_else(|| invalid("sampling schedule overflow"))?;
    let n = dates - spec.training;
    let terms = (k * model.lags).saturating_add(usize::from(model.intercept));
    let d = k.saturating_mul(terms);
    let state = if spec.coefficients.is_some() { d } else { k };
    let loading_drift = spec.volatility.is_some_and(|v| v.loading_drift.is_some());
    if let Some(drift) = spec.coefficients {
        validate_df(drift.innovation_df, d, n - 1)?;
    }
    if let Some(vol) = spec.volatility {
        validate_df(vol.sigma_df, 1, n)?;
        if let Some(drift) = vol.loading_drift {
            validate_df(drift.innovation_df, k - 1, n - 1)?;
        }
    }
    let horizon = model.horizon;
    let forecasts = horizon.saturating_mul(k);
    let irf = spec
        .response_dates
        .len()
        .saturating_mul(horizon.saturating_add(1))
        .saturating_mul(k)
        .saturating_mul(k);
    let path = n
        .saturating_mul(d)
        .saturating_mul(6)
        .saturating_add(state.saturating_pow(2))
        .saturating_add(if loading_drift {
            k.saturating_pow(3)
        } else {
            0
        })
        .saturating_add(irf.saturating_mul(2))
        .saturating_add(forecasts.saturating_mul(2));
    let keep = if spec.retain_draws { spec.draws } else { 0 };
    let memory = path
        .saturating_mul(keep.saturating_add(5))
        .saturating_add(
            forecasts
                .saturating_add(d)
                .saturating_mul(spec.draws.saturating_add(64))
                .saturating_mul(2),
        )
        .saturating_add(n.saturating_mul(state.saturating_pow(2)).saturating_mul(32));
    check_workspace(memory)?;
    // The coefficient block has d states. Each of the k-1 separate
    // loading regressions has at most k-1 states.
    let sweep = state
        .saturating_pow(3)
        .saturating_add(if loading_drift {
            k.saturating_pow(4)
        } else {
            0
        })
        .saturating_add(d);
    let simulation = n.saturating_mul(sweep).saturating_mul(sweeps);
    let reporting = n
        .saturating_mul(terms.saturating_pow(3))
        .saturating_add(irf.saturating_mul(terms))
        .saturating_add(horizon.saturating_mul(state.saturating_pow(2)))
        .saturating_add(forecasts.saturating_mul(k.saturating_mul(k).saturating_add(terms)));
    check_work(
        simulation
            .saturating_add(reporting.saturating_mul(spec.draws))
            .saturating_add(spec.training.saturating_mul(d).saturating_mul(terms)),
        "TVP VAR sampler",
    )?;
    Ok(sweeps)
}

/// Estimate a training-initialized VAR with drifting parameters and stochastic covariance.
///
/// Initial OLS equations and their ML covariance use only the training
/// prefix. Each disabled block is fixed at training values. For enabled
/// blocks, condition Gaussian coefficient and recursive loading paths on
/// the latest variances. Then refresh the volatility mixture indicators
/// and draw stationary log variances. Optional inverse-Wishart updates use the path
/// increments. Persistence is a fixed hyperparameter. The conditional ordering follows
/// [Del Negro and Primiceri](https://www.newyorkfed.org/research/staff_reports/sr619.html).
///
/// Summaries condition on the full observed sample. Date-specific responses
/// freeze the parameters at that date. Stability selection discards complete
/// thinned paths without resetting the chain. Forecast draws simulate future
/// parameter changes and reduced-form innovations using separate streams.
///
/// # Arguments
///
/// * `spec` - [`crate::TvpVarSpec`] separates the OLS initialization sample
///   from the period of time variation. Flatten finite equally spaced rows
///   of `x` by date then series, oldest first, in recursive order. Count the
///   initial lag window in `training` and leave at least one row afterward.
///   Both lag count and horizon must be positive. Omit either drift or
///   volatility to hold that block at its training estimate. Select response
///   dates as increasing zero-based input rows starting at or after `training`.
///   The seed, burn-in and positive thinning interval govern one chain. The
///   stability rule screens whole candidates before optional path storage.
///
/// # Returns
///
/// [`crate::TvpVarFit`] with one smoothed state block per row starting at
/// `training`, one response per requested date and H future steps in model
/// order. Historical estimates can depend on later observations. For an
/// as-of estimate, truncate the sample at the decision date before fitting.
/// Check `retained` and `rejected` even when individual paths are discarded.
///
/// # References
///
/// Primiceri (2005), [Time Varying Structural Vector Autoregressions and Monetary Policy](https://doi.org/10.1111/j.1467-937X.2005.00353.x),
/// motivates the drifting coefficients and triangular covariance model.
/// See also Del Negro and Primiceri (2015), [Time Varying Structural Vector Autoregressions and Monetary Policy: A Corrigendum](https://doi.org/10.1093/restud/rdv024),
/// on the ordering of volatility updates. Drift blocks here can be fixed.
///
/// # Examples
///
/// Start with a fixed training fit and inspect two post-training rows.
/// Enable [`crate::TvpDrift`] to allow coefficients to move between dates.
///
/// ```
/// use finstack_quant_econ::{TvpStability, TvpVarSpec, VarSpec, tvp_var};
///
/// let fit = tvp_var(&TvpVarSpec {
///     model: VarSpec { names: vec!["growth".into()], lags: 1, intercept: false, horizon: 2 },
///     x: vec![1., 0., 2., 1., 3., 1., 2.], training: 4,
///     coefficients: None, volatility: None,
///     response_dates: vec![4, 6], stability: TvpStability::Terminal,
///     seed: 321, burn_in: 0, thin: 1, draws: 4, retain_draws: false,
/// })?;
/// assert_eq!(fit.n_obs, 3);
/// assert_eq!(fit.responses[0].date, 4);
/// assert_eq!(fit.responses[1].date, 6);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects malformed data, insufficient or rank-deficient training samples,
/// invalid priors or sampling controls, out-of-sample response dates, resource
/// excesses, unresolved covariance factors and empty stability selections.
pub fn tvp_var(spec: &TvpVarSpec) -> Result<TvpVarFit> {
    let sweeps = validate(spec)?;
    let k = spec.model.names.len();
    let (training, _) = reduced_form(&spec.x[..spec.training * k], &spec.model, false)?;
    let prior = State::training(training.coefficients, &training.covariance, k)?;
    let data = Data::new(spec);
    let mut path = vec![prior.clone(); spec.x.len() / k - spec.training];
    let mut summary = Summary::default();
    let mut dynamics = Transitions::new(spec, &prior);
    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    for iteration in 1..=sweeps {
        data.sweep(&mut path, &prior, spec, &dynamics, &mut rng)?;
        dynamics.update(spec, &prior, &path, &mut rng)?;
        if iteration <= spec.burn_in || !(iteration - spec.burn_in).is_multiple_of(spec.thin) {
            continue;
        }
        let index = (iteration - spec.burn_in) / spec.thin - 1;
        if let Some(draw) = analyze(spec, &prior, &path, &dynamics, index, iteration)? {
            summary.push(draw, spec.retain_draws)?;
        }
    }
    summary.finish(spec, prior, training.covariance)
}
