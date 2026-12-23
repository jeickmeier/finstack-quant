//! Publication and settlement evidence for variance contracts.

use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use finstack_quant_cashflows::{ScheduleBuildOpts, schedule_from_classified_flows};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams, SettlementSource};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::scalars::SeriesAuthority;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Event state at the information cutoff on a scheduled observation date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariancePhase {
    /// The observation event has yet to occur.
    BeforeClose,
    /// The observation event occurred but the result is unavailable.
    Unpublished,
    /// The benchmark administrator has released the observation.
    Released,
}

/// Contractual fixing identity with the event state at the valuation cutoff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariancePublication {
    /// Date for which the intraday release state is known.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Publication phase applicable only to observations dated `as_of`.
    pub phase: VariancePhase,
    /// Required administrator of the fixing series.
    pub source: String,
    /// Required revision of the publication.
    pub version: String,
    /// Required level basis including adjustments.
    pub basis: String,
}

impl VariancePublication {
    /// Elect the official final release of unadjusted observations.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Information date after the official close was published.
    pub fn released(as_of: Date) -> Self {
        Self {
            as_of,
            phase: VariancePhase::Released,
            source: "official".into(),
            version: "final".into(),
            basis: "raw".into(),
        }
    }

    /// Return the exact series identity required by this contract.
    pub fn authority(&self) -> SeriesAuthority {
        SeriesAuthority {
            source: self.source.clone(),
            version: self.version.clone(),
            basis: self.basis.clone(),
        }
    }

    /// Validate the required fixing identity.
    pub fn validate(&self) -> Result<()> {
        self.authority().validate()
    }

    /// Advance the event clock to a scenario close without modifying official history.
    ///
    /// # Arguments
    ///
    /// * `rolled_date` - Date of the simulated close after the original information cutoff.
    pub fn rolled(&self, rolled_date: Date) -> Self {
        Self {
            as_of: rolled_date,
            phase: VariancePhase::Released,
            ..self.clone()
        }
    }

    /// The publication state at the close of `as_of`.
    ///
    /// The stated phase is kept on its own date. Any other date counts as
    /// released, so pricing then requires the official level in the market.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date, before or after the stated cutoff.
    pub fn recorded_at(&self, as_of: Date) -> Self {
        if self.as_of == as_of {
            self.clone()
        } else {
            self.rolled(as_of)
        }
    }
}

/// Evidence of the outstanding claim, separate from the observation cutoff.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum VariancePayment {
    /// The full contractual cash amount remains payable.
    Unpaid,
    /// Payment or other discharge has been confirmed.
    Discharged {
        /// Effective date of the discharge.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        date: Date,
    },
    /// Confirmed remaining claim subject to explicit payment terms.
    Residual {
        /// Outstanding signed amount in the contractual settlement currency.
        amount: Money,
        /// Agreed date of payment for the residual amount.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        due: Date,
    },
}

impl VariancePayment {
    /// The settlement evidence as it stood on `as_of`.
    ///
    /// A claim discharged later was still unpaid. A claim that is overdue
    /// stays unpaid, because its payment is never inferred.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date the evidence is stated at.
    pub fn recorded_at(&self, as_of: Date) -> Self {
        match *self {
            Self::Discharged { date } if date > as_of => Self::Unpaid,
            stated => stated,
        }
    }

    /// Validate the chronology and amount of the supplied settlement evidence.
    ///
    /// # Arguments
    ///
    /// * `settlement_date` - Original contractual date of payment of the fixed payoff.
    pub fn validate(&self, settlement_date: Date) -> Result<()> {
        match *self {
            Self::Residual { amount, due } if due < settlement_date || amount.amount() == 0.0 => {
                Err(Error::Validation(
                    "variance residual must be nonzero and due on or after settlement".into(),
                ))
            }
            Self::Discharged { date } if date < settlement_date => Err(Error::Validation(
                "variance discharge precedes contractual settlement".into(),
            )),
            _ => Ok(()),
        }
    }

    /// Resolve the outstanding payment date and any explicit residual amount.
    /// No claim remains only when discharge is confirmed at the cutoff.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date, including unpaid cash due that day.
    /// * `settlement_date` - Contractual payment date after or on the final observation.
    pub fn resolve(
        &self,
        as_of: Date,
        settlement_date: Date,
    ) -> Result<Option<(Date, Option<Money>)>> {
        self.validate(settlement_date)?;
        match *self {
            Self::Discharged { date } if date <= as_of => Ok(None),
            Self::Discharged { .. } => Err(Error::Validation(
                "variance discharge is after the valuation cutoff".into(),
            )),
            Self::Unpaid if settlement_date >= as_of => Ok(Some((settlement_date, None))),
            Self::Residual { amount, due } if due >= as_of => Ok(Some((due, Some(amount)))),
            _ => Err(Error::Validation(
                "overdue variance payment requires current residual terms or evidence of discharge"
                    .into(),
            )),
        }
    }
}

