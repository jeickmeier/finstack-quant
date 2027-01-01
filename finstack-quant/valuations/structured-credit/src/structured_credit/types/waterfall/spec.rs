//! Core waterfall recipient, tier, payment, and distribution types.

use super::{CoverageRules, CoverageTestSpec};
#[cfg(doc)]
use crate::structured_credit::CoverageTestAction;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::{Deserialize, Serialize};

/// Recipient of waterfall payments
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum RecipientType {
    /// Service provider (trustee, admin, rating agency, etc.)
    ServiceProvider(String),
    /// Manager fee (type indicates senior/subordinated/incentive)
    ManagerFee(ManagementFeeType),
    /// Tranche payment
    Tranche(String),
    /// Equity/residual distribution
    Equity,
    /// Reserve account (credit enhancement replenishment)
    ReserveAccount(String),
}

/// Type of management fee
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum ManagementFeeType {
    /// Senior variant.
    Senior,
    /// Subordinated variant.
    Subordinated,
    /// Incentive variant.
    Incentive,
}

/// Rounding convention for payments
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum RoundingConvention {
    /// Round to nearest precision
    #[default]
    Nearest,
    /// Round down (floor)
    Floor,
    /// Round up (ceiling)
    Ceiling,
}

/// How to calculate payment amount
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum PaymentCalculation {
    /// Fixed amount. A fee formula: validation rejects it for a tranche recipient,
    /// since a note is owed only its coupon and the return of its balance.
    FixedAmount {
        /// Amount.
        amount: Money,
        /// Rounding convention.
        rounding: Option<RoundingConvention>,
    },
    /// Percentage of collateral balance. A fee formula: validation rejects it for
    /// a tranche recipient.
    PercentageOfCollateral {
        /// Rate.
        rate: f64,
        /// Annualized.
        annualized: bool,
        /// Day count convention for annualization.
        day_count: Option<finstack_quant_core::dates::DayCount>,
        /// Rounding convention.
        rounding: Option<RoundingConvention>,
    },
    /// Percentage of the specially serviced collateral balance (CMBS special
    /// servicing fee): the balances of pool assets carrying a
    /// `special_servicing` spec. A fee formula: validation rejects it for a
    /// tranche recipient.
    PercentageOfSpecialServiced {
        /// Rate.
        rate: f64,
        /// Annualized.
        annualized: bool,
        /// Day count convention for annualization.
        day_count: Option<finstack_quant_core::dates::DayCount>,
        /// Rounding convention.
        rounding: Option<RoundingConvention>,
    },
    /// Interest due on tranche
    TrancheInterest {
        /// Tranche id.
        tranche_id: String,
        /// Rounding convention.
        rounding: Option<RoundingConvention>,
    },
    /// Principal payment to tranche
    TranchePrincipal {
        /// Tranche id.
        tranche_id: String,
        /// Balance the regular principal pass amortizes the tranche down to;
        /// `None` pays it in full. A coverage-test cure diversion at an earlier
        /// position pays toward zero and counts toward this target, so the
        /// regular pass only completes the remaining distance to it.
        target_balance: Option<Money>,
        /// Rounding convention.
        rounding: Option<RoundingConvention>,
    },
    /// All remaining cash.
    ///
    /// For the residual holder ([`RecipientType::Equity`]) this is uncapped. Paid
    /// to a debt class it is a turbo: principal paydown, capped at the balance the
    /// class has left, with the excess passing to the next recipient or tier.
    ResidualCash,
    /// Reserve account replenishment (up to target balance).
    ///
    /// The current reserve balance is passed dynamically via `WaterfallContext`
    /// at execution time, not stored here, because the balance changes each period.
    /// Validation rejects it for a tranche recipient.
    ReserveReplenishment {
        /// Target reserve balance the account should be replenished to.
        target_balance: Money,
    },
    /// Tranche interest with the coupon rate capped (available-funds / net-WAC cap).
    ///
    /// Identical to [`PaymentCalculation::TrancheInterest`] except the effective
    /// annualized coupon is capped at `cap_rate`, modelling an available-funds
    /// cap where a tranche cannot be paid more interest than the collateral's
    /// net weighted-average coupon supports. The cap defines the *claim*, not
    /// just the allocation: the capped-off coupon is never owed, so it does not
    /// defer, does not PIK, and does not enter IC coverage or excess-spread
    /// sizing (no carryforward in this variant).
    CappedTrancheInterest {
        /// Tranche id.
        tranche_id: String,
        /// Cap on the annualized coupon rate (decimal, e.g. `0.03` = 3%).
        cap_rate: f64,
        /// Rounding convention.
        rounding: Option<RoundingConvention>,
    },
    /// Net-WAC carryover repayment: the tranche's carryover balance brought
    /// into the period (`amount`, set by the engine each period from the
    /// interest its available-funds cap withheld in earlier periods), paid
    /// from the cash reaching this recipient and recorded as interest on the
    /// tranche outside its capped claim. A custom waterfall names the recipient
    /// `net_wac_carryover_<tranche_id>` and the tranche must accrue carryover
    /// under `waterfall_rules.afc`.
    NetWacCarryover {
        /// Tranche id.
        tranche_id: String,
        /// Carryover balance outstanding at the period's opening.
        amount: Money,
    },
    /// Manager incentive fee: `share` of the cash reaching this recipient
    /// that lies above the equity hurdle. The hurdle is tested on the
    /// [`EquityHistory`] in the `WaterfallContext` plus every equity
    /// distribution earlier in the same waterfall run plus this cash; the
    /// cash that lifts the equity IRR exactly to `hurdle_irr`
    /// ([`EquityHistory::hurdle_shortfall`]) passes to equity untouched and
    /// the manager shares only in the excess. Nothing is paid while the
    /// hurdle is unreachable, or when no equity history is supplied. The
    /// standard template places one recipient in the principal tier ahead of
    /// `equity_principal` and one ahead of the residual. Validation rejects it
    /// for a tranche recipient.
    IncentiveFee {
        /// Equity IRR hurdle as an annual decimal.
        hurdle_irr: f64,
        /// Share of the residual paid once the hurdle is met, in `[0, 1]`.
        share: f64,
    },
}

