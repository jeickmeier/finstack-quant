//! Debt stack by seniority: balances, leverage, cash/total coverage, liquidity,
//! rate profile, multi-currency FX consolidation, and contractual/scheduled
//! maturity walls from an evaluated capital structure.

use std::collections::{BTreeMap, HashMap, HashSet};

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, Period, PeriodId};
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_statements::capital_structure::{CapitalStructureCashflows, FxConversionRecord};
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::{FinancialModelSpec, FinancialStatementInstrument};
use finstack_quant_statements::{Error, Result};

use crate::analysis::units::{finite_ratio, require_currency};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::instruments::rates::cap_floor::RateOptionType;
use serde::{Deserialize, Serialize};

/// Rate structure classification of a debt tranche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DebtRateKind {
    /// Fixed coupon or step-up fixed schedule.
    Fixed,
    /// Floating benchmark index plus spread.
    Floating,
}

impl DebtRateKind {
    /// Wire name of the rate kind (`fixed` or `floating`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Floating => "floating",
        }
    }
}

/// Fixed, floating, and interest-rate-hedged composition of the debt stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DebtRateMix {
    /// Total reporting-currency balance of fixed-rate debt tranches.
    pub fixed_debt: Money,
    /// Total reporting-currency balance of floating-rate debt tranches.
    pub floating_debt: Money,
    /// Active pay-fixed swap and interest-rate cap notional in the reporting
    /// currency as of the reporting period close.
    pub hedged_notional: Money,
    /// `(fixed_debt + min(floating_debt, hedged_notional)) / total_debt` as a
    /// decimal in `[0, 1]`; `None` when `total_debt` is not positive.
    pub fixed_and_hedged_share: Option<f64>,
}

/// Off-instrument debt-like, lease, or preferred claim sourced from statement
/// nodes and included alongside modeled debt instruments in
/// [`capital_structure_summary`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapitalStructureAdjustment {
    /// Unique identifier for this claim in the capital structure table.
    pub id: String,
    /// Claim classification (`operating_lease`, `finance_lease`,
    /// `preferred_equity`, or `other_debt_like`).
    pub kind: DebtInstrumentKind,
    /// Seniority rank (`0` is most senior).
    pub rank: u32,
    /// Optional payment-class label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_class: Option<String>,
    /// Statement node holding the claim's period-end balance.
    pub balance_node: String,
    /// Optional statement node holding single-period interest, lease-interest,
    /// or preferred-dividend expense (summed over the LTM window). When `None`,
    /// the claim contributes zero interest to coverage ratios.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interest_node: Option<String>,
    /// Optional final contractual maturity date (`None` for perpetual preferred
    /// or unscheduled obligations).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub maturity: Option<Date>,
    /// Optional interest-rate classification (`fixed` or `floating`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_kind: Option<DebtRateKind>,
}

/// Request for [`capital_structure_summary`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapitalStructureSummaryConfig {
    /// Reporting period: balances are read at it and the LTM window ends at it.
    pub period: PeriodId,
    /// Statement node holding EBITDA for each single period (not already
    /// trailing). Never inferred from a conventional name.
    pub ebitda_node: String,
    /// Statement node holding the cash balance at the end of each period.
    /// Omitted, the summary has no cash, net debt, net leverage, or total liquidity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_node: Option<String>,
    /// Optional statement node holding single-period capital expenditures
    /// (positive cash outflow) for `(LTM EBITDA - LTM CapEx) / LTM Cash Interest`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capex_node: Option<String>,
    /// Optional reporting currency for consolidating multi-currency tranches
    /// using the evaluated run's `cs_cashflows.fx_conversions`. Defaults to
    /// `cs_cashflows.reporting_currency` when set, or the single shared tranche
    /// currency when all tranches match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reporting_currency: Option<Currency>,
    /// Optional debt-like, lease, or preferred claims read from statement nodes
    /// and merged into the ordered debt stack by `rank`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_claims: Vec<CapitalStructureAdjustment>,
}

impl CapitalStructureSummaryConfig {
    /// Construct a minimal summary configuration with only the required period
    /// and EBITDA node.
    ///
    /// # Arguments
    ///
    /// * `period` - Reporting period at which balances are read and the LTM window ends.
    /// * `ebitda_node` - Statement node holding single-period EBITDA.
    #[must_use]
    pub fn new(period: PeriodId, ebitda_node: impl Into<String>) -> Self {
        Self {
            period,
            ebitda_node: ebitda_node.into(),
            cash_node: None,
            capex_node: None,
            reporting_currency: None,
            other_claims: Vec::new(),
        }
    }
}

/// Instrument or claim type of a tranche in the debt stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DebtInstrumentKind {
    /// Corporate or government bond.
    Bond,
    /// Convertible bond, counted as debt at its balance.
    ConvertibleBond,
    /// Term loan.
    TermLoan,
    /// Revolving credit facility, counted at its drawn balance.
    RevolvingCredit,
    /// Operating lease liability (ASC 842 / IFRS 16), sourced from statement nodes.
    OperatingLease,
    /// Finance / capital lease liability, sourced from statement nodes.
    FinanceLease,
    /// Debt-like or mandatorily redeemable preferred equity, sourced from statement nodes.
    PreferredEquity,
    /// Other debt-like obligation (e.g., pension deficit, factoring, seller note).
    OtherDebtLike,
}

impl DebtInstrumentKind {
    /// Wire name of the kind, matching its serde spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bond => "bond",
            Self::ConvertibleBond => "convertible_bond",
            Self::TermLoan => "term_loan",
            Self::RevolvingCredit => "revolving_credit",
            Self::OperatingLease => "operating_lease",
            Self::FinanceLease => "finance_lease",
            Self::PreferredEquity => "preferred_equity",
            Self::OtherDebtLike => "other_debt_like",
        }
    }

    /// Whether this kind represents an off-instrument statement claim accepted
    /// in [`CapitalStructureSummaryConfig::other_claims`].
    #[must_use]
    pub const fn is_other_claim(self) -> bool {
        matches!(
            self,
            Self::OperatingLease | Self::FinanceLease | Self::PreferredEquity | Self::OtherDebtLike
        )
    }
}

/// One debt instrument or debt-like claim's row in a [`CapitalStructureSummary`].
///
/// Tranches in one payment class are pari passu, so the figures "through this
/// class" are the same on every tranche of the class: they count the whole
/// class and every class senior to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapitalStructureTranche {
    /// Instrument or claim identifier in the capital structure.
    pub id: String,
    /// Instrument or claim type.
    pub kind: DebtInstrumentKind,
    /// Seniority rank of the payment class; `0` is most senior. Every tranche
    /// has rank `0` when the waterfall declares no payment classes.
    pub rank: u32,
    /// Identifier of the payment class; `None` when the waterfall declares no
    /// payment classes.
    pub payment_class: Option<String>,
    /// Debt balance at the end of the reporting period in the tranche's native
    /// currency. For a revolver this is the drawn balance, not the commitment.
    pub native_balance: Money,
    /// Debt balance at the end of the reporting period in the summary's
    /// reporting currency (`summary.currency`).
    pub balance: Money,
    /// `balance` over total debt as a decimal (`0.25` means 25%); `None` when
    /// total debt is not positive.
    pub share_of_debt: Option<f64>,
    /// Final contractual maturity of the instrument (`None` for perpetual
    /// preferred equity or unscheduled claims).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub maturity: Option<Date>,
    /// Total reporting-currency balance of this payment class and every class
    /// senior to it.
    pub cumulative_debt: Money,
    /// `cumulative_debt` over LTM EBITDA, in turns (`3.5` means 3.5x); `None`
    /// when LTM EBITDA is partial or not positive.
    pub leverage: Option<f64>,
    /// `(cumulative_debt - cash)` over LTM EBITDA, in turns; `None` without a
    /// `cash_node` or when LTM EBITDA is partial or not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_leverage: Option<f64>,
    /// LTM EBITDA over the LTM total (cash plus PIK) interest of this class and
    /// every class senior to it, in turns; `None` when LTM EBITDA is partial or
    /// not positive, or that interest is unavailable or not positive.
    pub interest_coverage: Option<f64>,
    /// LTM EBITDA over the LTM cash interest (excluding PIK) of this class and
    /// every class senior to it, in turns; `None` when LTM EBITDA is partial or
    /// not positive, or cumulative cash interest is unavailable or not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash_interest_coverage: Option<f64>,
    /// This tranche's cash plus PIK interest expense summed over the LTM window
    /// in the reporting currency; `None` when the window is short or the
    /// instrument has no cashflows in one of its periods.
    pub ltm_interest: Option<Money>,
    /// This tranche's cash interest expense summed over the LTM window in the
    /// reporting currency; `None` when `ltm_interest` is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ltm_cash_interest: Option<Money>,
    /// This tranche's PIK interest expense summed over the LTM window in the
    /// reporting currency; `None` when `ltm_interest` is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ltm_pik_interest: Option<Money>,
    /// Revolving-credit total commitment at the reporting period in the
    /// reporting currency (`None` for non-revolvers or when unpopulated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commitment: Option<Money>,
    /// Revolving-credit letters of credit outstanding at the reporting period
    /// in the reporting currency (`None` for non-revolvers or when unpopulated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lc_outstanding: Option<Money>,
    /// Revolving-credit undrawn cash availability at the reporting period in
    /// the reporting currency (`None` for non-revolvers or when unpopulated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undrawn_capacity: Option<Money>,
    /// Revolving-credit utilization `(balance + lc_outstanding) / commitment`
    /// as a decimal (`0.40` means 40%); `None` when `commitment` is absent or
    /// not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utilization: Option<f64>,
    /// Fixed vs. floating coupon classification of the tranche.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_kind: Option<DebtRateKind>,
    /// Realized annual effective cost of debt (`ltm_interest / balance`) as a
    /// decimal (`0.065` means 6.5%); `None` when `ltm_interest` is unavailable
    /// or `balance` is not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_rate: Option<f64>,
}

/// Outstanding or scheduled principal falling due in one calendar year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MaturityWallBucket {
    /// Calendar year of the principal due in this bucket.
    pub year: i32,
    /// Reporting-currency principal amount falling due in `year`.
    pub amount: Money,
    /// `amount` over total debt as a decimal; `None` when total debt is not
    /// positive.
    pub share_of_debt: Option<f64>,
}

/// Debt stack by seniority at one period. Returned by
/// [`capital_structure_summary`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapitalStructureSummary {
    /// Reporting period.
    pub as_of: PeriodId,
    /// Reporting currency every consolidated figure is expressed in.
    pub currency: Currency,
    /// Sum of reporting-currency tranche balances at the reporting period.
    pub total_debt: Money,
    /// Cash balance at the reporting period; `None` without a `cash_node`.
    pub cash: Option<Money>,
    /// `total_debt` less `cash`; `None` without a `cash_node`. Negative when
    /// cash exceeds debt.
    pub net_debt: Option<Money>,
    /// Sum of revolving-credit commitments at the reporting period (zero when
    /// no revolver commitments are present).
    pub total_commitment: Money,
    /// Sum of revolving-credit undrawn availability at the reporting period
    /// (zero when no revolver availability is present).
    pub total_undrawn_capacity: Money,
    /// `cash + total_undrawn_capacity` at the reporting period; `None` without
    /// a `cash_node`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_liquidity: Option<Money>,
    /// EBITDA summed over the LTM window; `None` when the window is short. It
    /// is reported when zero or negative, though the ratios are then `None`.
    pub ltm_ebitda: Option<Money>,
    /// Periods a full LTM window holds: 4 for quarters, 12 for months, and for a
    /// daily model the model's days in the trailing twelve months plus any
    /// calendar days of that year before the model's first day.
    pub ltm_periods_required: u32,
    /// Periods of the window that are in the model and hold an EBITDA value.
    pub ltm_periods_found: u32,
    /// `total_debt` over LTM EBITDA, in turns; `None` when LTM EBITDA is
    /// partial or not positive.
    pub total_leverage: Option<f64>,
    /// `net_debt` over LTM EBITDA, in turns; `None` without a `cash_node` or
    /// when LTM EBITDA is partial or not positive. Negative when cash exceeds
    /// debt.
    pub net_leverage: Option<f64>,
    /// LTM EBITDA over the LTM total (cash plus PIK) interest of every tranche,
    /// in turns; `None` when LTM EBITDA is partial or not positive, or that
    /// interest is unavailable or not positive.
    pub total_coverage: Option<f64>,
    /// LTM EBITDA over the LTM cash interest (excluding PIK) of every tranche,
    /// in turns; `None` when LTM EBITDA is partial or not positive, or cash
    /// interest is unavailable or not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_cash_coverage: Option<f64>,
    /// `(LTM EBITDA - LTM CapEx)` over LTM cash interest of every tranche, in
    /// turns; `None` without `capex_node`, when the LTM window is short, or
    /// when cash interest is unavailable or not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ebitda_less_capex_coverage: Option<f64>,
    /// Balance-weighted average remaining maturity in years (`ACT/365.25`)
    /// across positive-balance tranches with a contractual maturity date; `None`
    /// when no dated positive-balance debt exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weighted_average_maturity_years: Option<f64>,
    /// Balance-weighted average effective annual cost of debt across
    /// positive-balance tranches (decimal); `None` when any positive-balance
    /// tranche lacks an LTM effective rate or total debt is not positive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weighted_average_cost_of_debt: Option<f64>,
    /// Fixed vs. floating debt composition and active interest-rate hedge
    /// coverage at the reporting period close.
    pub rate_mix: DebtRateMix,
    /// Scheduled principal (amortization plus bullet maturities) falling due
    /// within 12 calendar months of the reporting period close (including any
    /// past-due balances).
    pub near_term_maturities_12m: Money,
    /// Scheduled principal (amortization plus bullet maturities) falling due
    /// within 24 calendar months of the reporting period close (including any
    /// past-due balances).
    pub near_term_maturities_24m: Money,
    /// Tranches by rank, then model declaration order (with `other_claims`
    /// appended after instruments of the same rank).
    pub tranches: Vec<CapitalStructureTranche>,
    /// Non-zero balances by calendar year of final contractual maturity,
    /// ascending. Uses the balance at the reporting period and ignores any
    /// scheduled amortization after it; omits perpetual/undated claims.
    pub maturity_wall: Vec<MaturityWallBucket>,
    /// Amortization-aware principal maturity wall combining future model
    /// `scheduled_principal_due` payments with unamortized bullet residuals at
    /// final contractual maturity, grouped by calendar year ascending.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scheduled_maturity_wall: Vec<MaturityWallBucket>,
    /// Audited FX conversions from `cs_cashflows.fx_conversions` applied at the
    /// reporting period to convert foreign-currency tranches or hedges into
    /// `currency`. Empty for single-currency stacks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx_conversions: Vec<FxConversionRecord>,
}

