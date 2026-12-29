//! Sweep capacity, pro-rata allocation, available-cash caps, and
//! the [`StagedInstrumentFlow`] working struct.

use crate::capital_structure::cashflows::{CashflowBreakdown, add_optional_money};
use crate::capital_structure::principal::PrincipalAllocation;
use crate::capital_structure::{PrepaymentPrice, PrepaymentTerms};
use crate::error::Result;
use finstack_quant_core::money::Money;
use rust_decimal::{Decimal, RoundingStrategy};

/// What an instrument's own call terms charge for a prepayment on the period's
/// last day.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CallCost {
    /// Cash paid per unit of principal repaid, at least one.
    Price(Decimal),
    /// The call schedule has no provision in force yet.
    NotCallable,
    /// The price cannot be computed, and why. It is an error only when a
    /// prepayment would pay it.
    Unavailable(String),
}

/// Per-instrument working state during waterfall allocation.
///
/// Named fields make the allocation logic readable and resilient to
/// future field additions.
pub(super) struct StagedInstrumentFlow {
    /// Instrument identifier (e.g. "TL-1")
    pub instrument_id: String,
    /// Cashflow breakdown (mutated during allocation)
    pub breakdown: CashflowBreakdown,
    /// Dated principal claims and the economic balance available to repay.
    pub principal: PrincipalAllocation,
    /// Payment-class rank (`0` = most senior). Empty `payment_classes` uses `0`.
    pub class_rank: u32,
    /// Scheduled principal claim, replaced by its paid amount at Amortization.
    pub scheduled_principal: Money,
    /// Whether the waterfall can prepay this instrument (true for term loans
    /// and revolvers; false for bonds, convertibles, and hedges).
    pub prepayment_eligible: bool,
    /// What the instrument's call terms charge for a prepayment this period.
    pub call_cost: CallCost,
    /// Maximum additional dynamic revolver draw permitted at `period.end`,
    /// or `None` when the instrument cannot be auto-drawn in this period.
    pub revolver_draw_capacity: Option<Money>,
    /// Whether this revolver can accept a period-end auto-repayment posting.
    pub revolver_repay_eligible: bool,
    /// Fees of new refinancing debt, already paid from its proceeds.
    pub refinanced_fees: Money,
}

/// Selects the principal component of a [`CashflowBreakdown`]
/// (`scheduled_principal`, `mandatory_prepayment`, `sweep_prepayment` or
/// `voluntary_prepayment`) that a payment rung records its cash in.
pub(super) type PrincipalComponent = fn(&mut CashflowBreakdown) -> &mut Option<Money>;

/// What one prepayment paid.
pub(super) struct PrepaymentPaid {
    /// Principal repaid.
    pub principal: Money,
    /// Call premium paid on top of the principal.
    pub premium: Money,
    /// Elected loans with principal outstanding that cannot be called yet.
    pub not_callable: Vec<String>,
}

impl PrepaymentPaid {
    /// All cash the prepayment used.
    pub(super) fn cash(&self) -> Result<Money> {
        Ok(self.principal.checked_add(self.premium)?)
    }
}