/// Equity's cash history to date, the input of an incentive-fee IRR test.
#[derive(Debug, Clone, PartialEq)]
pub struct EquityHistory {
    /// Date the equity capital was invested (the deal closing date).
    pub invested_on: Date,
    /// Equity capital invested at closing (the equity notes' original par).
    pub invested: Money,
    /// Every distribution to equity so far, in date order.
    pub distributions: Vec<(Date, Money)>,
}

impl EquityHistory {
    /// Annual IRR of the equity investment against its distributions to date
    /// plus `candidate` paid on `payment_date`, or `None` when no IRR exists
    /// (no capital invested, or no rate solves the stream yet).
    ///
    /// # Arguments
    ///
    /// * `payment_date` - Date the candidate distribution would be paid.
    /// * `candidate` - Cash that would reach equity on `payment_date`.
    #[must_use]
    pub fn irr_with(&self, payment_date: Date, candidate: Money) -> Option<f64> {
        if self.invested.amount() <= 0.0 {
            return None;
        }
        let mut flows: Vec<(Date, f64)> = Vec::with_capacity(self.distributions.len() + 2);
        flows.push((self.invested_on, -self.invested.amount()));
        flows.extend(
            self.distributions
                .iter()
                .map(|(date, amount)| (*date, amount.amount())),
        );
        flows.push((payment_date, candidate.amount()));
        finstack_quant_core::cashflow::xirr(&flows)
            .ok()
            .filter(|irr| irr.is_finite())
    }

