//! Tranche structures for structured credit instruments.

// InterestSpec removed with loan; retain coupon for metadata only
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
#[cfg(test)]
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::InstrumentId;

use serde::{Deserialize, Serialize};

use super::enums::TriggerConsequence;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;

fn is_zero_priority(value: &u32) -> bool {
    *value == 0
}

/// Coverage-test trigger specification for a tranche or deal.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoverageTrigger {
    /// Breach threshold, expressed as a coverage ratio (1.20 means 120%).
    pub trigger_level: f64,
    /// Optional higher coverage ratio required to cure a breach.
    pub cure_level: Option<f64>,
    /// Date on which the breach was recorded, if one has occurred.
    #[serde(default)]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub breach_date: Option<Date>,
    /// Consequence applied while the trigger is breached.
    pub consequence: TriggerConsequence,
}

impl CoverageTrigger {
    /// Create a coverage trigger with no separate cure threshold.
    ///
    /// # Arguments
    /// * `trigger_level` - Positive coverage ratio at which the test passes, such as 1.20 for 120%.
    /// * `consequence` - Cash-distribution or reinvestment action while the test is breached.
    pub fn new(trigger_level: f64, consequence: TriggerConsequence) -> Self {
        Self {
            trigger_level,
            cure_level: None,
            breach_date: None,
            consequence,
        }
    }

    /// Determine breach status, retaining an existing breach until its cure level.
    ///
    /// # Arguments
    /// * `current_level` - Current dimensionless coverage ratio (1.20 means 120%).
    pub fn is_breached(&self, current_level: f64) -> bool {
        if self.breach_date.is_some() {
            !self.is_cured(current_level)
        } else {
            current_level < self.trigger_level
        }
    }

    /// Advance the per-path breach/cure state at a contractual payment date.
    pub(crate) fn update(&mut self, current_level: f64, date: Date) -> bool {
        let breached = self.is_breached(current_level);
        if breached {
            self.breach_date.get_or_insert(date);
        } else {
            self.breach_date = None;
        }
        breached
    }

    /// Return whether current_level has reached the cure threshold.
    ///
    /// When no cure level is configured, the breach threshold itself is used.
    ///
    /// # Arguments
    /// * `current_level` - Current dimensionless coverage ratio, such as 1.25 for 125%.
    pub fn is_cured(&self, current_level: f64) -> bool {
        if let Some(cure) = self.cure_level {
            current_level >= cure
        } else {
            current_level >= self.trigger_level
        }
    }
}

/// Structured credit tranche with attachment/detachment points
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct Tranche {
    /// Unique tranche identifier
    pub id: InstrumentId,

    /// Lower structural boundary as a percent of the capital structure
    /// (`0.0` for the first-loss class). `None` until
    /// [`TrancheStructure::new`] derives it from the balance shares in
    /// payment-priority order; a declared value must match that share
    /// within the structure's thickness tolerance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_pct: Option<f64>,
    /// Upper structural boundary as a percent of the capital structure
    /// (`100.0` for the most senior class); derived like
    /// [`Self::attach_pct`](field@Self::attach_pct) when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detach_pct: Option<f64>,

    /// Tranche characteristics
    pub seniority: TrancheSeniority,
    /// Credit rating (if rated by agencies)
    pub rating: Option<CreditRating>,

    /// Size and balances
    pub original_balance: Money,
    /// Current outstanding balance (after amortization and losses)
    pub current_balance: Money,
    /// Interest specification
    pub coupon: RateSpec,

    /// Coverage test triggers
    pub oc_trigger: Option<CoverageTrigger>,
    /// Interest coverage trigger specification
    pub ic_trigger: Option<CoverageTrigger>,

    /// Payment characteristics
    pub frequency: Tenor,
    /// Day count convention for interest accrual
    pub day_count: DayCount,
    /// Accumulated deferred interest (if payment has been deferred)
    pub deferred_interest: Money,

    /// Whether interest shortfalls capitalize into tranche balance (PIK accretion).
    ///
    /// When `true`, unpaid interest is added to the outstanding tranche balance
    /// and accrues interest in subsequent periods (payment-in-kind).
    /// When `false` (default for debt tranches), shortfalls are tracked but do
    /// NOT increase the balance, matching standard CLO/ABS indenture treatment
    /// where shortfalls are paid from future interest collections.
    #[serde(default)]
    pub pik_enabled: bool,

    /// Whether the coupon is a non-deferrable claim the template pays from
    /// principal proceeds when interest proceeds fall short (and the deal's
    /// `principal_covers_senior_interest` allows it). `None` follows the
    /// seniority convention: senior notes are non-deferrable, every other
    /// class defers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub non_deferrable: Option<bool>,

    /// Legal final maturity date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,

    /// Payment priority (1 = most senior, paid first).
    ///
    /// Optional wire field: `0` means unassigned (omitted on serialization) and
    /// [`TrancheStructure::new`] ranks every tranche by structural seniority,
    /// input order breaking ties. Positive values are persisted on the wire so
    /// pari-passu structures sharing equal `payment_priority` round-trip
    /// cleanly through JSON (Record 02 item 6).
    #[serde(default, skip_serializing_if = "is_zero_priority")]
    pub payment_priority: u32,

    /// Attributes for scenario selection
    pub attributes: Attributes,
}