/// Apply a prepayment at its position in the priority stack, taking its
/// principal and premium from `remaining_cash`.
///
/// `requested` is principal. The principal repaid is limited by the request,
/// the eligible economic principal net of reserves, and the cash left, which
/// must also pay the premium. Earlier payments consume principal capacity;
/// later scheduled claims and prepayments reserve none. Payment classes keep
/// their seniority within the eligible facilities.
pub(super) fn apply_prepayment(
    staged: &mut [StagedInstrumentFlow],
    remaining_cash: &mut Money,
    requested: Money,
    terms: PrepaymentTerms<'_>,
    component: PrincipalComponent,
) -> Result<PrepaymentPaid> {
    let currency = remaining_cash.currency();
    if requested.amount_decimal().is_sign_negative() && !requested.amount_decimal().is_zero() {
        return Err(crate::error::Error::capital_structure(format!(
            "A prepayment request of {} {currency} is negative; a request cannot be negative",
            requested.amount()
        )));
    }
    let mut paid = PrepaymentPaid {
        principal: Money::from((0_i64, currency)),
        premium: Money::from((0_i64, currency)),
        not_callable: Vec::new(),
    };
    let mut claims = Vec::with_capacity(staged.len());
    for s in staged.iter() {
        let mut claim = PricedClaim {
            principal: Decimal::ZERO,
            price: Decimal::ONE,
        };
        if s.prepayment_eligible && terms.facilities.includes(&s.instrument_id) {
            let capacity = s.principal.get_prepayment_capacity();
            if capacity.currency() != currency {
                return Err(crate::error::Error::CurrencyMismatch(
                    currency,
                    capacity.currency(),
                ));
            }
            claim.principal = capacity.amount_decimal();
        }
        if terms.price == Some(PrepaymentPrice::CallSchedule)
            && claim.principal > Decimal::ZERO
            && requested.amount_decimal() > Decimal::ZERO
        {
            match &s.call_cost {
                CallCost::Price(price) => claim.price = *price,
                CallCost::NotCallable => {
                    claim.principal = Decimal::ZERO;
                    paid.not_callable.push(s.instrument_id.clone());
                }
                // An error only if the prepayment reaches the instrument's class.
                CallCost::Unavailable(_) => {}
            }
        }
        claims.push(claim);
    }

    let quantum = payment_quantum(currency);
    let mut request_left = requested.amount_decimal();
    for members in class_members(staged) {
        let reached =
            request_left > Decimal::ZERO && remaining_cash.amount_decimal() > Decimal::ZERO;
        if reached && terms.price == Some(PrepaymentPrice::CallSchedule) {
            for index in &members {
                if let CallCost::Unavailable(why) = &staged[*index].call_cost
                    && claims[*index].principal > Decimal::ZERO
                {
                    return Err(crate::error::Error::capital_structure(format!(
                        "instrument '{}' has no call price for its prepayment: {why}",
                        staged[*index].instrument_id
                    )));
                }
            }
        }
        let class: Vec<(&str, PricedClaim)> = members
            .iter()
            .map(|index| (staged[*index].instrument_id.as_str(), claims[*index]))
            .collect();
        let allocation = allocate_prepayment_class(
            &class,
            request_left,
            remaining_cash.amount_decimal(),
            quantum,
        )?;
        for (index, (principal, premium)) in members.into_iter().zip(allocation.payments) {
            let principal = Money::from_decimal(principal, currency);
            let premium = Money::from_decimal(premium, currency);
            request_left -= principal.amount_decimal();
            *remaining_cash = remaining_cash
                .checked_sub(principal)?
                .checked_sub(premium)?;
            paid.principal = paid.principal.checked_add(principal)?;
            paid.premium = paid.premium.checked_add(premium)?;
            let s = &mut staged[index];
            s.principal.pay_prepayment(principal)?;
            s.breakdown.principal_payment = s.breakdown.principal_payment.checked_add(principal)?;
            add_optional_money(component(&mut s.breakdown), Some(principal))?;
            add_optional_money(&mut s.breakdown.prepayment_premium, Some(premium))?;
        }
        if allocation.out_of_cash {
            // The cash left cannot repay one more unit here at its premium. A
            // junior class does not receive it.
            break;
        }
    }
    Ok(paid)
}

/// Principal a prepayment may repay on one instrument, and its price.
#[derive(Debug, Clone, Copy)]
struct PricedClaim {
    principal: Decimal,
    /// Cash per unit of principal, at least one.
    price: Decimal,
}

/// How one payment class shares a prepayment.
#[derive(Debug, PartialEq)]
struct ClassPrepayment {
    /// Principal and premium paid on each claim, in claim order.
    payments: Vec<(Decimal, Decimal)>,
    /// A premium stopped the cash from repaying all the principal asked of
    /// this class.
    out_of_cash: bool,
}