    /// Cash on `payment_date` that lifts the equity IRR to `hurdle_irr`,
    /// capped at `candidate`, via direct ACT/365F compounding of dated
    /// contributions and prior distributions to `payment_date` (Record 11 item 6):
    ///
    /// ```text
    /// required = max(0, invested · (1 + r)^t_inv − Σ dist_i · (1 + r)^t_i)
    /// shortfall = min(candidate, required)
    /// ```
    ///
    /// # Arguments
    ///
    /// * `payment_date` - Date the candidate distribution would be paid.
    /// * `candidate` - Total cash that could reach equity on `payment_date`.
    /// * `hurdle_irr` - Equity IRR hurdle as an annual decimal (`> -1.0`).
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `hurdle_irr` is non-finite or `<= -1.0`,
    /// `invested` is non-positive, any contribution/distribution date follows
    /// `payment_date`, or currencies do not match.
    pub fn hurdle_shortfall(
        &self,
        payment_date: Date,
        candidate: Money,
        hurdle_irr: f64,
    ) -> finstack_quant_core::Result<Money> {
        use finstack_quant_core::dates::{DayCount, DayCountContext};

        if !hurdle_irr.is_finite() || hurdle_irr <= -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity hurdle_irr must be finite and greater than -1.0, got {hurdle_irr}"
            )));
        }
        let currency = candidate.currency();
        if self.invested.currency() != currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: currency,
                actual: self.invested.currency(),
            });
        }
        if self.invested.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "equity hurdle_shortfall requires positive opening equity investment".into(),
            ));
        }
        if self.invested_on > payment_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity investment date {} cannot follow payment_date {payment_date}",
                self.invested_on
            )));
        }

        let log_factor = hurdle_irr.ln_1p();
        let compound = |date: Date, amt: f64| -> finstack_quant_core::Result<f64> {
            if date > payment_date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "equity history date {date} cannot follow payment_date {payment_date}"
                )));
            }
            let t =
                DayCount::Act365F.year_fraction(date, payment_date, DayCountContext::default())?;
            let val = amt * (t * log_factor).exp();
            if !val.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "equity hurdle compounding overflowed".into(),
                ));
            }
            Ok(val)
        };

        let mut net_compounded = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        net_compounded.add(compound(self.invested_on, self.invested.amount())?)?;
        for &(date, dist) in &self.distributions {
            if dist.currency() != currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: currency,
                    actual: dist.currency(),
                });
            }
            net_compounded.add(-compound(date, dist.amount())?)?;
        }
        let required = net_compounded.get_total()?.max(0.0);
        let capped = required.min(candidate.amount().max(0.0));
        Money::from_model_value(capped, currency)
    }
}

/// Allocation mode within a tier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum AllocationMode {
    /// Pay recipients sequentially in order until tier allocation exhausted
    Sequential,
    /// Distribute proportionally by weight or equally if no weights
    ProRata,
}

/// Payment type classification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum PaymentType {
    /// Fee payment funded from interest collections.
    Fee,
    /// Coupon payment funded from interest collections.
    Interest,
    /// Capital repayment funded from principal collections.
    Principal,
    /// Excess-interest distribution; does not retire equity principal.
    Residual,
    /// Coverage-test position: the tier pays nobody itself. While any of its
    /// [`WaterfallTier::tests`] fails, the interest still undistributed at
    /// this point in the waterfall is diverted (up to the cure amount) per the
    /// test's [`CoverageTestAction`], so only tiers ranked below the test can
    /// lose cash to it.
    CoverageTest,
}

/// Individual payment recipient within a tier
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recipient {
    /// Unique identifier
    pub id: String,
    /// Recipient type
    pub recipient_type: RecipientType,
    /// How to calculate payment amount
    pub calculation: PaymentCalculation,
    /// Weight for pro-rata distribution (None = equal weight)
    pub weight: Option<f64>,
}

impl Recipient {
    /// Create a new recipient
    pub fn new(
        id: impl Into<String>,
        recipient_type: RecipientType,
        calculation: PaymentCalculation,
    ) -> Self {
        Self {
            id: id.into(),
            recipient_type,
            calculation,
            weight: None,
        }
    }

    /// Create a fixed fee recipient
    #[must_use]
    pub fn fixed_fee(id: impl Into<String>, provider: impl Into<String>, amount: Money) -> Self {
        Self::new(
            id,
            RecipientType::ServiceProvider(provider.into()),
            PaymentCalculation::FixedAmount {
                amount,
                rounding: None,
            },
        )
    }

    /// Create a tranche interest recipient
    #[must_use]
    pub fn tranche_interest(id: impl Into<String>, tranche_id: impl Into<String>) -> Self {
        let tranche_id_str = tranche_id.into();
        Self::new(
            id,
            RecipientType::Tranche(tranche_id_str.clone()),
            PaymentCalculation::TrancheInterest {
                tranche_id: tranche_id_str,
                rounding: None,
            },
        )
    }

