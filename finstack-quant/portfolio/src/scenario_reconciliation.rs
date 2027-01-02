//! Check the signed, sized marks behind a scenario batch before publishing
//! or projecting a portfolio P&L into a currency-free historical panel.

use crate::scenarios::{ScenarioPnl, ScenarioPnlBatchItem};
use crate::types::PositionId;
use crate::valuation::{PortfolioValuation, PositionValue};
use crate::{Error, Portfolio, Result};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_scenarios::{AppliedShockTarget, CarryStatus, ShockMagnitude};

/// Monetary evidence for one position at a single valuation cut.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioHoldingValue {
    /// Published instrument mark in the native currency before position sizing.
    pub unit_value: Money,
    /// Signed native mark after applying the position scale.
    pub value_native: Money,
    /// Base units per native unit at this endpoint. Absent for a domestic holding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fx_rate: Option<f64>,
    /// Signed translated mark contributing to the portfolio NAV.
    pub value_base: Money,
}

impl ScenarioHoldingValue {
    fn capture(row: &PositionValue) -> Result<Self> {
        let result = row.valuation_result.as_ref().ok_or_else(|| {
            Error::invalid_input("scenario P&L requires a published instrument mark")
        })?;
        Ok(Self {
            unit_value: result.value,
            value_native: row.value_native,
            fx_rate: row.fx_rate,
            value_base: row.value_base,
        })
    }

    fn validate(&self, scale: DecimalWire, currency: Currency) -> Result<()> {
        if self.unit_value.checked_mul(scale.0)? != self.value_native {
            return Err(Error::invalid_input(
                "scenario P&L signed native mark is inconsistent",
            ));
        }
        let expected = match (self.value_native.currency() == currency, self.fx_rate) {
            (true, None) => self.value_native,
            (false, Some(rate)) => self.value_native.convert_at_rate_f64(currency, rate)?,
            _ => {
                return Err(Error::invalid_input(
                    "scenario P&L FX rate disagrees with currencies",
                ));
            }
        };
        if expected != self.value_base {
            return Err(Error::invalid_input(
                "scenario P&L translated mark is inconsistent",
            ));
        }
        Ok(())
    }
}

/// The same holding occurrence and normalized signed quantity at both endpoints.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioHoldingMarks {
    /// Unique portfolio position identifier.
    pub position_id: PositionId,
    /// Embedded instrument identifier. Multiple holdings can use the same instrument.
    pub instrument_id: String,
    /// Exact signed number of deals after percentage normalization.
    pub scale: DecimalWire,
    /// Opening mark, before applying this scenario.
    pub opening: ScenarioHoldingValue,
    /// Repriced mark after all actions, excluding any separately reported cash.
    pub stressed: ScenarioHoldingValue,
}

/// Checked change in NAV and holding-level reconciliation for a scenario.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioPnlReconciliation {
    /// Shared portfolio opening cut.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub opening_date: Date,
    /// Final valuation cut after applying the scenario roll, if any.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub stressed_date: Date,
    /// Complete position axis in opening portfolio order.
    pub holdings: Vec<ScenarioHoldingMarks>,
    /// Final NAV in portfolio base currency.
    pub stressed_value: Money,
    /// Checked sum of the signed position changes in portfolio base currency.
    pub holding_subtotal: Money,
    /// Headline NAV change less the holding subtotal, including Money rounding.
    pub difference: Money,
}

impl ScenarioPnlReconciliation {
    pub(crate) fn capture(
        book: &Portfolio,
        opening: &PortfolioValuation,
        stressed: &PortfolioValuation,
        pnl: &ScenarioPnl,
    ) -> Result<Self> {
        let positions = book.positions();
        if opening.position_values.len() != positions.len()
            || stressed.position_values.len() != positions.len()
        {
            return Err(Error::invalid_input(
                "scenario P&L position inventory changed",
            ));
        }
        let mut holdings = Vec::with_capacity(positions.len());
        for ((position, (first_id, first)), (last_id, last)) in positions
            .iter()
            .zip(&opening.position_values)
            .zip(&stressed.position_values)
        {
            if first_id != &position.position_id
                || last_id != first_id
                || first.position_id != *first_id
                || last.position_id != *first_id
                || first.entity_id != position.entity_id
                || last.entity_id != position.entity_id
            {
                return Err(Error::invalid_input(
                    "scenario P&L position order or identity changed",
                ));
            }
            holdings.push(ScenarioHoldingMarks {
                position_id: position.position_id.clone(),
                instrument_id: position.instrument.id().to_owned(),
                scale: position.signed_scale()?.into(),
                opening: ScenarioHoldingValue::capture(first)?,
                stressed: ScenarioHoldingValue::capture(last)?,
            });
        }
        let holding_subtotal =
            Money::zero(book.base_currency).checked_sum(pnl.by_position.values().copied())?;
        Ok(Self {
            opening_date: opening.as_of,
            stressed_date: stressed.as_of,
            holdings,
            stressed_value: stressed.total_base_currency,
            holding_subtotal,
            difference: pnl.total.checked_sub(holding_subtotal)?,
        })
    }

