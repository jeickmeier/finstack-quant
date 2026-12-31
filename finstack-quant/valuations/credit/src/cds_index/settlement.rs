//! Confirmed cash is fixed on the buyer axis and separate from projected loss.
use super::{CdsIndex, IndexPricing};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

/// Resolved obligations and effective exposure on the attached series and version.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CdsIndexSettlement {
    /// Valuation close for the instrument's factor, roster and obligations.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// All named exits, or the confirmed events on an aggregate index.
    /// An empty list explicitly confirms no exits or unpaid event cash.
    pub events: Vec<IndexEvent>,
    /// Eligible earned coupons as payment date and signed buyer cash.
    /// Provide a zero amount to confirm no entitlement on an eligible date.
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
    pub earned: Vec<(Date, Money)>,
}

/// One confirmed exit with its unique event identity.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IndexEvent {
    /// Stable nonempty credit-event identifier within this series.
    pub id: String,
    /// Exited original member, required for a named roster.
    pub reference_entity: Option<String>,
    /// Effective exit date no later than valuation close.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub effective: Date,
    /// Actual settlement state. All monetary amounts use buyer cash signs.
    pub cash: IndexEventCash,
}

/// Confirmed legal settlement for one index credit event.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum IndexEventCash {
    /// Already settled. No remaining entitlement.
    Settled,
    /// Confirmed net obligation with no component breakdown.
    Net {
        /// Contractual payment date.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        due: Date,
        /// Signed cash received by the protection buyer.
        amount: Money,
    },
    /// Separately identified components paid on the same date.
    Components {
        /// Contractual payment date.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        due: Date,
        /// Protection payment received by the buyer.
        protection: Money,
        /// Signed accrued premium, negative when the buyer pays.
        accrued: Money,
    },
}

impl CdsIndexSettlement {
    pub(super) fn validate(&self, index: &CdsIndex) -> Result<()> {
        let mut ids = BTreeSet::new();
        let mut names = index
            .constituents
            .iter()
            .filter(|c| c.defaulted)
            .map(|c| c.credit.reference_entity.as_str())
            .collect::<BTreeSet<_>>();
        for event in &self.events {
            if event.id.trim().is_empty()
                || !ids.insert(&event.id)
                || event.effective > self.as_of
                || event.effective > index.premium_leg.end
            {
                return Err(Error::Validation(
                    "Invalid CDS index event identity or effective date".into(),
                ));
            }
            match (&index.pricing, event.reference_entity.as_deref()) {
                (IndexPricing::Constituents, Some(name)) if names.remove(name) => (),
                (IndexPricing::SingleCurve, None) if index.index_factor < 1.0 => (),
                _ => {
                    return Err(Error::Validation(
                        "CDS index event must identify one exited exposure".into(),
                    ));
                }
            }
        }
        if index.pricing == IndexPricing::Constituents && !names.is_empty() {
            return Err(Error::Validation(
                "Missing CDS index event for an exited member".into(),
            ));
        }
        self.event_rows(index)?;
        let mut dates = BTreeSet::new();
        for (due, amount) in &self.earned {
            if !dates.insert(*due)
                || !crate::cds::cash_is_eligible(
                    *due,
                    self.as_of,
                    index.include_valuation_date_cashflows,
                )
                || amount.currency() != index.notional.currency()
            {
                return Err(Error::Validation(
                    "Invalid or duplicate CDS index earned coupon".into(),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn event_rows(&self, index: &CdsIndex) -> Result<Vec<CashFlow>> {
        let mut flows = Vec::new();
        let mut add = |due, cash: Money, kind| -> Result<()> {
            if due < self.as_of || cash.currency() != index.notional.currency() {
                return Err(Error::Validation(
                    "Overdue or wrong-currency CDS index event cash".into(),
                ));
            }
            if crate::cds::cash_is_eligible(due, self.as_of, index.include_valuation_date_cashflows)
            {
                flows.push(index.buyer_cash(due, cash, kind)?);
            }
            Ok(())
        };
        for event in &self.events {
            match event.cash {
                IndexEventCash::Settled => (),
                IndexEventCash::Net { due, amount } => {
                    add(due, amount, CFKind::DerivativeSettlement)?
                }
                IndexEventCash::Components {
                    due,
                    protection,
                    accrued,
                } => {
                    add(due, protection, CFKind::ProtectionPayment)?;
                    add(due, accrued, CFKind::AccruedOnDefault)?;
                }
            }
        }
        Ok(flows)
    }
}

impl CdsIndex {
    pub(super) fn buyer_cash(&self, due: Date, amount: Money, kind: CFKind) -> Result<CashFlow> {
        let signed = match self.side {
            finstack_quant_valuations_core::instruments::PayReceive::Pay => amount,
            finstack_quant_valuations_core::instruments::PayReceive::Receive => {
                amount.checked_neg()
            }
        };
        CashFlowParams::new(due, None, signed, kind, 0.0, None).build()
    }

    pub(super) fn validate_at(&self, as_of: Date) -> Result<&CdsIndexSettlement> {
        self.validate()?;
        let state = self.settlement.as_ref().ok_or_else(|| {
            Error::Validation("CDS index exposure requires dated settlement state".into())
        })?;
        if state.as_of != as_of {
            return Err(Error::Validation(
                "CDS index settlement must match valuation close".into(),
            ));
        }
        Ok(state)
    }

    // Even a depleted or expired series needs authoritative close state
    // before its contingent risks can be reported as zero.
    pub(super) fn has_live_coverage(&self, as_of: Date) -> Result<bool> {
        self.validate_at(as_of)?;
        Ok(self.index_factor > 0.0 && as_of < self.premium_leg.end)
    }

    // A hypothetical roll holds the validated opening roster fixed. Actual
    // valuation at another close still needs a separately confirmed snapshot.
    pub(super) fn held_for_roll(&self, as_of: Date, rolled_date: Date) -> Result<Self> {
        let mut state = self.validate_at(as_of)?.clone();
        if rolled_date < as_of {
            return Err(Error::Validation(
                "Cannot roll CDS index state backwards".into(),
            ));
        }
        let eligible = |due| {
            crate::cds::cash_is_eligible(due, rolled_date, self.include_valuation_date_cashflows)
        };
        state.as_of = rolled_date;
        self.held_earned(as_of, rolled_date, &mut state)?;
        for event in &mut state.events {
            match event.cash {
                IndexEventCash::Net { due, .. } | IndexEventCash::Components { due, .. }
                    if !eligible(due) =>
                {
                    event.cash = IndexEventCash::Settled
                }
                _ => (),
            }
        }
        Ok(Self {
            settlement: Some(state),
            ..self.clone()
        })
    }
}
