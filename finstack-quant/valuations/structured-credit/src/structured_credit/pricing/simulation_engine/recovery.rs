//! Simulation helpers for structured credit cashflow projection.
//!
//! This module contains internal helpers used by the pricing engine
//! for period-by-period simulation.

use finstack_quant_core::dates::Date;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use std::collections::VecDeque;

/// The primary assumption selected at economic default, before any complement rounding.
#[derive(Clone, Copy, Debug)]
pub(super) enum RecoveryFactor {
    Rate(f64),
    Severity(f64),
}

impl RecoveryFactor {
    pub(super) fn proceeds(self, par: Money) -> finstack_quant_core::Result<Money> {
        let factor = match self {
            Self::Rate(rate) => rate,
            Self::Severity(severity) => severity,
        };
        let dec = finstack_quant_core::decimal::f64_to_decimal(factor)?;
        let prod = match par.checked_mul(dec) {
            Ok(v) => v,
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::DecimalUnderflow,
            )) => Money::zero(par.currency()),
            Err(e) => return Err(e),
        };
        match self {
            Self::Rate(_) => Ok(prod),
            Self::Severity(_) => par.checked_sub(prod),
        }
    }
}

/// Recovery queue for delayed recovery processing.
///
/// Recoveries from defaulted assets are typically received 6-12 months after
/// the default event. This queue holds pending recoveries until they can be
/// released based on the configured recovery lag.
#[derive(Clone, Debug, Default)]
pub(crate) struct RecoveryQueue {
    /// Queue of pending claims: (receipt date, recovery amount, defaulted par).
    pending: VecDeque<(Date, Money, Money)>,
}

impl RecoveryQueue {
    /// Create a new empty recovery queue.
    pub(crate) fn new() -> Self {
        Self {
            pending: VecDeque::new(),
        }
    }

    /// Add a new recovery claim to the queue.
    ///
    /// `due_date` is the checked calendar receipt date,
    /// `amount` the recovery cash expected on the claim and `par` the
    /// defaulted par the claim stands for, which the market-value coverage
    /// rule carries instead of the recovery and which the at-liquidation loss
    /// recognition books against the recovery when the claim settles. Claims
    /// with neither cash nor par are dropped.
    pub(crate) fn add_recovery(&mut self, due_date: Date, amount: Money, par: Money) {
        if amount.amount() > 0.0 || par.amount() > 0.0 {
            let index = self
                .pending
                .partition_point(|(date, _, _)| *date <= due_date);
            self.pending.insert(index, (due_date, amount, par));
        }
    }

    /// Total pending (unreleased) recovery amount.
    pub(crate) fn pending_amount(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        self.pending
            .iter()
            .try_fold(Money::from((0_i64, currency)), |acc, (_, amt, _)| {
                acc.checked_add(*amt)
            })
    }

    /// Total defaulted par behind the pending (unreleased) claims.
    pub(crate) fn pending_par(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        self.pending
            .iter()
            .try_fold(Money::from((0_i64, currency)), |acc, (_, _, par)| {
                acc.checked_add(*par)
            })
    }

    /// Remove and return every pending recovery, in FIFO (receipt-date) order.
    ///
    /// Used at simulation termination: recoveries from defaults within the
    /// lag window of the final payment date never mature inside the period
    /// loop and must be drained explicitly rather than silently dropped.
    pub(crate) fn drain_pending(&mut self) -> Vec<(Date, Money, Money)> {
        self.pending.drain(..).collect()
    }

    /// Release every claim whose checked receipt date has arrived.
    ///
    /// Returns the recovery cash released this period and the defaulted par
    /// behind it.
    pub(crate) fn release_matured(
        &mut self,
        current_date: Date,
        currency: Currency,
    ) -> finstack_quant_core::Result<(Money, Money)> {
        let mut released = Money::from((0_i64, currency));
        let mut released_par = Money::from((0_i64, currency));
        let count = self
            .pending
            .partition_point(|(due, _, _)| *due <= current_date);
        for (_, amount, par) in self.pending.iter().take(count) {
            released = released.checked_add(*amount)?;
            released_par = released_par.checked_add(*par)?;
        }
        self.pending.drain(..count);
        Ok((released, released_par))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn recovery_claims_release_in_receipt_order() {
        let mut queue = RecoveryQueue::new();
        queue.add_recovery(
            date!(2024 - 04 - 29),
            Money::new(20.0, Currency::USD).expect("second claim"),
            Money::new(50.0, Currency::USD).expect("second par"),
        );
        queue.add_recovery(
            date!(2024 - 03 - 31),
            Money::new(10.0, Currency::USD).expect("first claim"),
            Money::new(25.0, Currency::USD).expect("first par"),
        );
        assert_eq!(
            queue
                .release_matured(date!(2024 - 03 - 01), Currency::USD)
                .expect("early")
                .0
                .amount(),
            0.0
        );
        assert_eq!(
            queue
                .release_matured(date!(2024 - 03 - 31), Currency::USD)
                .expect("first")
                .0
                .amount(),
            10.0
        );
        assert_eq!(
            queue
                .release_matured(date!(2024 - 04 - 29), Currency::USD)
                .expect("second")
                .0
                .amount(),
            20.0
        );
        assert_eq!(
            queue
                .release_matured(date!(2024 - 04 - 30), Currency::USD)
                .expect("repeat")
                .0
                .amount(),
            0.0
        );
    }

    #[test]
    fn primary_severity_survives_money_allocation() {
        let par = Money::from((100_000_000_000_000_000_i64, Currency::USD));
        let proceeds = RecoveryFactor::Severity(1e-17).proceeds(par).unwrap();
        // CASHFLOWS-011 reference: one dollar of loss on 10^17 dollars of par.
        assert_eq!(
            proceeds,
            Money::from((99_999_999_999_999_999_i64, Currency::USD))
        );
        assert!(RecoveryFactor::Severity(1e-100).proceeds(par).is_err());
    }

    #[test]
    fn recovery_release_failure_is_atomic() {
        let mut queue = RecoveryQueue::new();
        queue.add_recovery(
            date!(2025 - 03 - 31),
            Money::new(10.0, Currency::USD).unwrap(),
            Money::new(25.0, Currency::USD).unwrap(),
        );
        assert!(
            queue
                .release_matured(date!(2025 - 03 - 31), Currency::EUR)
                .is_err()
        );
        assert_eq!(
            queue
                .release_matured(date!(2025 - 03 - 31), Currency::USD)
                .unwrap()
                .0
                .amount(),
            10.0
        );
    }
}
