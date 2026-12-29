//! Rounding of payments that must balance at everyone who receives and pays them.
//!
//! Rounding one row at a time can break another: what the claims receive need not
//! be what the entities pay. Here every payment goes up or down to a whole minor
//! unit so that each node still pays out exactly what it takes in, and the changes
//! are as small as that allows. This is a minimum-cost flow. Each payment starts at
//! its nearest unit, and whole units then move along the cheapest path from a node
//! that keeps too much to one that lacks it, until none is left.

use super::entity_recovery::{add, overflow};
use crate::invalid_input;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// Decimal places below the minor unit that decide the rounding. Noise beyond them
/// must not decide who gets the odd unit.
const COMPARED_PLACES: u32 = 3;
/// A whole minor unit at [`COMPARED_PLACES`].
const UNIT: i128 = 1_000;
/// Weight of the amounts over the order of the payments, which only breaks ties.
const TIE_SHIFT: u32 = 48;

/// Money that moves from one node to another.
pub(super) struct Payment {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) amount: Decimal,
}

/// A payment in minor units: `down`, and one more when `up`.
struct Rounded {
    down: Decimal,
    up: bool,
    /// Cost of going up instead of down, or `None` for a whole amount.
    cost: Option<i128>,
}

/// Round `payments` to `decimals` places so that every node stays balanced.
///
/// Of two equally close results, the one that rounds up the earlier payments wins.
///
/// # Arguments
///
/// * `nodes` - Number of nodes. Each takes in what it pays out before rounding.
/// * `payments` - Nonnegative amounts in order of preference.
/// * `decimals` - Decimal places of the minor unit.
///
/// # Errors
///
/// Returns a validation error when a node is out of balance before rounding or an
/// amount is too large.
pub(super) fn round_payments(
    nodes: usize,
    payments: &[Payment],
    decimals: u32,
) -> Result<Vec<Decimal>> {
    let units = Decimal::from(10_u64.pow(decimals));
    let mut rounded = Vec::with_capacity(payments.len());
    let mut net = vec![Decimal::ZERO; nodes];
    for (order, payment) in (1_i128..).zip(payments) {
        let amount = payment
            .amount
            .checked_mul(units)
            .ok_or_else(overflow)?
            .round_dp(COMPARED_PLACES);
        let down = amount.floor();
        let remainder = ((amount - down) * Decimal::from(1_000))
            .to_i128()
            .ok_or_else(overflow)?;
        let cost = (remainder != 0).then(|| ((UNIT - 2 * remainder) << TIE_SHIFT) + order);
        let up = cost.is_some_and(|cost| cost < 0);
        let whole = add(down, Decimal::from(u8::from(up)))?;
        net[payment.to] = add(net[payment.to], whole)?;
        net[payment.from] = add(net[payment.from], -whole)?;
        rounded.push(Rounded { down, up, cost });
    }

    let mut excess = net
        .into_iter()
        .map(|net| net.to_i64().ok_or_else(overflow))
        .collect::<Result<Vec<_>>>()?;
    while let Some(start) = excess.iter().position(|&units| units > 0) {
        let (end, path) = cheapest_path(start, &excess, payments, &rounded).ok_or_else(|| {
            invalid_input("payments between the entities do not balance to the minor unit")
        })?;
        for payment in path {
            rounded[payment].up = !rounded[payment].up;
        }
        excess[start] -= 1;
        excess[end] += 1;
    }
    rounded
        .into_iter()
        .map(|payment| {
            add(payment.down, Decimal::from(u8::from(payment.up)))?
                .checked_div(units)
                .ok_or_else(|| Error::Internal("minor unit scale is zero".into()))
        })
        .collect()
}

/// Cheapest way to move one unit from `start` to a node that lacks one: that node,
/// and the payments that change. A unit moves along a payment that goes up and
/// against one that goes down.
fn cheapest_path(
    start: usize,
    excess: &[i64],
    payments: &[Payment],
    rounded: &[Rounded],
) -> Option<(usize, Vec<usize>)> {
    // Cost, the payment that reached the node and the node before it.
    let mut reached: Vec<Option<(i128, usize, usize)>> = vec![None; excess.len()];
    reached[start] = Some((0, 0, start));
    // Costs along a cycle are never negative, so this ends.
    let mut changed = true;
    while changed {
        changed = false;
        for (index, (payment, state)) in payments.iter().zip(rounded).enumerate() {
            let Some(cost) = state.cost else { continue };
            let (from, to, cost) = if state.up {
                (payment.to, payment.from, -cost)
            } else {
                (payment.from, payment.to, cost)
            };
            let Some((before, ..)) = reached[from] else {
                continue;
            };
            let total = before + cost;
            if reached[to].is_none_or(|(known, ..)| total < known) {
                reached[to] = Some((total, index, from));
                changed = true;
            }
        }
    }
    let (_, end) = excess
        .iter()
        .enumerate()
        .filter(|(_, units)| **units < 0)
        .filter_map(|(node, _)| reached[node].map(|(cost, ..)| (cost, node)))
        .min()?;
    let mut path = Vec::new();
    let mut node = end;
    while node != start {
        let (_, payment, before) = reached[node]?;
        path.push(payment);
        node = before;
    }
    Some((end, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cents(amount: i64) -> Decimal {
        Decimal::new(amount, 2)
    }

    fn round(nodes: usize, payments: &[(usize, usize, Decimal)]) -> Result<Vec<Decimal>> {
        let payments: Vec<Payment> = payments
            .iter()
            .map(|&(from, to, amount)| Payment { from, to, amount })
            .collect();
        round_payments(nodes, &payments, 2)
    }

    /// Nodes 1 and 2 pay 3 and 4 half a cent each. Whoever pays a whole cent, each
    /// receiver gets one.
    #[test]
    fn units_move_through_more_than_one_node() {
        let half = Decimal::new(5, 3);
        let rounded = round(
            5,
            &[
                (1, 3, half),
                (1, 4, half),
                (2, 3, half),
                (2, 4, half),
                (0, 1, cents(1)),
                (0, 2, cents(1)),
                (3, 0, cents(1)),
                (4, 0, cents(1)),
            ],
        )
        .expect("rounded");
        assert_eq!(rounded[..4], [cents(1), cents(0), cents(0), cents(1)]);
    }

    #[test]
    fn a_node_that_does_not_balance_is_an_error() {
        assert!(round(2, &[(0, 1, cents(100))]).is_err());
        assert!(
            round(
                3,
                &[(0, 1, cents(100)), (1, 2, cents(50)), (2, 0, cents(100))]
            )
            .is_err()
        );
    }
}
