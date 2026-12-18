//! Capital-structure fixtures using validated production instruments and evaluators.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::capital_structure::CapitalStructureCashflows;
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff};
use finstack_quant_statements::types::FinancialStatementInstrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

/// Run real bond contracts through the public capital structure runtime.
pub(crate) fn bond_flows(
    contracts: impl IntoIterator<Item = (&'static str, Bond)>,
    periods: &str,
    as_of: Date,
) -> CapitalStructureCashflows {
    let mut builder = ModelBuilder::new("contractual-flows");
    builder.periods(periods, None).expect("reporting dates");
    for (id, bond) in contracts {
        builder.add_debt(id, FinancialStatementInstrument::Bond(bond));
    }
    let model = builder.build().expect("valid bond portfolio");
    Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            as_of,
            ObservationCutoff::FullSnapshot,
        )
        .expect("contractual bond evaluation")
        .cs_cashflows
        .expect("capital structure cashflows")
}
