//! Hand-built [`StatementResult`] fixtures for unit and integration tests.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use finstack_quant_statements::evaluator::{ResultCell, StatementResult};
use indexmap::IndexMap;

/// Store scalar or monetary cells on a hand-built result through
/// [`StatementResult::set_cell`].
pub(crate) trait HandSetResult {
    /// Store one finite scalar cell.
    fn set_scalar(
        &mut self,
        node_id: &str,
        period_id: PeriodId,
        value: f64,
    ) -> finstack_quant_statements::Result<()>;

    /// Replace a node's cells with finite scalar cells.
    fn set_series(
        &mut self,
        node_id: &str,
        values: IndexMap<PeriodId, f64>,
    ) -> finstack_quant_statements::Result<()>;

    /// Replace a node's cells with monetary cells.
    fn set_money_series(&mut self, node_id: &str, values: IndexMap<PeriodId, Money>);
}

impl HandSetResult for StatementResult {
    fn set_scalar(
        &mut self,
        node_id: &str,
        period_id: PeriodId,
        value: f64,
    ) -> finstack_quant_statements::Result<()> {
        self.set_cell(node_id, period_id, ResultCell::scalar(value)?);
        Ok(())
    }

    fn set_series(
        &mut self,
        node_id: &str,
        values: IndexMap<PeriodId, f64>,
    ) -> finstack_quant_statements::Result<()> {
        let cells = values
            .into_iter()
            .map(|(period, value)| Ok((period, ResultCell::scalar(value)?)))
            .collect::<finstack_quant_statements::Result<IndexMap<_, _>>>()?;
        self.cells.insert(node_id.to_string(), cells);
        Ok(())
    }

    fn set_money_series(&mut self, node_id: &str, values: IndexMap<PeriodId, Money>) {
        self.cells.insert(
            node_id.to_string(),
            values
                .into_iter()
                .map(|(period, money)| (period, ResultCell::money(money)))
                .collect(),
        );
    }
}