impl CapitalStructureSummary {
    /// Export one row per tranche, in [`tranches`](Self::tranches) order, as a
    /// [`TableEnvelope`].
    ///
    /// Columns: `id`, `kind`, `rank`, `payment_class`, `native_currency`,
    /// `native_balance`, `balance`, `share_of_debt`, `maturity`, `rate_kind`,
    /// `effective_rate`, `cumulative_debt`, `leverage`, `net_leverage`,
    /// `interest_coverage`, `cash_interest_coverage`, `ltm_interest`,
    /// `ltm_cash_interest`, `ltm_pik_interest`, `commitment`, `lc_outstanding`,
    /// `undrawn_capacity`, and `utilization`. Reporting amounts are in
    /// [`currency`](Self::currency). The columns remain when there are no
    /// tranches.
    #[must_use]
    pub fn to_table(&self) -> TableEnvelope {
        let rows = &self.tranches;
        let nullable = |f: fn(&CapitalStructureTranche) -> Option<f64>| {
            TableColumnData::NullableFloat64(rows.iter().map(f).collect())
        };
        TableEnvelope {
            row_count: rows.len(),
            columns: vec![
                TableColumn::new(
                    "id",
                    TableColumnData::String(rows.iter().map(|t| t.id.clone()).collect()),
                ),
                TableColumn::new(
                    "kind",
                    TableColumnData::String(
                        rows.iter().map(|t| t.kind.as_str().to_string()).collect(),
                    ),
                ),
                TableColumn::new(
                    "rank",
                    TableColumnData::Int64(rows.iter().map(|t| i64::from(t.rank)).collect()),
                ),
                TableColumn::new(
                    "payment_class",
                    TableColumnData::NullableString(
                        rows.iter().map(|t| t.payment_class.clone()).collect(),
                    ),
                ),
                TableColumn::new(
                    "native_currency",
                    TableColumnData::String(
                        rows.iter()
                            .map(|t| t.native_balance.currency().to_string())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "native_balance",
                    TableColumnData::Float64(
                        rows.iter().map(|t| t.native_balance.amount()).collect(),
                    ),
                ),
                TableColumn::new(
                    "balance",
                    TableColumnData::Float64(rows.iter().map(|t| t.balance.amount()).collect()),
                ),
                TableColumn::new("share_of_debt", nullable(|t| t.share_of_debt)),
                TableColumn::new(
                    "maturity",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|t| t.maturity.map(|d| d.to_string()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "rate_kind",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|t| t.rate_kind.map(|rk| rk.as_str().to_string()))
                            .collect(),
                    ),
                ),
                TableColumn::new("effective_rate", nullable(|t| t.effective_rate)),
                TableColumn::new(
                    "cumulative_debt",
                    TableColumnData::Float64(
                        rows.iter().map(|t| t.cumulative_debt.amount()).collect(),
                    ),
                ),
                TableColumn::new("leverage", nullable(|t| t.leverage)),
                TableColumn::new("net_leverage", nullable(|t| t.net_leverage)),
                TableColumn::new("interest_coverage", nullable(|t| t.interest_coverage)),
                TableColumn::new(
                    "cash_interest_coverage",
                    nullable(|t| t.cash_interest_coverage),
                ),
                TableColumn::new(
                    "ltm_interest",
                    nullable(|t| t.ltm_interest.map(|interest| interest.amount())),
                ),
                TableColumn::new(
                    "ltm_cash_interest",
                    nullable(|t| t.ltm_cash_interest.map(|interest| interest.amount())),
                ),
                TableColumn::new(
                    "ltm_pik_interest",
                    nullable(|t| t.ltm_pik_interest.map(|interest| interest.amount())),
                ),
                TableColumn::new("commitment", nullable(|t| t.commitment.map(|m| m.amount()))),
                TableColumn::new(
                    "lc_outstanding",
                    nullable(|t| t.lc_outstanding.map(|m| m.amount())),
                ),
                TableColumn::new(
                    "undrawn_capacity",
                    nullable(|t| t.undrawn_capacity.map(|m| m.amount())),
                ),
                TableColumn::new("utilization", nullable(|t| t.utilization)),
            ],
            metadata: Default::default(),
        }
    }
}

/// Source backing one row of the ordered debt stack.
enum StackSource<'a> {
    Instrument,
    OtherClaim {
        balance_node: &'a str,
        interest_node: Option<&'a str>,
    },
}

/// One tranche's contract terms and seniority, before reading cashflows.
struct StackEntry<'a> {
    id: &'a str,
    kind: DebtInstrumentKind,
    maturity: Option<Date>,
    rank: u32,
    payment_class: Option<&'a str>,
    rate_kind: Option<DebtRateKind>,
    source: StackSource<'a>,
}

/// Per-tranche reporting-currency interest split over the LTM window.
#[derive(Clone, Copy)]
struct TrancheLtmInterest {
    total: Money,
    cash: Money,
    pik: Money,
}

/// Per-tranche revolving-credit availability metrics in the reporting currency.
#[derive(Clone, Copy, Default)]
struct RevolverMetrics {
    commitment: Option<Money>,
    lc_outstanding: Option<Money>,
    undrawn_capacity: Option<Money>,
    utilization: Option<f64>,
}

/// Per-tranche gathered financial inputs before class-level aggregation.
struct GatheredTranche<'a> {
    entry: &'a StackEntry<'a>,
    native_balance: Money,
    balance: Money,
    interest: Option<TrancheLtmInterest>,
    revolver: RevolverMetrics,
}