impl Serialize for Tranche {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for Tranche {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tranche = Self::deserialize(deserializer)?;
        Self::validate_original_terms(
            tranche.original_balance,
            tranche.attach_pct,
            tranche.detach_pct,
        )
        .map_err(serde::de::Error::custom)?;
        Ok(tranche)
    }
}

impl Tranche {
    /// Notes observe the registered term market's adjusted publication date.
    /// Payment and accrual dates remain on the deal schedule.
    pub(crate) fn term_request<'a>(
        &self,
        start: Date,
        end: Date,
        as_of: Date,
        market: Option<&'a finstack_quant_core::market_data::context::MarketContext>,
    ) -> finstack_quant_core::Result<Option<finstack_quant_cashflows::builder::TermRequest<'a>>>
    {
        let RateSpec::Floating(spec) = &self.coupon else {
            return Ok(None);
        };
        Ok(Some(finstack_quant_cashflows::builder::TermRequest {
            currency: self.original_balance.currency(),
            start,
            end,
            as_of,
            fixing_convention: spec.get_term_market_convention()?,
            market: market.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "floating tranche requires a market snapshot".into(),
                )
            })?,
        }))
    }

    /// Whether the coupon is a non-deferrable claim: the explicit
    /// `non_deferrable` when set, else `true` for senior notes only.
    #[must_use]
    pub fn is_non_deferrable(&self) -> bool {
        self.non_deferrable
            .unwrap_or(self.seniority == TrancheSeniority::Senior)
    }

    /// Create a tranche with declared attachment and detachment points.
    ///
    /// # Arguments
    ///
    /// * `id` - Stable identifier for the note.
    /// * `attach_pct` - Lower structural boundary as a percent of the capital structure.
    /// * `detach_pct` - Upper structural boundary as a percent of the capital structure.
    /// * `seniority` - Structural rank that determines priority in the waterfall.
    /// * `original_balance` - Positive original balance in the deal currency.
    /// * `coupon` - Fixed or floating coupon terms.
    /// * `maturity` - Legal final maturity date.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` unless the original balance is positive and the
    /// boundaries are finite with `0 <= attach_pct < detach_pct <= 100`.
    pub fn new(
        id: impl Into<String>,
        attach_pct: f64,
        detach_pct: f64,
        seniority: TrancheSeniority,
        original_balance: Money,
        coupon: RateSpec,
        maturity: Date,
    ) -> finstack_quant_core::Result<Self> {
        Self::with_optional_bounds(
            id,
            Some(attach_pct),
            Some(detach_pct),
            seniority,
            original_balance,
            coupon,
            maturity,
        )
    }

    fn with_optional_bounds(
        id: impl Into<String>,
        attach_pct: Option<f64>,
        detach_pct: Option<f64>,
        seniority: TrancheSeniority,
        original_balance: Money,
        coupon: RateSpec,
        maturity: Date,
    ) -> finstack_quant_core::Result<Self> {
        Self::validate_original_terms(original_balance, attach_pct, detach_pct)?;
        Ok(Self {
            id: InstrumentId::new(id.into()),
            attach_pct,
            detach_pct,
            seniority,
            rating: None,
            original_balance,
            current_balance: original_balance,
            coupon,
            oc_trigger: None,
            ic_trigger: None,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            deferred_interest: Money::from((0_i64, original_balance.currency())),
            pik_enabled: false,
            non_deferrable: None,
            maturity,
            // Unassigned until `TrancheStructure::new` ranks the notes.
            payment_priority: 0,
            attributes: Attributes::new(),
        })
    }

    /// Creates a new builder.
    #[must_use]
    pub fn builder() -> TrancheBuilder {
        TrancheBuilder::new()
    }

    /// Create a tranche whose attachment and detachment points are derived
    /// from its balance share when it joins a [`TrancheStructure`].
    ///
    /// # Arguments
    ///
    /// * `id` - Stable tranche identifier.
    /// * `seniority` - Structural seniority that ranks the note in the
    ///   capital structure (and therefore where its derived points sit).
    /// * `original_balance` - Original note balance in the deal currency;
    ///   its share of the structure's total becomes the note's thickness.
    /// * `coupon` - Fixed or floating coupon terms.
    /// * `maturity` - Legal final maturity of the note.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `original_balance` is not positive.
    pub fn from_balance(
        id: impl Into<String>,
        seniority: TrancheSeniority,
        original_balance: Money,
        coupon: RateSpec,
        maturity: Date,
    ) -> finstack_quant_core::Result<Self> {
        Self::with_optional_bounds(
            id,
            None,
            None,
            seniority,
            original_balance,
            coupon,
            maturity,
        )
    }

    fn validate_original_terms(
        original_balance: Money,
        attach_pct: Option<f64>,
        detach_pct: Option<f64>,
    ) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error::Validation;

        if original_balance.amount_decimal() <= rust_decimal::Decimal::ZERO {
            return Err(Validation(
                "tranche original_balance must be positive".into(),
            ));
        }
        match (attach_pct, detach_pct) {
            (Some(attach), Some(detach)) => {
                if !attach.is_finite() || !detach.is_finite() {
                    return Err(Validation(
                        "tranche attachment and detachment points must be finite".into(),
                    ));
                }
                if attach < 0.0 || detach <= attach {
                    return Err(Validation(
                        "tranche attach_pct must be non-negative and below detach_pct".into(),
                    ));
                }
                if detach > 100.0 {
                    return Err(Validation("tranche detach_pct must not exceed 100".into()));
                }
            }
            (None, None) => {}
            _ => {
                return Err(Validation(
                    "attach_pct and detach_pct must be set together, or both omitted so the \
                     TrancheStructure derives them from the balances"
                        .into(),
                ));
            }
        }
        Ok(())
    }

    /// Resolved attachment point in percent (`0.0` for a tranche whose
    /// points have not been derived yet).
    pub fn effective_attach_pct(&self) -> f64 {
        self.attach_pct.unwrap_or(0.0)
    }

    /// Resolved detachment point in percent (`0.0` for a tranche whose
    /// points have not been derived yet).
    pub fn effective_detach_pct(&self) -> f64 {
        self.detach_pct.unwrap_or(0.0)
    }

    /// Tranche thickness (detachment - attachment)
    pub fn thickness(&self) -> f64 {
        self.effective_detach_pct() - self.effective_attach_pct()
    }

    /// Calculate the dollar loss allocated to this tranche given cumulative pool losses.
    ///
    /// Uses attachment/detachment point convention (INTEX/Moody's Analytics):
    /// - Losses below attachment: zero allocation to this tranche
    /// - Losses between attachment and detachment: proportional allocation
    /// - Losses above detachment: tranche fully impaired (loss = original balance)
    ///
    /// # Arguments
    /// * `cumulative_loss_pct` - Cumulative net loss in percentage points of
    ///   performing pool balance, in `[0, 100]` (for example, `12.0` means 12%).
    ///
    /// # Errors
    ///
    /// Returns an error when `cumulative_loss_pct` is non-finite.
    pub fn loss_allocation(&self, cumulative_loss_pct: f64) -> finstack_quant_core::Result<Money> {
        if cumulative_loss_pct <= self.effective_attach_pct() {
            // Losses have not reached this tranche's subordination
            Ok(Money::from((0_i64, self.original_balance.currency())))
        } else if cumulative_loss_pct >= self.effective_detach_pct() {
            // Tranche fully impaired — written down to zero
            Ok(self.original_balance)
        } else {
            // Partial loss: only the portion between attachment and detachment
            let loss_within_tranche_pct = cumulative_loss_pct - self.effective_attach_pct();
            let loss_rate = loss_within_tranche_pct / self.thickness();
            self.original_balance.checked_mul_f64(loss_rate)
        }
    }

    /// Builder methods for fluent construction
    #[must_use]
    pub fn with_rating(mut self, rating: CreditRating) -> Self {
        self.rating = Some(rating);
        self
    }
}

