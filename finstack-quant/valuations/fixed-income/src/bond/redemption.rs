//! Redemption of a whole bond by its issuer before maturity.

use super::Bond;
use super::pricing::tree::BondValuator;
use crate::balance_path::principal_due_unpaid;
use crate::earned_interest::settle_coupon_on;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{Error, Result};

/// A bond called in full on one date.
#[derive(Debug, Clone)]
pub struct BondRedemption {
    /// The bond's schedule up to the redemption date, in the holder's
    /// perspective. It ends with the interest earned to that date and the
    /// remaining principal at par. The call premium is not in it.
    pub schedule: CashFlowSchedule,
    /// Clean call price as a multiple of the principal redeemed (`1.02` is 102%
    /// of par), without accrued interest.
    pub price: f64,
}

impl Bond {
    /// Redeem the whole bond on `date` at its call price.
    ///
    /// Each call window of `call_put` that contains `date` gives a price: the
    /// stated one, or for a make-whole the reference value of the remaining
    /// cashflows floored at the stated one. The issuer uses the cheapest. The
    /// holder also receives the interest earned to `date`; earned PIK interest
    /// is capitalized first and redeemed with the principal. A payment already
    /// earned but due later, because its date is a holiday, moves to `date`.
    ///
    /// Returns `None` when no call window contains `date`.
    ///
    /// # Arguments
    ///
    /// * `schedule` - The bond's full schedule in the holder's perspective.
    /// * `market` - Holds the reference discount curve of a make-whole call. No
    ///   other call reads it.
    /// * `date` - Redemption date, after issue and before maturity.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a date outside the life of the bond, a
    /// bond with a `return_floor`, whose call price depends on returns to date,
    /// or a coupon compounded from overnight fixings that is only part earned.
    /// Propagates make-whole curve errors.
    pub fn redeem(
        &self,
        schedule: &CashFlowSchedule,
        market: &MarketContext,
        date: Date,
    ) -> Result<Option<BondRedemption>> {
        let invalid = |why: &str| {
            Error::Validation(format!(
                "Bond '{}' cannot be redeemed on {date}: {why}",
                self.id
            ))
        };
        if date <= self.issue_date || date >= self.maturity {
            return Err(invalid(
                "the date is not between its issue date and its maturity",
            ));
        }
        if self.return_floor.is_some() {
            return Err(invalid(
                "its call price under a `return_floor` is not supported",
            ));
        }
        let calls: Vec<_> = self
            .call_put
            .iter()
            .flat_map(|options| &options.calls)
            .filter(|call| call.start <= date && date <= call.end)
            .collect();
        if calls.is_empty() {
            return Ok(None);
        }
        if schedule
            .get_meta()
            .overnight_coupons
            .iter()
            .any(|coupon| coupon.accrual.get_start() < date && date < coupon.accrual.get_end())
        {
            return Err(invalid(
                "its overnight-compounded coupon is only part earned; use an interest period date",
            ));
        }

        let mut flows: Vec<CashFlow> = Vec::new();
        let mut accrued = 0.0;
        let indices = schedule.get_coupon_parent_indices()?;
        for (flow, parent) in schedule.get_flows().iter().zip(indices) {
            if parent.is_some() {
                // Settle the original calculation once, including any PIK,
                // without splitting an already aggregated cash row.
                continue;
            }
            if flow.get_date() <= date {
                flows.push(flow.clone());
            } else if flow.get_kind().is_coupon() || flow.get_kind() == CFKind::Pik {
                if let Some(earned) = settle_coupon_on(flow, date)? {
                    accrued += earned.get_amount().amount();
                    flows.push(earned);
                }
            } else if flow
                .get_balance_date()
                .is_some_and(|balance| balance <= date)
            {
                let mut due = CashFlowParams::from(flow);
                due.date = date;
                flows.push(due.build()?);
            }
        }
        let notional = schedule.get_opening().copied();
        let mut meta = schedule.get_meta().clone();
        for parent in std::mem::take(&mut meta.coupon_calculations) {
            let pending = parent.payment_date > date;
            if let Some((retained, rows)) = parent.settle_by(date)? {
                if pending {
                    accrued += retained.cash.amount();
                }
                flows.extend(rows);
                meta.coupon_calculations.push(retained);
            }
        }
        meta.overnight_coupons
            .retain(|coupon| coupon.accrual.get_end() <= date);
        for coupon in &mut meta.overnight_coupons {
            coupon.payment_date = coupon.payment_date.min(date);
        }
        meta.projected_fixings
            .retain(|fixing| fixing.date() <= date);
        let open = CashFlowSchedule::from_flows(flows.clone(), notional, meta.clone())?;
        let principal = open.outstanding_at_dates(&[date])?[0];
        if principal.amount() <= 0.0 {
            return Err(invalid("no principal is outstanding"));
        }

        let remaining: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind().is_cash_settlement())
            .map(|flow| (flow.get_date(), flow.get_amount()))
            .collect();
        // An instalment already due but paid later is owed at par beside the call.
        let pending = principal_due_unpaid(schedule, date);
        let mut price = f64::INFINITY;
        for call in calls {
            let stated = call.price_pct_of_par / 100.0;
            let clean = match &call.make_whole {
                None => stated,
                Some(spec) => {
                    let reference = market.get_discount(&spec.reference_curve_id)?;
                    BondValuator::make_whole_call_price(
                        spec,
                        reference.as_ref(),
                        date,
                        &remaining,
                        stated * principal.amount(),
                        accrued + pending,
                    )? / principal.amount()
                }
            };
            price = price.min(clean);
        }

        flows.push(
            CashFlowParams::new(date, None, principal, CFKind::Notional, 0.0, None)
                .with_principal(principal.checked_neg(), date)
                .build()?,
        );
        Ok(Some(BondRedemption {
            schedule: CashFlowSchedule::from_flows(flows, notional, meta)?,
            price,
        }))
    }
}