/// Summarize the debt stack by seniority at one period.
///
/// Only bonds, convertible bonds, term loans, revolvers, and any configured
/// [`CapitalStructureSummaryConfig::other_claims`] enter the debt stack; swaps,
/// cap/floors, and swaptions are excluded from debt balances and interest
/// (active pay-fixed swaps and interest-rate caps are measured separately in
/// [`CapitalStructureSummary::rate_mix`]). Seniority is the rank of the
/// waterfall's payment classes. A model with no waterfall or no payment classes
/// has one implicit class: every instrument has rank `0` and no class id.
///
/// Multi-currency stacks are consolidated into `config.reporting_currency` (or
/// `cs_cashflows.reporting_currency`) using only the audited rates recorded in
/// `cs_cashflows.fx_conversions`. Mixed currencies without a matching FX
/// conversion record return [`Error::InvalidInput`] (no implicit FX is ever
/// applied).
///
/// LTM EBITDA, LTM CapEx, and LTM interest sum the twelve calendar months of
/// model periods ending at `period` given by
/// [`ltm_window`](finstack_quant_core::dates::ltm_window), the slots `ttm()`
/// reads in a formula: 4 quarters or 12 months, and on a daily model every
/// calendar day of the trailing year. An incomplete window is never annualized
/// or partially summed: LTM EBITDA and every ratio are `None`, and
/// [`CapitalStructureSummary::ltm_periods_found`] reports how many slots held.
/// Zero or negative LTM EBITDA also produces `None` ratios.
///
/// # Arguments
///
/// * `results` - Evaluated statement results holding `cs_cashflows` and all
///   configured statement nodes (`ebitda_node`, optional `cash_node`, optional
///   `capex_node`, and any `other_claims` balance/interest nodes).
/// * `model` - Model whose `capital_structure` supplies instruments,
///   declaration order, hedges, and payment classes, and whose `periods` bound
///   the LTM window and scheduled maturity wall.
/// * `config` - Reporting period, statement nodes, optional reporting currency,
///   and optional off-instrument debt-like claims.
///
/// # Returns
///
/// The summary with tranches ordered by rank and declaration order, class-level
/// gross/net leverage and total/cash coverage, revolver liquidity, WAM, WACD,
/// rate mix, near-term maturities, both contractual and amortization-aware
/// maturity walls, and applied FX conversions.
///
/// # Errors
///
/// Returns [`Error::InvalidInput`] when the model has no capital structure or
/// no debt instruments once hedges are excluded; an instrument is neither one
/// of the debt kinds nor a hedge; `cs_cashflows` is absent; `period` is not in
/// the model; a configured node is absent or non-finite; an instrument has no
/// cashflows at `period` or is in no class while payment classes are declared;
/// an `other_claims` entry has an invalid kind or duplicate id; or foreign
/// currency conversion is needed without a matching record in
/// `cs_cashflows.fx_conversions`.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{PeriodId, StubKind};
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
/// use finstack_quant_statements::builder::ModelBuilder;
/// use finstack_quant_statements::capital_structure::{
///     CapitalStructureCashflows, CashflowBreakdown,
/// };
/// use finstack_quant_statements::types::FinancialStatementInstrument;
/// use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
/// use finstack_quant_statements::evaluator::{ResultCell, StatementResult};
/// use finstack_quant_statements_analytics::analysis::{
///     capital_structure_summary, CapitalStructureSummaryConfig,
/// };
/// use time::macros::date;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut builder = ModelBuilder::new("borrower");
/// builder.periods("2025Q1..2025Q4", None)?;
/// let bond = Bond::fixed(
///     InstrumentId::new("SENIOR"),
///     Money::new(1_000.0, Currency::USD)?,
///     Rate::from_decimal(0.05)?,
///     date!(2025 - 01 - 01),
///     date!(2030 - 01 - 01),
///     StubKind::ShortFront,
///     CurveId::new("USD-OIS"),
/// )?;
/// builder.add_debt("SENIOR", FinancialStatementInstrument::Bond(bond));
/// let model = builder.build()?;
///
/// let quarters = (1..=4)
///     .map(|quarter| PeriodId::quarter(2025, quarter))
///     .collect::<Result<Vec<_>, _>>()?;
/// let row = CashflowBreakdown {
///     interest_expense_cash: Money::new(12.5, Currency::USD)?,
///     debt_balance: Money::new(1_000.0, Currency::USD)?,
///     ..CashflowBreakdown::with_currency(Currency::USD)
/// };
/// let mut cashflows = CapitalStructureCashflows::new();
/// cashflows.by_instrument.insert(
///     "SENIOR".to_string(),
///     quarters.iter().map(|id| (*id, row.clone())).collect(),
/// );
/// let mut results = StatementResult::new();
/// results.cs_cashflows = Some(cashflows);
/// for id in &quarters {
///     results.set_cell("ebitda", *id, ResultCell::scalar(50.0)?);
/// }
///
/// let summary = capital_structure_summary(
///     &results,
///     &model,
///     &CapitalStructureSummaryConfig::new(quarters[3], "ebitda"),
/// )?;
/// assert_eq!(summary.total_leverage, Some(5.0)); // 1,000 / (4 * 50)
/// assert_eq!(summary.total_coverage, Some(4.0)); // 200 / (4 * 12.5)
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - Coverage and leverage interpretation:
///   `docs/REFERENCES.md#tuckman-serrat-fixed-income`
pub fn capital_structure_summary(
    results: &StatementResult,
    model: &FinancialModelSpec,
    config: &CapitalStructureSummaryConfig,
) -> Result<CapitalStructureSummary> {
    let period = config.period;
    let stack = debt_stack(model, &config.other_claims)?;
    let cashflows = results.cs_cashflows.as_ref().ok_or_else(|| {
        Error::invalid_input(
            "Capital structure summary needs results with cs_cashflows; evaluate the model with \
             its capital structure",
        )
    })?;
    let period_obj = model
        .periods
        .iter()
        .find(|p| p.id == period)
        .ok_or_else(|| {
            Error::invalid_input(format!(
                "Capital structure summary period {period} is not in the model"
            ))
        })?;
    let period_close = period_obj.end.previous_day().unwrap_or(period_obj.end);

    for node in std::iter::once(&config.ebitda_node)
        .chain(&config.cash_node)
        .chain(&config.capex_node)
    {
        if !results.has_node(node) {
            return Err(Error::invalid_input(format!(
                "Capital structure summary node '{node}' is not in the results"
            )));
        }
    }
    for claim in &config.other_claims {
        if !results.has_node(&claim.balance_node) {
            return Err(Error::invalid_input(format!(
                "Capital structure summary claim '{}' balance node '{}' is not in the results",
                claim.id, claim.balance_node
            )));
        }
        if let Some(interest_node) = &claim.interest_node
            && !results.has_node(interest_node)
        {
            return Err(Error::invalid_input(format!(
                "Capital structure summary claim '{}' interest node '{}' is not in the results",
                claim.id, interest_node
            )));
        }
    }

    // Read native instrument balances first to resolve reporting currency.
    let mut first_instrument_currency: Option<Currency> = None;
    let mut instrument_balances: HashMap<&str, Money> = HashMap::new();
    for entry in &stack {
        if matches!(entry.source, StackSource::Instrument) {
            let bal = balance_at(cashflows, entry.id, period)?;
            if first_instrument_currency.is_none() {
                first_instrument_currency = Some(bal.currency());
            }
            instrument_balances.insert(entry.id, bal);
        }
    }
    let currency = config
        .reporting_currency
        .or(cashflows.reporting_currency)
        .or(first_instrument_currency)
        .ok_or_else(|| {
            Error::invalid_input("Capital structure summary could not determine reporting currency")
        })?;

    let mut applied_fx: Vec<FxConversionRecord> = Vec::new();
    let mut record_fx = |rec: FxConversionRecord| {
        if !applied_fx.iter().any(|existing| existing == &rec) {
            applied_fx.push(rec);
        }
    };

    // Resolve reporting-currency balances and revolver availability at `period`.
    let mut native_balances = Vec::with_capacity(stack.len());
    let mut converted_balances = Vec::with_capacity(stack.len());
    let mut revolver_metrics_list = Vec::with_capacity(stack.len());
    let mut total_debt = Money::zero(currency);
    let mut total_commitment = Money::zero(currency);
    let mut total_undrawn_capacity = Money::zero(currency);

    for entry in &stack {
        let (native_bal, rev_metrics) = match entry.source {
            StackSource::Instrument => {
                let bal = instrument_balances[entry.id];
                let rev = revolver_metrics_at(cashflows, entry, period, currency, &mut record_fx)?;
                (bal, rev)
            }
            StackSource::OtherClaim { balance_node, .. } => {
                let bal = node_money_at(results, balance_node, period, currency, cashflows)?;
                (bal, RevolverMetrics::default())
            }
        };
        let converted = convert_money_at(
            native_bal,
            period,
            currency,
            cashflows,
            &format!("tranche '{}'", entry.id),
            Some(&mut record_fx),
        )?;
        total_debt = total_debt.checked_add(converted)?;
        if let Some(comm) = rev_metrics.commitment {
            total_commitment = total_commitment.checked_add(comm)?;
        }
        if let Some(undrawn) = rev_metrics.undrawn_capacity {
            total_undrawn_capacity = total_undrawn_capacity.checked_add(undrawn)?;
        }
        native_balances.push(native_bal);
        converted_balances.push(converted);
        revolver_metrics_list.push(rev_metrics);
    }

    let ltm = finstack_quant_core::dates::ltm_window(period, &model.periods)
        .map_err(|error| Error::invalid_input(error.to_string()))?;
    let required = ltm.required();
    let window: Vec<PeriodId> = ltm
        .slots
        .into_iter()
        .filter(|slot| model.periods.iter().any(|p| p.id == *slot))
        .collect();
    let full_window = window.len() == required;

    let ebitda_values = node_values(results, &config.ebitda_node, &window, currency)?;
    let found = ebitda_values.len();
    let ltm_ebitda_amount = (found == required)
        .then(|| finite_sum(&ebitda_values, &config.ebitda_node))
        .transpose()?;
    let ltm_ebitda = ltm_ebitda_amount
        .map(|amount| Money::new(amount, currency))
        .transpose()?;
    // Ratios need a positive LTM EBITDA; a negative one is no multiple.
    let earnings = ltm_ebitda_amount.filter(|amount| *amount > 0.0);

    let ltm_capex_amount = match &config.capex_node {
        Some(node) if full_window => {
            let capex_values = node_values(results, node, &window, currency)?;
            (capex_values.len() == required)
                .then(|| finite_sum(&capex_values, node))
                .transpose()?
        }
        _ => None,
    };

    let cash = config
        .cash_node
        .as_deref()
        .map(|node| cash_at(results, node, period, currency))
        .transpose()?;
    let net_debt = cash
        .map(|cash| {
            total_debt
                .checked_sub(cash)
                .map_err(|error| Error::eval(error.to_string()))
        })
        .transpose()?;
    let total_liquidity = cash
        .map(|cash| {
            cash.checked_add(total_undrawn_capacity)
                .map_err(|error| Error::eval(error.to_string()))
        })
        .transpose()?;

    let interests = stack
        .iter()
        .map(|entry| {
            if !full_window {
                return Ok(None);
            }
            match entry.source {
                StackSource::Instrument => {
                    ltm_instrument_interest(cashflows, entry.id, &window, currency)
                }
                StackSource::OtherClaim { interest_node, .. } => {
                    ltm_claim_interest(results, interest_node, &window, currency, cashflows)
                }
            }
        })
        .collect::<Result<Vec<_>>>()?;

    let gathered: Vec<GatheredTranche<'_>> = stack
        .iter()
        .zip(native_balances)
        .zip(converted_balances)
        .zip(interests)
        .zip(revolver_metrics_list)
        .map(
            |((((entry, native_balance), balance), interest), revolver)| GatheredTranche {
                entry,
                native_balance,
                balance,
                interest,
                revolver,
            },
        )
        .collect();

    let mut tranches = Vec::with_capacity(stack.len());
    let mut cumulative_debt = Money::zero(currency);
    let mut cumulative_interest = Some(Money::zero(currency));
    let mut cumulative_cash_interest = Some(Money::zero(currency));

    for rank_rows in gathered.chunk_by(|a, b| a.entry.rank == b.entry.rank) {
        for item in rank_rows {
            cumulative_debt = cumulative_debt.checked_add(item.balance)?;
            cumulative_interest = match (cumulative_interest, item.interest) {
                (Some(sum), Some(int)) => Some(sum.checked_add(int.total)?),
                _ => None,
            };
            cumulative_cash_interest = match (cumulative_cash_interest, item.interest) {
                (Some(sum), Some(int)) => Some(sum.checked_add(int.cash)?),
                _ => None,
            };
        }
        let leverage = earnings
            .map(|ebitda| finite_ratio(cumulative_debt.amount(), ebitda))
            .transpose()?;
        let class_net_leverage = match (earnings, cash) {
            (Some(ebitda), Some(c)) => {
                let class_net = cumulative_debt
                    .checked_sub(c)
                    .map_err(|error| Error::eval(error.to_string()))?;
                Some(finite_ratio(class_net.amount(), ebitda)?)
            }
            _ => None,
        };
        let interest_coverage = coverage(earnings, cumulative_interest)?;
        let cash_interest_coverage = coverage(earnings, cumulative_cash_interest)?;

        for item in rank_rows {
            let effective_rate = if item.balance.amount() > 0.0 {
                item.interest
                    .map(|int| finite_ratio(int.total.amount(), item.balance.amount()))
                    .transpose()?
            } else {
                None
            };
            tranches.push(CapitalStructureTranche {
                id: item.entry.id.to_string(),
                kind: item.entry.kind,
                rank: item.entry.rank,
                payment_class: item.entry.payment_class.map(str::to_string),
                native_balance: item.native_balance,
                balance: item.balance,
                share_of_debt: share(item.balance, total_debt)?,
                maturity: item.entry.maturity,
                cumulative_debt,
                leverage,
                net_leverage: class_net_leverage,
                interest_coverage,
                cash_interest_coverage,
                ltm_interest: item.interest.map(|int| int.total),
                ltm_cash_interest: item.interest.map(|int| int.cash),
                ltm_pik_interest: item.interest.map(|int| int.pik),
                commitment: item.revolver.commitment,
                lc_outstanding: item.revolver.lc_outstanding,
                undrawn_capacity: item.revolver.undrawn_capacity,
                utilization: item.revolver.utilization,
                rate_kind: item.entry.rate_kind,
                effective_rate,
            });
        }
    }

    let total_cash_coverage = coverage(earnings, cumulative_cash_interest)?;
    let ebitda_less_capex_coverage = match (ltm_ebitda_amount, ltm_capex_amount) {
        (Some(ebitda), Some(capex)) if ebitda > 0.0 => {
            let net_cf = ebitda - capex;
            if !net_cf.is_finite() {
                return Err(Error::invalid_input(
                    "Capital structure summary: LTM EBITDA minus CapEx is non-finite",
                ));
            }
            coverage(Some(net_cf), cumulative_cash_interest)?
        }
        _ => None,
    };

    let weighted_average_maturity_years = compute_wam(&tranches, period_close)?;
    let weighted_average_cost_of_debt = compute_wacd(&tranches)?;
    let rate_mix = compute_rate_mix(
        model,
        &tranches,
        total_debt,
        &RateMixPeriodContext {
            period,
            period_close,
            currency,
            cashflows,
        },
        &mut record_fx,
    )?;
    let (scheduled_maturity_wall, near_term_maturities_12m, near_term_maturities_24m) =
        compute_scheduled_maturity_wall(
            &tranches,
            &stack,
            &model.periods,
            period_obj,
            period_close,
            cashflows,
            total_debt,
        )?;
    let maturity_wall = maturity_wall(&tranches, total_debt)?;

    Ok(CapitalStructureSummary {
        as_of: period,
        currency,
        total_debt,
        cash,
        net_debt,
        total_commitment,
        total_undrawn_capacity,
        total_liquidity,
        ltm_ebitda,
        ltm_periods_required: u32::try_from(required)
            .map_err(|_| Error::invalid_input("LTM window is too long"))?,
        ltm_periods_found: found as u32,
        total_leverage: earnings
            .map(|ebitda| finite_ratio(total_debt.amount(), ebitda))
            .transpose()?,
        net_leverage: earnings
            .zip(net_debt)
            .map(|(ebitda, net_debt)| finite_ratio(net_debt.amount(), ebitda))
            .transpose()?,
        total_coverage: coverage(earnings, cumulative_interest)?,
        total_cash_coverage,
        ebitda_less_capex_coverage,
        weighted_average_maturity_years,
        weighted_average_cost_of_debt,
        rate_mix,
        near_term_maturities_12m,
        near_term_maturities_24m,
        tranches,
        maturity_wall,
        scheduled_maturity_wall,
        fx_conversions: applied_fx,
    })
}