/// Builder for creating tranches with validation
pub struct TrancheBuilder {
    id: Option<String>,
    attach_pct: Option<f64>,
    detach_pct: Option<f64>,
    seniority: Option<TrancheSeniority>,
    original_balance: Option<Money>,
    coupon: Option<RateSpec>,
    maturity: Option<Date>,
    rating: Option<CreditRating>,
    frequency: Tenor,
    day_count: DayCount,
    pik_enabled: bool,
    non_deferrable: Option<bool>,
    current_balance: Option<Money>,
    deferred_interest: Option<Money>,
    payment_priority: u32,
    oc_trigger: Option<CoverageTrigger>,
    ic_trigger: Option<CoverageTrigger>,
    attributes: Option<Attributes>,
}

impl TrancheBuilder {
    /// Empty builder with the tranche defaults (quarterly, Act/360); reached
    /// through [`Tranche::builder`].
    fn new() -> Self {
        Self {
            id: None,
            attach_pct: None,
            detach_pct: None,
            seniority: None,
            original_balance: None,
            coupon: None,
            maturity: None,
            rating: None,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            pik_enabled: false,
            non_deferrable: None,
            current_balance: None,
            deferred_interest: None,
            payment_priority: 0,
            oc_trigger: None,
            ic_trigger: None,
            attributes: None,
        }
    }

    /// Set tranche ID
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Set attachment and detachment points (as percentages)
    #[must_use]
    pub fn attach_detach(mut self, attachment: f64, detachment: f64) -> Self {
        self.attach_pct = Some(attachment);
        self.detach_pct = Some(detachment);
        self
    }

    /// Set the attachment point alone; pair it with [`Self::detach_pct`].
    ///
    /// # Arguments
    ///
    /// * `attachment` - Attachment point in percent of the pool (0 = first loss).
    #[must_use]
    pub fn attach_pct(mut self, attachment: f64) -> Self {
        self.attach_pct = Some(attachment);
        self
    }

    /// Set the detachment point alone; pair it with [`Self::attach_pct`].
    ///
    /// # Arguments
    ///
    /// * `detachment` - Detachment point in percent of the pool (100 = top of the structure).
    #[must_use]
    pub fn detach_pct(mut self, detachment: f64) -> Self {
        self.detach_pct = Some(detachment);
        self
    }

    /// Set tranche seniority level
    #[must_use]
    pub fn seniority(mut self, seniority: TrancheSeniority) -> Self {
        self.seniority = Some(seniority);
        self
    }

    /// Set original tranche balance
    #[must_use]
    pub fn balance(mut self, balance: Money) -> Self {
        self.original_balance = Some(balance);
        self
    }

    /// Set coupon specification (fixed or floating)
    #[must_use]
    pub fn coupon(mut self, coupon: RateSpec) -> Self {
        self.coupon = Some(coupon);
        self
    }

    /// Set legal maturity date
    #[must_use]
    pub fn maturity(mut self, date: Date) -> Self {
        self.maturity = Some(date);
        self
    }

