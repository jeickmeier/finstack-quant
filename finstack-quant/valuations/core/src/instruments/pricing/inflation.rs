//! Inflation observation lag and reference CPI resolution helpers.

use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::{
    context::MarketContext,
    scalars::{
        InflationExpectedRelease, InflationIndex, InflationLag, InflationObservation,
        InflationSeries, SeriesInterpolation,
    },
};

/// Apply an inflation lag to a date.
///
/// - `Months(m)` subtracts `m` calendar months
/// - `Days(d)` subtracts `d` calendar days
/// - `None` returns the date unchanged
///
/// Returns a validation error when the lag underflows the supported calendar
/// or the lag convention is unsupported.
///
/// # Arguments
///
/// * `date` - Contractual date before applying the observation shift.
/// * `lag` - Explicit contractual calendar-month or calendar-day shift.
pub fn apply_inflation_lag(date: Date, lag: InflationLag) -> finstack_quant_core::Result<Date> {
    match lag {
        InflationLag::None => Ok(date),
        InflationLag::Months(m) => date.add_months(-i32::from(m.get())),
        InflationLag::Days(d) => date.add_days(-i64::from(d.get())),
        _ => Err(finstack_quant_core::Error::Validation(
            "unsupported inflation lag convention".into(),
        )),
    }
}

/// Release authority for a single monthly contribution to a contractual CPI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InflationAnchor {
    /// Selected published version with actual availability.
    Observed(InflationObservation),
    /// Unpublished month with an explicit release assumption known at the cutoff.
    Projected(InflationExpectedRelease),
}

/// Resolved reference CPI together with the information needed to distinguish
/// observed fixings from projections for option valuation.
pub struct InflationReferenceValue {
    /// Exact monthly series, reference base and vintage applying to both anchors.
    pub series: InflationSeries,
    /// Inclusive knowledge date of the selected snapshot.
    pub knowledge_date: Date,
    /// First contributing month and its release evidence.
    pub first: InflationAnchor,
    /// Optional second month and its positive linear weight. The first month receives the balance.
    pub second: Option<(InflationAnchor, f64)>,
    /// Reference CPI after observation lag and monthly interpolation.
    pub value: f64,
    /// Whether every required anchor has an available historical fixing.
    pub is_known: bool,
    /// Latest expected release among outstanding anchors, or `None` when all
    /// anchors are observed. This is a schedule assumption, not actual availability.
    pub publication_date: Option<Date>,
}

/// Contractual monthly anchors and right-hand weight on the original reference date.
fn reference_anchors(
    date: Date,
    lag: InflationLag,
    interpolation: SeriesInterpolation,
) -> finstack_quant_core::Result<(Date, Option<(Date, f64)>)> {
    let (weight_date, months) = match lag {
        InflationLag::Months(months) => (date, months.get()),
        _ => (apply_inflation_lag(date, lag)?, 0),
    };
    let first = weight_date
        .replace_day(1)
        .map_err(|_| finstack_quant_core::InputError::InvalidDateRange)?
        .add_months(-i32::from(months))?;
    let right = if interpolation == SeriesInterpolation::Linear && weight_date.day() > 1 {
        let weight = f64::from(weight_date.day() - 1)
            / f64::from(weight_date.month().length(weight_date.year()));
        Some((first.add_months(1)?, weight))
    } else {
        None
    };
    Ok((first, right))
}

/// Select the months in a reference CPI that require the projection curve.
///
/// # Arguments
///
/// * `index` - Monthly CPI observation and release snapshot at the selected information cut.
/// * `date` - Contractual reference date before applying lag.
/// * `knowledge_date` - Inclusive information cutoff; must match `index.knowledge_date()`.
/// * `lag` - Contractual shift in calendar months or days.
/// * `interpolation` - Step or daily linear rule determining which monthly prints contribute.
///
/// # Errors
/// Returns an error for a mismatched knowledge cutoff, missing or overdue release information, or invalid dates.
pub fn projected_reference_months(
    index: &InflationIndex,
    date: Date,
    knowledge_date: Date,
    lag: InflationLag,
    interpolation: SeriesInterpolation,
) -> finstack_quant_core::Result<Vec<Date>> {
    if index.knowledge_date() != knowledge_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "inflation index '{}' snapshot cutoff {} does not match requested knowledge date {knowledge_date}",
            index.id(),
            index.knowledge_date()
        )));
    }
    let (first, right) = reference_anchors(date, lag, interpolation)?;
    let mut projected = Vec::new();
    for month in std::iter::once(first).chain(right.map(|(month, _)| month)) {
        if matches!(
            monthly_source(index, month, knowledge_date)?,
            InflationAnchor::Projected(_)
        ) {
            projected.push(month);
        }
    }
    Ok(projected)
}