/// Debt instruments and off-instrument claims with their rank, ordered by rank
/// then declaration order.
fn debt_stack<'a>(
    model: &'a FinancialModelSpec,
    other_claims: &'a [CapitalStructureAdjustment],
) -> Result<Vec<StackEntry<'a>>> {
    let capital_structure = model.capital_structure.as_ref().ok_or_else(|| {
        Error::invalid_input(format!(
            "Capital structure summary: model '{}' has no capital structure",
            model.id
        ))
    })?;
    let classes = capital_structure
        .waterfall
        .as_ref()
        .map_or(&[][..], |waterfall| &waterfall.payment_classes);
    let class_of: HashMap<&str, (u32, &str)> = classes
        .iter()
        .flat_map(|class| {
            class
                .instrument_ids
                .iter()
                .map(move |id| (id.as_str(), (class.rank, class.id.as_str())))
        })
        .collect();

    let mut seen_ids: HashSet<&str> = HashSet::new();
    let mut stack =
        Vec::with_capacity(capital_structure.debt_instruments.len() + other_claims.len());
    for debt in &capital_structure.debt_instruments {
        // The enum is non-exhaustive: a later instrument kind must be classified here.
        let (kind, maturity) = match &debt.spec {
            FinancialStatementInstrument::Bond(bond) => {
                (DebtInstrumentKind::Bond, Some(bond.maturity))
            }
            FinancialStatementInstrument::ConvertibleBond(bond) => {
                (DebtInstrumentKind::ConvertibleBond, Some(bond.maturity))
            }
            FinancialStatementInstrument::TermLoan(loan) => {
                (DebtInstrumentKind::TermLoan, Some(loan.maturity))
            }
            FinancialStatementInstrument::RevolvingCredit(revolver) => {
                (DebtInstrumentKind::RevolvingCredit, Some(revolver.maturity))
            }
            FinancialStatementInstrument::InterestRateSwap(_)
            | FinancialStatementInstrument::CapFloor(_)
            | FinancialStatementInstrument::Swaption(_) => continue,
            other => {
                return Err(Error::invalid_input(format!(
                    "Capital structure summary: instrument '{}' is a '{}', which is neither \
                     debt nor a hedge",
                    debt.id,
                    InstrumentJson::from(other.clone()).type_tag()
                )));
            }
        };
        let (rank, payment_class) = if classes.is_empty() {
            (0, None)
        } else {
            let (rank, class) = class_of.get(debt.id.as_str()).ok_or_else(|| {
                Error::invalid_input(format!(
                    "Capital structure summary: instrument '{}' is in no payment class, so it \
                     has no seniority",
                    debt.id
                ))
            })?;
            (*rank, Some(*class))
        };
        let rate_kind = debt.spec.is_floating_rate().map(|floating| {
            if floating {
                DebtRateKind::Floating
            } else {
                DebtRateKind::Fixed
            }
        });
        seen_ids.insert(debt.id.as_str());
        stack.push(StackEntry {
            id: &debt.id,
            kind,
            maturity,
            rank,
            payment_class,
            rate_kind,
            source: StackSource::Instrument,
        });
    }

    for claim in other_claims {
        if claim.id.trim().is_empty() {
            return Err(Error::invalid_input(
                "Capital structure summary: `other_claims` entry has an empty id",
            ));
        }
        if !claim.kind.is_other_claim() {
            return Err(Error::invalid_input(format!(
                "Capital structure summary: `other_claims` entry '{}' uses kind '{}'; expected \
                 operating_lease, finance_lease, preferred_equity, or other_debt_like",
                claim.id,
                claim.kind.as_str()
            )));
        }
        if !seen_ids.insert(claim.id.as_str()) {
            return Err(Error::invalid_input(format!(
                "Capital structure summary: duplicate tranche id '{}'",
                claim.id
            )));
        }
        stack.push(StackEntry {
            id: &claim.id,
            kind: claim.kind,
            maturity: claim.maturity,
            rank: claim.rank,
            payment_class: claim.payment_class.as_deref(),
            rate_kind: claim.rate_kind,
            source: StackSource::OtherClaim {
                balance_node: &claim.balance_node,
                interest_node: claim.interest_node.as_deref(),
            },
        });
    }

    if stack.is_empty() {
        return Err(Error::invalid_input(format!(
            "Capital structure summary: model '{}' has no debt instruments once swaps, cap/floors \
             and swaptions are excluded",
            model.id
        )));
    }
    stack.sort_by_key(|entry| entry.rank);
    Ok(stack)
}

/// Debt balance of an instrument at the reporting period.
fn balance_at(
    cashflows: &CapitalStructureCashflows,
    instrument_id: &str,
    period: PeriodId,
) -> Result<Money> {
    cashflows
        .by_instrument
        .get(instrument_id)
        .and_then(|rows| rows.get(&period))
        .map(|row| row.debt_balance)
        .ok_or_else(|| {
            Error::invalid_input(format!(
                "Capital structure summary: instrument '{instrument_id}' has no cashflows in \
                 period {period}"
            ))
        })
}

/// Convert `amount` into `target_currency` using audited FX records in
/// `cs_cashflows.fx_conversions` for `period`. Fails with "no implicit FX"
/// if a foreign currency lacks a matching conversion record.
pub(crate) fn convert_money_at(
    amount: Money,
    period: PeriodId,
    target_currency: Currency,
    cashflows: &CapitalStructureCashflows,
    context: &str,
    mut on_record: Option<&mut dyn FnMut(FxConversionRecord)>,
) -> Result<Money> {
    if amount.currency() == target_currency {
        return Ok(amount);
    }
    let rec = cashflows
        .fx_conversions
        .get(&period)
        .and_then(|records| {
            records
                .iter()
                .find(|r| r.from == amount.currency() && r.to == target_currency)
        })
        .ok_or_else(|| {
            Error::invalid_input(format!(
                "Capital structure summary: {context} is in {} in period {period} while the \
                 reporting currency is {target_currency}; no implicit FX is applied and no \
                 matching record exists in cs_cashflows.fx_conversions",
                amount.currency()
            ))
        })?;
    if !rec.rate.is_finite() || rec.rate <= 0.0 {
        return Err(Error::invalid_input(format!(
            "Capital structure summary: FX rate {}/{} in period {period} must be positive and \
             finite, got {}",
            rec.from, rec.to, rec.rate
        )));
    }
    if let Some(callback) = on_record.as_mut() {
        callback(rec.clone());
    }
    Ok(Money::new(amount.amount() * rec.rate, target_currency)?)
}

/// Read revolver commitment, LC usage, undrawn capacity, and utilization at `period`.
fn revolver_metrics_at(
    cashflows: &CapitalStructureCashflows,
    entry: &StackEntry<'_>,
    period: PeriodId,
    target_currency: Currency,
    record_fx: &mut dyn FnMut(FxConversionRecord),
) -> Result<RevolverMetrics> {
    if entry.kind != DebtInstrumentKind::RevolvingCredit {
        return Ok(RevolverMetrics::default());
    }
    let Some(row) = cashflows
        .by_instrument
        .get(entry.id)
        .and_then(|rows| rows.get(&period))
    else {
        return Ok(RevolverMetrics::default());
    };
    let ctx = format!("revolver '{}'", entry.id);
    let commitment = row
        .commitment
        .map(|m| convert_money_at(m, period, target_currency, cashflows, &ctx, Some(record_fx)))
        .transpose()?;
    let lc_outstanding = row
        .lc_outstanding
        .map(|m| convert_money_at(m, period, target_currency, cashflows, &ctx, Some(record_fx)))
        .transpose()?;
    let undrawn_capacity = row
        .undrawn_capacity
        .map(|m| convert_money_at(m, period, target_currency, cashflows, &ctx, Some(record_fx)))
        .transpose()?;
    let drawn = convert_money_at(
        row.debt_balance,
        period,
        target_currency,
        cashflows,
        &ctx,
        Some(record_fx),
    )?;
    let utilization = match commitment {
        Some(comm) if comm.amount() > 0.0 => {
            let used = drawn
                .checked_add(lc_outstanding.unwrap_or_else(|| Money::zero(target_currency)))
                .map_err(|error| Error::eval(error.to_string()))?;
            Some(finite_ratio(used.amount(), comm.amount())?)
        }
        _ => None,
    };
    Ok(RevolverMetrics {
        commitment,
        lc_outstanding,
        undrawn_capacity,
        utilization,
    })
}

/// Read a single-period statement node as typed `Money` (preserving its native
/// currency if monetary, or tagging a scalar node with `default_currency`).
fn node_money_at(
    results: &StatementResult,
    node: &str,
    period: PeriodId,
    default_currency: Currency,
    _cashflows: &CapitalStructureCashflows,
) -> Result<Money> {
    let value = crate::cell_float(results, node, &period).ok_or_else(|| {
        Error::invalid_input(format!(
            "Capital structure summary node '{node}' has no value in period {period}"
        ))
    })?;
    if !value.is_finite() {
        return Err(Error::invalid_input(format!(
            "Capital structure summary node '{node}' is non-finite in period {period}"
        )));
    }
    match results.get_money(node, &period) {
        Some(money) => Ok(money),
        None => Ok(Money::new(value, default_currency)?),
    }
}

/// Finite values of a node across the slots that hold one, rejecting a monetary
/// node in another currency.
fn node_values(
    results: &StatementResult,
    node: &str,
    slots: &[PeriodId],
    currency: Currency,
) -> Result<Vec<f64>> {
    let mut values = Vec::with_capacity(slots.len());
    for slot in slots {
        require_currency(results, node, slot, currency)?;
        let Some(value) = crate::cell_float(results, node, slot) else {
            continue;
        };
        if !value.is_finite() {
            return Err(Error::invalid_input(format!(
                "Capital structure summary node '{node}' is non-finite in period {slot}"
            )));
        }
        values.push(value);
    }
    Ok(values)
}

/// Cash balance at the reporting period, as the node's typed amount when it has one.
fn cash_at(
    results: &StatementResult,
    node: &str,
    period: PeriodId,
    currency: Currency,
) -> Result<Money> {
    require_currency(results, node, &period, currency)?;
    let value = crate::cell_float(results, node, &period).ok_or_else(|| {
        Error::invalid_input(format!(
            "Capital structure summary cash node '{node}' has no value in period {period}"
        ))
    })?;
    if !value.is_finite() {
        return Err(Error::invalid_input(format!(
            "Capital structure summary node '{node}' is non-finite in period {period}"
        )));
    }
    match results.get_money(node, &period) {
        Some(amount) => Ok(amount),
        None => Ok(Money::new(value, currency)?),
    }
}

/// Cash, PIK, and total interest over the LTM window in `target_currency`;
/// `None` if a slot has no cashflows.
fn ltm_instrument_interest(
    cashflows: &CapitalStructureCashflows,
    instrument_id: &str,
    window: &[PeriodId],
    target_currency: Currency,
) -> Result<Option<TrancheLtmInterest>> {
    let Some(rows) = cashflows.by_instrument.get(instrument_id) else {
        return Ok(None);
    };
    let mut total_cash = Money::zero(target_currency);
    let mut total_pik = Money::zero(target_currency);
    let ctx = format!("instrument '{instrument_id}' interest");
    for &slot in window {
        let Some(row) = rows.get(&slot) else {
            return Ok(None);
        };
        row.validate_currency_invariant()
            .map_err(|error| Error::invalid_input(error.to_string()))?;
        let cash_part = convert_money_at(
            row.interest_expense_cash,
            slot,
            target_currency,
            cashflows,
            &ctx,
            None,
        )?;
        let pik_part = convert_money_at(
            row.interest_expense_pik,
            slot,
            target_currency,
            cashflows,
            &ctx,
            None,
        )?;
        total_cash = total_cash.checked_add(cash_part)?;
        total_pik = total_pik.checked_add(pik_part)?;
    }
    let total = total_cash.checked_add(total_pik)?;
    Ok(Some(TrancheLtmInterest {
        total,
        cash: total_cash,
        pik: total_pik,
    }))
}

/// LTM interest for an off-instrument statement claim.
fn ltm_claim_interest(
    results: &StatementResult,
    interest_node: Option<&str>,
    window: &[PeriodId],
    target_currency: Currency,
    cashflows: &CapitalStructureCashflows,
) -> Result<Option<TrancheLtmInterest>> {
    let Some(node) = interest_node else {
        let zero = Money::zero(target_currency);
        return Ok(Some(TrancheLtmInterest {
            total: zero,
            cash: zero,
            pik: zero,
        }));
    };
    let mut total_cash = Money::zero(target_currency);
    let ctx = format!("claim interest node '{node}'");
    for &slot in window {
        let Some(val) = crate::cell_float(results, node, &slot) else {
            return Ok(None);
        };
        if !val.is_finite() {
            return Err(Error::invalid_input(format!(
                "Capital structure summary node '{node}' is non-finite in period {slot}"
            )));
        }
        let raw = match results.get_money(node, &slot) {
            Some(money) => money,
            None => Money::new(val, target_currency)?,
        };
        let converted = convert_money_at(raw, slot, target_currency, cashflows, &ctx, None)?;
        total_cash = total_cash.checked_add(converted)?;
    }
    Ok(Some(TrancheLtmInterest {
        total: total_cash,
        cash: total_cash,
        pik: Money::zero(target_currency),
    }))
}

