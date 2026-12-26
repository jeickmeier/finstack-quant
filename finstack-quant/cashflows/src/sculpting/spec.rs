//! Specification and result types for DSCR / target-coverage debt sculpting.

use crate::builder::{AmortizationSpec, CashFlowSchedule, RateSpec, ScheduleParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;

fn default_true() -> bool {
    true
}

/// Target Debt Service Coverage Ratio (DSCR) profile over the loan life.
///
/// Project finance structures commonly pair a lower target DSCR during
/// contracted off-take phases (e.g., 1.25x) with a higher target DSCR during
/// merchant phases (e.g., 1.40x).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TargetDscrSpec {
    /// Constant target DSCR across every debt-service period (must be finite and > 0).
    Constant {
        /// Target coverage ratio (e.g., `1.30` for 1.30x DSCR).
        dscr: f64,
    },
    /// Piecewise-constant effective-from target DSCR schedule.
    ///
    /// Each `(effective_date, dscr)` pair applies from `effective_date` forward
    /// until the next step. Dates must be strictly increasing and every `dscr`
    /// must be finite and strictly positive.
    Stepped {
        /// Ordered `(effective_date, target_dscr)` step pairs.
        #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
        schedule: Vec<(Date, f64)>,
    },
}

impl TargetDscrSpec {
    /// Validate finiteness, positivity, and date ordering.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any target DSCR is non-finite or `<= 0`,
    /// or if a stepped schedule is empty or not strictly increasing in date.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Constant { dscr } => {
                if !dscr.is_finite() || *dscr <= 0.0 {
                    return Err(Error::Validation(format!(
                        "target DSCR must be finite and strictly positive; got {dscr}"
                    )));
                }
                Ok(())
            }
            Self::Stepped { schedule } => {
                if schedule.is_empty() {
                    return Err(Error::Validation(
                        "stepped target DSCR schedule must be non-empty".into(),
                    ));
                }
                for (date, dscr) in schedule {
                    if !dscr.is_finite() || *dscr <= 0.0 {
                        return Err(Error::Validation(format!(
                            "target DSCR on {date} must be finite and strictly positive; got {dscr}"
                        )));
                    }
                }
                if schedule.windows(2).any(|w| w[0].0 >= w[1].0) {
                    return Err(Error::Validation(
                        "stepped target DSCR schedule dates must be strictly increasing".into(),
                    ));
                }
                Ok(())
            }
        }
    }

    /// Resolve the active target DSCR for a period ending on `date`.
    ///
    /// # Arguments
    ///
    /// * `date` - Period accrual end date.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `date` precedes the first step in a
    /// [`Self::Stepped`] schedule.
    pub fn at(&self, date: Date) -> Result<f64> {
        match self {
            Self::Constant { dscr } => Ok(*dscr),
            Self::Stepped { schedule } => {
                let idx = schedule.partition_point(|(effective, _)| *effective <= date);
                idx.checked_sub(1).map(|i| schedule[i].1).ok_or_else(|| {
                    Error::Validation(format!(
                        "no target DSCR step is effective on or before {date}"
                    ))
                })
            }
        }
    }
}

/// How caller-supplied CFADS observations align to coupon / debt-service periods.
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
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CfadsAlignment {
    /// Require one CFADS entry matching each coupon accrual end date (1-to-1).
    #[default]
    Exact,
    /// Sum all CFADS entries falling in `(accrual_start, accrual_end]` for each
    /// debt-service period (supports higher-frequency cashflow forecasts).
    AggregateByPeriod,
}

