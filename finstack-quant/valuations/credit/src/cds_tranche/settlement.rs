//! Explicit daily protection, cash eligibility and loss-resolution terms.
use super::{CdsTranche, TrancheClaims};
use finstack_quant_core::dates::{Date, DateExt, calendar_by_id_strict};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Rule applied to each modeled loss day, independently of coupon dates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProtectionSettlement {
    /// Pay at that civil close even on a holiday.
    CivilDay,
    /// Count business days strictly after default on the stated calendar.
    BusinessDays {
        /// Positive number of business days.
        lag: u16,
        /// Registered settlement calendar identifier.
        calendar_id: String,
    },
}
impl ProtectionSettlement {
    pub(super) fn payment(&self, day: Date) -> Result<Date> {
        match self {
            Self::CivilDay => Ok(day),
            Self::BusinessDays { lag, calendar_id } => {
                day.add_business_days(i32::from(*lag), calendar_by_id_strict(calendar_id)?)
            }
        }
    }
}

/// Residual running-quote basis. Economic value always uses earned premium.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrancheQuoteBasis {
    /// Full coupon PV without an accrued rebate.
    Dirty,
    /// Remove elapsed premium at the authored settlement date.
    Clean {
        /// Date on which the quoted upfront exchanges.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        settlement: Date,
    },
}

/// Limits for one complete dated loss and recovery projection.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheLimits {
    /// Positive tolerance per loss or recovery fraction of original tranche notional.
    pub normalized_tolerance: f64,
    /// Positive adaptive bisection depth.
    pub max_depth: usize,
    /// Aggregate number of factor evaluations across all dates and legs.
    pub max_factor_evaluations: u64,
    /// Aggregate number of finite-pool visits across dates and legs.
    pub max_state_visits: u64,
    /// Positive adjacent rounding step in original-pool fractions.
    pub grid_step: f64,
}

/// Contractual settlement elections, confirmed claims and numerical limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheSettlement {
    /// Payment convention for modeled protection.
    pub protection: ProtectionSettlement,
    /// Include eligible unpaid same-day cash at unit discount.
    pub include_today: bool,
    /// Basis of the residual running quote.
    pub quote: TrancheQuoteBasis,
    /// Explicit earned and confirmed payment state.
    pub claims: TrancheClaims,
    /// Bounded projection controls.
    pub limits: TrancheLimits,
}

impl TrancheSettlement {
    /// Select civil-close settlement, scheduled balances, same-day cash and dirty par.
    /// Uses 1e-8 of original tranche notional per erosion channel, depth 20,
    /// 100 million factor callbacks and 20 billion state visits.
    pub fn same_day() -> Self {
        Self {
            protection: ProtectionSettlement::CivilDay,
            include_today: true,
            quote: TrancheQuoteBasis::Dirty,
            claims: TrancheClaims::scheduled(),
            limits: TrancheLimits {
                normalized_tolerance: 1e-8,
                max_depth: 20,
                max_factor_evaluations: 100_000_000,
                max_state_visits: 20_000_000_000,
                grid_step: 0.001,
            },
        }
    }

    /// Validate the settlement calendar and numerical controls before binding a trade.
    pub fn validate_controls(&self) -> Result<()> {
        let limits = self.limits;
        if !limits.normalized_tolerance.is_finite()
            || limits.normalized_tolerance <= 0.0
            || !limits.grid_step.is_finite()
            || limits.grid_step <= 0.0
            || limits.max_depth == 0
            || limits.max_factor_evaluations == 0
            || limits.max_state_visits == 0
        {
            return Err(Error::Validation(
                "invalid tranche integration or work limits".into(),
            ));
        }
        if let ProtectionSettlement::BusinessDays { lag, calendar_id } = &self.protection {
            if *lag == 0 {
                return Err(Error::Validation(
                    "a business-day settlement lag must be positive".into(),
                ));
            }
            calendar_by_id_strict(calendar_id)?;
        }
        Ok(())
    }
    pub(super) fn validate(&self, tranche: &CdsTranche) -> Result<()> {
        self.validate_controls()?;
        self.claims.validate(tranche)
    }

    pub(super) fn includes(&self, payment: Date, as_of: Date) -> bool {
        payment > as_of || (payment == as_of && self.include_today)
    }
}