    /// Create a tranche principal recipient
    #[must_use]
    pub fn tranche_principal(
        id: impl Into<String>,
        tranche_id: impl Into<String>,
        target_balance: Option<Money>,
    ) -> Self {
        let tranche_id_str = tranche_id.into();
        Self::new(
            id,
            RecipientType::Tranche(tranche_id_str.clone()),
            PaymentCalculation::TranchePrincipal {
                tranche_id: tranche_id_str,
                target_balance,
                rounding: None,
            },
        )
    }
}

/// Collection account(s) a waterfall tier draws on.
///
/// Interest and principal proceeds are separate accounts in the executor.
/// A tier normally draws on the account matching its [`PaymentType`]; a
/// `Fee` or `Interest` tier may instead be allowed to top up from principal
/// proceeds (the CLO principal-waterfall convention that senior fees and
/// senior note interest shortfalls are paid from principal before any note
/// is redeemed). Cash taken from principal this way is reported as
/// [`WaterfallDistribution::principal_used_for_interest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FundingSource {
    /// Interest proceeds only (the default for fee, interest and residual tiers).
    Interest,
    /// Principal proceeds only (the default for principal tiers).
    Principal,
    /// Interest proceeds first, then principal proceeds for any shortfall.
    InterestThenPrincipal,
}

impl FundingSource {
    /// Account a tier of `payment_type` draws on when it sets no explicit
    /// funding source.
    ///
    /// # Arguments
    ///
    /// * `payment_type` - Tier classification; `Principal` tiers draw on
    ///   principal proceeds, every other tier on interest proceeds.
    #[must_use]
    pub fn default_for(payment_type: PaymentType) -> Self {
        match payment_type {
            PaymentType::Principal => Self::Principal,
            _ => Self::Interest,
        }
    }
}

/// Waterfall tier: a payment step with recipients, or a coverage-test
/// position ([`PaymentType::CoverageTest`]) carrying `tests` and no recipients.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaterfallTier {
    /// Unique tier identifier
    pub id: String,
    /// Priority order (lower = higher priority)
    pub priority: usize,
    /// Recipients in this tier (empty for a coverage-test tier)
    pub recipients: Vec<Recipient>,
    /// Payment type classification
    pub payment_type: PaymentType,
    /// How to allocate within tier
    pub allocation_mode: AllocationMode,
    /// Coverage tests evaluated at this position (only for
    /// [`PaymentType::CoverageTest`] tiers; empty otherwise). Every test in
    /// one tier shares the same [`CoverageTestAction`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<CoverageTestSpec>,
    /// Collection account(s) this tier draws on; `None` uses
    /// [`FundingSource::default_for`] the tier's `payment_type`. See
    /// [`Self::effective_funding`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub funding: Option<FundingSource>,
}

impl WaterfallTier {
    /// Create a new waterfall tier
    #[must_use]
    pub fn new(id: impl Into<String>, priority: usize, payment_type: PaymentType) -> Self {
        Self {
            id: id.into(),
            priority,
            recipients: Vec::new(),
            payment_type,
            allocation_mode: AllocationMode::Sequential,
            tests: Vec::new(),
            funding: None,
        }
    }

    /// Set the collection account(s) this tier draws on.
    ///
    /// # Arguments
    ///
    /// * `source` - Account(s) to pay this tier from; `InterestThenPrincipal`
    ///   lets a fee or interest tier top up from principal proceeds.
    #[must_use]
    pub fn funding(mut self, source: FundingSource) -> Self {
        self.funding = Some(source);
        self
    }

    /// Account(s) this tier draws on: the explicit `funding`, or the default
    /// for its `payment_type`.
    #[must_use]
    pub fn effective_funding(&self) -> FundingSource {
        self.funding
            .unwrap_or_else(|| FundingSource::default_for(self.payment_type))
    }

