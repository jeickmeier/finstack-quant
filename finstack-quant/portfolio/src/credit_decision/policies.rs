//! The recommended ticket beside simple policies on the same opportunity set.

use super::sizing::{
    Closing, CreditAllocationSpec, CreditBook, CreditBreach, CreditOpportunity, ROUNDING, capacity,
    credit_allocation, measure,
};
use crate::{Error, Result};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::summation::neumaier_sum;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One dated opportunity set with an optional incumbent policy and outcome.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditPoliciesSpec {
    /// Opening book, candidates and mandate shared by every policy.
    pub allocation: CreditAllocationSpec,
    /// Closing funded balance by facility ID under the policy in use today, in
    /// base currency. Facilities left out keep their opening balance. Omit the
    /// map when there is no such policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incumbent: Option<BTreeMap<String, f64>>,
    /// Realized return by facility ID as a decimal fraction of closing funded
    /// principal over the horizon. Include income, exit proceeds and credit
    /// losses, net of funding and hedging, but exclude trade cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realized: Option<BTreeMap<String, f64>>,
}

/// Rule that sets the closing balances.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AllocationPolicy {
    /// Keep the opening book.
    NoTrade,
    /// Fund every eligible new facility with the same amount, the largest that
    /// keeps the whole book inside the mandate.
    Equal,
    /// Use the balances supplied for the policy in use today.
    Incumbent,
    /// Take the ticket recommended by [`credit_allocation`].
    Recommended,
}

/// One policy's book, the limits it breaks and its outcome.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditPolicyResult {
    /// Rule that produced the book.
    pub policy: AllocationPolicy,
    /// True when `breaches` is empty.
    pub feasible: bool,
    /// Every limit the book breaks.
    pub breaches: Vec<CreditBreach>,
    /// Closing book, with expected profit after costs in `net_return`.
    pub book: CreditBook,
    /// Realized profit after trade cost in base currency, including cash
    /// earnings. Absent unless every funded facility has a realized return.
    pub realized_return: Option<f64>,
}

/// Policies compared on one date.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditPolicies {
    /// Common decision and input date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Currency used for every amount.
    pub base_currency: Currency,
    /// Common return horizon in months.
    pub horizon_months: u32,
    /// Funded capital including cash in base currency.
    pub capital: f64,
    /// No trade, equal, incumbent (when supplied) and recommended, in that order.
    pub policies: Vec<CreditPolicyResult>,
}

fn known<'a>(
    spec: &CreditAllocationSpec,
    name: &str,
    values: Option<&'a BTreeMap<String, f64>>,
) -> Result<Option<&'a BTreeMap<String, f64>>> {
    for (id, value) in values.into_iter().flatten() {
        if !spec.positions.iter().any(|p| p.id == *id) {
            return Err(Error::invalid_input(format!(
                "{name} names unknown facility '{id}'"
            )));
        }
        if !value.is_finite() {
            return Err(Error::invalid_input(format!(
                "{name} for facility '{id}' must be finite"
            )));
        }
    }
    Ok(values)
}

fn is_new(p: &CreditOpportunity) -> bool {
    p.funded == 0.0 && p.max_funded > 0.0
}

/// Largest common amount for the new facilities that every limit allows.
fn equal_amount(spec: &CreditAllocationSpec, opening: &CreditBook) -> Result<f64> {
    let m = &spec.limits;
    let new = || {
        spec.positions
            .iter()
            .zip(&opening.positions)
            .filter(|(p, _)| is_new(p))
    };
    // Exposure added to the whole book, or to one group, per unit of the amount.
    // Summed as `measure` sums the book, so a limit is met exactly.
    let rate = |value: fn(&CreditOpportunity) -> f64| neumaier_sum(new().map(|(p, _)| value(p)));
    let share = |same: fn(&CreditOpportunity, &CreditOpportunity) -> bool, p| {
        new().filter(|(q, _)| same(p, q)).count() as f64
    };
    let count = rate(|_| 1.0)?;
    let whole_book = [
        m.turnover_cap * spec.capital / count,
        capacity(opening.cash, m.cash_floor, count),
        capacity(
            m.loss_limit,
            opening.expected_loss,
            rate(|p| p.expected_loss)?,
        ),
        capacity(
            m.stress_limit,
            opening.stress_loss,
            rate(|p| p.stress_loss)?,
        ),
        capacity(
            m.committed_limit,
            opening.committed,
            rate(|p| p.commitment_ratio)?,
        ),
        capacity(m.duration_limit, opening.duration, rate(|p| p.duration)?) * spec.capital,
    ];
    let facilities = new().flat_map(|(p, room)| {
        [
            p.max_funded,
            room.parent_room / share(|a, b| a.parent == b.parent, p),
            room.sector_room / share(|a, b| a.sector == b.sector, p),
            room.rating_room / share(|a, b| a.rating == b.rating, p),
        ]
    });
    let amount = whole_book
        .into_iter()
        .chain(facilities)
        .fold(f64::INFINITY, f64::min);
    // Dividing by a decimal rate can land just below an affordable minimum.
    Ok(new()
        .map(|(p, _)| p.minimum_ticket)
        .filter(|&least| amount < least && least - amount <= ROUNDING * least)
        .fold(amount, f64::max))
}

