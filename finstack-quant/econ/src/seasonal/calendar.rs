//! Dated flow regressors on a common sample and filter extension.
//!
//! An offset of zero denotes the first sample period. Negative offsets use
//! Euclidean division so the backcast months and quarters wrap across years
//! under the same one-based period convention as the in-sample design.

use super::types::*;
use finstack_quant_core::{
    Error, Result,
    dates::{Date, easter_monday},
    math::elementary::powi,
};
use std::collections::BTreeSet;

pub(super) struct Design {
    pub rows: Vec<Vec<f64>>,
    pub names: Vec<String>,
    pub calendar: usize,
}

pub(super) fn time(spec: &SeasonalSpec, t: i32) -> (i32, usize) {
    let p = spec.period as i32;
    let offset = spec.start_period as i32 - 1 + t;
    (
        spec.start_year + offset.div_euclid(p),
        offset.rem_euclid(p) as usize + 1,
    )
}

pub(super) fn validate(spec: &SeasonalSpec, pad: usize) -> Result<()> {
    let n = spec.y.len();
    if !matches!(spec.period, 4 | 12)
        || !(1..=spec.period).contains(&spec.start_period)
        || !(1600..=9999).contains(&spec.start_year)
        || n < (4 + usize::from(spec.revise)) * spec.period
        || spec.horizon == 0
        || pad > 120000
        || n > 120000
        || time(spec, -(pad as i32)).0 < 1583
        || time(spec, (n + pad - 1) as i32).0 > 9999
    {
        return Err(Error::Validation("seasonal adjustment needs four years (five for revisions), frequency 4 or 12 and valid Gregorian dates including the prediction horizon".into()));
    }
    crate::check_finite(&spec.y)?;
    crate::check_workspace(spec.orders.len().saturating_mul(80))?;
    if spec.fixed.is_some()
        && (spec.detect.is_some()
            || spec.transform == SeasonalTransform::Auto
            || spec.orders.len() != 1)
    {
        return Err(Error::Validation(
            "fixed seasonal parameters require one order, one transformation and no detection"
                .into(),
        ));
    }
    if spec
        .calendar
        .and_then(|c| c.easter_days)
        .is_some_and(|d| !(1..=25).contains(&d))
    {
        return Err(Error::Validation(
            "Easter windows cover one through 25 preceding days".into(),
        ));
    }
    let mut dates = BTreeSet::new();
    for e in &spec.interventions {
        let date = (e.year, e.period);
        if !(1..=spec.period).contains(&e.period)
            || date < time(spec, 0)
            || date >= time(spec, n as i32)
            || !dates.insert(date)
            || match e.kind {
                SeasonalKind::TemporaryChange => !e.decay.is_some_and(|d| d > 0. && d < 1.),
                _ => e.decay.is_some(),
            }
        {
            return Err(Error::Validation("interventions need distinct sample dates and temporary changes alone require decay in (0,1)".into()));
        }
    }
    let limit = spec.detect.map_or(0, |d| d.limit);
    if let Some(d) = spec.detect {
        if !(d.threshold.is_finite() && d.threshold > 0. && d.decay > 0. && d.decay < 1.)
            || limit == 0
            || limit > n
        {
            return Err(Error::Validation(
                "invalid outlier threshold, decay or inclusion limit".into(),
            ));
        }
        crate::check_work(
            n.saturating_mul(n).saturating_mul(limit).saturating_mul(3),
            "seasonal detection",
        )?;
    }
    crate::check_workspace(
        (n + 2 * pad).saturating_mul(64 + 4 * (spec.interventions.len() + limit)),
    )?;
    crate::check_work(
        (n + 2 * pad)
            .saturating_mul(16 + spec.interventions.len() + limit)
            .saturating_mul(1 + limit),
        "seasonal regressors",
    )
}

fn invalid_date() -> Error {
    Error::Validation("seasonal calendar outside Gregorian range".into())
}

fn easter(year: i32, period: usize, days: usize) -> Result<[f64; 12]> {
    let mut date = easter_monday(year)
        .and_then(|d| d.previous_day())
        .ok_or_else(invalid_date)?;
    let mut counts = [0.; 12];
    for _ in 0..days {
        date = date.previous_day().ok_or_else(invalid_date)?;
        counts[(date.month() as usize - 1) / (12 / period)] += 1. / days as f64;
    }
    Ok(counts)
}

fn calendar_rows(
    spec: &SeasonalSpec,
    pad: usize,
    c: SeasonalCalendar,
    design: &mut Design,
) -> Result<()> {
    let p = spec.period;
    if c.trading_days {
        design
            .names
            .extend(["mon", "tue", "wed", "thu", "fri", "sat"].map(|s| format!("{s}_minus_sun")));
    }
    if c.leap_year {
        design.names.push("leap_year".into());
    }
    let mut means = [0.; 12];
    if let Some(days) = c.easter_days {
        design.names.push(format!("easter_{days}"));
        for year in 1600..2100 {
            for (mean, x) in means.iter_mut().zip(easter(year, p, days)?) {
                *mean += x / 500.;
            }
        }
    }
    design.calendar = design.names.len();
    for (i, row) in design.rows.iter_mut().enumerate() {
        let (year, month) = time(spec, i as i32 - pad as i32);
        let first = 1 + (month - 1) * (12 / p);
        let mut weekdays = [0.; 7];
        let mut leap = 0.;
        for m in first..first + 12 / p {
            let month = u8::try_from(m)
                .ok()
                .and_then(|m| m.try_into().ok())
                .ok_or_else(invalid_date)?;
            let date = Date::from_calendar_date(year, month, 1).map_err(|_| invalid_date())?;
            let len = month.length(year) as usize;
            let start = date.weekday().number_days_from_monday() as usize;
            if m == 2 {
                leap = len as f64 - 28.25;
            }
            for d in 0..len {
                weekdays[(start + d) % 7] += 1.;
            }
        }
        if c.trading_days {
            row.extend(weekdays[..6].iter().map(|d| d - weekdays[6]));
        }
        if c.leap_year {
            row.push(leap);
        }
        if let Some(days) = c.easter_days {
            row.push(easter(year, p, days)?[month - 1] - means[month - 1]);
        }
    }
    Ok(())
}

pub(super) fn profile(kind: SeasonalKind, decay: f64, h: usize) -> f64 {
    match kind {
        SeasonalKind::AdditiveOutlier => f64::from(h == 0),
        SeasonalKind::LevelShift => 1.,
        SeasonalKind::TemporaryChange => powi(decay, h as i32),
    }
}

pub(super) fn build(
    spec: &SeasonalSpec,
    pad: usize,
    events: &[SeasonalIntervention],
) -> Result<Design> {
    let mut design = Design {
        names: vec![],
        rows: vec![vec![]; spec.y.len() + 2 * pad],
        calendar: 0,
    };
    if let Some(c) = spec.calendar {
        calendar_rows(spec, pad, c, &mut design)?;
    }
    for e in events {
        let start =
            pad + (e.year - spec.start_year) as usize * spec.period + e.period - spec.start_period;
        design
            .names
            .push(format!("{:?}_{}_{:02}", e.kind, e.year, e.period));
        for (i, row) in design.rows.iter_mut().enumerate() {
            row.push(if i < start {
                0.
            } else {
                profile(e.kind, e.decay.unwrap_or(0.), i - start)
            });
        }
    }
    Ok(design)
}