/// Export a resolved, undiscounted variance claim with its fixing provenance.
///
/// # Arguments
///
/// * `cash` - Actual payment date and signed currency amount, absent only after discharge.
/// * `day_count` - Contract day count retained on the exported cashflow schedule.
/// * `publication` - Official fixing identity and publication cutoff supporting settlement.
/// * `id` - Contract identifier recorded on the settlement.
/// * `currency` - Contractual settlement currency retained even after discharge.
/// * `as_of` - Effective information date at which the observations were admitted.
pub fn variance_cashflow_schedule(
    cash: Option<(Date, Money)>,
    day_count: DayCount,
    publication: &VariancePublication,
    id: &str,
    currency: finstack_quant_core::currency::Currency,
    as_of: Date,
) -> Result<CashFlowSchedule> {
    publication.validate()?;
    let (flows, representation) = match cash {
        Some((date, amount)) => {
            if amount.currency() != currency {
                return Err(Error::Validation(
                    "variance payment currency differs from contract".into(),
                ));
            }
            let mut row =
                CashFlowParams::new(date, None, amount, CFKind::DerivativeSettlement, 0.0, None);
            row.settlement_source = Some(Box::new(SettlementSource {
                id: id.to_owned(),
                authority: publication.authority(),
                cutoff: as_of,
            }));
            (vec![row.build()?], CashflowRepresentation::Contractual)
        }
        None => (Vec::new(), CashflowRepresentation::NoResidual),
    };
    schedule_from_classified_flows(
        flows,
        day_count,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((0_i64, currency))),
            meta: CashFlowMeta {
                untracked_principal: true,
                representation,
                ..Default::default()
            },
        },
    )
}

/// Convert a projected settlement crossing a theta horizon into economic period cash.
///
/// # Arguments
///
/// * `amount` - Signed undiscounted scenario payment in settlement currency.
/// * `market` - Frozen snapshot supplying the payment-date FX conversion.
/// * `due` - Actual payment date on the simulated path.
/// * `base_currency` - Reporting currency for both total and zero income.
pub fn variance_period_cash(
    amount: Money,
    market: &finstack_quant_core::market_data::context::MarketContext,
    due: Date,
    base_currency: finstack_quant_core::currency::Currency,
) -> Result<crate::metrics::PeriodCash> {
    Ok(crate::metrics::PeriodCash {
        total: crate::metrics::period_cash::convert_payment(amount, market, due, base_currency)?,
        income: Money::zero(base_currency),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn confirmed_evidence_and_residual_dates_are_not_inferred() -> Result<()> {
        let due = date!(2025 - 01 - 08);
        let later = date!(2025 - 01 - 10);
        let discharged = VariancePayment::Discharged { date: later };
        assert_eq!(
            VariancePayment::Unpaid.resolve(due, due)?,
            Some((due, None))
        );
        assert!(VariancePayment::Unpaid.resolve(later, due).is_err());
        assert!(discharged.resolve(due, due).is_err());
        assert_eq!(discharged.resolve(later, due)?, None);
        assert!(
            VariancePayment::Discharged {
                date: date!(2025 - 01 - 07)
            }
            .resolve(later, due)
            .is_err()
        );
        let remaining = Money::from((-29_i64, Currency::EUR));
        let residual = VariancePayment::Residual {
            amount: remaining,
            due: later,
        };
        assert_eq!(
            residual.resolve(later, due)?,
            Some((later, Some(remaining)))
        );
        assert!(residual.resolve(date!(2025 - 01 - 11), due).is_err());
        assert!(
            VariancePayment::Residual {
                amount: Money::zero(Currency::EUR),
                due: later
            }
            .validate(due)
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn settlement_wire_preserves_authority_and_rejects_mismatched_rows() -> Result<()> {
        let publication = VariancePublication::released(date!(2025 - 01 - 08));
        let schedule = variance_cashflow_schedule(
            Some((date!(2025 - 01 - 10), Money::from((-29_i64, Currency::EUR)))),
            DayCount::Act365F,
            &publication,
            "EUR-SWAP",
            Currency::EUR,
            date!(2025 - 01 - 08),
        )?;
        let mut wire = serde_json::to_value(&schedule).expect("cashflow wire");
        let restored: CashFlowSchedule = serde_json::from_value(wire.clone()).expect("restore");
        assert_eq!(restored.get_flows().len(), 1);
        let row = &restored.get_flows()[0];
        let source = row.get_settlement_source().expect("source");
        assert_eq!(source.id, "EUR-SWAP");
        assert_eq!(source.authority.source, "official");
        assert_eq!(source.authority.version, "final");
        assert_eq!(source.authority.basis, "raw");
        assert_eq!(source.cutoff, date!(2025 - 01 - 08));
        wire["flows"][0]["kind"] = serde_json::json!("fixed");
        assert!(serde_json::from_value::<CashFlowSchedule>(wire).is_err());
        let discharged = variance_cashflow_schedule(
            None,
            DayCount::Act365F,
            &publication,
            "EUR-SWAP",
            Currency::EUR,
            date!(2025 - 01 - 08),
        )?;
        assert!(discharged.get_flows().is_empty());
        assert_eq!(discharged.get_notional().initial.currency(), Currency::EUR);
        assert_eq!(
            discharged.get_meta().representation,
            CashflowRepresentation::NoResidual
        );
        Ok(())
    }
}
