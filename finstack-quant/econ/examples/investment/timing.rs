//! Verify that releases after the decision cannot change the frozen forecasts.
//!
//! Compare the same credit and market decisions after changing only later
//! records. Then move selected releases across the cutoff to exercise both
//! inclusion and exclusion on adjacent calendar days.

use super::{
    Result, Study, Value, credit, econ, focus_archive, forecast, json, markets, selection_issuers,
};

fn freeze(data: &Study, spec: &forecast::StudyArchive) -> Result<Vec<Value>> {
    let mut trace = Some((String::from("timing"), Vec::new()));
    let horizons: Vec<_> = (0..=10).collect();
    let run = forecast::run(
        spec,
        &spec.issuers,
        &horizons,
        true,
        &["dynamic", "mixed", "seasonal"],
        &mut trace,
        Some("credit/macro"),
    )?;
    credit::run(data, spec, &run, &mut trace)?;
    let mut frozen = vec![json!(
        run.rows
            .iter()
            .map(|r| (&r.issuer, &r.scenario, r.horizon, r.period, &r.point))
            .collect::<Vec<_>>()
    )];
    let listed = selection_issuers(spec, data);
    let selection = forecast::run(
        spec,
        &listed,
        &[1],
        false,
        &["dynamic", "seasonal"],
        &mut trace,
        None,
    )?;
    frozen.push(json!(
        selection
            .rows
            .iter()
            .map(|r| (&r.issuer, &r.scenario, r.horizon, r.period, &r.point))
            .collect::<Vec<_>>()
    ));
    markets::selection(data, &spec.decisions, &selection, &mut trace)?;
    markets::rotation(&data.market, &spec.decisions, &mut trace)?;
    // Compare every training and projection call, plus only the pre-outcome
    // portion of the market panels. Scores may legitimately change.
    for mut call in trace.ok_or("missing timing trace")?.1 {
        match call["method"].as_str() {
            Some("evaluate_survival" | "evaluate_migration") => {}
            Some("evaluate_signals") => frozen.push(call["args"][0]["signals"].take()),
            Some("nowcast") => frozen.push(call["expected"].take()),
            _ => frozen.push(call),
        }
    }
    Ok(frozen)
}

/// Check for dependence on information released after the review.
///
/// # Arguments
///
/// * `data` - Owned credit and market panel to perturb without changing the caller's data.
/// * `original` - Full issuer and macro archive used to select the review.
/// * `cutoff` - Inclusive review date in whole days from 1970-01-01.
///
/// # Returns
///
/// Prints confirmation once the linked decisions and cutoff checks agree.
///
/// # Errors
///
/// Propagates forecast failures or a change to a decision after perturbation.
///
/// # Panics
///
/// The fixture checks assert the expected BoxCo identity, exposure and market
/// history around the publication cutoff.
pub(super) fn check(mut data: Study, original: forecast::StudyArchive, cutoff: i32) -> Result<()> {
    let mut spec = focus_archive(&original, &data);
    let before = freeze(&data, &spec)?;
    for r in spec.releases.iter_mut().filter(|r| r.available > cutoff) {
        r.value *= 0.5;
    }
    for m in data.market.iter_mut().filter(|m| m.available > cutoff) {
        m.returns = [0.01; 5];
    }
    for firm in &mut data.issuers {
        for r in &mut firm.grades {
            if r.available > cutoff {
                r.grade = (r.grade + 1) % 3;
            }
            if r.confirmed > cutoff {
                r.facility = 0;
            }
        }
        firm.loans.retain(|l| l.opened <= cutoff);
        for loan in firm.loans.iter_mut().filter(|l| l.reported > cutoff) {
            loan.event = Some(econ::ExitCause::Prepayment);
        }
        firm.listed.retain(|m| m.available <= cutoff);
        if firm.exit.as_ref().is_some_and(|e| e.available > cutoff) {
            firm.exit = None;
        }
    }
    if freeze(&data, &spec)? != before {
        return Err("a future record changed a frozen decision".into());
    }
    credit::check_opening(&mut data.issuers[2], cutoff)?;
    markets::check_close(&mut data.market, cutoff)?;
    eprintln!("Verified linked inputs, projections and ranking signals at cutoff {cutoff}");
    Ok(())
}