    /// Create a coverage-test tier at `priority` carrying `tests`.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique tier identifier.
    /// * `priority` - Position in the waterfall (lower runs first); `0` lets
    ///   [`Waterfall::add_tier`] assign the next priority.
    /// * `tests` - Coverage tests evaluated at this position; they must share
    ///   one [`CoverageTestAction`].
    #[must_use]
    pub fn coverage_tests(
        id: impl Into<String>,
        priority: usize,
        tests: Vec<CoverageTestSpec>,
    ) -> Self {
        Self {
            id: id.into(),
            priority,
            recipients: Vec::new(),
            payment_type: PaymentType::CoverageTest,
            allocation_mode: AllocationMode::Sequential,
            tests,
            funding: None,
        }
    }

    /// Add a recipient to this tier
    #[must_use]
    pub fn add_recipient(mut self, recipient: Recipient) -> Self {
        self.recipients.push(recipient);
        self
    }

    /// Set allocation mode
    #[must_use]
    pub fn allocation_mode(mut self, mode: AllocationMode) -> Self {
        self.allocation_mode = mode;
        self
    }

    /// Tranche ids whose interest claim this tier pays.
    pub(crate) fn interest_tranche_ids(&self) -> impl Iterator<Item = &str> {
        self.recipients
            .iter()
            .filter_map(|recipient| match &recipient.calculation {
                PaymentCalculation::TrancheInterest { tranche_id, .. }
                | PaymentCalculation::CappedTrancheInterest { tranche_id, .. } => {
                    Some(tranche_id.as_str())
                }
                _ => None,
            })
    }
}

/// Result of waterfall distribution
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaterfallDistribution {
    /// Payment date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Total available cash at start
    pub total_available: Money,

    /// Tier-level allocations
    pub tier_allocations: Vec<(String, Money)>,

    /// Detailed payment records
    pub payment_records: Vec<PaymentRecord>,

    /// Coverage test results as `(test id, ratio, passed)`. The ratio is
    /// `None` when the test has no claim outstanding (a zero denominator);
    /// such a test passes.
    pub coverage_tests: Vec<(String, Option<f64>, bool)>,

    /// Total diverted cash
    pub diverted_cash: Money,
    /// Remaining undistributed cash
    pub remaining_cash: Money,
    /// Undistributed interest retained for subsequent interest-waterfall periods.
    pub remaining_interest: Money,
    /// Undistributed principal retained for reinvestment or debt repayment.
    pub remaining_principal: Money,
    /// Principal proceeds spent on fee or interest tiers whose
    /// [`FundingSource`] is `InterestThenPrincipal`. Already netted out of
    /// `remaining_principal`; reported so the principal account's use is
    /// visible.
    pub principal_used_for_interest: Money,
    /// Whether any diversions occurred
    pub had_diversions: bool,
    /// Detailed diverted payment records.
    #[serde(default)]
    pub diverted_amounts: Vec<DiversionRecord>,

    /// Recovery proceeds included in this period's available cash.
    /// Tracked separately from principal collections for trustee report reconciliation.
    #[serde(default = "WaterfallDistribution::zero_usd")]
    pub recovery_proceeds: Money,
}

impl WaterfallDistribution {
    fn zero_usd() -> Money {
        Money::from((0_i64, finstack_quant_core::currency::Currency::USD))
    }

    /// A waterfall that moved nothing on `payment_date`, for a settlement with
    /// no waterfall run.
    pub(crate) fn empty(payment_date: Date, currency: Currency) -> Self {
        let zero = Money::from((0_i64, currency));
        Self {
            payment_date,
            total_available: zero,
            tier_allocations: Vec::new(),
            payment_records: Vec::new(),
            coverage_tests: Vec::new(),
            diverted_cash: zero,
            remaining_cash: zero,
            remaining_interest: zero,
            remaining_principal: zero,
            principal_used_for_interest: zero,
            had_diversions: false,
            diverted_amounts: Vec::new(),
            recovery_proceeds: zero,
        }
    }

    /// Cash paid to each recipient, summed over `payment_records` in
    /// execution order. A tranche's interest and principal share one
    /// `RecipientType::Tranche` key.
    ///
    /// # Errors
    ///
    /// Returns a currency-mismatch error when a recipient's payments are in
    /// different currencies.
    pub fn distributions(&self) -> finstack_quant_core::Result<BTreeMap<RecipientType, Money>> {
        self.paid_by_recipient(|_| true)
    }

