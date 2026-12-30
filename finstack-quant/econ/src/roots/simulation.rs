//! Calibration and period alignment for finite-sample root tests.
//!
//! The simulated series has the original length. Each draw undergoes the same searches as
//! the observed series, and each output statistic has its own reference column for its
//! rejection tail.

use super::{estimate::estimate, spec::*};
use crate::{AdfRegression, check_finite, check_work, check_workspace};
use finstack_quant_core::{Error, Result, math::random::Pcg64Rng};

impl RootSpec {
    pub(super) fn null(&self) -> RootNull {
        match self.method {
            RootMethod::Kpss | RootMethod::FourierKpss => RootNull::Stationarity,
            RootMethod::Hegy => RootNull::SeasonalUnitRoots,
            _ => RootNull::UnitRoot,
        }
    }

    pub(super) fn break_count(&self) -> usize {
        match self.method {
            RootMethod::ZivotAndrews => 1,
            RootMethod::TwoBreakAdf => 2,
            RootMethod::MinimumLm => self.breaks.unwrap_or(0),
            _ => 0,
        }
    }

    pub(super) fn segment(&self) -> usize {
        (self.trim.unwrap_or(0.15) * self.y.len() as f64).ceil() as usize
    }

    fn period(&self, t: usize) -> i32 {
        self.periods.as_ref().map_or(t as i32, |periods| periods[t])
    }

    fn validate(&self) -> Result<()> {
        use RootMethod::*;
        let n = self.y.len();
        if n < 4
            || n > i32::MAX as usize
            || self.periods.as_ref().is_some_and(|p| {
                p.len() != n || p.windows(2).any(|w| w[0].checked_add(1) != Some(w[1]))
            })
        {
            return Err(Error::Validation(
                "unit-root tests require at least four consecutive aligned periods".into(),
            ));
        }
        check_finite(&self.y)?;
        if self.simulations == 0
            || !(0. < self.level && self.level < 1.)
            || self.level < 1. / (self.simulations as f64 + 1.)
        {
            return Err(Error::Validation(
                "simulation count and level must permit a rejection rank".into(),
            ));
        }
        let hac = matches!(self.method, PhillipsPerron | Kpss | FourierKpss);
        let seasonal = self.method == Hegy;
        let fourier = matches!(self.method, FourierAdf | FourierKpss);
        let b = self.break_count();
        if (self.regression == AdfRegression::None
            && !matches!(self.method, Adf | PhillipsPerron | Hegy))
            || (matches!(self.method, MinimumLm | ZivotAndrews | TwoBreakAdf)
                && self.regression != AdfRegression::Trend)
            || hac != self.bandwidth.is_some()
            || (hac && (self.lags != 0 || self.lag_search.is_some()))
            || self
                .bandwidth
                .is_some_and(|h| h >= n - usize::from(self.method == PhillipsPerron))
            || self.lags >= n - 1
            || (self.method == MinimumLm) != self.breaks.is_some()
            || b > 2
            || (b > 0) != self.shift.is_some()
            || (b == 0 && self.trim.is_some())
        {
            return Err(Error::Validation(
                "incompatible deterministic terms, lags, bandwidth or breaks for unit-root test"
                    .into(),
            ));
        }
        if seasonal != self.season.is_some()
            || self
                .season
                .is_some_and(|s| !(2..=12).contains(&s) || s >= n)
            || (self.seasonal_dummies.is_some() && !seasonal)
            || (self.seasonal_dummies == Some(true) && self.regression == AdfRegression::None)
            || (self.frequency.is_some() && self.max_frequency.is_some())
            || fourier != (self.frequency.is_some() || self.max_frequency.is_some())
            || self
                .frequency
                .or(self.max_frequency)
                .is_some_and(|f| f == 0 || f > (n - 1) / 2)
        {
            return Err(Error::Validation("HEGY requires a supported season and Fourier tests require one frequency setting below Nyquist".into()));
        }
        let season = self.season.unwrap_or(1);
        let n_eff = n.saturating_sub(self.lags + season);
        let deterministic = match self.regression {
            AdfRegression::None => 0,
            AdfRegression::Constant => 1,
            AdfRegression::Trend => 2,
        };
        let extra = if self.seasonal_dummies == Some(true) {
            season - 1
        } else {
            0
        };
        let width = season
            + deterministic
            + extra
            + self.lags
            + 2 * usize::from(fourier)
            + b * (1 + usize::from(self.shift == Some(RootShift::Both)));
        if n_eff <= width && !hac {
            return Err(Error::Validation(
                "insufficient residual degrees of freedom at the maximum lag".into(),
            ));
        }
        let mut scans = self.max_frequency.unwrap_or(1);
        if b > 0 {
            let segment = self.segment();
            let trim = self.trim.unwrap_or(0.15);
            if !(0. < trim && trim < 1.)
                || segment < self.lags + 3
                || segment.saturating_mul(b + 1) > n
            {
                return Err(Error::Validation("break trimming must allow every segment and at least lags plus three rows per segment".into()));
            }
            let slack = n - segment * (b + 1);
            scans = if b == 1 {
                slack + 1
            } else {
                (slack + 1).saturating_mul(slack + 2) / 2
            };
        }
        let search = if self.lag_search.is_some() {
            self.lags + 1
        } else {
            0
        };
        let repetitions = scans
            .saturating_add(search)
            .saturating_add(usize::from(fourier))
            .saturating_add(if seasonal { season / 2 + 2 } else { 0 });
        let cost = width
            .saturating_mul(width)
            .saturating_mul(repetitions)
            .saturating_add(self.bandwidth.unwrap_or(0));
        check_work(
            n.saturating_mul(cost)
                .saturating_mul(self.simulations.saturating_add(1)),
            "unit-root null simulation",
        )?;
        check_workspace(
            n.saturating_mul(width + 8)
                .saturating_mul(16)
                .saturating_add(self.simulations.saturating_mul(season + 4)),
        )?;
        Ok(())
    }
}