/// Balance-weighted average remaining maturity in years across dated tranches.
fn compute_wam(tranches: &[CapitalStructureTranche], period_close: Date) -> Result<Option<f64>> {
    let mut weighted_terms = Vec::new();
    let mut weights = Vec::new();
    for tranche in tranches {
        let bal = tranche.balance.amount();
        if bal <= 0.0 {
            continue;
        }
        let Some(maturity) = tranche.maturity else {
            continue;
        };
        let remaining_days = (maturity - period_close).whole_days().max(0) as f64;
        let years = remaining_days / 365.25;
        weighted_terms.push(bal * years);
        weights.push(bal);
    }
    if weights.is_empty() {
        return Ok(None);
    }
    let total_weight = neumaier_sum(weights)
        .map_err(|_| Error::invalid_input("Capital structure WAM weight sum is non-finite"))?;
    if total_weight <= 0.0 {
        return Ok(None);
    }
    let total_weighted = neumaier_sum(weighted_terms)
        .map_err(|_| Error::invalid_input("Capital structure WAM numerator is non-finite"))?;
    finite_ratio(total_weighted, total_weight).map(Some)
}

/// Balance-weighted average effective annual cost of debt across positive-balance
/// tranches. Returns `None` if any positive-balance tranche has no effective rate.
fn compute_wacd(tranches: &[CapitalStructureTranche]) -> Result<Option<f64>> {
    let mut weighted_terms = Vec::new();
    let mut weights = Vec::new();
    for tranche in tranches {
        let bal = tranche.balance.amount();
        if bal <= 0.0 {
            continue;
        }
        let Some(rate) = tranche.effective_rate else {
            return Ok(None);
        };
        weighted_terms.push(bal * rate);
        weights.push(bal);
    }
    if weights.is_empty() {
        return Ok(None);
    }
    let total_weight = neumaier_sum(weights)
        .map_err(|_| Error::invalid_input("Capital structure WACD weight sum is non-finite"))?;
    if total_weight <= 0.0 {
        return Ok(None);
    }
    let total_weighted = neumaier_sum(weighted_terms)
        .map_err(|_| Error::invalid_input("Capital structure WACD numerator is non-finite"))?;
    finite_ratio(total_weighted, total_weight).map(Some)
}

/// Period and FX context for computing hedge coverage in [`compute_rate_mix`].
struct RateMixPeriodContext<'a> {
    period: PeriodId,
    period_close: Date,
    currency: Currency,
    cashflows: &'a CapitalStructureCashflows,
}

/// Compute fixed/floating debt totals and active interest-rate hedge notional.
fn compute_rate_mix(
    model: &FinancialModelSpec,
    tranches: &[CapitalStructureTranche],
    total_debt: Money,
    ctx: &RateMixPeriodContext<'_>,
    record_fx: &mut dyn FnMut(FxConversionRecord),
) -> Result<DebtRateMix> {
    let currency = ctx.currency;
    let period = ctx.period;
    let period_close = ctx.period_close;
    let cashflows = ctx.cashflows;
    let mut fixed_debt = Money::zero(currency);
    let mut floating_debt = Money::zero(currency);
    for tranche in tranches {
        match tranche.rate_kind {
            Some(DebtRateKind::Fixed) => {
                fixed_debt = fixed_debt.checked_add(tranche.balance)?;
            }
            Some(DebtRateKind::Floating) => {
                floating_debt = floating_debt.checked_add(tranche.balance)?;
            }
            None => {}
        }
    }

    let mut hedged_notional = Money::zero(currency);
    if let Some(cs) = model.capital_structure.as_ref() {
        for debt in &cs.debt_instruments {
            let active_notional = match &debt.spec {
                FinancialStatementInstrument::InterestRateSwap(irs)
                    if irs.side == PayReceive::Pay
                        && irs.fixed_leg.start <= period_close
                        && irs.fixed_leg.end > period_close =>
                {
                    Some(irs.notional)
                }
                FinancialStatementInstrument::CapFloor(cf)
                    if matches!(
                        cf.rate_option_type,
                        RateOptionType::Cap | RateOptionType::Caplet
                    ) && cf.start_date <= period_close
                        && cf.maturity > period_close =>
                {
                    Some(cf.notional)
                }
                _ => None,
            };
            if let Some(notional) = active_notional {
                let converted = convert_money_at(
                    notional,
                    period,
                    currency,
                    cashflows,
                    &format!("hedge '{}'", debt.id),
                    Some(record_fx),
                )?;
                hedged_notional = hedged_notional.checked_add(converted)?;
            }
        }
    }

    let fixed_and_hedged_share = if total_debt.amount() > 0.0 {
        let effective_hedged = floating_debt
            .amount()
            .max(0.0)
            .min(hedged_notional.amount().max(0.0));
        let ratio = finite_ratio(fixed_debt.amount() + effective_hedged, total_debt.amount())?;
        Some(ratio.clamp(0.0, 1.0))
    } else {
        None
    };

    Ok(DebtRateMix {
        fixed_debt,
        floating_debt,
        hedged_notional,
        fixed_and_hedged_share,
    })
}

/// Non-zero balances grouped by calendar year of final maturity, ascending.
fn maturity_wall(
    tranches: &[CapitalStructureTranche],
    total_debt: Money,
) -> Result<Vec<MaturityWallBucket>> {
    let mut by_year: BTreeMap<i32, Money> = BTreeMap::new();
    for tranche in tranches {
        if tranche.balance.amount() == 0.0 {
            continue;
        }
        let Some(maturity) = tranche.maturity else {
            continue;
        };
        let year = maturity.year();
        let amount = by_year
            .get(&year)
            .copied()
            .unwrap_or_else(|| Money::zero(tranche.balance.currency()));
        by_year.insert(year, amount.checked_add(tranche.balance)?);
    }
    by_year
        .into_iter()
        .map(|(year, amount)| {
            Ok(MaturityWallBucket {
                year,
                amount,
                share_of_debt: share(amount, total_debt)?,
            })
        })
        .collect()
}