/// Additional sizing and amortization constraints on DSCR debt sculpting.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SculptingConstraints {
    /// Optional interest-only grace end date; periods with `accrual_end <= grace_end`
    /// have zero scheduled principal repayment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub grace_end: Option<Date>,
    /// Optional target residual balloon principal at maturity (defaults to zero).
    /// Capitalized interest keeps 12 decimal places, so when the last periods
    /// pay no cash the closing balance can miss the target in the last places.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_balloon: Option<Money>,
    /// Optional maximum debt size (e.g., leverage or LTV cap). When binding,
    /// target DSCR is scaled up uniformly so the smaller loan still amortizes
    /// cleanly to `target_balloon`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_debt: Option<Money>,
    /// Optional minimum Loan Life Coverage Ratio (`PV(CFADS) / sized_principal >= min_llcr`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_llcr: Option<f64>,
    /// Optional discount curve identifier for discounting CFADS in LLCR sizing.
    /// When omitted, CFADS is discounted at the debt's own period interest+fee factors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llcr_discount_curve_id: Option<CurveId>,
    /// Enforce non-negative scheduled principal (`P_i >= 0`) in every period
    /// (default `true`). When `true`, CFADS dips clamp debt capacity so neither
    /// negative amortization nor a DSCR breach occurs. Set to `false` to capitalize
    /// unpaid coupon interest as PIK during amortization. Fees, and interest in
    /// the grace period, remain payable in cash and limit the debt size.
    #[serde(default = "default_true")]
    pub non_negative_principal: bool,
}

impl Default for SculptingConstraints {
    fn default() -> Self {
        Self {
            grace_end: None,
            target_balloon: None,
            max_debt: None,
            min_llcr: None,
            llcr_discount_curve_id: None,
            non_negative_principal: true,
        }
    }
}

/// Complete input specification for [`super::sculpt_debt`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SculptingRequest {
    /// Loan origination / issue date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Loan maturity date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Currency of CFADS, debt principal, and emitted cashflows.
    pub currency: Currency,
    /// Forecast Cash Flow Available for Debt Service (`(date, amount)` pairs) in `currency`.
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
    pub cfads: Vec<(Date, Money)>,
    /// How `cfads` dates map onto debt-service coupon boundaries. Defaults to [`CfadsAlignment::Exact`].
    #[serde(default)]
    pub cfads_alignment: CfadsAlignment,
    /// Target DSCR profile (constant or stepped by effective date).
    pub target_dscr: TargetDscrSpec,
    /// Debt coupon specification (fixed decimal rate or floating index + spread).
    pub rate: RateSpec,
    /// Payment frequency, day count, calendar, BDC, stub, and payment lag conventions.
    pub schedule: ScheduleParams,
    /// Optional recurring drawn-balance fee in annual basis points (`100` = 1% p.a.).
    #[serde(default, with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub periodic_fee_bp: Decimal,
    /// Optional grace period, balloon, max-debt cap, LLCR cap, and non-negative principal policy.
    #[serde(default)]
    pub constraints: SculptingConstraints,
    /// Valuation date separating historical fixings from projected forwards; required
    /// with a floating rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub as_of: Option<Date>,
}

/// Which sizing constraint determined [`SculptedDebtResult::sized_principal`].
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
#[serde(rename_all = "snake_case")]
pub enum SculptingBindingConstraint {
    /// Pure DSCR sculpting determined the debt capacity.
    Dscr,
    /// `constraints.max_debt` (e.g., leverage or LTV limit) capped the loan size.
    MaxDebt,
    /// `constraints.min_llcr` (Loan Life Coverage Ratio) capped the loan size.
    MinLlcr,
}

/// Per-period cashflow and coverage breakdown of a sculpted debt schedule.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SculptedPeriod {
    /// Period accrual start date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub accrual_start: Date,
    /// Period accrual end date (economic balance date).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub accrual_end: Date,
    /// Adjusted cash payment date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Period CFADS aligned to this debt-service period.
    pub cfads: Money,
    /// Contractual target DSCR for this period.
    pub target_dscr: f64,
    /// Realized DSCR (`cfads / total_debt_service`), or `None` if `total_debt_service == 0`.
    pub actual_dscr: Option<f64>,
    /// Effective annual coupon rate (decimal).
    pub effective_rate: f64,
    /// Accrual year fraction for the period.
    pub year_fraction: f64,
    /// Opening principal balance at period start.
    pub opening_balance: Money,
    /// Cash coupon interest for the period.
    pub interest: Money,
    /// Unpaid coupon interest added to principal as PIK, excluded from cash debt service.
    pub capitalized_interest: Money,
    /// Recurring balance-based fees for the period.
    pub fees: Money,
    /// Sculpted scheduled principal repayment (`CFKind::Amortization`).
    pub scheduled_principal: Money,
    /// Total scheduled debt service (`interest + fees + scheduled_principal`).
    pub total_debt_service: Money,
    /// Closing principal balance after capitalization and scheduled principal (before terminal balloon redemption).
    pub closing_balance: Money,
}