    pub(crate) fn shares_opening_and_horizon(&self, other: &Self) -> bool {
        self.opening_date == other.opening_date
            && self.stressed_date == other.stressed_date
            && self.holdings.len() == other.holdings.len()
            && self.holdings.iter().zip(&other.holdings).all(|(a, b)| {
                a.position_id == b.position_id
                    && a.instrument_id == b.instrument_id
                    && a.scale == b.scale
                    && a.opening == b.opening
            })
    }

    fn validate(&self, pnl: &ScenarioPnl) -> Result<()> {
        if self.holdings.len() != pnl.by_position.len() {
            return Err(Error::invalid_input(
                "scenario P&L position count differs from holding evidence",
            ));
        }
        let currency = pnl.base_value.currency();
        for (row, (id, change)) in self.holdings.iter().zip(&pnl.by_position) {
            if row.position_id != *id
                || id.as_str().trim().is_empty()
                || row.instrument_id.trim().is_empty()
            {
                return Err(Error::invalid_input(
                    "scenario P&L position identity or order is inconsistent",
                ));
            }
            row.opening.validate(row.scale, currency)?;
            row.stressed.validate(row.scale, currency)?;
            if row.opening.unit_value.currency() != row.stressed.unit_value.currency()
                || row
                    .stressed
                    .value_base
                    .checked_sub(row.opening.value_base)?
                    != *change
            {
                return Err(Error::invalid_input(format!(
                    "scenario P&L position '{id}' disagrees with its endpoint marks"
                )));
            }
        }
        // Follow the NAV owner's many-term Money rule at each cut and on
        // the subtotal. Permitted sub-minor rounding need not distribute
        // across subtraction, so retain and check the difference separately.
        let zero = Money::zero(currency);
        let first = zero.checked_sum(self.holdings.iter().map(|row| row.opening.value_base))?;
        let last = zero.checked_sum(self.holdings.iter().map(|row| row.stressed.value_base))?;
        let subtotal = zero.checked_sum(pnl.by_position.values().copied())?;
        if first != pnl.base_value
            || last != self.stressed_value
            || last.checked_sub(first)? != pnl.total
            || subtotal != self.holding_subtotal
            || pnl.total.checked_sub(subtotal)? != self.difference
        {
            return Err(Error::invalid_input(
                "scenario P&L NAV, holding subtotal or difference is inconsistent",
            ));
        }
        Ok(())
    }
}

impl ScenarioPnlBatchItem {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.scenario_id != self.report.scenario_id {
            return Err(Error::invalid_input(
                "scenario_id disagrees with the applied report",
            ));
        }
        self.report
            .validate_evidence()
            .map_err(|error| Error::invalid_input(error.to_string()))?;
        self.pnl.validate_currency()?;
        self.reconciliation.validate(&self.pnl)?;
        let evidence = &self.reconciliation;
        if self.report.effective_as_of(evidence.opening_date) != evidence.stressed_date
            || self
                .report
                .time_roll
                .as_ref()
                .is_some_and(|roll| roll.old_date != evidence.opening_date)
        {
            return Err(Error::invalid_input(
                "scenario P&L dates disagree with the applied report",
            ));
        }
        let holdings = &evidence.holdings;
        let missing_root = |index: usize, id: &str| {
            holdings
                .get(index)
                .is_none_or(|lot| lot.instrument_id != id)
        };
        if self
            .report
            .changes
            .changed_instrument_indices
            .iter()
            .any(|&index| index >= holdings.len())
        {
            return Err(Error::invalid_input(
                "scenario P&L inventory differs from changed instruments",
            ));
        }
        for shock in &self.report.applied_shocks {
            match &shock.shock {
                ShockMagnitude::CollateralAssumptions { changes }
                    if changes
                        .iter()
                        .any(|row| missing_root(row.root_index, &row.root_id)) =>
                {
                    return Err(Error::invalid_input(
                        "scenario P&L collateral disagrees with its holding",
                    ));
                }
                ShockMagnitude::Fx(delivery) if delivery.on != evidence.stressed_date => {
                    return Err(Error::invalid_input(
                        "scenario P&L FX date disagrees with the valuation cut",
                    ));
                }
                _ => {}
            }
            if let AppliedShockTarget::Instruments { indices, overrides } = &shock.applies_to
                && (indices.iter().any(|&index| index >= holdings.len())
                    || overrides
                        .iter()
                        .any(|row| missing_root(row.root_index, &row.root_id)))
            {
                return Err(Error::invalid_input(
                    "scenario P&L instrument effect disagrees with its holding",
                ));
            }
        }
        if let Some(roll) = &self.report.time_roll
            && matches!(
                roll.coverage.status,
                CarryStatus::Complete | CarryStatus::Incomplete
            )
            && (roll.coverage.rows.len() != holdings.len()
                || roll.coverage.rows.iter().zip(holdings).any(|(row, lot)| {
                    row.position.as_ref().is_none_or(|position| {
                        position.instrument_id != lot.instrument_id
                            || position.position_id != lot.position_id.as_str()
                            || position.scale != lot.scale
                    })
                }))
        {
            return Err(Error::invalid_input(
                "scenario P&L carry disagrees with the signed holdings",
            ));
        }
        Ok(())
    }
}
