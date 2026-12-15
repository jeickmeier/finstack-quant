//! Point-in-time borrower review inputs and evidence.

use super::{SaleLine, SalesBridge};
use crate::analysis::PeerStats;
use finstack_quant_core::{
    currency::Currency,
    dates::{Date, FiscalConfig, PeriodId},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Standardized issuer data in one currency and consolidation scope.
/// Each observation is a complete revision of one discrete quarter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancialReviewSpec {
    /// Borrower identifier, excluded from its own peer set.
    pub issuer: String,
    /// Reporting currency. All monetary observations are in major units.
    pub currency: Currency,
    /// Inclusive publication cutoff by calendar day.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Opening month and day for FY labels. Omit for Gregorian quarters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fiscal: Option<FiscalConfig>,
    /// Historical filings, including earlier revisions, in any order.
    pub observations: Vec<FinancialObservation>,
    /// Independently dated original budgets and subsequent forecasts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plans: Vec<FinancialPlan>,
    /// Optional sector and revenue screen for quarter-specific peer margins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_screen: Option<ReviewPeerScreen>,
    /// Optional minimum acceptable quarter FCF divided by reported EBITDA, as a decimal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversion_floor: Option<f64>,
}

/// Discrete single-quarter flows and closing balances after source mapping.
/// A revised filing replaces the entire prior snapshot, including nulls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancialObservation {
    /// Quarter label such as 2025Q1 or FY2025Q1.
    pub period: PeriodId,
    /// Final inclusive calendar day of this quarter.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub period_end: Date,
    /// First day the snapshot became known.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub available: Date,
    /// Immutable source document and row-range reference.
    pub source: String,
    /// Increasing revision number within one quarter. The first revision defaults to zero.
    #[serde(default)]
    pub revision: u32,
    /// Revenue for this quarter.
    pub revenue: Option<f64>,
    /// Reported operating earnings before interest, taxes, depreciation and amortization.
    pub ebitda: Option<f64>,
    /// Separately verified credit-agreement earnings. Never inferred from analyst adjustments.
    pub contractual_ebitda: Option<f64>,
    /// Signed analyst adjustments, positive for addbacks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjustments: Vec<ReviewAdjustment>,
    /// Levered free cash flow.
    pub free_cash_flow: Option<f64>,
    /// Operating cash flow after changes in working capital.
    pub operating_cash_flow: Option<f64>,
    /// Positive capital expenditure outflow.
    pub capex: Option<f64>,
    /// Net income for the same accounting period.
    pub net_income: Option<f64>,
    /// Cash interest excluding capitalized and payment-in-kind interest.
    pub cash_interest: Option<f64>,
    /// Noncash interest paid in kind.
    pub pik_interest: Option<f64>,
    /// Positive cost of goods sold.
    pub cogs: Option<f64>,
    /// Closing total assets.
    pub total_assets: Option<f64>,
    /// Closing liabilities.
    pub total_liabilities: Option<f64>,
    /// Closing equity, possibly negative.
    pub total_equity: Option<f64>,
    /// Closing gross interest-bearing borrowings.
    pub total_debt: Option<f64>,
    /// Unrestricted cash and equivalents at quarter end.
    pub cash: Option<f64>,
    /// Cash at the opening of the quarter, on the same perimeter as closing cash.
    pub opening_cash: Option<f64>,
    /// Net cash movement from all activities including FX.
    pub cash_change: Option<f64>,
    /// Closing trade receivables.
    pub accounts_receivable: Option<f64>,
    /// Closing inventories.
    pub inventory: Option<f64>,
    /// Closing trade payables.
    pub accounts_payable: Option<f64>,
    /// Product quantities and unit prices for a sales bridge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sales: Vec<SaleLine>,
}

/// Approved monetary adjustment in the statement's currency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewAdjustment {
    /// Stable label identifying repeated adjustments across quarters.
    pub id: String,
    /// Signed contribution to analyst-adjusted earnings.
    pub amount: f64,
    /// Source row or approval reference.
    pub source: String,
}

/// A frozen plan dated before the target quarter's first earnings release.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancialPlan {
    /// Fiscal or calendar quarter to compare.
    pub period: PeriodId,
    /// Publication date of this plan.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub available: Date,
    /// Source row or workbook version.
    pub source: String,
    /// Original budget or subsequent management forecast.
    pub kind: ReviewPlanKind,
    /// Planned sales.
    pub revenue: f64,
    /// Planned reported earnings.
    pub ebitda: Option<f64>,
    /// Planned levered free cash flow.
    pub free_cash_flow: Option<f64>,
    /// Planned quantity and price per product.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sales: Vec<SaleLine>,
}

/// The two independently selected plan vintages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewPlanKind {
    /// Earliest published budget for the quarter.
    Budget,
    /// Last published forecast before the first actual release.
    Forecast,
}

/// Predeclared peer universe and inclusive size bounds in the reporting currency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewPeerScreen {
    /// Required sector code, case-sensitive.
    pub sector: String,
    /// Minimum quarterly revenue.
    pub minimum_revenue: f64,
    /// Maximum quarterly revenue.
    pub maximum_revenue: f64,
    /// Dated membership and reported margin inputs, on the same fiscal calendar.
    pub peers: Vec<ReviewPeer>,
}

/// One dated peer comparison on the borrower's reporting basis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewPeer {
    /// Stable peer issuer identifier.
    pub issuer: String,
    /// Sector membership as of this observation.
    pub sector: String,
    /// Matching fiscal period.
    pub period: PeriodId,
    /// First date this peer record could be used.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub available: Date,
    /// Source record, retained for review.
    pub source: String,
    /// Quarterly peer sales in the same currency.
    pub revenue: Option<f64>,
    /// Quarterly reported EBITDA.
    pub ebitda: Option<f64>,
}

