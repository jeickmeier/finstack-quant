//! Announcement-window market models on an ordered trading calendar.
//!
//! Offsets count trading sessions. Each fit ends before the omitted gap and the entire
//! event window. Coverage failures stay attached to their announcements, while inference on
//! the equal-event mean has separate cluster requirements.

use crate::{Covariance, LinearSpec, check_level, check_workspace, linear};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{LeastSquares, mean},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Upper bound on event-by-window work for market-model event studies.
const MAX_EVENT_STUDY_WORK: usize = 100_000_000;

/// One issuer's daily security returns and announcement sessions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventAsset {
    /// Unique nonempty issuer label, shared by all events on this series.
    pub issuer: String,
    /// One simple decimal total return per market session. Use finite values of at least −1 or
    /// `None` for an unobserved return. Missing values invalidate affected estimation or event
    /// windows.
    pub returns: Vec<Option<f64>>,
    /// Distinct IDs from the common trading calendar, one per announcement in the desired
    /// output order. Map after-close news to the next trading session.
    pub announcements: Vec<i32>,
}

/// Market-model event study with one inclusive window per announcement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventStudySpec {
    /// Strictly increasing common trading-session IDs, with no omitted trading days.
    pub sessions: Vec<i32>,
    /// Simple decimal total market returns, in session order, each at least −1.
    pub market: Vec<f64>,
    /// Issuer panels sharing the market calendar, currency and distribution treatment. Use
    /// distinct issuer labels and at least one announcement across the panels.
    pub assets: Vec<EventAsset>,
    /// Number of preceding sessions used to estimate each market model, at least three.
    pub estimation: usize,
    /// Sessions omitted between the estimation sample and start of the event window.
    pub gap: usize,
    /// Sessions before the announcement included in the cumulative abnormal return.
    pub before: usize,
    /// Sessions after the announcement included in the cumulative abnormal return.
    pub after: usize,
    /// Two-sided coverage fraction in (0, 1) for the mean event effect.
    pub level: f64,
}

/// Market-adjusted results for one announcement, including unsupported events.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnouncementEffect {
    /// Identifier shared with the source return series and used as the issuer cluster for
    /// inference.
    pub issuer: String,
    /// First trading session affected by the news.
    pub session: i32,
    /// True if another announcement window for this issuer intersects this one.
    pub overlaps: bool,
    /// First and last session IDs of the pre-event regression when fitted.
    pub estimation_sessions: Option<[i32; 2]>,
    /// Estimated daily intercept and market beta, absent if the window failed.
    pub coefficients: Option<[f64; 2]>,
    /// Daily decimal return less fitted market-model return, earliest event session first.
    /// Empty if any required session is missing.
    pub abnormal: Vec<f64>,
    /// Sum of daily abnormal returns in decimal units, absent for incomplete windows.
    pub car: Option<f64>,
    /// Reason a cumulative return could not be computed, absent for complete windows. An
    /// overlap alone does not exclude an announcement.
    pub unavailable: Option<String>,
}

/// Equal-event mean cumulative abnormal return and two-way clustered uncertainty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventStudyFit {
    /// Event rows in asset and announcement input order, including overlapping windows.
    pub events: Vec<AnnouncementEffect>,
    /// Number of complete event windows included in the mean.
    pub matched: usize,
    /// Arithmetic mean in decimal units over all matched announcements, absent if none have
    /// complete windows.
    pub mean_car: Option<f64>,
    /// Two-way CR1 standard error by issuer and announcement session, when supported.
    pub std_error: Option<f64>,
    /// Pointwise Student-t lower bound for the mean, if supported.
    pub lower: Option<f64>,
    /// Pointwise Student-t upper bound for the mean, if supported.
    pub upper: Option<f64>,
    /// Two-sided p-value for a zero mean cumulative abnormal return, absent when clustered
    /// inference is unsupported.
    pub p_value: Option<f64>,
    /// Reason for withholding mean inference, including unresolved market-model arithmetic.
    pub unavailable: Option<String>,
    /// Regression diagnostics and cautions about interpretation.
    pub warnings: Vec<String>,
}

