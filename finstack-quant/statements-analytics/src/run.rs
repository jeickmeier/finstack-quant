//! Checks that results came from the model a caller supplies with them.

use finstack_quant_statements::evaluator::{RunProvenance, StatementResult};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::{Error, Result};

/// Provenance of `results`, proved to be a run of `model` on a named source
/// snapshot.
pub(crate) fn verified_run<'a>(
    model: &FinancialModelSpec,
    results: &'a StatementResult,
) -> Result<&'a RunProvenance> {
    let run = results
        .provenance
        .as_ref()
        .filter(|run| run.source_snapshot.is_some())
        .ok_or_else(|| {
            Error::invalid_input(
                "the statement run names no source snapshot. Set the model's `source_snapshot` \
                 before it is evaluated.",
            )
        })?;
    let expected = RunProvenance::for_run(
        model,
        run.observation_cutoff,
        run.valuation_date,
        run.market_content_hash.clone(),
    )?;
    if &expected != run || results.periods.as_ref() != Some(&model.periods) {
        return Err(Error::invalid_input(
            "the statement run does not match its source model or period plan",
        ));
    }
    Ok(run)
}
