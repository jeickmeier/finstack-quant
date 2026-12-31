//! Principal exchanges and explicit movements of outstanding principal.

use super::PrepaymentApplicationOrder;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

/// Automatic par exchanges. Both choices track the same opening stock and
/// retain all explicit events, scheduled installments and capitalized interest.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum PrincipalExchange {
    /// Suppress automatic exchanges, allowing a residual balance.
    None,
    /// Pay the opening stock at issue and receive the residual at redemption.
    InitialAndFinal,
}

/// An explicit economic movement and its independently dated signed cash.
/// Both amounts are literal, including zero. The classification never
/// determines their signs or changes the cash to match the balance.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrincipalEventSpec {
    /// Date the signed principal change takes effect.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub(crate) date: Date,
    /// Actual cash settlement date. Noncash changes use the economic date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub(crate) payment_date: Date,
    /// Signed principal change in the opening currency.
    pub(crate) delta: Money,
    /// Cash received (positive) or paid (negative) in the opening currency.
    pub(crate) cash: Money,
    /// Principal classification, including zero-cash PIK and write-downs.
    pub(crate) kind: CFKind,
    /// Override for a prepayment's effect on future installments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) application_order: Option<PrepaymentApplicationOrder>,
}

impl<'de> serde::Deserialize<'de> for PrincipalEventSpec {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
            date: Date,
            #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
            payment_date: Date,
            delta: Money,
            cash: Money,
            kind: CFKind,
            application_order: Option<PrepaymentApplicationOrder>,
        }
        let row = Wire::deserialize(deserializer)?;
        Self::new(row.date, row.payment_date, row.delta, row.cash, row.kind)
            .and_then(|event| event.with_application_order(row.application_order))
            .map_err(serde::de::Error::custom)
    }
}

impl PrincipalEventSpec {
    /// Validate an explicit movement before it enters the builder.
    ///
    /// # Arguments
    ///
    /// * `date` - Economic date on which the change starts affecting accrual.
    /// * `payment_date` - Actual settlement date, independent of the economic
    ///   date except for noncash events, which must use the same date.
    /// * `delta` - Signed change in outstanding principal, positive for an
    ///   increase and negative for a reduction.
    /// * `cash` - Signed settlement in the currency of `delta`, positive for
    ///   receipts and negative for payments. Noncash events require zero.
    /// * `kind` - Notional, amortization, prepayment, revolving draw or
    ///   repayment, PIK, or defaulted notional. Corrections may reverse signs.
    pub fn new(
        date: Date,
        payment_date: Date,
        delta: Money,
        cash: Money,
        kind: CFKind,
    ) -> Result<Self> {
        let event = Self {
            date,
            payment_date,
            delta,
            cash,
            kind,
            application_order: None,
        };
        event.validate()?;
        Ok(event)
    }

    /// Select how a prepayment reduces subsequent installments.
    ///
    /// # Arguments
    ///
    /// * `order` - Explicit allocation for a reducing prepayment. `None`
    ///   retains the allocation specified by the builder.
    pub fn with_application_order(
        mut self,
        order: Option<PrepaymentApplicationOrder>,
    ) -> Result<Self> {
        if order.is_some()
            && (self.kind != CFKind::PrePayment
                || self.delta.amount_decimal() >= rust_decimal::Decimal::ZERO)
        {
            return Err(Error::Validation(
                "application_order requires a reducing prepayment".into(),
            ));
        }
        self.application_order = order;
        Ok(self)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        self.flow().map(|_| ())
    }

    pub(crate) fn flow(&self) -> Result<CashFlow> {
        if !self.kind.is_principal_like() {
            return Err(Error::Validation(format!(
                "add_principal_event: {} is not a principal kind",
                self.kind
            )));
        }
        if self.cash.currency() != self.delta.currency() {
            return Err(Error::CurrencyMismatch {
                expected: self.delta.currency(),
                actual: self.cash.currency(),
            });
        }
        CashFlowParams::new(self.payment_date, None, self.cash, self.kind, 0.0, None)
            .with_principal(self.delta, self.date)
            .build()
    }
}
