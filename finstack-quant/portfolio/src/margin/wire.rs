//! JSON wire-format types for margin results.
//!
//! These `*Wire` structs provide a stable, deterministically-ordered
//! serialization representation for the core domain types in
//! [`super::results`]. They are an internal implementation detail: the public
//! `serde::Serialize`/`Deserialize` impls for [`NettingSetMargin`] and
//! [`PortfolioMarginResult`] delegate to the corresponding wire type so that
//! `HashMap`-backed fields serialize in a stable order. Nested SIMM sensitivities
//! use the margin crate's canonical [`SimmSensitivitiesJson`] tuple-array shape.

use std::collections::BTreeMap;

use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_margin::types::SimmSensitivitiesJson;
use finstack_quant_margin::types::{
    ImCollateralResult, ImMethodology, NettingSetId, SimmSensitivities,
};
use rust_decimal::Decimal;

use crate::types::PositionId;

use super::results::{NettingSetMargin, PortfolioMarginResult};

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "NettingSetMargin")]
pub(super) struct NettingSetMarginWire {
    netting_set_id: NettingSetId,
    csa_id: Option<String>,
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    as_of: Date,
    initial_margin: Money,
    variation_margin: Money,
    total_margin: Money,
    position_count: usize,
    im_methodology: ImMethodology,
    is_approximate: bool,
    sensitivities: Option<SimmSensitivitiesJson>,
    im_breakdown: BTreeMap<String, Money>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    degraded_position_ids: Vec<PositionId>,
}

impl From<&NettingSetMargin> for NettingSetMarginWire {
    fn from(m: &NettingSetMargin) -> Self {
        Self {
            netting_set_id: m.netting_set_id.clone(),
            csa_id: m.csa_id.clone(),
            as_of: m.as_of,
            initial_margin: m.initial_margin,
            variation_margin: m.variation_margin,
            total_margin: m.total_margin,
            position_count: m.position_count,
            im_methodology: m.im_methodology,
            is_approximate: m.is_approximate,
            sensitivities: m.sensitivities.as_ref().map(SimmSensitivitiesJson::from),
            im_breakdown: m.im_breakdown.clone(),
            degraded_position_ids: m.degraded_position_ids.clone(),
        }
    }
}

impl From<NettingSetMarginWire> for NettingSetMargin {
    fn from(w: NettingSetMarginWire) -> Self {
        Self {
            netting_set_id: w.netting_set_id,
            csa_id: w.csa_id,
            as_of: w.as_of,
            initial_margin: w.initial_margin,
            variation_margin: w.variation_margin,
            total_margin: w.total_margin,
            position_count: w.position_count,
            im_methodology: w.im_methodology,
            is_approximate: w.is_approximate,
            sensitivities: w.sensitivities.map(SimmSensitivities::from),
            im_breakdown: w.im_breakdown,
            degraded_position_ids: w.degraded_position_ids,
        }
    }
}

impl serde::Serialize for NettingSetMargin {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        NettingSetMarginWire::from(self).serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for NettingSetMargin {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = NettingSetMarginWire::deserialize(deserializer)?;
        let currency = wire.initial_margin.currency();
        if wire.variation_margin.currency() != currency || wire.total_margin.currency() != currency
        {
            return Err(serde::de::Error::custom(
                "netting-set margin currencies must match",
            ));
        }
        let positive_vm = if wire.variation_margin.amount_decimal() > Decimal::ZERO {
            wire.variation_margin
        } else {
            Money::zero(currency)
        };
        let expected_total = wire
            .initial_margin
            .checked_add(positive_vm)
            .map_err(serde::de::Error::custom)?;
        if wire.total_margin != expected_total {
            return Err(serde::de::Error::custom(format!(
                "netting-set total_margin {} does not equal initial_margin + max(variation_margin, 0) {}",
                wire.total_margin.amount_decimal(),
                expected_total.amount_decimal()
            )));
        }
        Ok(wire.into())
    }
}

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "DegradedPosition")]
pub(super) struct DegradedPositionWire {
    position_id: String,
    message: String,
}

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "PortfolioMarginResult")]
pub(super) struct PortfolioMarginResultWire {
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    as_of: Date,
    base_currency: Currency,
    total_initial_margin: Money,
    by_csa: BTreeMap<String, ImCollateralResult>,
    total_required_im_collateral: Money,
    total_im_transfer: Money,
    total_segregated_im: Money,
    total_variation_margin: Money,
    total_margin: Money,
    netting_sets: Vec<NettingSetMargin>,
    total_positions: usize,
    positions_without_margin: usize,
    degraded_positions: Vec<DegradedPositionWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<DegradedPositionWire>,
}