/// Complete output of [`super::sculpt_debt`].
///
/// Carries the sized debt capacity, binding constraint, materialized
/// [`CashFlowSchedule`], plug-and-play [`AmortizationSpec`] (`CustomPrincipal` or `Sculpted`),
/// and period-by-period DSCR diagnostics.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SculptedDebtResult {
    /// Final sized initial principal respecting all active constraints.
    pub sized_principal: Money,
    /// Pure DSCR-sculpted capacity before `max_debt` and `min_llcr` caps.
    pub unconstrained_principal: Money,
    /// Constraint that determined `sized_principal`.
    pub binding_constraint: SculptingBindingConstraint,
    /// Uniform DSCR multiplier applied when `max_debt` or `min_llcr` bound. It is
    /// the largest one that every period can meet, so interest on a balloon can
    /// keep it low. `1.0` when DSCR binds or no debt service falls due.
    pub dscr_uplift_factor: f64,
    /// Minimum realized DSCR across all periods with positive debt service.
    pub min_dscr: f64,
    /// Total CFADS divided by total scheduled debt service over the loan life.
    pub average_dscr: f64,
    /// Realized Loan Life Coverage Ratio (`PV(CFADS) / sized_principal`), if `sized_principal > 0`.
    pub llcr: Option<f64>,
    /// Dated repayments for rebuilding the schedule. [`AmortizationSpec::Sculpted`]
    /// retains negative installments when unpaid interest was capitalized.
    pub amortization: AmortizationSpec,
    /// Materialized and validated [`CashFlowSchedule`] matching `sized_principal` and `amortization`.
    pub schedule: CashFlowSchedule,
    /// Per-period sculpted balances, debt service, and realized coverage ratios.
    pub periods: Vec<SculptedPeriod>,
}

impl SculptedDebtResult {
    /// Export [`Self::periods`] as a columnar [`TableEnvelope`] for Arrow,
    /// pandas, and Polars consumers.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table assembly fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let periods = &self.periods;
        let dates = |get: fn(&SculptedPeriod) -> Date| {
            TableColumnData::Date(periods.iter().map(get).collect())
        };
        let floats = |get: fn(&SculptedPeriod) -> f64| {
            TableColumnData::Float64(periods.iter().map(get).collect())
        };
        let columns = vec![
            TableColumn::new("accrual_start", dates(|p| p.accrual_start)),
            TableColumn::new("accrual_end", dates(|p| p.accrual_end)),
            TableColumn::new("payment_date", dates(|p| p.payment_date)),
            TableColumn::new("cfads", floats(|p| p.cfads.amount())),
            TableColumn::new("target_dscr", floats(|p| p.target_dscr)),
            TableColumn::new(
                "actual_dscr",
                TableColumnData::NullableFloat64(periods.iter().map(|p| p.actual_dscr).collect()),
            ),
            TableColumn::new("effective_rate", floats(|p| p.effective_rate)),
            TableColumn::new("year_fraction", floats(|p| p.year_fraction)),
            TableColumn::new("opening_balance", floats(|p| p.opening_balance.amount())),
            TableColumn::new("interest", floats(|p| p.interest.amount())),
            TableColumn::new(
                "capitalized_interest",
                floats(|p| p.capitalized_interest.amount()),
            ),
            TableColumn::new("fees", floats(|p| p.fees.amount())),
            TableColumn::new(
                "scheduled_principal",
                floats(|p| p.scheduled_principal.amount()),
            ),
            TableColumn::new(
                "total_debt_service",
                floats(|p| p.total_debt_service.amount()),
            ),
            TableColumn::new("closing_balance", floats(|p| p.closing_balance.amount())),
            TableColumn::new(
                "currency",
                TableColumnData::String(
                    periods
                        .iter()
                        .map(|p| p.opening_balance.currency().code().to_owned())
                        .collect(),
                ),
            ),
        ];
        TableEnvelope::new(columns, Default::default())
    }
}