    /// Set credit rating
    #[must_use]
    pub fn rating(mut self, rating: CreditRating) -> Self {
        self.rating = Some(rating);
        self
    }

    /// Set payment frequency
    #[must_use]
    pub fn frequency(mut self, frequency: Tenor) -> Self {
        self.frequency = frequency;
        self
    }

    /// Set day count convention
    #[must_use]
    pub fn day_count(mut self, day_count: DayCount) -> Self {
        self.day_count = day_count;
        self
    }

    /// Enable PIK (payment-in-kind) accretion for interest shortfalls.
    #[must_use]
    pub fn pik_enabled(mut self, enabled: bool) -> Self {
        self.pik_enabled = enabled;
        self
    }

    /// Mark the coupon non-deferrable (paid from principal proceeds when
    /// interest falls short) or deferrable, overriding the seniority
    /// convention.
    ///
    /// # Arguments
    ///
    /// * `non_deferrable` - `true` for a coupon the trust must pay in full
    ///   every period, `false` for one that defers.
    #[must_use]
    pub fn non_deferrable(mut self, non_deferrable: bool) -> Self {
        self.non_deferrable = Some(non_deferrable);
        self
    }

    /// Set the current (factored) balance; defaults to the original balance.
    ///
    /// # Arguments
    ///
    /// * `balance` - Outstanding principal today, in the tranche currency,
    ///   at most the original balance.
    #[must_use]
    pub fn current_balance(mut self, balance: Money) -> Self {
        self.current_balance = Some(balance);
        self
    }

    /// Set interest already deferred (unpaid, still owed) at closing.
    ///
    /// # Arguments
    ///
    /// * `amount` - Deferred interest carried into the projection, in the
    ///   tranche currency; zero when omitted.
    #[must_use]
    pub fn deferred_interest(mut self, amount: Money) -> Self {
        self.deferred_interest = Some(amount);
        self
    }

    /// Attach a per-tranche overcollateralization trigger.
    ///
    /// # Arguments
    ///
    /// * `trigger` - Breach/cure levels and the consequence applied while
    ///   breached.
    #[must_use]
    pub fn oc_trigger(mut self, trigger: CoverageTrigger) -> Self {
        self.oc_trigger = Some(trigger);
        self
    }

    /// Attach a per-tranche interest-coverage trigger.
    ///
    /// # Arguments
    ///
    /// * `trigger` - Breach/cure levels and the consequence applied while
    ///   breached.
    #[must_use]
    pub fn ic_trigger(mut self, trigger: CoverageTrigger) -> Self {
        self.ic_trigger = Some(trigger);
        self
    }

    /// Set free-form attributes (tags and metadata) on the tranche.
    ///
    /// # Arguments
    ///
    /// * `attributes` - Attribute bag replacing the empty default.
    #[must_use]
    pub fn attributes(mut self, attributes: Attributes) -> Self {
        self.attributes = Some(attributes);
        self
    }

    /// Set the explicit waterfall payment priority rank (`1` = most senior).
    ///
    /// Leaving `0` (the default) lets [`TrancheStructure::new`] assign distinct
    /// ranks from seniority and input order; supplying a positive rank on every
    /// tranche preserves authored pari-passu ranks through serialization.
    ///
    /// # Arguments
    ///
    /// * `priority` - Payment priority rank (`0` = derive automatically, `>= 1` = authored rank).
    #[must_use]
    pub fn payment_priority(mut self, priority: u32) -> Self {
        self.payment_priority = priority;
        self
    }

    /// Build the tranche with validation.
    ///
    /// Attachment and detachment points may both be omitted, in which case
    /// [`TrancheStructure::new`] derives them from the balance shares;
    /// supplying only one of the two is an error.
    pub fn build(self) -> finstack_quant_core::Result<Tranche> {
        let id = self.id.ok_or_else(|| {
            finstack_quant_core::Error::Validation("Tranche requires id".to_string())
        })?;
        let seniority = self.seniority.ok_or_else(|| {
            finstack_quant_core::Error::Validation("Tranche requires seniority".to_string())
        })?;
        let original_balance = self.original_balance.ok_or_else(|| {
            finstack_quant_core::Error::Validation("Tranche requires original_balance".to_string())
        })?;

        let coupon = self.coupon.ok_or_else(|| {
            finstack_quant_core::Error::Validation("Tranche requires coupon".to_string())
        })?;
        let maturity = self.maturity.ok_or_else(|| {
            finstack_quant_core::Error::Validation("Tranche requires maturity".to_string())
        })?;

        let mut tranche = Tranche::with_optional_bounds(
            id,
            self.attach_pct,
            self.detach_pct,
            seniority,
            original_balance,
            coupon,
            maturity,
        )?;

        if let Some(rating) = self.rating {
            tranche = tranche.with_rating(rating);
        }

        tranche.frequency = self.frequency;
        tranche.day_count = self.day_count;
        tranche.pik_enabled = self.pik_enabled;
        tranche.non_deferrable = self.non_deferrable;
        if let Some(balance) = self.current_balance {
            tranche.current_balance = balance;
        }
        if let Some(deferred) = self.deferred_interest {
            tranche.deferred_interest = deferred;
        }
        tranche.oc_trigger = self.oc_trigger;
        tranche.ic_trigger = self.ic_trigger;
        tranche.payment_priority = self.payment_priority;
        if let Some(attributes) = self.attributes {
            tranche.attributes = attributes;
        }

        Ok(tranche)
    }
}