fn monthly_source(
    index: &InflationIndex,
    month: Date,
    knowledge_date: Date,
) -> finstack_quant_core::Result<InflationAnchor> {
    match index.get_observation(month) {
        Ok(observation) => Ok(InflationAnchor::Observed(observation)),
        Err(finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
            ..
        })) => {
            let release = index.get_expected_release(month)?.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "inflation index '{}' has no observation or expected release for {month}",
                    index.id()
                ))
            })?;
            if release.expected_release <= knowledge_date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "inflation index '{}' fixing for {month} is overdue on {knowledge_date}",
                    index.id(),
                )));
            }
            Ok(InflationAnchor::Projected(release))
        }
        Err(error) => Err(error),
    }
}

/// Resolve a contractual reference CPI, applying month lag and daily weight
/// once, together with the availability of every interpolation anchor.
///
/// Exact observations in the selected knowledge snapshot take priority over
/// release assumptions. A missing observation projects only when a matching
/// expected release is strictly after the cutoff. Missing or overdue release
/// facts error; valuation-date changes never publish a fixing.
///
/// # Arguments
///
/// * `market` - Market context holding the inflation index history and, for
///   unpublished anchors, the unlagged inflation curve named `index_id`.
/// * `index_id` - Identifier shared by the inflation index and inflation curve.
/// * `series` - Exact contractual publication identity, scale, currency and release version.
/// * `date` - Contractual reference date before the observation lag is applied.
/// * `knowledge_date` - Inclusive information cutoff; must match the supplied
///   index snapshot. This is independent of the product's valuation date.
/// * `lag` - Observation lag: month lags keep the contractual month's daily
///   weight, day lags shift the reference date itself.
/// * `interpolation` - `Step` uses the first-of-month anchor only; `Linear`
///   interpolates daily between consecutive monthly anchors.
///
/// # Errors
///
/// Returns an error for a mismatched snapshot cutoff, missing/overdue fixing
/// facts, missing projection coverage, invalid levels, or calendar overflow.
pub fn resolve_reference_inflation(
    market: &MarketContext,
    index_id: &str,
    series: &InflationSeries,
    date: Date,
    knowledge_date: Date,
    lag: InflationLag,
    interpolation: SeriesInterpolation,
) -> finstack_quant_core::Result<InflationReferenceValue> {
    let index = market.get_inflation_index(index_id)?;
    if index.get_series() != series {
        return Err(finstack_quant_core::Error::Validation(format!(
            "inflation index '{index_id}' series or release selection differs from the contract"
        )));
    }
    if index.knowledge_date() != knowledge_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "inflation index '{index_id}' snapshot cutoff {} does not match requested knowledge date {knowledge_date}",
            index.knowledge_date()
        )));
    }
    let (first, right) = reference_anchors(date, lag, interpolation)?;
    let resolve = |reference_month| -> finstack_quant_core::Result<(f64, InflationAnchor)> {
        let source = monthly_source(&index, reference_month, knowledge_date)?;
        let level = match source {
            InflationAnchor::Observed(observation) => observation.value,
            InflationAnchor::Projected(_) => {
                let curve = market.get_inflation_curve(index_id)?;
                if curve.get_series() != series {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "inflation projection '{index_id}' series or release selection differs from the contract"
                    )));
                }
                curve.cpi_on_date(reference_month)?
            }
        };
        Ok((level, source))
    };
    let (left, first) = resolve(first)?;
    let (value, second) = if let Some((month, weight)) = right {
        let (right, source) = resolve(month)?;
        let interpolated = if left <= right {
            weight.mul_add(right - left, left)
        } else {
            (1.0 - weight).mul_add(left - right, right)
        };
        (interpolated, Some((source, weight)))
    } else {
        (left, None)
    };
    if !value.is_finite() || value <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "inflation index '{index_id}' reference CPI is not finite and positive"
        )));
    }
    let publication_date = std::iter::once(first)
        .chain(second.map(|(source, _)| source))
        .filter_map(|source| match source {
            InflationAnchor::Projected(release) => Some(release.expected_release),
            InflationAnchor::Observed(_) => None,
        })
        .max();
    Ok(InflationReferenceValue {
        series: series.clone(),
        knowledge_date,
        first,
        second,
        value,
        is_known: publication_date.is_none(),
        publication_date,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::{
        InflationExpectedRelease, InflationIndex, InflationObservation,
    };
    use finstack_quant_core::market_data::term_structures::InflationCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    fn cpi_series() -> InflationSeries {
        InflationSeries::new("US-CPI-U", "fixture=100", false, Currency::USD, "first")
    }

    fn inflation_market(
        cutoff: Date,
        observations: Vec<InflationObservation>,
        releases: Vec<InflationExpectedRelease>,
    ) -> MarketContext {
        let index = InflationIndex::new("CPI", observations, cpi_series(), cutoff)
            .unwrap()
            .with_expected_releases(releases)
            .unwrap();
        MarketContext::new()
            .insert_inflation_index(index)
            .insert(
                InflationCurve::builder("CPI")
                    .series(cpi_series())
                    .base_date(date!(2024 - 01 - 01))
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::Linear)
                    .extrapolation(ExtrapolationPolicy::Flat)
                    .knots([(0.0, 306.0), (5.0, 306.0)])
                    .build()
                    .unwrap(),
            )
            .expect("insert market curve")
    }

    #[test]
    fn observations_win_and_outstanding_releases_admit_projection() {
        let cutoff = date!(2024 - 02 - 20);
        let january = date!(2024 - 01 - 01);
        let february = date!(2024 - 02 - 01);
        let market = inflation_market(
            cutoff,
            vec![InflationObservation {
                reference_month: january,
                value: 300.0,
                available_on: date!(2024 - 02 - 12),
            }],
            vec![
                InflationExpectedRelease {
                    reference_month: january,
                    expected_release: date!(2024 - 02 - 24),
                    known_on: january,
                },
                InflationExpectedRelease {
                    reference_month: february,
                    expected_release: date!(2024 - 03 - 12),
                    known_on: january,
                },
            ],
        );
        let result = resolve_reference_inflation(
            &market,
            "CPI",
            &cpi_series(),
            date!(2024 - 04 - 15),
            cutoff,
            InflationLag::months(3),
            SeriesInterpolation::Linear,
        )
        .unwrap();
        assert!((result.value - 302.8).abs() < 1e-12);
        assert!(!result.is_known);
        assert_eq!(result.knowledge_date, cutoff);
        assert_eq!(result.series, cpi_series());
        assert!(
            matches!(result.first, InflationAnchor::Observed(observation) if observation.available_on == date!(2024 - 02 - 12))
        );
        assert!(
            matches!(result.second, Some((InflationAnchor::Projected(release), _)) if release.known_on == january && release.reference_month == february)
        );
        assert_eq!(result.publication_date, Some(date!(2024 - 03 - 12)));
        assert!(
            resolve_reference_inflation(
                &market,
                "CPI",
                &cpi_series(),
                date!(2024 - 04 - 15),
                date!(2024 - 03 - 12),
                InflationLag::months(3),
                SeriesInterpolation::Linear,
            )
            .is_err()
        );
    }

    #[test]
    fn same_lookup_key_cannot_mix_publications_or_vintages() {
        let cutoff = date!(2024 - 02 - 20);
        let february = date!(2024 - 02 - 01);
        for other in [
            InflationSeries {
                series_id: "other".into(),
                ..cpi_series()
            },
            InflationSeries {
                selection: "revised".into(),
                ..cpi_series()
            },
            InflationSeries {
                reference_base: "other=100".into(),
                ..cpi_series()
            },
            InflationSeries {
                seasonally_adjusted: true,
                ..cpi_series()
            },
            InflationSeries {
                currency: Currency::GBP,
                ..cpi_series()
            },
        ] {
            let index = InflationIndex::new("CPI", vec![], other.clone(), cutoff)
                .unwrap()
                .with_expected_releases(vec![InflationExpectedRelease {
                    reference_month: february,
                    expected_release: date!(2024 - 03 - 12),
                    known_on: cutoff,
                }])
                .unwrap();
            let market = inflation_market(cutoff, vec![], vec![]).insert_inflation_index(index);
            // The snapshot and projection have the same lookup key. Neither
            // choice of contract may bridge their distinct publication bases.
            for required in [&cpi_series(), &other] {
                let result = resolve_reference_inflation(
                    &market,
                    "CPI",
                    required,
                    february,
                    cutoff,
                    InflationLag::None,
                    SeriesInterpolation::Step,
                );
                assert!(
                    matches!(result, Err(finstack_quant_core::Error::Validation(message)) if message.contains("series or release selection"))
                );
            }
        }
    }

    #[test]
    fn missing_or_overdue_release_facts_never_project() {
        let cutoff = date!(2024 - 03 - 12);
        for releases in [
            vec![],
            vec![InflationExpectedRelease {
                reference_month: date!(2024 - 02 - 01),
                expected_release: cutoff,
                known_on: date!(2024 - 01 - 01),
            }],
        ] {
            let market = inflation_market(cutoff, vec![], releases);
            assert!(
                resolve_reference_inflation(
                    &market,
                    "CPI",
                    &cpi_series(),
                    date!(2024 - 02 - 01),
                    cutoff,
                    InflationLag::None,
                    SeriesInterpolation::Step,
                )
                .is_err()
            );
        }
    }

    #[test]
    fn monthly_geometry_and_unused_anchors_do_not_depend_on_metadata() {
        let cutoff = date!(2024 - 03 - 01);
        let january = date!(2024 - 01 - 01);
        let observations = vec![InflationObservation {
            reference_month: january,
            value: 300.0,
            available_on: date!(2024 - 02 - 12),
        }];
        let market = inflation_market(cutoff, observations, vec![]);
        for (lag, contract_date) in [
            (InflationLag::None, january),
            (InflationLag::months(0), january),
            (InflationLag::days(0), january),
            (InflationLag::days(10), date!(2024 - 01 - 11)),
            (InflationLag::months(3), date!(2024 - 04 - 01)),
        ] {
            let result = resolve_reference_inflation(
                &market,
                "CPI",
                &cpi_series(),
                contract_date,
                cutoff,
                lag,
                SeriesInterpolation::Linear,
            )
            .unwrap();
            assert_eq!(result.value, 300.0);
            assert!(result.is_known);
        }
        let step = resolve_reference_inflation(
            &market,
            "CPI",
            &cpi_series(),
            date!(2024 - 01 - 15),
            cutoff,
            InflationLag::None,
            SeriesInterpolation::Step,
        )
        .unwrap();
        assert_eq!(step.value, 300.0);
        assert!(
            resolve_reference_inflation(
                &market,
                "CPI",
                &cpi_series(),
                date!(2024 - 01 - 15),
                cutoff,
                InflationLag::None,
                SeriesInterpolation::Linear,
            )
            .is_err()
        );
        assert!(
            resolve_reference_inflation(
                &market,
                "CPI",
                &cpi_series(),
                date!(2023 - 12 - 15),
                cutoff,
                InflationLag::None,
                SeriesInterpolation::Step,
            )
            .is_err()
        );
    }

    #[test]
    fn month_lag_uses_contract_month_weight_and_preserves_extreme_levels() {
        let cutoff = date!(2024 - 03 - 01);
        for (left, right, expected) in [
            (285.0, 314.0, 313.0),
            (f64::from_bits(1), f64::from_bits(1), f64::from_bits(1)),
            (f64::MAX, f64::MAX, f64::MAX),
        ] {
            let market = inflation_market(
                cutoff,
                vec![
                    InflationObservation {
                        reference_month: date!(2023 - 11 - 01),
                        value: left,
                        available_on: date!(2023 - 12 - 12),
                    },
                    InflationObservation {
                        reference_month: date!(2023 - 12 - 01),
                        value: right,
                        available_on: date!(2024 - 01 - 12),
                    },
                ],
                vec![],
            );
            let result = resolve_reference_inflation(
                &market,
                "CPI",
                &cpi_series(),
                date!(2024 - 02 - 29),
                cutoff,
                InflationLag::months(3),
                SeriesInterpolation::Linear,
            )
            .unwrap();
            assert_eq!(result.value, expected);
            assert!(result.is_known);
        }
    }

    #[test]
    fn date_offset_rejects_inflation_lag_underflow() {
        for lag in [InflationLag::months(1), InflationLag::days(1)] {
            assert!(apply_inflation_lag(Date::MIN, lag).is_err());
        }
        assert_eq!(
            apply_inflation_lag(Date::MIN, InflationLag::None).expect("no date shift"),
            Date::MIN
        );
    }
}
