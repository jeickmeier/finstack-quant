//! Principal-exchange policy and explicit principal events for
//! [`CashFlowBuilder`](crate::builder::CashFlowBuilder).

use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

/// Whether the builder emits issue-funding and maturity-redemption notionals.
///
/// Outstanding still starts at the configured initial principal for coupon
/// math. Scheduled [`AmortizationSpec`](super::AmortizationSpec) payments and
/// explicit principal events still emit. This is not the cross-currency
/// `NotionalExchange` policy (no final-only or MTM-resetting variants).
///
/// # Variants
///
/// - **`None`**: track outstanding only; no `CFKind::Notional` issue or
///   redemption flows. Vanilla IRS and basis swaps use this.
/// - **`InitialAndFinal`** (default): emit issue funding and the maturity
///   balloon on the lagged redemption date.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::PrincipalExchange;
///
/// assert_eq!(
///     PrincipalExchange::default(),
///     PrincipalExchange::InitialAndFinal
/// );
/// ```
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalExchange {
    /// Do not emit issue or redemption `CFKind::Notional` flows.
    None,
    /// Emit issue funding and maturity redemption (default).
    #[default]
    InitialAndFinal,
}

impl PrincipalExchange {
    /// Returns `true` for the default [`Self::InitialAndFinal`] variant.
    #[must_use]
    pub(crate) fn is_initial_and_final(&self) -> bool {
        matches!(self, Self::InitialAndFinal)
    }
}

/// JSON representation of an explicit principal event.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrincipalEventSpec {
    /// Event date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Cash settlement date, independently adjusted from the economic event date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Outstanding balance delta. Positive increases outstanding, negative repays.
    pub delta: Money,
    /// Signed cash in the principal currency, positive for receipts and
    /// negative for outflows. Defaults to `-delta` for cash settlements and
    /// zero for PIK and write-downs. A zero delta permits cash-only exchanges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_cash: Option<Money>,
    /// Cashflow classification to emit.
    pub kind: CFKind,
    /// When `true` and a repayment exceeds the live outstanding balance, reduce
    /// the repayment and its cash leg to that balance. A repayment within the
    /// balance keeps its `settlement_cash`, so a call premium is paid in full.
    /// Uncapped events on the same economic date settle first, followed by
    /// capped repayments in input order. A smaller cash receipt is preserved,
    /// including zero.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cap_to_outstanding: bool,
    /// Optional per-event override for how a `CFKind::PrePayment` reduction
    /// adjusts subsequent scheduled amortization (`InverseOrder`, `ProRata`, or
    /// `ForwardOrder`). `None` inherits the builder's `prepayment_application_order`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_order: Option<super::PrepaymentApplicationOrder>,
}

impl PrincipalEventSpec {
    /// Create an uncapped event with the standard settlement amount and the
    /// builder's prepayment order. Set `settlement_cash`, `cap_to_outstanding`, or
    /// `application_order` on the result to override those defaults.
    ///
    /// # Arguments
    ///
    /// * `date` - Economic date when the change affects interest accrual.
    /// * `payment_date` - Cash settlement date, which may differ from `date`.
    /// * `delta` - Signed balance change in the loan currency. Draws increase
    ///   principal and repayments decrease it.
    /// * `kind` - Principal classification. Draws and PIK increase the balance,
    ///   repayments and write-downs reduce it. PIK and write-downs have no cash
    ///   leg and require the same economic and payment date.
    #[must_use]
    pub fn new(date: Date, payment_date: Date, delta: Money, kind: CFKind) -> Self {
        Self {
            date,
            payment_date,
            delta,
            kind,
            settlement_cash: None,
            cap_to_outstanding: false,
            application_order: None,
        }
    }

    /// Check directions on builder instructions only. A finished schedule
    /// can also contain a negative Notional delta for its terminal redemption.
    pub(crate) fn validate(&self) -> Result<()> {
        let delta = self.delta.amount_decimal();
        let increasing = match self.kind {
            CFKind::Notional | CFKind::RevolvingDraw | CFKind::Pik => true,
            CFKind::Amortization
            | CFKind::PrePayment
            | CFKind::RevolvingRepayment
            | CFKind::DefaultedNotional => false,
            _ => {
                return Err(Error::Validation(format!(
                    "add_principal_event: {} is not a principal kind",
                    self.kind
                )));
            }
        };
        if (increasing && delta < Decimal::ZERO) || (!increasing && delta > Decimal::ZERO) {
            let sign = if increasing { ">=" } else { "<=" };
            return Err(Error::Validation(format!(
                "add_principal_event: {} requires delta {sign} 0, got {delta} on {}",
                self.kind, self.date
            )));
        }
        if let Some(cash) = self.settlement_cash {
            if cash.currency() != self.delta.currency() {
                return Err(Error::CurrencyMismatch {
                    expected: self.delta.currency(),
                    actual: cash.currency(),
                });
            }
            if !cash.amount_decimal().is_zero()
                && (!self.kind.is_cash_settlement()
                    || (!delta.is_zero()
                        && delta.is_sign_negative() == cash.amount_decimal().is_sign_negative()))
            {
                return Err(Error::Validation(format!(
                    "add_principal_event: invalid settlement_cash for {} with delta {delta} on {}",
                    self.kind, self.date
                )));
            }
        }
        if !self.kind.is_cash_settlement() && self.payment_date != self.date {
            return Err(Error::Validation(format!(
                "add_principal_event: {} requires payment_date equal to date",
                self.kind
            )));
        }
        Ok(())
    }

    pub(crate) fn is_capped_repayment(&self) -> bool {
        self.cap_to_outstanding && self.delta.amount_decimal() < Decimal::ZERO
    }

    /// Resolve a validated instruction once against the live economic balance.
    pub(crate) fn settlement(&self, outstanding: Decimal) -> (Decimal, Money) {
        let delta = self.delta.amount_decimal();
        let currency = self.delta.currency();
        let cash = self.settlement_cash.unwrap_or_else(|| {
            if self.kind.is_cash_settlement() {
                self.delta.checked_neg()
            } else {
                Money::zero(currency)
            }
        });
        let available = outstanding.max(Decimal::ZERO);
        if self.is_capped_repayment() && -delta > available {
            (
                -available,
                Money::from_decimal(cash.amount_decimal().min(available), currency),
            )
        } else {
            (delta, cash)
        }
    }
}