/// Compare the recommended ticket with simple policies on one opportunity set.
///
/// Every policy starts from the same opening book and is checked against the
/// same mandate. No trade keeps that book. Equal funds each facility with a
/// zero opening balance and a positive maximum by one common amount, the
/// largest that keeps the whole book inside the mandate. If that amount is
/// below any of their minimum tickets, the policy is infeasible. The incumbent
/// policy uses the supplied balances and may break limits. The recommended
/// book is the `after` book of [`credit_allocation`].
///
/// To replay several dates, call this once per date. Each date stands alone, so
/// the results do not compound into a track record.
///
/// # Arguments
///
/// * `spec` - Opportunity set in the form [`credit_allocation`] takes, the
///   incumbent policy's closing balances in base currency and realized
///   returns by facility as decimal fractions of closing funded principal.
///
/// # Returns
///
/// One result per policy with its closing book, expected profit after costs,
/// every broken limit and the realized profit where known.
///
/// # Errors
///
/// Returns an error for any input [`credit_allocation`] rejects, including an
/// opening book outside the mandate, and for unknown facility IDs, nonfinite
/// values or negative incumbent balances.
pub fn credit_policies(spec: &CreditPoliciesSpec) -> Result<CreditPolicies> {
    let book = &spec.allocation;
    let choice = credit_allocation(book)?;
    let incumbent = known(book, "incumbent balance", spec.incumbent.as_ref())?;
    if let Some((id, _)) = incumbent.into_iter().flatten().find(|(_, v)| **v < 0.0) {
        return Err(Error::invalid_input(format!(
            "incumbent balance for facility '{id}' must not be negative"
        )));
    }
    let realized = known(book, "realized return", spec.realized.as_ref())?;
    let result = |policy, (closed, breaches): (CreditBook, Vec<CreditBreach>)| -> Result<_> {
        let realized_return = realized
            .and_then(|returns| {
                closed
                    .positions
                    .iter()
                    .filter(|p| p.funded > 0.0)
                    .map(|p| returns.get(&p.id).map(|rate| p.funded * rate))
                    .collect::<Option<Vec<_>>>()
            })
            .map(|earned| {
                let other = [closed.cash * book.cash_return, -closed.trade_cost];
                neumaier_sum(earned.into_iter().chain(other))
            })
            .transpose()?;
        Ok(CreditPolicyResult {
            policy,
            feasible: breaches.is_empty(),
            breaches,
            book: closed,
            realized_return,
        })
    };

    let amount = equal_amount(book, &choice.before)?;
    let closing: Vec<_> = book
        .positions
        .iter()
        .map(|p| {
            let (funded, traded) = if is_new(p) {
                (amount, amount)
            } else {
                (p.funded, 0.0)
            };
            Closing { funded, traded }
        })
        .collect();
    let (equal, mut breaches) = measure(book, &closing)?;
    if amount == 0.0 {
        // `measure` checks the minimum only where something is traded.
        breaches.extend(
            book.positions
                .iter()
                .filter(|p| is_new(p) && p.minimum_ticket > 0.0)
                .map(|p| CreditBreach::new("minimum_ticket", Some(&p.id), 0.0, p.minimum_ticket)),
        );
    }

    let mut policies = vec![
        result(AllocationPolicy::NoTrade, (choice.before, Vec::new()))?,
        result(AllocationPolicy::Equal, (equal, breaches))?,
    ];
    if let Some(targets) = incumbent {
        let closing: Vec<_> = book
            .positions
            .iter()
            .map(|p| {
                let funded = targets.get(&p.id).copied().unwrap_or(p.funded);
                Closing {
                    funded,
                    traded: (funded - p.funded).abs(),
                }
            })
            .collect();
        policies.push(result(
            AllocationPolicy::Incumbent,
            measure(book, &closing)?,
        )?);
    }
    policies.push(result(
        AllocationPolicy::Recommended,
        (choice.after, Vec::new()),
    )?);
    Ok(CreditPolicies {
        as_of: book.as_of,
        base_currency: book.base_currency,
        horizon_months: book.horizon_months,
        capital: book.capital,
        policies,
    })
}