/// Collection of tranches forming the capital structure
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TrancheStructure {
    /// Ordered tranches (typically sorted by payment priority)
    pub tranches: Vec<Tranche>,
    /// Common currency of every tranche, fixed at assembly.
    #[serde(skip)]
    currency: Currency,
}

/// Deserialize a `TrancheStructure` through the same validation +
/// `payment_priority` assignment path as [`TrancheStructure::new`].
///
/// When every tranche omits `payment_priority` (or carries `0`), priorities
/// are assigned from structural seniority; positive wire priorities are
/// preserved so pari-passu structures round-trip cleanly.
impl<'de> Deserialize<'de> for TrancheStructure {
    fn deserialize<D>(deserializer: D) -> core::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawTrancheStructure {
            tranches: Vec<Tranche>,
        }
        let raw = RawTrancheStructure::deserialize(deserializer)?;
        TrancheStructure::new(raw.tranches).map_err(serde::de::Error::custom)
    }
}

impl TrancheStructure {
    /// Create new tranche structure.
    ///
    /// Assigns each tranche a distinct `payment_priority` by seniority, using
    /// input order to break ties. Resolves omitted boundaries from balance
    /// shares and checks continuity in attachment order without reordering notes.
    ///
    /// # Arguments
    ///
    /// * `tranches` - Non-empty set of notes in the desired reporting order.
    ///   Notes of equal seniority must be supplied in payment order.
    pub fn new(mut tranches: Vec<Tranche>) -> finstack_quant_core::Result<Self> {
        if tranches.is_empty() {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        // Assign deterministic, distinct payment priorities by structural rank,
        // or preserve caller-supplied positive priorities (for pari-passu
        // structures, Record 02 item 6). Reject mixed zero and positive values
        // so partial wire priorities are never silently overwritten.
        Self::assign_priorities(&mut tranches)?;

        // Notes built without points take the balance-share boundaries;
        // declared points are then validated against those same shares.
        Self::resolve_attachment_points(&mut tranches)?;

        let currency = tranches[0].original_balance.currency();
        let structure = Self { tranches, currency };
        structure.validate_structure()?;
        Ok(structure)
    }

    /// Currency shared by every tranche in the structure.
    #[inline]
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// Look up a tranche by its identifier.
    ///
    /// # Arguments
    ///
    /// * `tranche_id` - Tranche identifier (`Tranche::id`) to find; matched
    ///   exactly and case-sensitively.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] with id
    /// `tranche:<tranche_id>` when no tranche in the structure has that id.
    pub fn require(&self, tranche_id: &str) -> finstack_quant_core::Result<&Tranche> {
        self.tranches
            .iter()
            .find(|t| t.id.as_str() == tranche_id)
            .ok_or_else(|| {
                finstack_quant_core::InputError::NotFound {
                    id: format!("tranche:{tranche_id}"),
                }
                .into()
            })
    }

    /// Total original balance of all tranches combined.
    ///
    /// # Errors
    ///
    /// Returns a currency-mismatch error if a tranche was mutated into a
    /// different currency after assembly.
    pub fn total_size(&self) -> finstack_quant_core::Result<Money> {
        self.tranches
            .iter()
            .try_fold(Money::from((0_i64, self.currency)), |acc, t| {
                acc.checked_add(t.original_balance)
            })
    }

    /// Create a structure whose attachment and detachment points come from
    /// the balance shares alone: any declared points are discarded, the
    /// first-loss class attaches at 0 and the most senior class detaches at
    /// 100, in payment-priority order.
    ///
    /// # Arguments
    ///
    /// * `tranches` - Notes of the capital structure; their `seniority` and
    ///   `original_balance` decide the derived boundaries.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::new`] (empty structure, mixed
    /// currencies, non-positive balances).
    pub fn from_balances(mut tranches: Vec<Tranche>) -> finstack_quant_core::Result<Self> {
        for tranche in &mut tranches {
            tranche.attach_pct = None;
            tranche.detach_pct = None;
        }
        Self::new(tranches)
    }

    /// Balance-share boundaries per tranche in the input order: the most
    /// junior rank (highest `payment_priority`) attaches at 0 and each senior
    /// rank stacks on top; the most senior rank detaches at exactly 100.
    /// Pari-passu tranches sharing the same `payment_priority` share a single
    /// combined `(attach_pct, detach_pct)` band (Record 02 item 6).
    fn derived_attachment_points(
        tranches: &[Tranche],
    ) -> finstack_quant_core::Result<Vec<(f64, f64)>> {
        let total: f64 = tranches.iter().map(|t| t.original_balance.amount()).sum();
        if !total.is_finite() || total <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "tranche structure needs a positive total original balance to derive attachment points".to_string(),
            ));
        }
        let mut by_priority: std::collections::BTreeMap<std::cmp::Reverse<u32>, Vec<usize>> =
            std::collections::BTreeMap::new();
        for (idx, t) in tranches.iter().enumerate() {
            by_priority
                .entry(std::cmp::Reverse(t.payment_priority))
                .or_default()
                .push(idx);
        }
        let mut points = vec![(0.0, 0.0); tranches.len()];
        let mut cumulative = 0.0;
        let group_count = by_priority.len();
        for (rank, (_prio, indices)) in by_priority.into_iter().enumerate() {
            let group_bal: f64 = indices
                .iter()
                .map(|&i| tranches[i].original_balance.amount())
                .sum();
            let share = group_bal / total * 100.0;
            let detachment = if rank + 1 == group_count {
                100.0
            } else {
                cumulative + share
            };
            for idx in indices {
                points[idx] = (cumulative, detachment);
            }
            cumulative = detachment;
        }
        Ok(points)
    }

    /// Derive authoritative attachment/detachment points from balance shares
    /// and payment-priority ranks (Record 02 item 6). When a caller supplies
    /// legacy `attach_pct`/`detach_pct` fields, their thickness is validated
    /// to match the exact balance share (retiring `THICKNESS_TOLERANCE_PCT = 0.5`)
    /// and the stored band is set to the canonical junior-to-senior derived band.
    fn resolve_attachment_points(tranches: &mut [Tranche]) -> finstack_quant_core::Result<()> {
        let derived = Self::derived_attachment_points(tranches)?;
        const EXACT_TOL: f64 = 1e-6;
        for (tranche, (attachment, detachment)) in tranches.iter_mut().zip(derived) {
            let expected_thickness = detachment - attachment;
            match (tranche.attach_pct, tranche.detach_pct) {
                (Some(a), Some(d)) => {
                    let authored_thickness = d - a;
                    if (authored_thickness - expected_thickness).abs() > EXACT_TOL {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "tranche '{}' authored thickness {authored_thickness:.6}% \
                             [{a}, {d}] conflicts with balance shares ({expected_thickness:.6}%, \
                             derived band [{attachment:.6}, {detachment:.6}])",
                            tranche.id
                        )));
                    }
                    tranche.attach_pct = Some(attachment);
                    tranche.detach_pct = Some(detachment);
                }
                (None, None) => {
                    tranche.attach_pct = Some(attachment);
                    tranche.detach_pct = Some(detachment);
                }
                _ => {
                    return Err(finstack_quant_core::Error::Validation(
                        "attach_pct and detach_pct must both be omitted or both match the derived balance band"
                            .to_string(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Assign a structurally ranked, distinct `payment_priority` to each tranche.
    ///
    /// A real CLO/ABS carries multiple notes at one `TrancheSeniority` (Class
    /// A-1, A-2, A-3 all `Senior`); deriving `payment_priority` from the
    /// 4-valued seniority enum directly collapses them onto one value, which
    /// breaks `senior_to` (a strict `<` filter) and
    /// the OC/IC coverage denominators built on them.
    ///
    /// Ranking rule: `(TrancheSeniority discriminant ASCENDING, then original
    /// input-vector index ASCENDING)`. The seniority enum
    /// (`Senior < Mezzanine < Subordinated < Equity`) is the unambiguous
    /// structural ordering — the senior class is paid first and gets priority
    /// `1` (`1 = most senior`). The input-vector index breaks ties so that
    /// multiple notes at one seniority receive *distinct* strictly-increasing
    /// priorities; callers must therefore pass pari-passu Class A-1/A-2/A-3 in
    /// seniority order.
    ///
    /// Ranking on the seniority enum (rather than `attach_pct`) is
    /// deliberate: `attach_pct` is used inconsistently across the
    /// codebase's deals (some put the senior class at `0%`, some at the top of
    /// the stack), whereas `TrancheSeniority` is unambiguous. This preserves
    /// the historical relative ordering for every distinct-seniority deal and
    /// only changes behavior for genuinely same-seniority notes (the bug).
    ///
    /// After assignment the priorities are `1..=n`, distinct and contiguous.
    fn assign_priorities(tranches: &mut [Tranche]) -> finstack_quant_core::Result<()> {
        let all_positive = tranches.iter().all(|t| t.payment_priority > 0);
        let all_zero = tranches.iter().all(|t| t.payment_priority == 0);
        if all_positive {
            return Ok(());
        }
        if !all_zero {
            return Err(finstack_quant_core::Error::Validation(
                "tranche payment_priority must be omitted (0) on all tranches or supplied (> 0) on all tranches"
                    .to_string(),
            ));
        }
        // Rank indices by seniority discriminant ascending, input index
        // ascending as the tie-break for sequential same-seniority notes.
        let mut order: Vec<usize> = (0..tranches.len()).collect();
        order.sort_by(|&a, &b| {
            // `TrancheSeniority` derives `Ord` (Senior < Mezzanine <
            // Subordinated < Equity); the input-index tie-break orders
            // genuinely sequential same-seniority notes by caller order.
            tranches[a]
                .seniority
                .cmp(&tranches[b].seniority)
                .then(a.cmp(&b))
        });
        for (rank, &idx) in order.iter().enumerate() {
            tranches[idx].payment_priority = (rank as u32) + 1;
        }

        // Priorities are distinct and contiguous (1..=n) by construction.
        debug_assert!(
            {
                let mut prios: Vec<u32> = tranches.iter().map(|t| t.payment_priority).collect();
                prios.sort_unstable();
                prios == (1..=tranches.len() as u32).collect::<Vec<_>>()
            },
            "assigned payment priorities must be distinct and contiguous 1..=n"
        );
        Ok(())
    }

    /// Check the capital structure in attachment order without changing the
    /// caller's order, which breaks ties between notes of equal seniority.
    pub(super) fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        let tranches = &self.tranches;
        for tranche in tranches {
            Tranche::validate_original_terms(
                tranche.original_balance,
                tranche.attach_pct,
                tranche.detach_pct,
            )?;
        }

        let derived = Self::derived_attachment_points(tranches)?;
        const TOLERANCE: f64 = 1e-6;
        for (tranche, (expected_attach, expected_detach)) in tranches.iter().zip(derived) {
            if (tranche.effective_attach_pct() - expected_attach).abs() > TOLERANCE
                || (tranche.effective_detach_pct() - expected_detach).abs() > TOLERANCE
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "tranche '{}' attachment/detachment [{}, {}] does not match balance-derived \
                     band [{expected_attach:.6}, {expected_detach:.6}]",
                    tranche.id,
                    tranche.effective_attach_pct(),
                    tranche.effective_detach_pct(),
                )));
            }
        }

        let currency = self.currency;
        for tranche in tranches {
            if tranche.original_balance.currency() != currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: currency,
                    actual: tranche.original_balance.currency(),
                });
            }
        }

        Ok(())
    }

    /// Get tranches strictly senior to a given tranche.
    ///
    /// # Arguments
    ///
    /// * `tranche_id` - Identifier of the target tranche; must exist in the structure.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] when `tranche_id`
    /// is not in the structure (Record 02 item 7).
    pub fn senior_to(&self, tranche_id: &str) -> finstack_quant_core::Result<Vec<&Tranche>> {
        let target = self.require(tranche_id)?;
        Ok(self
            .tranches
            .iter()
            .filter(|t| t.payment_priority < target.payment_priority)
            .collect())
    }

    /// Get total balance of senior tranches, propagating unknown-tranche,
    /// currency, or overflow errors.
    ///
    /// # Arguments
    ///
    /// * `tranche_id` - Identifier of the target tranche whose senior notes are summed.
    ///
    /// # Errors
    ///
    /// Returns `NotFound` when `tranche_id` is unknown, or an error if adding
    /// senior balances overflows or mixes currencies.
    pub fn senior_balance(&self, tranche_id: &str) -> finstack_quant_core::Result<Money> {
        self.senior_to(tranche_id)?
            .iter()
            .try_fold(Money::from((0_i64, self.currency)), |acc, t| {
                acc.checked_add(t.current_balance)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::Month;

    fn test_date() -> Date {
        Date::from_calendar_date(2024, Month::January, 1).expect("valid date")
    }

    #[test]
    fn constructor_serde_and_structure_validate_original_terms() {
        let create = |original_balance, attach, detach| {
            Tranche::new(
                "A",
                attach,
                detach,
                TrancheSeniority::Senior,
                Money::from((original_balance, Currency::USD)),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                test_date(),
            )
        };
        let valid = create(100_i64, 0.0, 100.0).expect("valid terms");
        for balance in [-1_i64, 0] {
            assert!(create(balance, 0.0, 100.0).is_err());
            let mut invalid = valid.clone();
            invalid.original_balance = Money::from((balance, Currency::USD));
            let wire = serde_json::to_value(&invalid).expect("serialize terms");
            assert!(serde_json::from_value::<Tranche>(wire).is_err());
            assert!(TrancheStructure::new(vec![invalid]).is_err());
        }

        assert!(create(100, f64::NAN, 100.0).is_err());
        assert!(create(100, 0.0, f64::INFINITY).is_err());
        let mut incomplete = valid;
        incomplete.detach_pct = None;
        let wire = serde_json::to_value(&incomplete).expect("serialize terms");
        assert!(serde_json::from_value::<Tranche>(wire).is_err());
        assert!(TrancheStructure::new(vec![incomplete.clone()]).is_err());

        incomplete.attach_pct = None;
        let wire = serde_json::to_value(&incomplete).expect("serialize terms");
        let tranche = serde_json::from_value::<Tranche>(wire).expect("both points omitted");
        let structure = TrancheStructure::new(vec![tranche]).expect("derive points");
        let resolved = &structure.tranches[0];
        assert_eq!(resolved.attach_pct, Some(0.0));
        assert_eq!(resolved.detach_pct, Some(100.0));
    }

    #[test]
    fn builder_requires_both_attachment_points_or_neither() {
        let builder = || {
            Tranche::builder()
                .id("A")
                .seniority(TrancheSeniority::Senior)
                .balance(Money::from((10_000_000_i64, Currency::USD)))
                .coupon(RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                })
                .maturity(test_date())
        };
        let both = builder()
            .detach_pct(100.0)
            .attach_pct(10.0)
            .build()
            .expect("both points");
        assert_eq!(
            (both.attach_pct, both.detach_pct),
            (Some(10.0), Some(100.0))
        );
        let neither = builder().build().expect("no points");
        assert_eq!((neither.attach_pct, neither.detach_pct), (None, None));
        let error = builder()
            .detach_pct(100.0)
            .build()
            .expect_err("one point only");
        assert!(
            error
                .to_string()
                .contains("attach_pct and detach_pct must be set together"),
            "{error}"
        );
    }

    #[test]
    fn test_tranche_creation() {
        let tranche = Tranche::new(
            "EQUITY",
            0.0,
            10.0,
            TrancheSeniority::Equity,
            Money::from((100_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(12, 2),
            },
            test_date(),
        )
        .expect("should succeed");

        assert_eq!(tranche.attach_pct, Some(0.0));
        assert_eq!(tranche.detach_pct, Some(10.0));
        assert_eq!(tranche.thickness(), 10.0);
    }

    #[test]
    fn test_loss_allocation() {
        let tranche = Tranche::new(
            "MEZZ",
            10.0,
            15.0,
            TrancheSeniority::Mezzanine,
            Money::from((50_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(8, 2),
            },
            test_date(),
        )
        .expect("should succeed");

        // No loss case
        let loss = tranche.loss_allocation(5.0).expect("loss");
        assert_eq!(loss.amount(), 0.0);

        // Partial loss case (12% cumulative loss)
        let loss = tranche.loss_allocation(12.0).expect("loss");
        assert!(loss.amount() > 0.0);
        assert!(loss.amount() < tranche.original_balance.amount());

        // Full loss case (20% cumulative loss)
        let loss = tranche.loss_allocation(20.0).expect("loss");
        assert_eq!(loss.amount(), tranche.original_balance.amount());
    }

    #[test]
    fn test_tranche_structure_validation() {
        let equity = Tranche::builder()
            .id("EQUITY")
            .attach_detach(0.0, 10.0)
            .seniority(TrancheSeniority::Equity)
            .balance(Money::from((100_000_000_i64, Currency::USD)))
            .coupon(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(12, 2),
            })
            .maturity(test_date())
            .build()
            .expect("should succeed");

        let senior = Tranche::builder()
            .id("SENIOR")
            .attach_detach(10.0, 100.0)
            .seniority(TrancheSeniority::Senior)
            .balance(Money::from((900_000_000_i64, Currency::USD)))
            .coupon(RateSpec::Floating(
                finstack_quant_cashflows::builder::FloatingRateSpec {
                    index_id: "SOFR-3M".into(),
                    forward_curve_id: Some(CurveId::new("SOFR-3M".to_string())),
                    spread_bp: rust_decimal::Decimal::try_from(150.0).expect("valid"),
                    gearing: rust_decimal::Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_cap_bp: None,
                    all_in_floor_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: None,
                    reset_lag_days: 2,
                    fixing_calendar_id: None,
                    compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                    overnight_basis: None,
                    index_day_count: None,
                },
            ))
            .maturity(test_date())
            .build()
            .expect("should succeed");

        let structure = TrancheStructure::new(vec![equity, senior]).expect("should succeed");
        assert_eq!(structure.tranches.len(), 2);
        assert_eq!(
            structure.total_size().expect("total").amount(),
            1_000_000_000.0
        );
    }

    #[test]
    fn test_coverage_trigger() {
        let trigger = CoverageTrigger {
            cure_level: Some(1.25),
            ..CoverageTrigger::new(1.20, TriggerConsequence::DivertCashFlow)
        };

        // Breach scenario
        assert!(trigger.is_breached(1.15));
        assert!(!trigger.is_cured(1.22)); // Below cure level
        assert!(trigger.is_cured(1.26)); // Above cure level

        // Not breached
        assert!(!trigger.is_breached(1.25));
    }

    #[test]
    fn production_waterfall_breached_trigger_requires_cure_threshold() {
        let mut trigger = CoverageTrigger {
            cure_level: Some(1.25),
            ..CoverageTrigger::new(1.20, TriggerConsequence::DivertCashFlow)
        };
        trigger.breach_date = Some(test_date());
        assert!(
            trigger.is_breached(1.22),
            "an existing breach persists until the cure threshold"
        );
        assert!(!trigger.is_breached(1.25));
    }

    #[test]
    fn pari_passu_tranche_structure_round_trips_json_cleanly() {
        let mat = test_date();
        let coupon = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        };
        let mut a1 = Tranche::new(
            "A-1",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((40_000_000_i64, Currency::USD)),
            coupon.clone(),
            mat,
        )
        .expect("A-1");
        a1.payment_priority = 1;
        let mut a2 = Tranche::new(
            "A-2",
            20.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((40_000_000_i64, Currency::USD)),
            coupon,
            mat,
        )
        .expect("A-2");
        a2.payment_priority = 1;
        let mut eq = Tranche::new(
            "EQ",
            0.0,
            20.0,
            TrancheSeniority::Equity,
            Money::from((20_000_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::ZERO,
            },
            mat,
        )
        .expect("EQ");
        eq.payment_priority = 2;

        let structure = TrancheStructure::new(vec![a1, a2, eq]).expect("pari-passu structure");
        let json = serde_json::to_string(&structure).expect("serialize pari-passu structure");
        let restored: TrancheStructure =
            serde_json::from_str(&json).expect("deserialize pari-passu structure");

        assert_eq!(restored.tranches.len(), 3);
        assert_eq!(restored.tranches[0].payment_priority, 1);
        assert_eq!(restored.tranches[1].payment_priority, 1);
        assert_eq!(restored.tranches[2].payment_priority, 2);
        assert_eq!(restored.tranches[0].attach_pct, Some(20.0));
        assert_eq!(restored.tranches[0].detach_pct, Some(100.0));
        assert_eq!(restored.tranches[1].attach_pct, Some(20.0));
        assert_eq!(restored.tranches[1].detach_pct, Some(100.0));
        assert_eq!(restored.tranches[2].attach_pct, Some(0.0));
        assert_eq!(restored.tranches[2].detach_pct, Some(20.0));
        assert!(restored.senior_to("A-1").expect("senior_to A-1").is_empty());
        assert!(restored.senior_to("A-2").expect("senior_to A-2").is_empty());
        assert_eq!(restored.senior_to("EQ").expect("senior_to EQ").len(), 2);
    }
}
