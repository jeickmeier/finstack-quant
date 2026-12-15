//! Re-run the linked decision with hostile changes to future records.

use super::{Result, Study, Value, credit, econ, focus_spec, json, markets, selection_spec};

fn freeze(data: &Study, spec: &econ::QuarterlyForecastSpec) -> Result<Vec<Value>> {
    let mut trace = Some((String::from("timing"), Vec::new()));
    let run = econ::forecast(spec)?;
    credit::run(data, spec, &run, &mut trace)?;
    let mut frozen = vec![json!([run.decisions, run.rows])];
    let selection = selection_spec(spec, data);
    markets::selection(
        data,
        &spec.decisions,
        &econ::forecast(&selection)?,
        &mut trace,
    )?;
    markets::rotation(&data.market, &spec.decisions, &mut trace)?;
    // Compare every training and projection call, plus only the pre-outcome
    // portion of the market panels. Scores may legitimately change.
    for mut call in trace.ok_or("missing timing trace")?.1 {
        match call["method"].as_str() {
            Some("evaluate_survival" | "evaluate_migration") => {}
            Some("evaluate_signals") => frozen.push(call["args"][0]["signals"].take()),
            Some("forecast") => frozen.push(call["expected"]["rows"].take()),
            _ => frozen.push(call),
        }
    }
    Ok(frozen)
}

pub(super) fn check(
    mut data: Study,
    original: econ::QuarterlyForecastSpec,
    cutoff: i32,
) -> Result<()> {
    let mut spec = focus_spec(&original, &data);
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