impl From<&PortfolioMarginResult> for PortfolioMarginResultWire {
    fn from(r: &PortfolioMarginResult) -> Self {
        let netting_sets: Vec<NettingSetMargin> =
            r.netting_sets_sorted().into_iter().cloned().collect();
        let to_wire = |entries: &[(PositionId, String)]| -> Vec<DegradedPositionWire> {
            entries
                .iter()
                .map(|(id, msg)| DegradedPositionWire {
                    position_id: id.to_string(),
                    message: msg.clone(),
                })
                .collect()
        };
        let degraded_positions = to_wire(&r.degraded_positions);
        let notes = to_wire(&r.notes);
        Self {
            as_of: r.as_of,
            base_currency: r.base_currency,
            total_initial_margin: r.total_initial_margin,
            by_csa: r.by_csa.clone(),
            total_required_im_collateral: r.total_required_im_collateral,
            total_im_transfer: r.total_im_transfer,
            total_segregated_im: r.total_segregated_im,
            total_variation_margin: r.total_variation_margin,
            total_margin: r.total_margin,
            netting_sets,
            total_positions: r.total_positions,
            positions_without_margin: r.positions_without_margin,
            degraded_positions,
            notes,
        }
    }
}

impl From<PortfolioMarginResultWire> for PortfolioMarginResult {
    fn from(w: PortfolioMarginResultWire) -> Self {
        let from_wire = |entries: Vec<DegradedPositionWire>| -> Vec<(PositionId, String)> {
            entries
                .into_iter()
                .map(|d| (PositionId::new(d.position_id), d.message))
                .collect()
        };
        let degraded_positions = from_wire(w.degraded_positions);
        let notes = from_wire(w.notes);
        let by_netting_set: FxHashMap<NettingSetId, NettingSetMargin> = w
            .netting_sets
            .into_iter()
            .map(|wire| {
                let ns = wire;
                (ns.netting_set_id.clone(), ns)
            })
            .collect();
        Self {
            as_of: w.as_of,
            base_currency: w.base_currency,
            total_initial_margin: w.total_initial_margin,
            by_csa: w.by_csa,
            total_required_im_collateral: w.total_required_im_collateral,
            total_im_transfer: w.total_im_transfer,
            total_segregated_im: w.total_segregated_im,
            total_variation_margin: w.total_variation_margin,
            total_margin: w.total_margin,
            by_netting_set,
            total_positions: w.total_positions,
            positions_without_margin: w.positions_without_margin,
            degraded_positions,
            notes,
        }
    }
}

impl serde::Serialize for PortfolioMarginResult {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        PortfolioMarginResultWire::from(self).serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for PortfolioMarginResult {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = PortfolioMarginResultWire::deserialize(deserializer)?;
        let base = wire.base_currency;
        for (label, money) in [
            ("total_initial_margin", wire.total_initial_margin),
            (
                "total_required_im_collateral",
                wire.total_required_im_collateral,
            ),
            ("total_im_transfer", wire.total_im_transfer),
            ("total_segregated_im", wire.total_segregated_im),
            ("total_variation_margin", wire.total_variation_margin),
            ("total_margin", wire.total_margin),
        ] {
            if money.currency() != base {
                return Err(serde::de::Error::custom(format!(
                    "{label} currency {} does not match base currency {base}",
                    money.currency()
                )));
            }
        }