/// Test for ordinary or seasonal roots, or for stationarity under KPSS.
///
/// Simulate from zero prehistory with independent Gaussian innovations and
/// no deterministic drift or shifts. Replay any lag, break and frequency
/// searches on every draw. HEGY marginal tests use the joint seasonal null.
/// The plus-one upper or lower tail includes ties. Each test uses its own
/// simulated order statistic with strict rejection beyond the threshold.
///
/// # Arguments
///
/// * `spec` - [`crate::RootSpec`] supplies at least four finite consecutive levels, with one
///   optional period code per row. Choose the method first, since it determines the null and
///   compatible deterministic terms. Use a Bartlett bandwidth for Phillips–Perron and KPSS
///   variants, a cycle length for HEGY and exactly one frequency setting for Fourier tests.
///   Omit unrelated options. Set `level` to the marginal significance probability, for
///   example 0.05, and choose enough seeded simulations to attain it.
///
/// # Returns
///
/// The effective sample, selected nuisance parameters and one marginal decision per
/// statistic. Each decision has a critical value and an inclusive Monte Carlo p-value. HEGY
/// decisions share a joint null but carry no multiplicity adjustment.
///
/// # Errors
///
/// Rejects incompatible options, period gaps, invalid trimming or lag orders,
/// excessive simulations or storage, and singular or numerically unresolved
/// regressions on the original sample or any replicate.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, RootLagSearch, RootMethod, RootNull, RootSpec, unit_root};
///
/// let fit = unit_root(&RootSpec {
///     y: vec![4., 4.3, 4.1, 4.8, 5., 4.9, 4.2, 4.7, 5.1, 4.6, 4.2, 4.5],
///     periods: None, method: RootMethod::Adf, regression: AdfRegression::Constant,
///     lags: 1, lag_search: Some(RootLagSearch::Bic), bandwidth: None,
///     season: None, seasonal_dummies: None, breaks: None, shift: None, trim: None,
///     frequency: None, max_frequency: None, simulations: 99, seed: 14, level: 0.05,
/// })?;
/// assert_eq!(fit.null, RootNull::UnitRoot);
/// assert_eq!(fit.lag_scores.len(), 2);
/// assert_eq!(fit.tests.len(), 1);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Dickey and Fuller (1979). [Distribution of the Estimators for Autoregressive Time Series
///   with a Unit Root](https://doi.org/10.1080/01621459.1979.10482531). Ordinary unit-root
///   reference.
/// * Kwiatkowski, Phillips, Schmidt and Shin (1992). [Testing the Null Hypothesis of
///   Stationarity Against the Alternative of a Unit
///   Root](https://doi.org/10.1016/0304-4076(92)90104-Y). Stationarity null.
/// * Hylleberg, Engle, Granger and Yoo (1990). [Seasonal Integration and
///   Cointegration](https://doi.org/10.1016/0304-4076(90)90080-D). Seasonal roots. Here
///   critical values come from repeated finite-sample simulation.
pub fn unit_root(spec: &RootSpec) -> Result<RootFit> {
    spec.validate()?;
    let result = estimate(&spec.y, spec)?;
    let n = spec.y.len();
    let null = spec.null();
    let mut rng = Pcg64Rng::new(spec.seed.into(), 0);
    let mut draws = vec![Vec::with_capacity(spec.simulations); result.stats.len()];
    let mut sample = vec![0.; n];
    for _ in 0..spec.simulations {
        for t in 0..n {
            let lag = spec.season.unwrap_or(1);
            let previous = if null == RootNull::Stationarity || t < lag {
                0.
            } else {
                sample[t - lag]
            };
            sample[t] = previous + rng.normal(0., 1.)?;
        }
        let fit = estimate(&sample, spec)?;
        for (column, (_, value, _)) in draws.iter_mut().zip(fit.stats) {
            column.push(value);
        }
    }
    // Compare ranks using the same division as each reported p-value. A
    // floating product can round just below a mathematically integral rank.
    let divisor = (spec.simulations + 1) as f64;
    let mut rank = (spec.level * divisor).floor() as usize;
    if (rank + 1) as f64 / divisor <= spec.level {
        rank += 1;
    } else if rank as f64 / divisor > spec.level {
        rank -= 1;
    }
    let mut tests = Vec::with_capacity(result.stats.len());
    for ((name, statistic, tail), mut column) in result.stats.into_iter().zip(draws) {
        let count = column
            .iter()
            .filter(|&&draw| match tail {
                RootTail::Left => draw <= statistic,
                RootTail::Right => draw >= statistic,
            })
            .count();
        let p_value = (count + 1) as f64 / divisor;
        let index = if tail == RootTail::Left {
            rank - 1
        } else {
            spec.simulations - rank
        };
        let (_, critical, _) = column.select_nth_unstable_by(index, f64::total_cmp);
        tests.push(RootStatistic {
            name,
            statistic,
            tail,
            critical_value: *critical,
            exceedances: count,
            p_value,
            reject: p_value <= spec.level,
        });
    }
    let calibration = "PCG64 stream 0, iid standard Gaussian innovations, zero prehistory, no drift or shifts, all searches repeated, inclusive plus-one tails".into();
    Ok(RootFit {
        method: spec.method,
        null,
        regression: spec.regression,
        n_obs: n - result.first,
        first_period: spec.period(result.first),
        last_period: spec.period(n - 1),
        lags: result.lags,
        lag_search: spec.lag_search,
        lag_scores: result.lag_scores,
        bandwidth: spec.bandwidth,
        season: spec.season,
        seasonal_dummies: spec.seasonal_dummies.unwrap_or(false),
        shift: spec.shift,
        trim: spec.shift.map(|_| spec.trim.unwrap_or(0.15)),
        break_periods: result.breaks.into_iter().map(|t| spec.period(t)).collect(),
        frequency: result.frequency,
        max_frequency: spec.max_frequency,
        tests,
        simulations: spec.simulations,
        seed: spec.seed,
        level: spec.level,
        calibration,
    })
}