/// Reproducible review of one borrower.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancialReview {
    /// Issuer of the selected statements.
    pub issuer: String,
    /// Reporting currency for every monetary output.
    pub currency: Currency,
    /// Inclusive information cutoff.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Selected filings, sorted from oldest to newest.
    pub quarters: Vec<FinancialQuarter>,
    /// Full fiscal years only, ending in the fourth quarter.
    pub annual: Vec<ReviewTotals>,
}

/// Four contiguous reported quarters. An unavailable flow stays null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewTotals {
    /// Quarter ending the trailing window.
    pub through: PeriodId,
    /// Four-quarter sales.
    pub revenue: Option<f64>,
    /// Four-quarter earnings before analyst adjustments.
    pub reported_ebitda: Option<f64>,
    /// Sum of four separate analyst bridges.
    pub adjusted_ebitda: Option<f64>,
    /// Four-quarter contractual earnings where supplied for every quarter.
    pub contractual_ebitda: Option<f64>,
    /// Four-quarter levered free cash flow.
    pub free_cash_flow: Option<f64>,
    /// Trailing FCF over trailing positive reported EBITDA.
    pub cash_conversion: Option<f64>,
    /// Closing gross borrowings less cash over trailing EBITDA, in turns.
    pub net_leverage: Option<f64>,
    /// Trailing EBITDA over positive cash interest, in turns.
    pub cash_interest_coverage: Option<f64>,
    /// Receivable days on a 365-day basis.
    pub dso: Option<f64>,
    /// Inventory days on a 365-day basis.
    pub dio: Option<f64>,
    /// Payable days on a 365-day basis.
    pub dpo: Option<f64>,
    /// DSO plus DIO less DPO, in days.
    pub cash_conversion_cycle: Option<f64>,
}

/// One dated borrower spread, with nulls when a measurement is unavailable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancialQuarter {
    /// Quarter label.
    pub period: PeriodId,
    /// Selected input, including publication, source, revision and individual adjustments.
    pub observation: FinancialObservation,
    /// Reported EBITDA in the statement currency.
    pub reported_ebitda: Option<f64>,
    /// Reported EBITDA plus signed analyst adjustments.
    pub adjusted_ebitda: Option<f64>,
    /// Separately supplied covenant earnings.
    pub contractual_ebitda: Option<f64>,
    /// Reported EBITDA divided by positive revenue, as a decimal.
    pub ebitda_margin: Option<f64>,
    /// Cost of goods sold as a decimal share of positive revenue.
    pub cogs_share: Option<f64>,
    /// Net income as a decimal share of positive revenue.
    pub net_margin: Option<f64>,
    /// Gross debt as a decimal share of positive assets.
    pub debt_share: Option<f64>,
    /// Unrestricted cash as a decimal share of positive assets.
    pub cash_share: Option<f64>,
    /// Quarter FCF divided by positive reported EBITDA.
    pub cash_conversion: Option<f64>,
    /// Net income less operating cash flow in the reporting currency.
    pub accruals: Option<f64>,
    /// Assets less liabilities and equity. Nonzero amounts require reconciliation.
    pub balance_gap: Option<f64>,
    /// Closing cash less opening cash and net movement.
    pub cash_gap: Option<f64>,
    /// Levered FCF less operating cash flow plus capex, exposing other cash items.
    pub free_cash_flow_gap: Option<f64>,
    /// Variance against the immediately preceding quarter if present.
    pub prior: Option<ReviewVariance>,
    /// Variance against the same quarter one year earlier.
    pub year_ago: Option<ReviewVariance>,
    /// Variance against the original budget.
    pub budget: Option<ReviewVariance>,
    /// Variance against the most recent eligible management forecast.
    pub forecast: Option<ReviewVariance>,
    /// Four-quarter trailing results, absent across a data gap.
    pub ttm: Option<ReviewTotals>,
    /// Selected and rejected peer observations and margin distribution.
    pub peers: Option<ReviewPeerReport>,
    /// Evidence for review, including unavailable denominators and reconciliation breaks.
    pub flags: Vec<String>,
}

/// Actual less comparator. Percentage changes are absent for nonpositive bases or sign reversals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewVariance {
    /// Comparator period.
    pub period: PeriodId,
    /// Comparator release date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub available: Date,
    /// Source version of the comparator.
    pub source: String,
    /// Sales change in currency units.
    pub revenue_change: Option<f64>,
    /// Decimal change relative to positive baseline sales.
    pub revenue_growth: Option<f64>,
    /// Change in reported earnings.
    pub ebitda_change: Option<f64>,
    /// Decimal change relative to positive baseline earnings.
    pub ebitda_growth: Option<f64>,
    /// Absolute change in free cash flow.
    pub free_cash_flow_change: Option<f64>,
    /// Exact sales bridge when product data are available on both sides.
    pub sales_bridge: Option<SalesBridge>,
}

/// Peer evidence at the report cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewPeerReport {
    /// Peer margin statistics including count, median and quartiles.
    pub margins: Option<PeerStats>,
    /// Selected peer identifiers and source rows.
    pub included: Vec<ReviewPeer>,
    /// Peer issuer identifiers and explicit reasons for exclusion.
    pub excluded: Vec<ReviewPeerExclusion>,
}

/// Exclusion from the margin comparison.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewPeerExclusion {
    /// Excluded issuer.
    pub issuer: String,
    /// Reason the observation did not enter the distribution.
    pub reason: String,
}