        for (id, account) in &wire.by_csa {
            if !wire
                .netting_sets
                .iter()
                .any(|ns| ns.csa_id.as_ref() == Some(id))
            {
                return Err(serde::de::Error::custom(
                    "IM account has no corresponding CSA netting set",
                ));
            }
            let currency = account.gross_initial_margin.currency();
            for amount in [
                account.gross_initial_margin,
                account.required_collateral,
                account.current_collateral,
            ] {
                if amount.currency() != currency || amount.amount_decimal() < Decimal::ZERO {
                    return Err(serde::de::Error::custom(
                        "IM account balances must be nonnegative in one currency",
                    ));
                }
            }
            if account.transfer.currency() != currency
                || account.required_collateral.amount_decimal()
                    > account.gross_initial_margin.amount_decimal()
            {
                return Err(serde::de::Error::custom(
                    "Invalid IM collateral transfer or target",
                ));
            }
            let difference = account
                .required_collateral
                .checked_sub(account.current_collateral)
                .map_err(|_| {
                    serde::de::Error::custom("Invalid IM collateral transfer or target")
                })?;
            if account.transfer.amount_decimal() != Decimal::ZERO && account.transfer != difference
            {
                return Err(serde::de::Error::custom(
                    "Invalid IM collateral transfer or target",
                ));
            }
        }
        // FX-dependent account totals cannot be rederived without the valuation
        // snapshot. Where every account uses the reporting currency, verify them.
        if wire
            .by_csa
            .values()
            .all(|a| a.gross_initial_margin.currency() == base)
        {
            let required = Money::zero(base)
                .checked_sum(wire.by_csa.values().map(|a| a.required_collateral))
                .map_err(serde::de::Error::custom)?;
            let transfers = Money::zero(base)
                .checked_sum(wire.by_csa.values().map(|a| a.transfer))
                .map_err(serde::de::Error::custom)?;
            let segregated = Money::zero(base)
                .checked_sum(
                    wire.by_csa
                        .values()
                        .filter(|a| a.segregated)
                        .map(|a| a.required_collateral),
                )
                .map_err(serde::de::Error::custom)?;
            if required != wire.total_required_im_collateral
                || transfers != wire.total_im_transfer
                || segregated != wire.total_segregated_im
            {
                return Err(serde::de::Error::custom(
                    "Portfolio IM collateral totals do not equal CSA accounts",
                ));
            }
        }

        let mut sum_positions = 0usize;
        let mut netting_ids = std::collections::HashSet::with_capacity(wire.netting_sets.len());
        for netting_set in &wire.netting_sets {
            if !netting_ids.insert(&netting_set.netting_set_id) {
                return Err(serde::de::Error::custom("duplicate netting-set identifier"));
            }
            if netting_set.initial_margin.currency() != base
                || netting_set.variation_margin.currency() != base
                || netting_set.total_margin.currency() != base
            {
                return Err(serde::de::Error::custom(format!(
                    "netting set {:?} is not stored in base currency {base}",
                    netting_set.netting_set_id
                )));
            }
            sum_positions = sum_positions
                .checked_add(netting_set.position_count)
                .ok_or_else(|| serde::de::Error::custom("netting-set position count overflowed"))?;
        }
        let sum_im = Money::zero(base)
            .checked_sum(wire.netting_sets.iter().map(|n| n.initial_margin))
            .map_err(serde::de::Error::custom)?;
        let sum_vm = Money::zero(base)
            .checked_sum(wire.netting_sets.iter().map(|n| n.variation_margin))
            .map_err(serde::de::Error::custom)?;
        let sum_total = Money::zero(base)
            .checked_sum(wire.netting_sets.iter().map(|n| n.total_margin))
            .map_err(serde::de::Error::custom)?;
        if wire.total_initial_margin != sum_im
            || wire.total_variation_margin != sum_vm
            || wire.total_margin != sum_total
        {
            return Err(serde::de::Error::custom(
                "portfolio margin totals do not equal netting-set sums",
            ));
        }
        if wire.total_positions != sum_positions {
            return Err(serde::de::Error::custom(format!(
                "total_positions {} does not equal netting-set position count {}",
                wire.total_positions, sum_positions
            )));
        }
        Ok(wire.into())
    }
}