// Return the absolute numerical uncertainty of this CAR. Excluded events
// contribute neither a return nor a bound to the mean.
fn measure_event(
    spec: &EventStudySpec,
    asset: &EventAsset,
    at: usize,
    row: &mut AnnouncementEffect,
) -> Result<f64> {
    let Some((start, end)) = at
        .checked_sub(spec.before)
        .zip(at.checked_add(spec.after))
        .filter(|&(_, end)| end < spec.sessions.len())
    else {
        row.unavailable = Some("Event window extends outside the calendar".into());
        return Ok(0.);
    };
    let Some(train_end) = start
        .checked_sub(spec.gap)
        .filter(|&end| end >= spec.estimation)
    else {
        row.unavailable = Some("Insufficient pre-event history".into());
        return Ok(0.);
    };
    let train = train_end - spec.estimation..train_end;
    let Some(y) = asset.returns[train.clone()]
        .iter()
        .copied()
        .collect::<Option<Vec<_>>>()
    else {
        row.unavailable = Some("Missing estimation return".into());
        return Ok(0.);
    };
    let market = &spec.market[train.clone()];
    if market
        .iter()
        .all(|v| v.partial_cmp(&market[0]) == Some(std::cmp::Ordering::Equal))
    {
        row.unavailable = Some("Market return has no variation in the estimation window".into());
        return Ok(0.);
    }
    let fit = LeastSquares::fit(market, 1, &y, true, None)?;
    let alpha = fit.coefficients()[0];
    let beta = fit.coefficients()[1];
    // Project the training return scales through the fitted intercept and
    // slope sensitivities. A market tracker has tiny residuals despite
    // ordinary-sized daily market and issuer returns.
    let weights = fit.coefficient_weights()?;
    let sensitivity = |column: &[f64]| {
        column
            .iter()
            .zip(&y)
            .zip(market)
            .map(|((&w, &r), &m)| w.abs() * (r.abs() + alpha.abs() + (beta * m).abs()))
            .sum::<f64>()
            * (8. * f64::EPSILON * y.len() as f64)
    };
    let intercept_error = sensitivity(&weights[..y.len()]);
    let slope_error = sensitivity(&weights[y.len()..]);
    let mut bound = 0.;
    row.estimation_sessions = Some([spec.sessions[train.start], spec.sessions[train.end - 1]]);
    row.coefficients = Some([alpha, beta]);
    for i in start..=end {
        let Some(ret) = asset.returns[i] else {
            row.abnormal.clear();
            row.unavailable = Some("Missing event return".into());
            return Ok(0.);
        };
        let exposure = beta * spec.market[i];
        row.abnormal.push(neumaier_sum([ret, -alpha, -exposure])?);
        bound += intercept_error
            + spec.market[i].abs() * slope_error
            + 4. * f64::EPSILON * (ret.abs() + alpha.abs() + exposure.abs());
    }
    row.car = Some(neumaier_sum(row.abnormal.iter().copied())?);
    Ok(bound)
}