/// Amortization-aware principal maturity wall plus 12m/24m near-term principal
/// maturities.
fn compute_scheduled_maturity_wall(
    tranches: &[CapitalStructureTranche],
    stack: &[StackEntry<'_>],
    all_periods: &[Period],
    reporting_period: &Period,
    period_close: Date,
    cashflows: &CapitalStructureCashflows,
    total_debt: Money,
) -> Result<(Vec<MaturityWallBucket>, Money, Money)> {
    let currency = total_debt.currency();
    let cutoff_12m = period_close
        .add_months(12)
        .map_err(|error| Error::invalid_input(error.to_string()))?;
    let cutoff_24m = period_close
        .add_months(24)
        .map_err(|error| Error::invalid_input(error.to_string()))?;

    let mut by_year: BTreeMap<i32, Money> = BTreeMap::new();
    let mut near_12m = Money::zero(currency);
    let mut near_24m = Money::zero(currency);

    let mut add_principal = |due_date: Date, amount: Money| -> Result<()> {
        if amount.amount() <= 0.0 {
            return Ok(());
        }
        let year = due_date.year();
        let bucket = by_year
            .get(&year)
            .copied()
            .unwrap_or_else(|| Money::zero(currency));
        by_year.insert(year, bucket.checked_add(amount)?);
        if due_date <= cutoff_12m {
            near_12m = near_12m.checked_add(amount)?;
        }
        if due_date <= cutoff_24m {
            near_24m = near_24m.checked_add(amount)?;
        }
        Ok(())
    };

    let future_periods: Vec<&Period> = all_periods
        .iter()
        .filter(|p| p.start >= reporting_period.end)
        .collect();

    for (tranche, entry) in tranches.iter().zip(stack) {
        if tranche.balance.amount() <= 0.0 {
            continue;
        }
        let mut remaining = tranche.balance;
        if matches!(entry.source, StackSource::Instrument)
            && let Some(rows) = cashflows.by_instrument.get(&tranche.id)
        {
            for p in &future_periods {
                if remaining.amount() <= 0.0 {
                    break;
                }
                if let Some(mat) = tranche.maturity
                    && p.start > mat
                {
                    break;
                }
                let Some(due_native) = rows.get(&p.id).and_then(|r| r.scheduled_principal_due)
                else {
                    continue;
                };
                if due_native.amount() <= 0.0 {
                    continue;
                }
                // Convert at the reporting period's FX rate so the principal
                // wall reconciles exactly to `tranche.balance`.
                let due = convert_money_at(
                    due_native,
                    reporting_period.id,
                    currency,
                    cashflows,
                    &format!("tranche '{}' scheduled principal", tranche.id),
                    None,
                )?;
                let pay = if due.amount_decimal() <= remaining.amount_decimal() {
                    due
                } else {
                    remaining
                };
                let p_close = p.end.previous_day().unwrap_or(p.end);
                add_principal(p_close, pay)?;
                remaining = remaining.checked_sub(pay)?;
            }
        }
        if remaining.amount() > 0.0
            && let Some(mat) = tranche.maturity
        {
            add_principal(mat, remaining)?;
        }
    }

    let buckets = by_year
        .into_iter()
        .map(|(year, amount)| {
            Ok(MaturityWallBucket {
                year,
                amount,
                share_of_debt: share(amount, total_debt)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok((buckets, near_12m, near_24m))
}

/// Compensated sum over a window, which finite inputs can still overflow.
fn finite_sum(values: &[f64], node: &str) -> Result<f64> {
    neumaier_sum(values.iter().copied()).map_err(|_| {
        Error::invalid_input(format!(
            "Capital structure summary: LTM sum of node '{node}' is non-finite"
        ))
    })
}

/// LTM EBITDA over LTM interest, when both are available and interest is positive.
fn coverage(earnings: Option<f64>, interest: Option<Money>) -> Result<Option<f64>> {
    earnings
        .zip(interest.map(|interest| interest.amount()))
        .filter(|(_, interest)| *interest > 0.0)
        .map(|(ebitda, interest)| finite_ratio(ebitda, interest))
        .transpose()
}

/// `part` as a decimal share of total debt; `None` when total debt is not positive.
fn share(part: Money, total: Money) -> Result<Option<f64>> {
    if total.amount() <= 0.0 {
        return Ok(None);
    }
    finite_ratio(part.amount(), total.amount()).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HandSetResult;
    use finstack_quant_core::dates::{Period, PeriodKind, build_periods};
    use finstack_quant_statements::capital_structure::{
        CashflowBreakdown, PaymentClassSpec, WaterfallSpec,
    };
    use finstack_quant_statements::types::NodeValueType;
    use finstack_quant_statements::types::{CapitalStructureSpec, DebtInstrumentSpec};
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond;
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
    use indexmap::IndexMap;
    use time::macros::date;

    const TOLERANCE: f64 = 1e-12;

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("finite amount")
    }

    fn eur(amount: f64) -> Money {
        Money::new(amount, Currency::EUR).expect("finite amount")
    }

    fn q(quarter: u8) -> PeriodId {
        PeriodId::quarter(2025, quarter).expect("valid quarter")
    }

    fn periods(range: &str) -> Vec<Period> {
        build_periods(range, None)
            .expect("valid range")
            .into_periods()
    }

    fn bond(maturity: Date) -> FinancialStatementInstrument {
        let mut bond = Bond::example().expect("example bond");
        bond.maturity = maturity;
        FinancialStatementInstrument::Bond(bond)
    }

    fn term_loan(maturity: Date) -> FinancialStatementInstrument {
        let mut loan = TermLoan::example().expect("example loan");
        loan.maturity = maturity;
        FinancialStatementInstrument::TermLoan(loan)
    }

    fn revolver(maturity: Date) -> FinancialStatementInstrument {
        let mut revolver = RevolvingCredit::example().expect("example revolver");
        revolver.maturity = maturity;
        FinancialStatementInstrument::RevolvingCredit(revolver)
    }

    fn swap() -> FinancialStatementInstrument {
        FinancialStatementInstrument::InterestRateSwap(
            InterestRateSwap::example().expect("example swap"),
        )
    }

    fn class(id: &str, rank: u32, instrument_ids: &[&str]) -> PaymentClassSpec {
        PaymentClassSpec {
            id: id.to_string(),
            rank,
            instrument_ids: instrument_ids.iter().map(|id| id.to_string()).collect(),
        }
    }

    fn model_of(
        range: &str,
        debts: Vec<(&str, FinancialStatementInstrument)>,
        classes: Vec<PaymentClassSpec>,
    ) -> FinancialModelSpec {
        let mut model = FinancialModelSpec::new(
            "borrower",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods(range),
            )
            .expect("valid period plan"),
        );
        model.capital_structure = Some(CapitalStructureSpec {
            debt_instruments: debts
                .into_iter()
                .map(|(id, spec)| DebtInstrumentSpec {
                    id: id.to_string(),
                    spec,
                })
                .collect(),
            meta: IndexMap::new(),
            reporting_currency: None,
            fx_policy: None,
            waterfall: Some(WaterfallSpec {
                payment_classes: classes,
                ..WaterfallSpec::default()
            }),
            covenants: None,
        });
        model
    }

    fn row(balance: f64, cash_interest: f64, pik_interest: f64) -> CashflowBreakdown {
        CashflowBreakdown {
            interest_expense_cash: usd(cash_interest),
            interest_expense_pik: usd(pik_interest),
            debt_balance: usd(balance),
            ..CashflowBreakdown::with_currency(Currency::USD)
        }
    }

    fn rows(
        quarters: &[PeriodId],
        balance: f64,
        cash_interest: f64,
        pik_interest: f64,
    ) -> IndexMap<PeriodId, CashflowBreakdown> {
        quarters
            .iter()
            .map(|id| (*id, row(balance, cash_interest, pik_interest)))
            .collect()
    }

    /// Quarterly model declared junior-first with a swap between the pair:
    ///
    /// | Instrument | Class | Balance | Quarterly interest      | LTM interest |
    /// | SUB        | 2L    | 420     | 8 cash + 2 PIK          | 40           |
    /// | TLA        | 1L    | 400     | 5 cash                  | 20           |
    /// | SWAP       | 1L    | 7       | 99 cash (hedge, ignored)| -            |
    /// | RCF        | 1L    | 100     | 1 cash                  | 4            |
    ///
    /// EBITDA 100, 110, 120, 130 sums to an LTM of 460; cash is 150 at Q4.
    fn fixture() -> (StatementResult, FinancialModelSpec) {
        let model = model_of(
            "2025Q1..2025Q4",
            vec![
                ("SUB", bond(date!(2031 - 03 - 15))),
                ("TLA", term_loan(date!(2029 - 06 - 30))),
                ("SWAP", swap()),
                ("RCF", revolver(date!(2029 - 01 - 15))),
            ],
            vec![
                class("2L", 1, &["SUB"]),
                class("1L", 0, &["TLA", "RCF", "SWAP"]),
            ],
        );
        let quarters = [q(1), q(2), q(3), q(4)];
        let mut cashflows = CapitalStructureCashflows::new();
        for (id, instrument_rows) in [
            ("SUB", rows(&quarters, 420.0, 8.0, 2.0)),
            ("TLA", rows(&quarters, 400.0, 5.0, 0.0)),
            ("SWAP", rows(&quarters, 7.0, 99.0, 0.0)),
            ("RCF", rows(&quarters, 100.0, 1.0, 0.0)),
        ] {
            cashflows
                .by_instrument
                .insert(id.to_string(), instrument_rows);
        }
        let mut results = StatementResult::new();
        results.cs_cashflows = Some(cashflows);
        results
            .set_series(
                "ebitda",
                quarters
                    .iter()
                    .copied()
                    .zip([100.0, 110.0, 120.0, 130.0])
                    .collect(),
            )
            .expect("finite fixture values");
        results
            .set_series("cash", quarters.iter().map(|id| (*id, 150.0)).collect())
            .expect("finite fixture values");
        (results, model)
    }

    fn config(period: PeriodId, cash_node: Option<&str>) -> CapitalStructureSummaryConfig {
        CapitalStructureSummaryConfig {
            period,
            ebitda_node: "ebitda".to_string(),
            cash_node: cash_node.map(str::to_string),
            capex_node: None,
            reporting_currency: None,
            other_claims: Vec::new(),
        }
    }

    fn error_of(
        results: &StatementResult,
        model: &FinancialModelSpec,
        config: &CapitalStructureSummaryConfig,
    ) -> String {
        let error =
            capital_structure_summary(results, model, config).expect_err("summary must fail");
        assert!(
            matches!(error, Error::InvalidInput(_)),
            "validation error expected: {error:?}"
        );
        error.to_string()
    }

    fn assert_close(actual: Option<f64>, expected: f64) {
        let actual = actual.expect("value present");
        assert!(
            (actual - expected).abs() < TOLERANCE,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn orders_by_rank_then_declaration_and_excludes_the_swap() {
        let (results, model) = fixture();
        let summary = capital_structure_summary(&results, &model, &config(q(4), Some("cash")))
            .expect("summary");
        let ids: Vec<_> = summary.tranches.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["TLA", "RCF", "SUB"]);
        assert_eq!(summary.tranches[0].kind, DebtInstrumentKind::TermLoan);
        assert_eq!(
            summary.tranches[1].kind,
            DebtInstrumentKind::RevolvingCredit
        );
        assert_eq!(summary.tranches[2].kind, DebtInstrumentKind::Bond);
        assert_eq!(summary.tranches[0].payment_class.as_deref(), Some("1L"));
        assert_eq!(summary.tranches[2].rank, 1);
        // 400 + 100 + 420, without the swap's 7.
        assert_eq!(summary.total_debt, usd(920.0));
        assert_eq!(summary.currency, Currency::USD);
        assert_eq!(summary.as_of, q(4));
    }

    #[test]
    fn ltm_sums_four_quarters_not_the_last_one() {
        let (results, model) = fixture();
        let summary = capital_structure_summary(&results, &model, &config(q(4), Some("cash")))
            .expect("summary");
        // 100 + 110 + 120 + 130 = 460; Q4 alone would be 130.
        assert_eq!(summary.ltm_ebitda, Some(usd(460.0)));
        assert_eq!(summary.ltm_periods_required, 4);
        assert_eq!(summary.ltm_periods_found, 4);
        // 920 / 460.
        assert_close(summary.total_leverage, 2.0);
        // (920 - 150) / 460.
        assert_eq!(summary.cash, Some(usd(150.0)));
        assert_eq!(summary.net_debt, Some(usd(770.0)));
        assert_close(summary.net_leverage, 770.0 / 460.0);
        // 460 / (40 + 20 + 4); the swap's 396 stays out.
        assert_close(summary.total_coverage, 7.1875);
        // Cash-only interest: SUB 32 + TLA 20 + RCF 4 = 56.
        assert_close(summary.total_cash_coverage, 460.0 / 56.0);
        // WACD = 64 / 920.
        assert_close(summary.weighted_average_cost_of_debt, 64.0 / 920.0);
    }

    /// Business-day model over 2024-2025 with one term loan (balance 261,
    /// interest 0.1 a day) and EBITDA of 1 a day.
    fn business_day_fixture() -> (StatementResult, FinancialModelSpec, Vec<PeriodId>) {
        let mut model = model_of(
            "2025Q1..2025Q1",
            vec![("TLA", term_loan(date!(2029 - 06 - 30)))],
            vec![class("1L", 0, &["TLA"])],
        );
        let mut reporting_days = Vec::new();
        let mut day = date!(2024 - 01 - 01);
        while day <= date!(2025 - 12 - 31) {
            if day.weekday().number_days_from_monday() < 5 {
                let id = PeriodId::from_date(day, PeriodKind::Daily, None).expect("day");
                reporting_days.push(Period {
                    id,
                    start: day,
                    end: day.next_day().expect("next day"),
                    is_actual: true,
                });
            }
            day = day.next_day().expect("next day");
        }
        model.periods = finstack_quant_core::dates::PeriodPlan::new(
            model.periods.get_calendar(),
            reporting_days,
        )
        .expect("business days");
        let days: Vec<PeriodId> = model.periods.iter().map(|p| p.id).collect();
        let mut cashflows = CapitalStructureCashflows::new();
        cashflows
            .by_instrument
            .insert("TLA".to_string(), rows(&days, 261.0, 0.1, 0.0));
        let mut results = StatementResult::new();
        results.cs_cashflows = Some(cashflows);
        results
            .set_series("ebitda", days.iter().map(|id| (*id, 1.0)).collect())
            .expect("finite fixture values");
        (results, model, days)
    }

    #[test]
    fn daily_ltm_needs_every_calendar_day_of_the_year() {
        let (results, model, days) = business_day_fixture();
        let at = *days.last().expect("last day");
        let summary =
            capital_structure_summary(&results, &model, &config(at, None)).expect("summary");
        assert_eq!(summary.ltm_periods_required, 365);
        assert_eq!(summary.ltm_periods_found, 261);
        assert_eq!(summary.ltm_ebitda, None);
        assert_eq!(summary.total_leverage, None);
        assert_eq!(summary.tranches[0].ltm_interest, None);
    }

    #[test]
    fn missing_second_day_prevents_trailing_leverage() {
        let (mut results, mut model, _) = business_day_fixture();
        let full = finstack_quant_core::dates::build_periods("2025D001..D365", None).unwrap();
        let ids: Vec<_> = full.iter().map(|row| row.id).collect();
        let target = *ids.last().unwrap();
        results
            .cs_cashflows
            .as_mut()
            .unwrap()
            .by_instrument
            .insert("TLA".into(), rows(&ids, 261.0, 0.1, 0.0));
        results
            .set_series(
                "ebitda",
                ids.iter().map(|id| (*id, f64::from(id.index()))).collect(),
            )
            .expect("finite fixture values");
        model.periods = full;
        let complete = capital_structure_summary(&results, &model, &config(target, None)).unwrap();
        let earnings = 365.0 * 366.0 / 2.0;
        assert_eq!(complete.ltm_ebitda, Some(usd(earnings)));
        assert_close(complete.total_leverage, 261.0 / earnings);
        let mut rows = model.periods.to_vec();
        rows.remove(1);
        model.periods =
            finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows)
                .unwrap();
        let sparse = capital_structure_summary(&results, &model, &config(target, None)).unwrap();
        assert_eq!(sparse.ltm_periods_found, 364);
        assert_eq!(sparse.ltm_ebitda, None);
        assert_eq!(sparse.total_leverage, None);
    }

    #[test]
    fn daily_ltm_inside_the_first_year_is_short() {
        let (results, model, _) = business_day_fixture();
        let at = PeriodId::from_date(date!(2024 - 12 - 30), PeriodKind::Daily, None).expect("day");
        let summary =
            capital_structure_summary(&results, &model, &config(at, None)).expect("summary");
        assert_eq!(summary.ltm_ebitda, None);
        assert_eq!(summary.total_leverage, None);
        assert_eq!(summary.tranches[0].ltm_interest, None);
        assert!(summary.ltm_periods_found < summary.ltm_periods_required);
    }

    #[test]
    fn figures_through_a_class_are_shared_by_its_pari_passu_tranches() {
        let (results, model) = fixture();
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        let [tla, rcf, sub] = summary.tranches.as_slice() else {
            panic!("three tranches");
        };
        for senior in [tla, rcf] {
            // Through 1L: debt 400 + 100 = 500, interest 20 + 4 = 24.
            assert_eq!(senior.cumulative_debt, usd(500.0));
            assert_close(senior.leverage, 500.0 / 460.0);
            assert_close(senior.interest_coverage, 460.0 / 24.0);
            assert_close(senior.cash_interest_coverage, 460.0 / 24.0);
        }
        // Through 2L: debt 920, total interest 64, cash interest 56.
        assert_eq!(sub.cumulative_debt, usd(920.0));
        assert_close(sub.leverage, 2.0);
        assert_close(sub.interest_coverage, 460.0 / 64.0);
        assert_close(sub.cash_interest_coverage, 460.0 / 56.0);
        assert_eq!(tla.ltm_interest, Some(usd(20.0)));
        assert_eq!(rcf.ltm_interest, Some(usd(4.0)));
        assert_eq!(sub.ltm_interest, Some(usd(40.0)));
        assert_eq!(sub.ltm_cash_interest, Some(usd(32.0)));
        assert_eq!(sub.ltm_pik_interest, Some(usd(8.0)));
        assert_close(tla.share_of_debt, 400.0 / 920.0);
        assert_close(rcf.share_of_debt, 100.0 / 920.0);
        assert_close(sub.share_of_debt, 420.0 / 920.0);
        assert_eq!(tla.maturity, Some(date!(2029 - 06 - 30)));
        // No cash node: no net figures.
        assert_eq!(summary.cash, None);
        assert_eq!(summary.net_debt, None);
        assert_eq!(summary.net_leverage, None);
        assert_eq!(summary.total_liquidity, None);
    }

    #[test]
    fn maturity_wall_groups_by_final_maturity_year() {
        let (results, model) = fixture();
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        // TLA 400 and RCF 100 both fall due in 2029; SUB 420 in 2031.
        let wall = &summary.maturity_wall;
        assert_eq!(wall.len(), 2);
        assert_eq!((wall[0].year, wall[0].amount), (2029, usd(500.0)));
        assert_close(wall[0].share_of_debt, 500.0 / 920.0);
        assert_eq!((wall[1].year, wall[1].amount), (2031, usd(420.0)));
        assert_close(wall[1].share_of_debt, 420.0 / 920.0);
        // Without future periods in the model, scheduled_maturity_wall matches maturity_wall.
        assert_eq!(summary.scheduled_maturity_wall, summary.maturity_wall);
    }

    #[test]
    fn zero_balance_tranche_stays_listed_but_makes_no_wall_bucket() {
        let (mut results, model) = fixture();
        let cashflows = results.cs_cashflows.as_mut().expect("cashflows");
        cashflows.by_instrument.insert(
            "SUB".to_string(),
            rows(&[q(1), q(2), q(3), q(4)], 0.0, 8.0, 2.0),
        );
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        assert_eq!(summary.tranches.len(), 3);
        assert_eq!(summary.tranches[2].balance, usd(0.0));
        assert_eq!(summary.tranches[2].effective_rate, None);
        assert_eq!(summary.maturity_wall.len(), 1);
        assert_eq!(summary.maturity_wall[0].year, 2029);
    }

    #[test]
    fn a_window_short_of_a_year_gives_null_ratios_and_says_so() {
        let (results, model) = fixture();
        let summary = capital_structure_summary(&results, &model, &config(q(3), Some("cash")))
            .expect("summary");
        assert_eq!(summary.ltm_periods_required, 4);
        assert_eq!(summary.ltm_periods_found, 3);
        assert_eq!(summary.ltm_ebitda, None);
        assert_eq!(summary.total_leverage, None);
        assert_eq!(summary.net_leverage, None);
        assert_eq!(summary.total_coverage, None);
        assert_eq!(summary.total_cash_coverage, None);
        assert_eq!(summary.weighted_average_cost_of_debt, None);
        for tranche in &summary.tranches {
            assert_eq!(tranche.leverage, None);
            assert_eq!(tranche.interest_coverage, None);
            assert_eq!(tranche.ltm_interest, None);
        }
        assert_eq!(summary.total_debt, usd(920.0));
        assert_eq!(summary.net_debt, Some(usd(770.0)));
    }

    #[test]
    fn a_missing_ebitda_value_in_the_window_gives_null_ratios() {
        let (mut results, model) = fixture();
        results
            .cells
            .get_mut("ebitda")
            .expect("ebitda")
            .shift_remove(&q(2));
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        assert_eq!(summary.ltm_periods_found, 3);
        assert_eq!(summary.ltm_ebitda, None);
        assert_eq!(summary.total_leverage, None);
        assert_eq!(summary.tranches[0].leverage, None);
        assert_eq!(summary.tranches[0].ltm_interest, Some(usd(20.0)));
        assert_eq!(summary.tranches[0].interest_coverage, None);
    }

    #[test]
    fn a_calendar_gap_in_the_model_is_a_short_window() {
        let (results, mut model) = fixture();
        let mut rows = model.periods.to_vec();
        rows.retain(|period| period.id != q(4));
        rows.extend(periods("2026Q1..2026Q1"));
        model.periods =
            finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows)
                .unwrap();
        let period = PeriodId::quarter(2026, 1).expect("valid quarter");
        let mut results = results;
        for instrument_rows in results
            .cs_cashflows
            .as_mut()
            .expect("cashflows")
            .by_instrument
            .values_mut()
        {
            let copy = instrument_rows[&q(3)].clone();
            instrument_rows.insert(period, copy);
        }
        results.cells.get_mut("ebitda").expect("ebitda").insert(
            period,
            finstack_quant_statements::evaluator::ResultCell::scalar(140.0).expect("finite"),
        );
        let summary =
            capital_structure_summary(&results, &model, &config(period, None)).expect("summary");
        assert_eq!(summary.ltm_periods_found, 3);
        assert_eq!(summary.total_leverage, None);
    }

    #[test]
    fn an_annual_period_is_its_own_window() {
        let model = model_of(
            "2025..2025",
            vec![("TL", term_loan(date!(2030 - 01 - 01)))],
            vec![],
        );
        let year = PeriodId::annual(2025).expect("valid annual period");
        let mut results = StatementResult::new();
        let mut cashflows = CapitalStructureCashflows::new();
        cashflows
            .by_instrument
            .insert("TL".to_string(), rows(&[year], 300.0, 10.0, 0.0));
        results.cs_cashflows = Some(cashflows);
        results
            .set_series(
                "ebitda",
                [(year, 100.0)].into_iter().collect::<IndexMap<_, _>>(),
            )
            .expect("finite fixture values");
        let summary =
            capital_structure_summary(&results, &model, &config(year, None)).expect("summary");
        assert_eq!(summary.ltm_periods_required, 1);
        assert_eq!(summary.ltm_periods_found, 1);
        assert_close(summary.total_leverage, 3.0);
        assert_close(summary.total_coverage, 10.0);
    }

    #[test]
    fn negative_or_zero_ltm_ebitda_is_reported_with_null_ratios() {
        for ebitda in [-25.0, 0.0] {
            let (mut results, model) = fixture();
            results
                .set_series(
                    "ebitda",
                    [q(1), q(2), q(3), q(4)]
                        .iter()
                        .map(|id| (*id, ebitda))
                        .collect(),
                )
                .expect("finite fixture values");
            let summary = capital_structure_summary(&results, &model, &config(q(4), Some("cash")))
                .expect("summary");
            assert_eq!(summary.ltm_ebitda, Some(usd(4.0 * ebitda)));
            assert_eq!(summary.ltm_periods_found, 4);
            assert_eq!(summary.total_leverage, None);
            assert_eq!(summary.net_leverage, None);
            assert_eq!(summary.total_coverage, None);
            assert_eq!(summary.tranches[0].leverage, None);
            assert_eq!(summary.tranches[0].interest_coverage, None);
        }
    }

    #[test]
    fn coverage_is_null_when_interest_is_not_positive() {
        let (mut results, model) = fixture();
        let quarters = [q(1), q(2), q(3), q(4)];
        let cashflows = results.cs_cashflows.as_mut().expect("cashflows");
        cashflows
            .by_instrument
            .insert("TLA".to_string(), rows(&quarters, 400.0, 0.0, 0.0));
        cashflows
            .by_instrument
            .insert("RCF".to_string(), rows(&quarters, 100.0, 0.0, 0.0));
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        assert_eq!(summary.tranches[0].interest_coverage, None);
        assert_close(summary.tranches[2].interest_coverage, 460.0 / 40.0);
        assert_close(summary.total_coverage, 460.0 / 40.0);
    }

    #[test]
    fn a_trailing_gap_in_a_tranches_rows_nulls_coverage_from_its_class_down() {
        let (mut results, model) = fixture();
        results
            .cs_cashflows
            .as_mut()
            .expect("cashflows")
            .by_instrument
            .get_mut("RCF")
            .expect("revolver")
            .shift_remove(&q(1));
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        assert_eq!(summary.tranches[1].ltm_interest, None);
        assert_eq!(summary.tranches[0].ltm_interest, Some(usd(20.0)));
        for tranche in &summary.tranches {
            assert_eq!(tranche.interest_coverage, None);
            assert!(tranche.leverage.is_some());
        }
        assert_eq!(summary.total_coverage, None);
    }

    #[test]
    fn no_payment_classes_means_one_implicit_class() {
        let (results, mut model) = fixture();
        model
            .capital_structure
            .as_mut()
            .expect("capital structure")
            .waterfall = None;
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        let ids: Vec<_> = summary.tranches.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["SUB", "TLA", "RCF"]);
        for tranche in &summary.tranches {
            assert_eq!(tranche.rank, 0);
            assert_eq!(tranche.payment_class, None);
            assert_eq!(tranche.cumulative_debt, usd(920.0));
            assert_close(tranche.leverage, 2.0);
            assert_close(tranche.interest_coverage, 7.1875);
        }

        let (results, mut model) = fixture();
        model
            .capital_structure
            .as_mut()
            .and_then(|structure| structure.waterfall.as_mut())
            .expect("waterfall")
            .payment_classes
            .clear();
        let empty =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        assert_eq!(empty, summary);
    }

    #[test]
    fn a_convertible_is_debt_at_its_own_maturity() {
        let (mut results, mut model) = fixture();
        let mut convertible = ConvertibleBond::example().expect("example convertible");
        convertible.maturity = date!(2028 - 12 - 01);
        let structure = model.capital_structure.as_mut().expect("capital structure");
        structure.debt_instruments.push(DebtInstrumentSpec {
            id: "CB".to_string(),
            spec: FinancialStatementInstrument::ConvertibleBond(convertible),
        });
        structure.waterfall = None;
        results
            .cs_cashflows
            .as_mut()
            .expect("cashflows")
            .by_instrument
            .insert(
                "CB".to_string(),
                rows(&[q(1), q(2), q(3), q(4)], 80.0, 0.0, 0.0),
            );
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        let cb = summary.tranches.last().expect("convertible");
        assert_eq!(cb.kind, DebtInstrumentKind::ConvertibleBond);
        assert_eq!(cb.maturity, Some(date!(2028 - 12 - 01)));
        assert_eq!(summary.maturity_wall[0].year, 2028);
    }

    #[test]
    fn a_monetary_ebitda_in_the_debt_currency_is_accepted() {
        let (mut results, model) = fixture();
        results.set_money_series(
            "ebitda",
            [
                (q(1), usd(100.0)),
                (q(2), usd(110.0)),
                (q(3), usd(120.0)),
                (q(4), usd(130.0)),
            ]
            .into_iter()
            .collect(),
        );
        let summary =
            capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
        assert_close(summary.total_leverage, 2.0);
    }

    #[test]
    fn rejects_a_model_without_a_capital_structure() {
        let (results, mut model) = fixture();
        model.capital_structure = None;
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("no capital structure"), "{message}");
    }

    #[test]
    fn rejects_a_stack_of_only_hedges() {
        let (results, _) = fixture();
        let model = model_of("2025Q1..2025Q4", vec![("SWAP", swap())], vec![]);
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("no debt instruments"), "{message}");
    }

    #[test]
    fn rejects_results_without_capital_structure_cashflows() {
        let (mut results, model) = fixture();
        results.cs_cashflows = None;
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("cs_cashflows"), "{message}");
    }

    #[test]
    fn rejects_a_period_outside_the_model() {
        let (results, model) = fixture();
        let period = PeriodId::quarter(2030, 1).expect("valid quarter");
        let message = error_of(&results, &model, &config(period, None));
        assert!(message.contains("not in the model"), "{message}");
    }

    #[test]
    fn rejects_nodes_missing_from_the_results() {
        let (results, model) = fixture();
        let mut request = config(q(4), None);
        request.ebitda_node = "nope".to_string();
        let message = error_of(&results, &model, &request);
        assert!(message.contains("'nope'"), "{message}");
        let message = error_of(&results, &model, &config(q(4), Some("missing_cash")));
        assert!(message.contains("'missing_cash'"), "{message}");
    }

    #[test]
    fn rejects_a_cash_node_with_no_value_at_the_period() {
        let (mut results, model) = fixture();
        results
            .cells
            .get_mut("cash")
            .expect("cash")
            .shift_remove(&q(4));
        let message = error_of(&results, &model, &config(q(4), Some("cash")));
        assert!(message.contains("no value in period"), "{message}");
    }

    #[test]
    fn rejects_an_instrument_with_no_row_at_the_period() {
        let (mut results, model) = fixture();
        results
            .cs_cashflows
            .as_mut()
            .expect("cashflows")
            .by_instrument
            .get_mut("TLA")
            .expect("term loan")
            .shift_remove(&q(4));
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("'TLA'"), "{message}");
    }

    #[test]
    fn rejects_an_instrument_in_no_class_when_classes_are_declared() {
        let (results, mut model) = fixture();
        model
            .capital_structure
            .as_mut()
            .and_then(|structure| structure.waterfall.as_mut())
            .expect("waterfall")
            .payment_classes = vec![class("1L", 0, &["TLA", "RCF"])];
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("'SUB'"), "{message}");
    }

    #[test]
    fn rejects_non_finite_ebitda_and_cash() {
        let (mut results, model) = fixture();
        results.cells.get_mut("ebitda").expect("ebitda").insert(
            q(2),
            finstack_quant_statements::evaluator::ResultCell::unavailable(
                finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
            ),
        );
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("non-finite"), "{message}");

        let (mut results, model) = fixture();
        results.cells.get_mut("cash").expect("cash").insert(
            q(4),
            finstack_quant_statements::evaluator::ResultCell::unavailable(
                finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
            ),
        );
        let message = error_of(&results, &model, &config(q(4), Some("cash")));
        assert!(message.contains("non-finite"), "{message}");
    }

    #[test]
    fn finite_inputs_cannot_produce_an_infinite_ratio() {
        let (mut results, model) = fixture();
        results
            .set_series(
                "ebitda",
                [q(1), q(2), q(3), q(4)]
                    .iter()
                    .map(|id| (*id, 1e-320))
                    .collect(),
            )
            .expect("finite fixture values");
        let error = capital_structure_summary(&results, &model, &config(q(4), None))
            .expect_err("summary must fail");
        assert!(
            error.to_string().contains("Decimal conversion overflow"),
            "{error}"
        );
    }

    #[test]
    fn rejects_tranches_in_more_than_one_currency() {
        let (mut results, model) = fixture();
        results
            .cs_cashflows
            .as_mut()
            .expect("cashflows")
            .by_instrument
            .insert(
                "SUB".to_string(),
                [(q(4), CashflowBreakdown::with_currency(Currency::EUR))]
                    .into_iter()
                    .collect(),
            );
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("no implicit FX"), "{message}");
    }

    #[test]
    fn rejects_trailing_interest_in_another_currency() {
        let (mut results, model) = fixture();
        results
            .cs_cashflows
            .as_mut()
            .expect("cashflows")
            .by_instrument
            .get_mut("SUB")
            .expect("bond")
            .insert(q(1), CashflowBreakdown::with_currency(Currency::EUR));
        let message = error_of(&results, &model, &config(q(4), None));
        assert!(message.contains("no implicit FX"), "{message}");
    }

    #[test]
    fn rejects_monetary_nodes_in_another_currency() {
        for node in ["ebitda", "cash"] {
            let (mut results, model) = fixture();
            results.node_value_types.insert(
                node.to_string(),
                NodeValueType::Monetary {
                    currency: Currency::EUR,
                },
            );
            results.set_money_series(
                node,
                [q(1), q(2), q(3), q(4)]
                    .iter()
                    .map(|id| {
                        let value = results.get(node, id).expect("fixture value");
                        (
                            *id,
                            Money::new(value, Currency::EUR).expect("finite amount"),
                        )
                    })
                    .collect(),
            );
            let message = error_of(&results, &model, &config(q(4), Some("cash")));
            assert!(message.contains("no implicit FX"), "{node}: {message}");
        }
    }

    #[test]
    fn config_rejects_unknown_fields_and_defaults_cash_to_none() {
        let config: CapitalStructureSummaryConfig =
            serde_json::from_str(r#"{"period": "2025Q4", "ebitda_node": "ebitda"}"#)
                .expect("valid config");
        assert_eq!(config.period, q(4));
        assert_eq!(config.cash_node, None);
        assert!(config.other_claims.is_empty());
        assert!(
            serde_json::from_str::<CapitalStructureSummaryConfig>(
                r#"{"period": "2025Q4", "ebitda_node": "ebitda", "cash": "cash"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn summary_round_trips_through_its_wire_form() {
        let (results, model) = fixture();
        let summary = capital_structure_summary(&results, &model, &config(q(4), Some("cash")))
            .expect("summary");
        let text = serde_json::to_string(&summary).expect("serialize");
        let back: CapitalStructureSummary = serde_json::from_str(&text).expect("deserialize");
        assert_eq!(back, summary);
        let wire: serde_json::Value = serde_json::from_str(&text).expect("json");
        assert_eq!(wire["as_of"], "2025Q4");
        assert_eq!(wire["tranches"][0]["kind"], "term_loan");
        assert_eq!(wire["tranches"][0]["maturity"], "2029-06-30");
    }

    #[test]
    fn multicurrency_fx_consolidation_revolver_liquidity_amortization_wall_and_other_claims() {
        let quarters_2025 = [q(1), q(2), q(3), q(4)];
        let q26_1 = PeriodId::quarter(2026, 1).expect("2026Q1");
        let q26_2 = PeriodId::quarter(2026, 2).expect("2026Q2");
        let q27_1 = PeriodId::quarter(2027, 1).expect("2027Q1");
        let all_periods = [q(1), q(2), q(3), q(4), q26_1, q26_2, q27_1];

        let mut pay_fixed_swap = InterestRateSwap::example().expect("example swap");
        pay_fixed_swap.side = PayReceive::Pay;
        pay_fixed_swap.notional = usd(200.0);
        pay_fixed_swap.fixed_leg.start = date!(2025 - 01 - 01);
        pay_fixed_swap.fixed_leg.end = date!(2028 - 12 - 31);

        let model = model_of(
            "2025Q1..2027Q1",
            vec![
                ("TLA", term_loan(date!(2029 - 06 - 30))),
                ("RCF", revolver(date!(2028 - 06 - 30))),
                ("EUR_NOTES", bond(date!(2030 - 06 - 30))),
                (
                    "HEDGE",
                    FinancialStatementInstrument::InterestRateSwap(pay_fixed_swap),
                ),
            ],
            vec![
                class("1L", 0, &["TLA", "RCF", "HEDGE"]),
                class("2L", 1, &["EUR_NOTES"]),
            ],
        );

        let mut cashflows = CapitalStructureCashflows::new();
        cashflows.reporting_currency = Some(Currency::USD);
        for &p in &all_periods {
            cashflows.fx_conversions.insert(
                p,
                vec![FxConversionRecord {
                    from: Currency::EUR,
                    to: Currency::USD,
                    rate: 1.25,
                    date: date!(2025 - 12 - 31),
                    source: "direct".to_string(),
                }],
            );
        }

        // TLA: USD 400 at 2025Q4, scheduled amortization 25 in 2026Q1, 25 in 2026Q2, 50 in 2027Q1 -> 300 residual in 2029.
        let mut tla_rows = rows(&all_periods, 400.0, 6.0, 0.0);
        tla_rows.get_mut(&q26_1).unwrap().scheduled_principal_due = Some(usd(25.0));
        tla_rows.get_mut(&q26_2).unwrap().scheduled_principal_due = Some(usd(25.0));
        tla_rows.get_mut(&q27_1).unwrap().scheduled_principal_due = Some(usd(50.0));
        cashflows.by_instrument.insert("TLA".into(), tla_rows);

        // RCF: USD 100 drawn, 300 commitment, 20 LC, 180 undrawn.
        let mut rcf_rows = rows(&all_periods, 100.0, 2.0, 0.0);
        for b in rcf_rows.values_mut() {
            b.commitment = Some(usd(300.0));
            b.lc_outstanding = Some(usd(20.0));
            b.undrawn_capacity = Some(usd(180.0));
        }
        cashflows.by_instrument.insert("RCF".into(), rcf_rows);

        // EUR_NOTES: EUR 200 (= USD 250 at 1.25), EUR 4 cash + EUR 1 PIK per quarter (= USD 20 cash + USD 5 PIK LTM).
        let eur_rows: IndexMap<PeriodId, CashflowBreakdown> = all_periods
            .iter()
            .map(|&p| {
                (
                    p,
                    CashflowBreakdown {
                        interest_expense_cash: eur(4.0),
                        interest_expense_pik: eur(1.0),
                        debt_balance: eur(200.0),
                        ..CashflowBreakdown::with_currency(Currency::EUR)
                    },
                )
            })
            .collect();
        cashflows.by_instrument.insert("EUR_NOTES".into(), eur_rows);

        let mut results = StatementResult::new();
        results.cs_cashflows = Some(cashflows);
        results
            .set_series("ebitda", quarters_2025.iter().map(|&p| (p, 50.0)).collect())
            .expect("ebitda");
        results
            .set_series("capex", quarters_2025.iter().map(|&p| (p, 10.0)).collect())
            .expect("capex");
        results
            .set_series("cash", quarters_2025.iter().map(|&p| (p, 70.0)).collect())
            .expect("cash");
        results
            .set_series(
                "lease_liab",
                quarters_2025.iter().map(|&p| (p, 50.0)).collect(),
            )
            .expect("lease");
        results
            .set_series(
                "pref_equity",
                quarters_2025.iter().map(|&p| (p, 100.0)).collect(),
            )
            .expect("pref");

        let cfg = CapitalStructureSummaryConfig {
            period: q(4),
            ebitda_node: "ebitda".into(),
            cash_node: Some("cash".into()),
            capex_node: Some("capex".into()),
            reporting_currency: Some(Currency::USD),
            other_claims: vec![
                CapitalStructureAdjustment {
                    id: "OP_LEASE".into(),
                    kind: DebtInstrumentKind::OperatingLease,
                    rank: 0,
                    payment_class: Some("1L".into()),
                    balance_node: "lease_liab".into(),
                    interest_node: None,
                    maturity: Some(date!(2026 - 11 - 30)),
                    rate_kind: Some(DebtRateKind::Fixed),
                },
                CapitalStructureAdjustment {
                    id: "HOLDCO_PREF".into(),
                    kind: DebtInstrumentKind::PreferredEquity,
                    rank: 2,
                    payment_class: Some("PREF".into()),
                    balance_node: "pref_equity".into(),
                    interest_node: None,
                    maturity: None,
                    rate_kind: Some(DebtRateKind::Fixed),
                },
            ],
        };

        let summary = capital_structure_summary(&results, &model, &cfg).expect("summary");
        assert_eq!(summary.currency, Currency::USD);
        // Total debt = 400 + 100 + 50 (lease) + 250 (EUR notes) + 100 (pref) = 900.
        assert_eq!(summary.total_debt, usd(900.0));
        assert_eq!(summary.total_commitment, usd(300.0));
        assert_eq!(summary.total_undrawn_capacity, usd(180.0));
        // Total liquidity = 70 cash + 180 undrawn = 250.
        assert_eq!(summary.total_liquidity, Some(usd(250.0)));
        assert_eq!(summary.fx_conversions.len(), 1);
        assert_eq!(summary.fx_conversions[0].from, Currency::EUR);

        // EUR_NOTES native vs reporting balance.
        let eur_tranche = summary
            .tranches
            .iter()
            .find(|t| t.id == "EUR_NOTES")
            .expect("EUR_NOTES");
        assert_eq!(eur_tranche.native_balance, eur(200.0));
        assert_eq!(eur_tranche.balance, usd(250.0));
        assert_eq!(eur_tranche.ltm_cash_interest, Some(usd(20.0)));
        assert_eq!(eur_tranche.ltm_pik_interest, Some(usd(5.0)));

        // RCF utilization = (100 + 20) / 300 = 0.40.
        let rcf_tranche = summary
            .tranches
            .iter()
            .find(|t| t.id == "RCF")
            .expect("RCF");
        assert_close(rcf_tranche.utilization, 0.40);

        // Cash interest total: TLA 24 + RCF 8 + EUR_NOTES 20 = 52.
        // LTM EBITDA = 200, LTM CapEx = 40 -> (200 - 40) / 52.
        assert_close(summary.total_cash_coverage, 200.0 / 52.0);
        assert_close(summary.ebitda_less_capex_coverage, 160.0 / 52.0);

        // Scheduled maturity wall:
        //   2026: TLA 25 + 25 + OP_LEASE 50 = 100
        //   2027: TLA 50 = 50
        //   2028: RCF 100 = 100
        //   2029: TLA residual 300 = 300
        //   2030: EUR_NOTES 250 = 250
        //   (HOLDCO_PREF has maturity=None, excluded from maturity wall)
        assert_eq!(summary.near_term_maturities_12m, usd(100.0));
        assert_eq!(summary.near_term_maturities_24m, usd(150.0));
        let wall_map: BTreeMap<i32, f64> = summary
            .scheduled_maturity_wall
            .iter()
            .map(|b| (b.year, b.amount.amount()))
            .collect();
        assert_eq!(
            wall_map,
            BTreeMap::from([
                (2026, 100.0),
                (2027, 50.0),
                (2028, 100.0),
                (2029, 300.0),
                (2030, 250.0),
            ])
        );

        // Active pay-fixed swap notional USD 200 captured in rate_mix.
        assert_eq!(summary.rate_mix.hedged_notional, usd(200.0));
        assert!(summary.weighted_average_maturity_years.is_some());
        assert!(summary.to_table().columns.len() >= 20);
    }
}