/// Split a principal `request` pro rata across one payment class so that the
/// principal and its premiums fit in `cash`.
///
/// Principal is allocated by [`allocate_class`]. Each premium is the claim's
/// exact premium rounded to the payment quantum. When the cash cannot cover
/// both, principal is the largest whole number of quanta whose cost fits.
fn allocate_prepayment_class(
    claims: &[(&str, PricedClaim)],
    request: Decimal,
    cash: Decimal,
    quantum: Decimal,
) -> Result<ClassPrepayment> {
    let overflow = || crate::error::Error::capital_structure("Waterfall allocation overflowed");
    let principals: Vec<(&str, Decimal)> = claims
        .iter()
        .map(|(id, claim)| (*id, claim.principal))
        .collect();
    let at_par = claims
        .iter()
        .all(|(_, claim)| claim.price == Decimal::ONE || claim.principal.is_zero());
    if at_par || cash <= Decimal::ZERO {
        let payments = allocate_class(&principals, request.min(cash), quantum)?
            .into_iter()
            .map(|principal| (principal, Decimal::ZERO))
            .collect();
        return Ok(ClassPrepayment {
            payments,
            out_of_cash: false,
        });
    }

    let mut total = Decimal::ZERO;
    let mut full_cost = Decimal::ZERO;
    for (_, claim) in claims {
        total = total.checked_add(claim.principal).ok_or_else(overflow)?;
        full_cost = claim
            .principal
            .checked_mul(claim.price)
            .and_then(|cost| full_cost.checked_add(cost))
            .ok_or_else(overflow)?;
    }
    let wanted = request.min(total);
    // Exact pro-rata principal costs the claims' average price per unit. Rounding
    // makes a target cheaper than that by at most half a quantum of premium per
    // claim, and by less than one quantum of principal per claim at the spread
    // between the highest and lowest price. A premium is never negative, so the
    // cash is a bound too. Start at the lower bound and step down until the rounded
    // cost fits.
    let prices = || claims.iter().map(|(_, claim)| claim.price);
    let spread = prices().max().unwrap_or_default() - prices().min().unwrap_or_default();
    let rounding = Decimal::from(claims.len())
        .checked_mul(quantum)
        .and_then(|quanta| quanta.checked_mul(Decimal::new(5, 1).checked_add(spread)?))
        .ok_or_else(overflow)?;
    let affordable = full_cost
        .checked_div(total)
        .and_then(|average| cash.checked_add(rounding)?.checked_div(average))
        .map(|principal| principal.min(cash))
        .and_then(|principal| principal.checked_div(quantum))
        .and_then(|quanta| quanta.floor().checked_mul(quantum))
        .ok_or_else(overflow)?;
    let mut target = wanted.min(affordable);
    let places = quantum.scale();
    while target > Decimal::ZERO {
        let mut cost = Decimal::ZERO;
        let mut payments = Vec::with_capacity(claims.len());
        for (principal, (_, claim)) in allocate_class(&principals, target, quantum)?
            .into_iter()
            .zip(claims)
        {
            let premium = principal
                .checked_mul(claim.price - Decimal::ONE)
                .ok_or_else(overflow)?
                .round_dp_with_strategy(places, RoundingStrategy::MidpointAwayFromZero);
            cost = principal
                .checked_add(premium)
                .and_then(|paid| cost.checked_add(paid))
                .ok_or_else(overflow)?;
            payments.push((principal, premium));
        }
        if cost <= cash {
            return Ok(ClassPrepayment {
                payments,
                out_of_cash: target < wanted,
            });
        }
        target = (target / quantum).ceil() * quantum - quantum;
    }
    Ok(ClassPrepayment {
        payments: vec![(Decimal::ZERO, Decimal::ZERO); claims.len()],
        out_of_cash: wanted > Decimal::ZERO,
    })
}

/// Pay one category (fees, interest) across instruments from the remaining
/// cash, replacing each claim with the amount paid.
///
/// A negative claim in an outflow category is an upstream sign-convention
/// error, not a receivable: it is rejected rather than netted against other
/// instruments' claims.
pub(super) fn apply_cash_cap_to_category<F>(
    staged: &mut [StagedInstrumentFlow],
    remaining_cash: &mut Money,
    category: &str,
    mut field: F,
) -> Result<()>
where
    F: FnMut(&mut StagedInstrumentFlow) -> &mut Money,
{
    let allocations = allocate_by_class(staged, remaining_cash, |s| {
        let claim = *field(s);
        if claim.amount_decimal().is_sign_negative() && !claim.amount_decimal().is_zero() {
            return Err(crate::error::Error::capital_structure(format!(
                "instrument '{}' has a negative {category} claim of {} {}; an outflow claim \
                 cannot be negative",
                s.instrument_id,
                claim.amount(),
                claim.currency()
            )));
        }
        Ok(claim)
    })?;
    for (s, paid) in staged.iter_mut().zip(allocations) {
        *field(s) = paid;
    }
    Ok(())
}

/// The payment quantum of a currency: one minor unit (a cent for USD, one
/// yen for JPY).
fn payment_quantum(currency: finstack_quant_core::currency::Currency) -> Decimal {
    Decimal::new(1, u32::from(currency.decimals()))
}