/// Estimate market-model abnormal returns around dated financial announcements.
///
/// Uses contiguous pre-event trading sessions and sums abnormal returns over
/// the inclusive event window. Every complete event enters the mean. Flagged
/// overlaps can include other news and are not separately identified effects.
/// The two-way cluster correction targets shared issuers and shared event dates,
/// not common shocks on distinct announcement dates with overlapping windows.
/// Events remain in the mean when market-model rounding precludes a test.
///
/// # Arguments
///
/// * `spec` - [`crate::EventStudySpec`] aligns market and issuer simple decimal returns on
///   one ordered trading calendar. Map each announcement to its first affected session.
///   Offsets count sessions, so `before` and `after` extend the inclusive event window and
///   `gap` separates it from the preceding estimation window. Set `level` to the two-sided
///   coverage for the mean cumulative abnormal return.
///
/// # Returns
///
/// One row per announcement in input order, including reasons for missing cumulative
/// returns. The mean uses complete events. Clustered inference needs at least two issuers
/// and two announcement sessions among them, as well as resolved variance.
///
/// # Errors
///
/// Rejects invalid calendars, duplicate announcements, nonfinite or impossible
/// returns, invalid lengths or coverage, and excessive work or arithmetic overflow.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{EventAsset, EventStudySpec, event_study};
///
/// let study = event_study(&EventStudySpec {
///     sessions: vec![10, 11, 12, 13, 14],
///     market: vec![0.01, -0.02, 0.005, 0.012, 0.003],
///     assets: vec![EventAsset {
///         issuer: "Issuer A".into(),
///         returns: vec![Some(0.02), Some(-0.015), Some(0.01), Some(0.04), Some(0.)],
///         announcements: vec![11, 13],
///     }],
///     estimation: 3, gap: 0, before: 0, after: 1, level: 0.95,
/// })?;
/// assert!(study.events[0].unavailable.is_some()); // Too little estimation history.
/// assert_eq!(study.events[1].abnormal.len(), 2);
/// assert!(study.mean_car.is_some());
/// assert!(study.p_value.is_none()); // Only one issuer.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * MacKinlay (1997). [Event Studies in Economics and
///   Finance](https://ideas.repec.org/a/aea/jeclit/v35y1997i1p13-39.html). The market-model
///   event window is combined here with issuer and session clustering.
pub fn event_study(spec: &EventStudySpec) -> Result<EventStudyFit> {
    check_level(spec.level)?;
    let n = spec.sessions.len();
    let count = spec
        .assets
        .iter()
        .fold(0usize, |s, a| s.saturating_add(a.announcements.len()));
    let width = spec.before.saturating_add(spec.after).saturating_add(1);
    let invalid = |x: &f64| !x.is_finite() || *x < -1.;
    if spec.estimation < 3
        || n != spec.market.len()
        || n == 0
        || spec.sessions.windows(2).any(|s| s[0] >= s[1])
        || spec.market.iter().any(invalid)
        || spec.assets.len() > i32::MAX as usize
        || count == 0
        || count.saturating_mul(spec.estimation.saturating_add(width)) > MAX_EVENT_STUDY_WORK
    {
        return Err(Error::Validation("Event study requires distinct ordered sessions, valid market returns, bounded windows and at least one event".into()));
    }
    check_workspace(
        count
            .saturating_mul(width + 32)
            .saturating_add(spec.estimation.saturating_mul(12)),
    )?;
    let mut issuers = BTreeSet::new();
    let mut events = Vec::with_capacity(count);
    let mut cars = Vec::new();
    let mut ids = Vec::new();
    let mut dates = Vec::new();
    let mut car_error = 0.;
    for (id, asset) in spec.assets.iter().enumerate() {
        if asset.issuer.trim().is_empty()
            || !issuers.insert(&asset.issuer)
            || asset.returns.len() != n
            || asset.returns.iter().flatten().any(invalid)
        {
            return Err(Error::Validation(
                "Expected distinct issuers and aligned simple decimal returns of at least −1"
                    .into(),
            ));
        }
        let indices = asset
            .announcements
            .iter()
            .map(|date| {
                spec.sessions.binary_search(date).map_err(|_| {
                    Error::Validation("Announcement must match a trading session".into())
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let distinct: BTreeSet<_> = indices.iter().copied().collect();
        if distinct.len() != indices.len() {
            return Err(Error::Validation(
                "Duplicate announcement for one issuer and session".into(),
            ));
        }
        for at in indices {
            let overlaps = distinct
                .range(at.saturating_sub(width - 1)..=at.saturating_add(width - 1))
                .nth(1)
                .is_some();
            let mut row = AnnouncementEffect {
                issuer: asset.issuer.clone(),
                session: spec.sessions[at],
                overlaps,
                estimation_sessions: None,
                coefficients: None,
                abnormal: vec![],
                car: None,
                unavailable: None,
            };
            car_error += measure_event(spec, asset, at, &mut row)?;
            if let Some(car) = row.car {
                cars.push(car);
                ids.push(id as i32);
                dates.push(row.session);
            }
            events.push(row);
        }
    }
    let mut warnings = vec![];
    if events.iter().any(|r| r.overlaps) {
        warnings.push("Overlapping announcement windows may share returns".into());
    }
    let mut result = EventStudyFit {
        events,
        matched: cars.len(),
        mean_car: mean(&cars)?,
        std_error: None,
        lower: None,
        upper: None,
        p_value: None,
        unavailable: None,
        warnings,
    };
    if ids.iter().collect::<BTreeSet<_>>().len() < 2
        || dates.iter().collect::<BTreeSet<_>>().len() < 2
    {
        result.unavailable = Some(
            "Need at least two issuers and two announcement dates with complete windows".into(),
        );
        return Ok(result);
    }
    let fit = linear(
        &[],
        &cars,
        &LinearSpec {
            names: vec![],
            intercept: true,
            level: spec.level,
            periods: None,
            weights: None,
            covariance: Covariance::Cr1TwoWay,
            clusters: Some(ids),
            other_clusters: Some(dates),
        },
    );
    match fit {
        Ok(fit) => {
            result.warnings.extend(fit.warnings);
            // Centering doubles the L1 error bound. Grouping cannot increase
            // that norm. Each of the three CR1 variance terms has correction
            // G/(G-1) <= 2 for this intercept-only regression.
            let d = 2. * car_error / cars.len() as f64;
            let scale = fit.residuals.iter().map(|v| v.abs()).sum::<f64>() / cars.len() as f64;
            let variance_bound = 6. * d * (2. * scale + d);
            if !variance_bound.is_finite() || fit.covariance[0][0] <= variance_bound {
                result.unavailable = Some(
                    "Clustered CAR variance is unresolved at market and security return precision"
                        .into(),
                );
            } else if let Some(p) = fit.p_values[0] {
                result.p_value = Some(p);
                result.lower = fit.lower[0];
                result.upper = fit.upper[0];
                result.std_error = Some(fit.std_errors[0]);
            } else {
                result.unavailable = Some("Unresolved clustered variance of event returns".into());
            }
        }
        Err(error) => {
            result.unavailable = Some(format!("Two-way event inference unavailable: {error}"))
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::finance::event_study_example;

    #[test]
    fn exact_trackers_stay_descriptive_but_resolved_events_match_r() -> Result<()> {
        let market: Vec<_> = (0..300).map(|i| (i % 9 - 4) as f64 * 0.01).collect();
        let mut spec = EventStudySpec {
            sessions: (0..300).collect(),
            assets: (0..100)
                .map(|i| EventAsset {
                    issuer: format!("Tracker {i}"),
                    returns: market.iter().copied().map(Some).collect(),
                    announcements: vec![62 + i],
                })
                .collect(),
            market,
            estimation: 60,
            gap: 0,
            before: 1,
            after: 1,
            level: 0.95,
        };
        let fit = event_study(&spec)?;
        assert_eq!(fit.matched, 100);
        assert!(fit.mean_car.unwrap().abs() < 1e-14);
        assert!(
            fit.events
                .iter()
                .all(|e| e.car.is_some() && e.abnormal.len() == 3)
        );
        assert!(fit.std_error.is_none() && fit.p_value.is_none());
        assert!(fit.lower.is_none() && fit.upper.is_none());
        assert!(fit.unavailable.is_some());
        for (i, asset) in spec.assets.iter_mut().enumerate() {
            asset.returns[62 + i] = Some(spec.market[62 + i] + (i + 1) as f64 * 1e-6);
        }
        let shifted = event_study(&spec)?;
        // R 4.6.1, lm and t.test for unique issuer and date clusters.
        assert!((shifted.mean_car.unwrap() - 5.05e-5).abs() < 1e-14);
        assert!((shifted.std_error.unwrap() - 2.901149197588312e-6).abs() < 1e-14);
        assert!((shifted.lower.unwrap() - 4.474349058306922e-5).abs() < 1e-14);
        assert!((shifted.upper.unwrap() - 5.625650941694135e-5).abs() < 1e-14);
        assert!(shifted.p_value.unwrap() < 0.001);
        Ok(())
    }

    #[test]
    fn event_window_uses_prior_market_fit_and_mean_clusters() -> Result<()> {
        let mut spec = event_study_example();
        let fit = event_study(&spec)?;
        assert_eq!(fit.events[0].estimation_sessions, Some([0, 4]));
        assert!((fit.events[0].car.unwrap() - 0.06).abs() < 1e-12);
        assert!((fit.events[1].car.unwrap() + 0.02).abs() < 1e-12);
        assert!((fit.mean_car.unwrap() - 0.02).abs() < 1e-12);
        assert!((fit.std_error.unwrap() - 0.04).abs() < 1e-12);
        spec.assets[0].returns[5] = Some(0.8);
        spec.assets[0].returns[9] = Some(0.9);
        assert_eq!(event_study(&spec)?, fit);
        Ok(())
    }
    #[test]
    fn events_keep_missing_rows_and_overlaps_visible() -> Result<()> {
        let mut spec = event_study_example();
        spec.assets[0].announcements.extend([0, 8]);
        spec.assets[1].returns[8] = None;
        let fit = event_study(&spec)?;
        assert_eq!(fit.matched, 2);
        assert!(fit.events[0].overlaps && fit.events[2].overlaps);
        assert!(fit.events[1].car.is_none() && fit.events[3].abnormal.is_empty());
        assert!(fit.std_error.is_none() && fit.unavailable.is_some());
        spec.assets[0].announcements.push(7);
        assert!(event_study(&spec).is_err());
        Ok(())
    }
}
