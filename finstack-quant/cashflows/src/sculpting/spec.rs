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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")
        )]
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
            Self::Stepped { schedule } => schedule
                .iter()
                .rev()
                .find(|(effective, _)| *effective <= date)
                .map(|(_, dscr)| *dscr)
                .ok_or_else(|| {
                    Error::Validation(format!(
                        "no target DSCR step is effective on or before {date}"
                    ))
                }),
        }
    }
}

/// How caller-supplied CFADS observations align to coupon / debt-service periods.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SculptingConstraints {
    /// Optional interest-only grace end date; periods with `accrual_end <= grace_end`
    /// have zero scheduled principal repayment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub grace_end: Option<Date>,
    /// Optional target residual balloon principal at maturity (defaults to zero).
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
    /// negative amortization nor a DSCR breach occurs.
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SculptingRequest {
    /// Loan origination / issue date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub issue_date: Date,
    /// Loan maturity date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Currency of CFADS, debt principal, and emitted cashflows.
    pub currency: Currency,
    /// Forecast Cash Flow Available for Debt Service (`(date, amount)` pairs) in `currency`.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")
    )]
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
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub periodic_fee_bp: Decimal,
    /// Optional grace period, balloon, max-debt cap, LLCR cap, and non-negative principal policy.
    #[serde(default)]
    pub constraints: SculptingConstraints,
    /// Optional valuation cutoff date separating historical fixings from projected forwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub as_of: Option<Date>,
}

/// Which sizing constraint determined [`SculptedDebtResult::sized_principal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SculptedPeriod {
    /// Period accrual start date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub accrual_start: Date,
    /// Period accrual end date (economic balance date).
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub accrual_end: Date,
    /// Adjusted cash payment date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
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
    /// Recurring balance-based fees for the period.
    pub fees: Money,
    /// Sculpted scheduled principal repayment (`CFKind::Amortization`).
    pub scheduled_principal: Money,
    /// Total scheduled debt service (`interest + fees + scheduled_principal`).
    pub total_debt_service: Money,
    /// Closing principal balance after scheduled principal (before terminal balloon redemption).
    pub closing_balance: Money,
}

/// Complete output of [`super::sculpt_debt`].
///
/// Carries the sized debt capacity, binding constraint, materialized
/// [`CashFlowSchedule`], plug-and-play [`AmortizationSpec`] (`CustomPrincipal`),
/// and period-by-period DSCR diagnostics.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SculptedDebtResult {
    /// Final sized initial principal respecting all active constraints.
    pub sized_principal: Money,
    /// Pure DSCR-sculpted capacity before `max_debt` and `min_llcr` caps.
    pub unconstrained_principal: Money,
    /// Constraint that determined `sized_principal`.
    pub binding_constraint: SculptingBindingConstraint,
    /// Uniform DSCR multiplier applied when `max_debt` or `min_llcr` bound (`1.0` when DSCR binds).
    pub dscr_uplift_factor: f64,
    /// Minimum realized DSCR across all periods with positive debt service.
    pub min_dscr: f64,
    /// Total CFADS divided by total scheduled debt service over the loan life.
    pub average_dscr: f64,
    /// Realized Loan Life Coverage Ratio (`PV(CFADS) / sized_principal`), if `sized_principal > 0`.
    pub llcr: Option<f64>,
    /// Ready-to-use [`AmortizationSpec::CustomPrincipal`] pluggable into `TermLoan`, `Bond`, or `CashFlowBuilder`.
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
        let columns = vec![
            TableColumn::new(
                "accrual_start",
                TableColumnData::Date(self.periods.iter().map(|p| p.accrual_start).collect()),
            ),
            TableColumn::new(
                "accrual_end",
                TableColumnData::Date(self.periods.iter().map(|p| p.accrual_end).collect()),
            ),
            TableColumn::new(
                "payment_date",
                TableColumnData::Date(self.periods.iter().map(|p| p.payment_date).collect()),
            ),
            TableColumn::new(
                "cfads",
                TableColumnData::Float64(self.periods.iter().map(|p| p.cfads.amount()).collect()),
            ),
            TableColumn::new(
                "target_dscr",
                TableColumnData::Float64(self.periods.iter().map(|p| p.target_dscr).collect()),
            ),
            TableColumn::new(
                "actual_dscr",
                TableColumnData::NullableFloat64(
                    self.periods.iter().map(|p| p.actual_dscr).collect(),
                ),
            ),
            TableColumn::new(
                "effective_rate",
                TableColumnData::Float64(self.periods.iter().map(|p| p.effective_rate).collect()),
            ),
            TableColumn::new(
                "year_fraction",
                TableColumnData::Float64(self.periods.iter().map(|p| p.year_fraction).collect()),
            ),
            TableColumn::new(
                "opening_balance",
                TableColumnData::Float64(
                    self.periods
                        .iter()
                        .map(|p| p.opening_balance.amount())
                        .collect(),
                ),
            ),
            TableColumn::new(
                "interest",
                TableColumnData::Float64(
                    self.periods.iter().map(|p| p.interest.amount()).collect(),
                ),
            ),
            TableColumn::new(
                "fees",
                TableColumnData::Float64(self.periods.iter().map(|p| p.fees.amount()).collect()),
            ),
            TableColumn::new(
                "scheduled_principal",
                TableColumnData::Float64(
                    self.periods
                        .iter()
                        .map(|p| p.scheduled_principal.amount())
                        .collect(),
                ),
            ),
            TableColumn::new(
                "total_debt_service",
                TableColumnData::Float64(
                    self.periods
                        .iter()
                        .map(|p| p.total_debt_service.amount())
                        .collect(),
                ),
            ),
            TableColumn::new(
                "closing_balance",
                TableColumnData::Float64(
                    self.periods
                        .iter()
                        .map(|p| p.closing_balance.amount())
                        .collect(),
                ),
            ),
            TableColumn::new(
                "currency",
                TableColumnData::String(
                    self.periods
                        .iter()
                        .map(|p| p.opening_balance.currency().to_string())
                        .collect(),
                ),
            ),
        ];
        TableEnvelope::new(columns, Default::default())
    }
}