/// Split `cash` across the claims of one payment class.
///
/// Claims are paid exactly and in full when the cash covers them. Otherwise
/// each claim's pro-rata quota is floored to the payment quantum, and the
/// whole quanta that flooring leaves over go one at a time to the claims
/// with the largest fractional remainder, ties broken by instrument id, never
/// above a claim. Cash that cannot be allocated stays in the pool.
///
/// Returns the amount paid on each claim, in claim order.
fn allocate_class(
    claims: &[(&str, Decimal)],
    cash: Decimal,
    quantum: Decimal,
) -> Result<Vec<Decimal>> {
    let overflow = || crate::error::Error::capital_structure("Waterfall allocation overflowed");
    let mut total = Decimal::ZERO;
    for (_, claim) in claims {
        total = total.checked_add(*claim).ok_or_else(overflow)?;
    }
    if total.is_zero() || cash <= Decimal::ZERO {
        return Ok(vec![Decimal::ZERO; claims.len()]);
    }
    if cash >= total {
        return Ok(claims.iter().map(|(_, claim)| *claim).collect());
    }
    let floor_to_quantum = |amount: Decimal| -> Result<Decimal> {
        (amount.checked_div(quantum).ok_or_else(overflow)?)
            .floor()
            .checked_mul(quantum)
            .ok_or_else(overflow)
    };
    let payable = floor_to_quantum(cash)?;
    let mut paid = Vec::with_capacity(claims.len());
    let mut remainders = Vec::with_capacity(claims.len());
    let mut allocated = Decimal::ZERO;
    for (index, (id, claim)) in claims.iter().enumerate() {
        // Exact when the product is representable; for very large amounts
        // the share is formed first, which is exact to 28 digits.
        let quota = payable
            .checked_mul(*claim)
            .and_then(|product| product.checked_div(total))
            .or_else(|| {
                claim
                    .checked_div(total)
                    .and_then(|share| share.checked_mul(payable))
            })
            .ok_or_else(overflow)?;
        let base = floor_to_quantum(quota)?;
        allocated = allocated.checked_add(base).ok_or_else(overflow)?;
        remainders.push((quota - base, *id, index));
        paid.push(base);
    }
    // Largest fractional remainder first; a stable id breaks ties.
    remainders.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(right.1)));
    if allocated > payable {
        return Err(overflow());
    }
    let mut leftover = payable - allocated;
    let mut progressed = true;
    while leftover >= quantum && progressed {
        progressed = false;
        for (_, _, index) in &remainders {
            if leftover < quantum {
                break;
            }
            if paid[*index] + quantum <= claims[*index].1 {
                paid[*index] += quantum;
                leftover -= quantum;
                progressed = true;
            }
        }
    }
    Ok(paid)
}

/// Indices of the staged rows of each payment class, senior class first.
fn class_members(staged: &[StagedInstrumentFlow]) -> Vec<Vec<usize>> {
    let mut ranks: Vec<u32> = staged.iter().map(|s| s.class_rank).collect();
    ranks.sort_unstable();
    ranks.dedup();
    ranks
        .into_iter()
        .map(|rank| {
            (0..staged.len())
                .filter(|index| staged[*index].class_rank == rank)
                .collect()
        })
        .collect()
}

