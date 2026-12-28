use finstack_quant_core::{currency::Currency, dates::Date};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements_analytics::analysis::{
    CorporateDcfRequest, DcfInputs, DcfOptions, DcfProjection, StatementValuationCut,
    TerminalFcffBasis,
};
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;

/// Identify the test snapshot and mark explicit historical fixture observations
/// as published on their period close. Individual cutoff cases override this.
pub fn snapshot(model: &mut FinancialModelSpec) {
    model
        .source_snapshot
        .get_or_insert_with(|| model.id.to_string());
    for node in model.nodes.values_mut() {
        if let Some(values) = &node.values {
            for period in model.periods.iter().filter(|period| period.is_actual()) {
                if values.contains_key(&period.get_id()) {
                    node.availability_dates
                        .entry(period.get_id())
                        .or_insert_with(|| period.get_end().previous_day().expect("period close"));
                }
            }
        }
    }
}

pub fn forecast_start(model: &FinancialModelSpec) -> Date {
    model
        .periods
        .iter()
        .find(|period| !period.is_actual())
        .expect("forecast fixture")
        .get_start()
}

pub fn request(
    model: &FinancialModelSpec,
    inputs: DcfInputs,
    options: DcfOptions,
    as_of: Date,
) -> CorporateDcfRequest {
    let terminal_date = model
        .periods
        .iter()
        .rfind(|period| !period.is_actual())
        .expect("forecast fixture")
        .get_end()
        .previous_day()
        .expect("period close");
    let normalized_annual_fcff = match inputs.terminal_value {
        TerminalValueSpec::ExitMultiple { .. } => None,
        _ => Some(TerminalFcffBasis::TrailingAdditive),
    };
    CorporateDcfRequest {
        cut: StatementValuationCut {
            as_of,
            observed_through: as_of,
            currency: Currency::USD,
        },
        inputs,
        projection: DcfProjection {
            terminal_date,
            normalized_annual_fcff,
            forward_remainder_node: None,
            stable_growth_ceiling: None,
        },
        options,
    }
}