    /// The principal portion of [`distributions`](Self::distributions): the
    /// payments the executor classified as capital
    /// (`PaymentRecord::is_principal`), per recipient.
    ///
    /// # Errors
    ///
    /// Returns a currency-mismatch error when a recipient's payments are in
    /// different currencies.
    pub fn principal_distributions(
        &self,
    ) -> finstack_quant_core::Result<BTreeMap<RecipientType, Money>> {
        self.paid_by_recipient(|record| record.is_principal)
    }

    fn paid_by_recipient(
        &self,
        include: impl Fn(&PaymentRecord) -> bool,
    ) -> finstack_quant_core::Result<BTreeMap<RecipientType, Money>> {
        let mut totals: BTreeMap<RecipientType, Money> = BTreeMap::new();
        for record in self.payment_records.iter().filter(|record| include(record)) {
            match totals.entry(record.recipient.clone()) {
                Entry::Occupied(mut total) => {
                    let next = total.get().checked_add(record.paid_amount)?;
                    total.insert(next);
                }
                Entry::Vacant(total) => {
                    total.insert(record.paid_amount);
                }
            }
        }
        Ok(totals)
    }
}

/// Record of a diverted payment from one tier to another recipient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiversionRecord {
    /// `WaterfallTier::id` of the coverage-test tier that diverted the cash.
    pub source_tier: String,
    /// `Recipient::id` that received the cash, or `principal_account` when a
    /// `Reinvest` test retained it as principal proceeds.
    pub target_tranche: String,
    /// Cash diverted, in the deal currency.
    pub amount: Money,
    /// Failing coverage tests that caused the diversion, for display.
    pub reason: String,
}

/// One recipient's payment as the waterfall executor made it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaymentRecord {
    /// `WaterfallTier::id` of the tier that made the payment.
    pub tier_id: String,
    /// `Recipient::id` within the tier.
    pub recipient_id: String,
    /// `WaterfallTier::priority` of that tier (lower runs first).
    pub priority: usize,
    /// Who was paid. An equity class is paid as `RecipientType::Equity`, every
    /// other class as `RecipientType::Tranche` with its id.
    pub recipient: RecipientType,
    /// Amount the recipient's calculation asked for, in the deal currency.
    pub requested_amount: Money,
    /// Cash actually paid, in the deal currency.
    pub paid_amount: Money,
    /// `requested_amount` less `paid_amount`.
    pub shortfall: Money,
    /// Whether a failing coverage test diverted this payment here.
    pub diverted: bool,
    /// Whether this payment is capital: it retires the tranche's balance and
    /// books to its principal flows rather than its interest flows.
    pub is_principal: bool,
}

/// Main waterfall engine with tier-based distribution
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Waterfall {
    /// Ordered payment tiers, including [`PaymentType::CoverageTest`] positions
    pub tiers: Vec<WaterfallTier>,
    /// Base currency
    pub currency: Currency,
    /// Collateral valuation rules for the OC tests; `None` values collateral
    /// at par with defaulted assets at recovery.
    pub coverage_rules: Option<CoverageRules>,
}

/// Fee recipients of the standard template, by rank.
#[derive(Debug, Clone, Default)]
pub struct TemplateFees {
    /// Senior fees paid ahead of every note (trustee, senior management,
    /// servicing); an empty list omits the fees tier.
    pub senior: Vec<Recipient>,
    /// Junior fees paid after every note coupon and ahead of principal (the
    /// subordinated management fee); an empty list omits the tier.
    pub junior: Vec<Recipient>,
    /// Manager incentive fee on the cash reaching equity above its IRR
    /// hurdle ([`PaymentCalculation::IncentiveFee`]): placed in the principal
    /// tier ahead of `equity_principal` and in a tier ahead of the residual.
    pub incentive: Option<Recipient>,
    /// Net-WAC carryover recipients ([`PaymentCalculation::NetWacCarryover`]),
    /// one per capped tranche, in a tier after principal and ahead of the
    /// incentive fee; empty omits the tier.
    pub carryover: Vec<Recipient>,
}
