//! Schedule builders shared by the hot-path and scaling benches: the loans of
//! `loans.rs` and a schedule of installments.

#[path = "loans.rs"]
mod loans;
pub(crate) use loans::*;

use super::common::usd;
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// USD 1mm repaid in `n_periods` equal installments of whole cents, 90 days apart.
pub(crate) fn installment_schedule(base: Date, n_periods: usize) -> CashFlowSchedule {
    let installment = Money::from_decimal(
        (Decimal::from(1_000_000) / Decimal::from(n_periods)).round_dp(2),
        Currency::USD,
    );
    let delta = Money::from_decimal(-installment.amount_decimal(), installment.currency());
    let flows = (1..=n_periods)
        .map(|i| {
            let date = base + time::Duration::days(90 * i as i64);
            CashFlowParams::new(date, None, installment, CFKind::Amortization, 0.25, None)
                .with_principal(delta, date)
                .build()
                .expect("valid installment")
        })
        .collect();
    let opening = Opening {
        opening_date: base,
        balance: usd(1_000_000.0),
        through_date: base + time::Duration::days(90 * n_periods as i64),
    };
    let meta = CashFlowMeta {
        issue_date: Some(base),
        ..CashFlowMeta::new(CashflowRepresentation::Contractual)
    };
    CashFlowSchedule::from_flows(flows, Some(opening), meta).expect("valid installment schedule")
}