/// Allocate `remaining` across staged rows: senior payment classes first,
/// then within each class by [`allocate_class`]. `claim` returns each row's
/// non-negative claim. `remaining` is reduced by exactly the cash allocated.
pub(super) fn allocate_by_class(
    staged: &mut [StagedInstrumentFlow],
    remaining: &mut Money,
    mut claim: impl FnMut(&mut StagedInstrumentFlow) -> Result<Money>,
) -> Result<Vec<Money>> {
    let currency = remaining.currency();
    let quantum = payment_quantum(currency);
    let mut claims = Vec::with_capacity(staged.len());
    for s in staged.iter_mut() {
        let amount = claim(s)?;
        if amount.currency() != currency {
            return Err(crate::error::Error::CurrencyMismatch(
                currency,
                amount.currency(),
            ));
        }
        claims.push(amount.amount_decimal().max(Decimal::ZERO));
    }
    let mut allocations = vec![Money::from((0_i64, currency)); staged.len()];
    for members in class_members(staged) {
        let class_claims: Vec<(&str, Decimal)> = members
            .iter()
            .map(|index| (staged[*index].instrument_id.as_str(), claims[*index]))
            .collect();
        let paid = allocate_class(&class_claims, remaining.amount_decimal(), quantum)?;
        for (index, amount) in members.into_iter().zip(paid) {
            let payment = Money::from_decimal(amount, currency);
            *remaining = remaining.checked_sub(payment)?;
            allocations[index] = payment;
        }
    }
    Ok(allocations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cents(value: i64) -> Decimal {
        Decimal::new(value, 2)
    }

    /// The record's example: five cents across three equal claims of two
    /// cents go two, two and one, by stable id.
    #[test]
    fn five_cents_across_three_equal_claims_follow_the_largest_remainder_rule() {
        let claims = [("b", cents(2)), ("c", cents(2)), ("a", cents(2))];
        let paid = allocate_class(&claims, cents(5), cents(1)).expect("allocation");
        // Ties go to the lowest ids, whatever the row order.
        assert_eq!(paid, [cents(2), cents(1), cents(2)]);
    }

    #[test]
    fn full_cover_pays_claims_exactly_and_shortfalls_keep_every_cent() {
        let third = Decimal::new(333_333, 6);
        let claims = [("a", third), ("b", cents(10))];
        // Enough cash: each claim is paid exactly, sub-cent part included.
        assert_eq!(
            allocate_class(&claims, cents(100), cents(1)).expect("allocation"),
            [third, cents(10)]
        );
        // Short cash is split in whole cents and never exceeds a claim.
        let paid = allocate_class(&claims, cents(20), cents(1)).expect("allocation");
        assert_eq!(paid, [cents(15), cents(5)]);
        // Cash below one quantum cannot be allocated and stays in the pool.
        let paid = allocate_class(&claims, Decimal::new(4, 3), cents(1)).expect("allocation");
        assert_eq!(paid, [Decimal::ZERO, Decimal::ZERO]);
    }

    /// The first claim cannot take a whole cent, so the cent goes to the second.
    #[test]
    fn a_cent_that_one_claim_cannot_take_goes_to_another() {
        let claims = [("a", Decimal::new(6, 3)), ("b", Decimal::new(994, 3))];
        let paid = allocate_class(&claims, cents(99), cents(1)).expect("allocation");
        assert_eq!(paid, [Decimal::ZERO, cents(99)]);
    }

    /// Three equal claims at 101: 35, 34 and 34 cents each owe a premium that rounds
    /// to nothing, so 1.03 of cash repays 1.03 of principal.
    #[test]
    fn a_prepayment_repays_every_cent_its_rounded_premiums_allow() {
        let claim = PricedClaim {
            principal: cents(100),
            price: Decimal::new(101, 2),
        };
        let paid = allocate_prepayment_class(
            &[("a", claim), ("b", claim), ("c", claim)],
            cents(300),
            cents(103),
            cents(1),
        )
        .expect("allocation");
        assert_eq!(
            paid,
            ClassPrepayment {
                payments: [35, 34, 34].map(|p| (cents(p), Decimal::ZERO)).to_vec(),
                out_of_cash: true,
            }
        );
    }

    /// The row order and the scale of the amounts do not change the total:
    /// every allocatable quantum is paid and none is lost.
    #[test]
    fn allocation_conserves_cash_across_row_orders_and_scales() {
        // Independent integer-cent quotas using rational arithmetic and the largest remainder rule.
        for (x, y, pool, paid) in [
            (
                94_892_500,
                14_753_112,
                99_798_274,
                [86_370_147, 13_428_126, 1],
            ),
            (
                94_892_500_000,
                14_753_112_000,
                99_798_274_000,
                [86_370_147_813, 13_428_126_186, 1],
            ),
            (
                94_892_500_000_000_000,
                14_753_112_000_000_000,
                99_798_274_000_000_000,
                [86_370_147_813_530_376, 13_428_126_186_469_623, 1],
            ),
        ] {
            let claims = [("x", cents(x)), ("y", cents(y)), ("z", cents(1))];
            let cash = cents(pool);
            let mut reversed = claims;
            reversed.reverse();
            let forward = allocate_class(&claims, cash, cents(1)).expect("allocation");
            let backward = allocate_class(&reversed, cash, cents(1)).expect("allocation");
            assert_eq!(forward, paid.map(cents));
            let mut backward = backward;
            backward.reverse();
            assert_eq!(forward, backward);
        }
    }
}
