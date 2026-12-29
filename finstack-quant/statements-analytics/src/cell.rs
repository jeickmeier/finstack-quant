//! Typed reads of statement cells for analytics.
//!
//! A cell without a value (missing, masked or unavailable) is never turned
//! into a floating-point `NaN`: callers either treat it as a gap
//! ([`cell_value`]) or receive its status and reason ([`cell_amount`]).

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::AmountOrScalar;

/// A cell's finite number, or `None` when the cell is absent or has no value
/// (missing, masked or unavailable): for output a reader sees, where a cell
/// without a value is a gap or a missing-data error.
pub(crate) fn cell_value(
    results: &StatementResult,
    node_id: &str,
    period_id: &PeriodId,
) -> Option<f64> {
    results
        .get_cell(node_id, period_id)
        .and_then(|cell| cell.numeric())
        .filter(|value| value.is_finite())
}

/// Why a cell has no value to compute on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CellGap {
    /// The result has no cell for the node and period.
    Absent,
    /// The cell is present without a value: its status, with the reason of an
    /// unavailable cell.
    NoValue(
        finstack_quant_statements::evaluator::CellStatus,
        Option<finstack_quant_statements::evaluator::UnavailableReason>,
    ),
}

impl std::fmt::Display for CellGap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Absent => f.write_str("has no cell"),
            Self::NoValue(status, reason) => {
                write!(f, "is {}", status.as_str())?;
                if let Some(reason) = reason {
                    write!(f, " ({})", reason.as_str())?;
                }
                Ok(())
            }
        }
    }
}

/// A cell's exact value: the scalar, or the tagged [`Money`] of a monetary
/// cell. A cell without a value gives its [`CellGap`].
///
/// [`Money`]: finstack_quant_core::money::Money
pub(crate) fn cell_amount(
    results: &StatementResult,
    node_id: &str,
    period_id: &PeriodId,
) -> Result<AmountOrScalar, CellGap> {
    let cell = results
        .get_cell(node_id, period_id)
        .ok_or(CellGap::Absent)?;
    cell.value.ok_or(CellGap::NoValue(cell.status, cell.reason))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_statements::evaluator::{CellStatus, ResultCell, UnavailableReason};

    #[test]
    fn typed_reads_keep_absent_masked_unavailable_zero_and_money_apart() {
        let period = PeriodId::quarter(2025, 1).expect("valid period");
        let usd = finstack_quant_core::currency::Currency::USD;
        let mut results = StatementResult::new();
        results.set_cell("zero", period, ResultCell::scalar(0.0).expect("finite"));
        results.set_cell(
            "cash",
            period,
            ResultCell::money(finstack_quant_core::money::Money::new(1.25, usd).expect("money")),
        );
        results.set_cell(
            "missing",
            period,
            ResultCell::without_value(CellStatus::Missing),
        );
        results.set_cell(
            "masked",
            period,
            ResultCell::without_value(CellStatus::Masked),
        );
        results.set_cell(
            "unavailable",
            period,
            ResultCell::unavailable(UnavailableReason::MissingInput),
        );

        assert_eq!(
            cell_amount(&results, "zero", &period),
            Ok(AmountOrScalar::Scalar(0.0))
        );
        assert_eq!(
            cell_amount(&results, "cash", &period)
                .ok()
                .and_then(|value| value.as_money()),
            Some(finstack_quant_core::money::Money::new(1.25, usd).expect("money"))
        );
        assert_eq!(
            cell_amount(&results, "absent", &period),
            Err(CellGap::Absent)
        );
        assert_eq!(
            cell_amount(&results, "missing", &period),
            Err(CellGap::NoValue(CellStatus::Missing, None))
        );
        assert_eq!(
            cell_amount(&results, "masked", &period),
            Err(CellGap::NoValue(CellStatus::Masked, None))
        );
        assert_eq!(
            cell_amount(&results, "unavailable", &period),
            Err(CellGap::NoValue(
                CellStatus::Unavailable,
                Some(UnavailableReason::MissingInput)
            ))
        );
        assert_eq!(
            cell_amount(&results, "unavailable", &period)
                .err()
                .map(|gap| gap.to_string()),
            Some("is unavailable (missing_input)".to_string())
        );
        assert_eq!(cell_value(&results, "zero", &period), Some(0.0));
        assert_eq!(cell_value(&results, "masked", &period), None);
    }
}
