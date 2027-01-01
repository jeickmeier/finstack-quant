//! Core structured-credit deal structs ([`StructuredCredit`], [`MarketConditions`], [`Metadata`], [`CreditModelConfig`]).

use super::*;

use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};

use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};

use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use serde::{Deserialize, Serialize};

/// Market conditions that affect prepayment behavior.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarketConditions {
    /// Finite annual decimal refinancing rate for RefinancingBurnout incentives; may be negative.
    pub refi_rate: f64,
}

/// Provenance identifying the versioned starter assumption profile used to
/// construct a deal via [`StructuredCredit::new_standard`] (Record 01 item 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StarterProfileProvenance {
    /// Starter profile identifier resolved in the embedded assumption registry.
    pub profile_id: String,
    /// Schema version of the embedded assumption registry document.
    pub schema_version: String,
}

/// Deal metadata (counterparties and identifiers).
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    /// Manager identifier (for CLO).
    pub manager_id: Option<String>,
    /// Servicer identifier (for ABS/RMBS/CMBS).
    pub servicer_id: Option<String>,
    /// Master servicer identifier (for CMBS/RMBS).
    pub master_servicer_id: Option<String>,
    /// Special servicer identifier (for CMBS).
    pub special_servicer_id: Option<String>,
    /// Trustee identifier (for ABS).
    pub trustee_id: Option<String>,
}

/// Configuration for deterministic + optional stochastic credit behavior models.
///
/// This groups the "credit model" knobs of [`StructuredCredit`] and of the
/// asset-backed facility. Both embed it with `#[serde(flatten)]`, so on the
/// wire its keys sit beside the instrument's own.
///
/// `prepayment_spec`, `default_spec`, and `recovery_spec` are required (there
/// are no hidden generic defaults; pass explicit no-event specs when desired).
/// The remaining six model keys are optional. An unknown key is refused
/// wherever the model is read. Read on its own (a binding's `credit_model`
/// setter) the refusal comes from `deny_unknown_fields` here; read as part of
/// an instrument it comes from the instrument, which is closed too.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditModelConfig {
    /// Required deterministic prepayment model specification.
    pub prepayment_spec: PrepaymentModelSpec,

    /// Required deterministic default model specification.
    pub default_spec: DefaultModelSpec,

    /// Required deterministic recovery model specification.
    pub recovery_spec: RecoveryModelSpec,

    /// Optional stochastic prepayment model specification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stochastic_prepay_spec: Option<StochasticPrepaySpec>,

    /// Optional stochastic default model specification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stochastic_default_spec: Option<StochasticDefaultSpec>,

    /// Optional stochastic recovery model for `price_stochastic`:
    /// `LogisticNormal` recoveries move with the systematic factor (and
    /// disperse per name), so a path with heavy defaults also recovers
    /// less. `None` keeps recoveries constant at the supplied flat recovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stochastic_recovery_spec: Option<finstack_quant_models::correlation::RecoverySpec>,

    /// Optional correlation structure for stochastic modeling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation_structure: Option<CorrelationStructure>,

    /// Explicit annual mean-reversion speed `κ >= 0` for the systematic
    /// stochastic factor (`0.0` = persistent single-draw factor across the
    /// horizon). Required when running stochastic rate/default/recovery models
    /// whose specification does not itself carry a mean-reversion speed
    /// (Record 15 item 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor_mean_reversion: Option<f64>,

    /// Optional roll-rate delinquency model with servicer advancing and loan
    /// modification. Asset and rep-line pools only: the default model then
    /// feeds the first delinquency bucket and only the roll out of the last
    /// bucket charges off. See [`DelinquencyModel`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delinquency: Option<DelinquencyModel>,

    /// Optional credit-card master-trust portfolio model. Asset and rep-line
    /// pools only: the pool is the investor interest in the receivables, the
    /// spec's payment rate, portfolio yield and charge-off rate replace the
    /// prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardPortfolioSpec>,
}

/// Builder-only staging state for [`CreditModelConfig`] with no generic
/// defaults: every field starts as `None`, and [`Self::finish`] fails unless
/// `prepayment_spec`, `default_spec`, and `recovery_spec` are all set.
#[derive(Debug, Clone, Default)]
pub(crate) struct CreditModelDraft {
    pub(crate) prepayment_spec: Option<PrepaymentModelSpec>,
    pub(crate) default_spec: Option<DefaultModelSpec>,
    pub(crate) recovery_spec: Option<RecoveryModelSpec>,
    pub(crate) stochastic_prepay_spec: Option<StochasticPrepaySpec>,
    pub(crate) stochastic_default_spec: Option<StochasticDefaultSpec>,
    pub(crate) stochastic_recovery_spec: Option<finstack_quant_models::correlation::RecoverySpec>,
    pub(crate) correlation_structure: Option<CorrelationStructure>,
    pub(crate) factor_mean_reversion: Option<f64>,
    pub(crate) delinquency: Option<DelinquencyModel>,
    pub(crate) card: Option<CardPortfolioSpec>,
}

impl From<CreditModelConfig> for CreditModelDraft {
    fn from(config: CreditModelConfig) -> Self {
        Self {
            prepayment_spec: Some(config.prepayment_spec),
            default_spec: Some(config.default_spec),
            recovery_spec: Some(config.recovery_spec),
            stochastic_prepay_spec: config.stochastic_prepay_spec,
            stochastic_default_spec: config.stochastic_default_spec,
            stochastic_recovery_spec: config.stochastic_recovery_spec,
            correlation_structure: config.correlation_structure,
            factor_mean_reversion: config.factor_mean_reversion,
            delinquency: config.delinquency,
            card: config.card,
        }
    }
}

impl CreditModelDraft {
    pub(crate) fn finish(
        self,
        builder_name: &str,
    ) -> finstack_quant_core::Result<CreditModelConfig> {
        let mut missing = Vec::new();
        if self.prepayment_spec.is_none() {
            missing.push("prepayment_spec");
        }
        if self.default_spec.is_none() {
            missing.push("default_spec");
        }
        if self.recovery_spec.is_none() {
            missing.push("recovery_spec");
        }
        if let (Some(prepayment_spec), Some(default_spec), Some(recovery_spec)) =
            (self.prepayment_spec, self.default_spec, self.recovery_spec)
        {
            return Ok(CreditModelConfig {
                prepayment_spec,
                default_spec,
                recovery_spec,
                stochastic_prepay_spec: self.stochastic_prepay_spec,
                stochastic_default_spec: self.stochastic_default_spec,
                stochastic_recovery_spec: self.stochastic_recovery_spec,
                correlation_structure: self.correlation_structure,
                factor_mean_reversion: self.factor_mean_reversion,
                delinquency: self.delinquency,
                card: self.card,
            });
        }
        let mut names = missing.into_iter();
        let mut message = format!("{builder_name}: missing required field");
        if let Some(first) = names.next() {
            message.push_str(" '");
            message.push_str(first);
            message.push('\'');
        }
        if let Some(second) = names.next() {
            message.push_str(" (also missing: '");
            message.push_str(second);
            message.push('\'');
            for name in names {
                message.push_str(", '");
                message.push_str(name);
                message.push('\'');
            }
            message.push(')');
        }
        Err(finstack_quant_core::Error::Validation(message))
    }
}

/// Unified structured credit instrument representation.
///
/// This single type handles CLO, ABS, CMBS, and RMBS instruments using
/// composition for deal-specific differences.
#[derive(
    Clone,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct StructuredCredit {
    /// Unique instrument identifier.
    pub id: InstrumentId,

    /// Deal classification (ABS/CLO/CMBS/RMBS).
    pub deal_type: DealType,

    /// Asset pool definition.
    pub pool: AssetPool,

    /// Tranche structure.
    pub tranches: TrancheStructure,

    /// Key dates.
    /// Deal closing date (issuance).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub closing_date: Date,
    /// First payment date to tranches.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub first_payment_date: Date,
    /// Legal final maturity date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,

    /// Buyer settlement date for clean/dirty price and spread metrics.
    /// `None` uses the valuation date. Cashflows payable on or before settlement
    /// belong to the seller; model PV remains measured on the valuation date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub quote_settlement_date: Option<Date>,

    /// Compounding of the deal's spread quotes: the Z-spread, discount margin
    /// and spread risk of every note, and the OAS unless
    /// `model_config.oas_quote_compounding` is set. Semiannual for US
    /// securities, annual for most European ones, quarterly for CLOs and many
    /// other floating notes. Never derived from the payment frequency.
    pub quote_compounding: finstack_quant_core::math::Compounding,

    /// Payment frequency for the structure.
    pub frequency: Tenor,

    /// Optional payment calendar identifier for schedule adjustments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,

    /// Business day convention for tranche payments (defaults to
    /// ModifiedFollowing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub business_day_convention: Option<BusinessDayConvention>,

    /// Discount curve for valuation.
    pub discount_curve_id: CurveId,

    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,

    /// Attributes for scenario selection.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,

    /// Credit model configuration (prepayment/default/recovery + optional stochastic specs).
    ///
    /// Serialized keys are flattened for flat JSON layout.
    #[builder(staged = crate::structured_credit::types::deal::CreditModelDraft)]
    #[serde(flatten)]
    pub credit_model: CreditModelConfig,

    /// Optional market conditions; required for routes consuming `refi_rate`
    /// (RefinancingBurnout stochastic prepayment).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_conditions: Option<MarketConditions>,

    /// Deal metadata (counterparties, identifiers).
    #[builder(default)]
    #[serde(default)]
    pub deal_metadata: Metadata,

    /// Provenance of the versioned starter profile when constructed via
    /// [`StructuredCredit::new_standard`] (Record 01 item 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter_profile: Option<StarterProfileProvenance>,

    /// Explicit valuation-date cashflow entitlement cut (Record 01 item 5):
    /// when `true`, cashflows payable on `as_of` are included in PV and
    /// repayment life; when `false`, only cashflows strictly after `as_of` are
    /// included.
    #[builder(default)]
    #[serde(default)]
    pub include_same_day_cashflows: bool,

    /// Explicit `u64` Philox RNG seed for stochastic Monte Carlo pricing
    /// (Record 01 item 6, Record 15 item 5). Either `stochastic_seed` or
    /// `instrument_pricing_overrides.model_config.mc_seed_scenario` must be
    /// supplied for stochastic pricing; implicit ID/date FNV seeding is
    /// retired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stochastic_seed: Option<u64>,

    /// Explicitly request matched reference-path draw spread attribution for
    /// pools containing stochastic revolvers (Record 16 items 5–6). When
    /// `false`, `draw_spread_attribution` is omitted (`None`) and no
    /// counterfactual waterfall replay is run.
    #[builder(default)]
    #[serde(default)]
    pub compute_draw_spread_attribution: bool,

    /// Interest rate swaps settled through the waterfall: net receipts join
    /// interest proceeds, net payments rank as senior or junior fees. See
    /// [`HedgeSwap`].
    #[builder(default)]
    #[serde(default)]
    pub hedge_swaps: Vec<HedgeSwap>,

    /// Senior transaction fees paid ahead of every note.
    ///
    /// `None` (the default) skips the fee tier. Use [`Self::with_standard_fees`]
    /// to apply the deal-type calibration from `types/constants.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fees: Option<DealFees>,

    /// Overcollateralization / interest-coverage tests evaluated each period.
    ///
    /// Each test names the tested class, its kind and level, and what a
    /// failure does with the diverted interest. The synthesized template
    /// places each test as a [`PaymentType::CoverageTest`] tier right after
    /// the interest tier of its [`CoverageTestSpec::placement_tranche`]
    /// (CLO/CBO: per-class interest tiers; ABS/RMBS/CMBS: after the single
    /// interest tier, so only residual cash turbos). A custom
    /// [`Self::waterfall`] receives them the same way. Only cash ranked below
    /// the test position can be diverted. Empty (the default) means no
    /// coverage tests run.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_valuations_structured_credit::structured_credit::CoverageTestSpec;
    ///
    /// // Class B must maintain 120% OC (tested on A + B) and 115% IC.
    /// let tests = vec![
    ///     CoverageTestSpec::oc("CLASS_B", 1.20),
    ///     CoverageTestSpec::ic("CLASS_B", 1.15),
    /// ];
    /// assert_eq!(tests[0].id, "OC_CLASS_B");
    /// ```
    ///
    /// Distinct from the per-tranche [`Tranche::oc_trigger`] /
    /// [`Tranche::ic_trigger`] (`structured_credit::CoverageTrigger`), which
    /// carry breach/cure memory and non-diversion consequences.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coverage_triggers: Vec<CoverageTestSpec>,

    /// Clean-up call pool factor threshold as a decimal fraction of the
    /// original balance (`0.10` = 10%).
    ///
    /// When the pool factor (current balance / original balance) drops below
    /// this threshold, the deal is optionally redeemed and all outstanding
    /// tranche balances are returned. Industry standard: typically 10%.
    ///
    /// Set to `None` to disable clean-up call (default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup_call_decimal: Option<f64>,

    /// Assumed optional redemption for price-to-call analytics. A deal-scope
    /// call liquidates the collateral at [`Self::liquidation_price_pct`] on
    /// the first payment date at or after the call date and redeems every
    /// note at the call price, ending the projection; a tranche-scope call
    /// leaves the deal's cashflows unchanged and only truncates that class's
    /// `*_to_call` metrics. `TrancheMetrics` always reports the to-maturity
    /// figures (projected without the call) next to the twins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_assumption: Option<CallAssumption>,

    /// Scheduled lender draws on notes after closing, ascending by date
    /// ([`TrancheDraw`]); empty for a fully funded structure.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tranche_draws: Vec<TrancheDraw>,

    /// Re-advance one note each revolving period up to its commitment and the
    /// borrowing base ([`TrancheReadvance`]); `None` for no re-advances.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tranche_readvance: Option<TrancheReadvance>,

    /// Price at which the collateral is realized when the deal is called or
    /// cleaned up, as a percent of par (`None` = par). The clean-up call is
    /// only exercised when the liquidation proceeds, pending recoveries and
    /// every cash account together cover the notes' claims.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub liquidation_price_pct: Option<f64>,

    /// How collateral losses reach the note balances.
    ///
    /// Required for pricing (Record 14 removed implicit family defaults).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_allocation: Option<LossAllocationPolicy>,

    /// When a collateral loss is booked: at default or when the defaulted
    /// loan liquidates after the recovery lag.
    ///
    /// Required for pricing (Record 14 removed implicit family defaults).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_recognition: Option<LossRecognition>,

    /// Whether the template waterfall pays senior fees and senior note
    /// interest shortfalls from principal proceeds before any note is
    /// redeemed (the CLO principal-waterfall convention).
    ///
    /// `None` (the default) follows the deal type: `true` for CLO/CBO,
    /// `false` otherwise. Ignored by a custom [`Self::waterfall`], whose tiers
    /// carry their own [`FundingSource`]; see
    /// [`Waterfall::fund_senior_interest_from_principal`] and
    /// [`Self::effective_principal_covers_senior_interest`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_covers_senior_interest: Option<bool>,

    /// Collateral valuation rules for the OC tests: rating haircuts, the
    /// value carried for defaulted collateral, the excess-CCC bucket and
    /// discount obligations. `None` values performing collateral at par with
    /// defaulted collateral at its modeled recovery. Attached to the template
    /// waterfall by [`Self::create_waterfall`], and to a custom
    /// [`Self::waterfall`] that carries no rules of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_rules: Option<CoverageRules>,

    /// Declarative waterfall rules (available-funds caps, etc.) layered onto the
    /// base waterfall each period by the simulation engine. `None` reproduces the base
    /// waterfall exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waterfall_rules: Option<WaterfallRules>,

    /// Custom payment waterfall used verbatim for pricing.
    ///
    /// `None` (the default) synthesizes the canonical sequential template from
    /// the tranche structure ([`Waterfall::standard_sequential`]) plus any
    /// [`Self::fees`]. When set, this waterfall is authoritative:
    /// [`Self::create_waterfall`] returns it (with deal-level
    /// [`Self::coverage_triggers`] appended) and no template is synthesized.
    /// [`Self::waterfall_rules`] overlays (AFC, step-down, shifting interest,
    /// controlled accumulation) still apply — they rewrite tiers generically by
    /// `payment_type`, so they compose with custom structures.
    ///
    /// The waterfall also **defines each tranche's interest claim** (not just
    /// cash allocation): an uncapped `TrancheInterest` recipient owes the full
    /// coupon accrual, a `CappedTrancheInterest` recipient owes the capped
    /// coupon (the capped-off portion is never owed and never defers), and a
    /// debt tranche with **no** interest recipient owes nothing (a
    /// principal-only class). Equity is exempt: its interest/principal split
    /// is a reporting convention driven by the tranche's metadata coupon.
    ///
    /// Constraints, enforced by `validate_invariants` and at pricing time so
    /// every construction path gets identical errors:
    /// - every tranche referenced by a tier recipient or coverage trigger must
    ///   exist in `tranches`, and tranche-keyed recipients must not target an
    ///   equity tranche (the engine records equity flows under
    ///   [`RecipientType::Equity`], paid via `ResidualCash`);
    /// - at most one interest-type recipient may name a given tranche (the
    ///   claim definition must be unambiguous);
    /// - `fees` must be `None` — senior fees are expressed as *leading*
    ///   [`PaymentType::Fee`] tiers of the custom waterfall, which then feed
    ///   the IC numerator and excess-spread/reserve sizing exactly like
    ///   template fees (fee tiers ranked below note interest are junior fees
    ///   and are deliberately not netted as senior claims);
    /// - the waterfall's `currency` must match the pool currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waterfall: Option<Waterfall>,

    /// Explicit opt-in to anchor registry CS01 / BucketedCs01 at zero Z-spread
    /// when no external price quote is supplied (Record 21 item 3). When
    /// `false` (default), registry CS01 requires a price quote (`quoted_clean_price_pct`
    /// or `quoted_dirty_price_currency`) so an anchor spread is never silently
    /// assumed.
    #[builder(default)]
    #[serde(default)]
    pub zero_z_spread_cs01: bool,
}

/// Setters for single fields of the staged [`CreditModelConfig`].
///
/// `credit_model(...)` replaces the whole configuration; these setters change
/// one field of the staged draft (starting with every field unset — no generic
/// defaults are supplied) and leave the rest.
impl StructuredCreditBuilder {
    fn staged_credit_model(&mut self) -> &mut CreditModelDraft {
        &mut self.credit_model
    }

    /// Set the deterministic prepayment model of the staged credit model.
    ///
    /// # Arguments
    ///
    /// * `value` - Prepayment curve and speed (CPR / PSA / SMM) applied to the
    ///   collateral pool.
    pub fn prepayment_spec(mut self, value: PrepaymentModelSpec) -> Self {
        self.staged_credit_model().prepayment_spec = Some(value);
        self
    }

    /// Set the deterministic default model of the staged credit model.
    ///
    /// # Arguments
    ///
    /// * `value` - Default curve and rate (CDR / SDA / MDR) applied to the
    ///   collateral pool.
    pub fn default_spec(mut self, value: DefaultModelSpec) -> Self {
        self.staged_credit_model().default_spec = Some(value);
        self
    }

    /// Set the deterministic recovery model of the staged credit model.
    ///
    /// # Arguments
    ///
    /// * `value` - Recovery rate (decimal fraction of defaulted par) and the
    ///   recovery lag in months.
    pub fn recovery_spec(mut self, value: RecoveryModelSpec) -> Self {
        self.staged_credit_model().recovery_spec = Some(value);
        self
    }

    /// Set the stochastic prepayment model used by stochastic pricing.
    ///
    /// # Arguments
    ///
    /// * `value` - Factor-driven prepayment specification; replaces any
    ///   previously staged one.
    pub fn stochastic_prepay_spec(mut self, value: StochasticPrepaySpec) -> Self {
        self.staged_credit_model().stochastic_prepay_spec = Some(value);
        self
    }

    /// Set the stochastic default model used by stochastic pricing.
    ///
    /// # Arguments
    ///
    /// * `value` - Factor-driven default specification; replaces any
    ///   previously staged one.
    pub fn stochastic_default_spec(mut self, value: StochasticDefaultSpec) -> Self {
        self.staged_credit_model().stochastic_default_spec = Some(value);
        self
    }

    /// Set the stochastic recovery model used by stochastic pricing.
    ///
    /// # Arguments
    ///
    /// * `value` - Recovery specification (constant or market-correlated);
    ///   without one, recoveries stay at the supplied flat recovery.
    pub fn stochastic_recovery_spec(
        mut self,
        value: finstack_quant_models::correlation::RecoverySpec,
    ) -> Self {
        self.staged_credit_model().stochastic_recovery_spec = Some(value);
        self
    }

    /// Set the correlation structure used by stochastic pricing.
    ///
    /// # Arguments
    ///
    /// * `value` - Pool asset dependence. Stochastic revolver spreads require an
    ///   explicit flat coefficient. Copula defaults use the copula's own input.
    pub fn correlation_structure(mut self, value: CorrelationStructure) -> Self {
        self.staged_credit_model().correlation_structure = Some(value);
        self
    }

    /// Set the roll-rate delinquency model (asset and rep-line pools only).
    ///
    /// # Arguments
    ///
    /// * `value` - Delinquency buckets, roll rates, servicer advancing and
    ///   loan-modification assumptions.
    pub fn delinquency(mut self, value: super::DelinquencyModel) -> Self {
        self.staged_credit_model().delinquency = Some(value);
        self
    }

    /// Set the credit-card master-trust portfolio model (asset and rep-line
    /// pools only).
    ///
    /// # Arguments
    ///
    /// * `value` - Payment rate, portfolio yield and charge-off rate that
    ///   replace the prepayment, coupon and default assumptions.
    pub fn card(mut self, value: super::CardPortfolioSpec) -> Self {
        self.staged_credit_model().card = Some(value);
        self
    }
}

#[cfg(test)]
mod builder_credit_model_tests {
    use super::*;

    #[test]
    fn field_setters_edit_the_staged_credit_model() {
        let prepayment = PrepaymentModelSpec::constant_cpr(0.123).expect("valid model");
        let default = DefaultModelSpec::constant_cdr(0.045).expect("valid model");
        let recovery = RecoveryModelSpec::constant(0.55, 6).expect("valid model");
        let builder = StructuredCredit::builder()
            .prepayment_spec(prepayment.clone())
            .default_spec(default.clone());
        assert_eq!(builder.credit_model.prepayment_spec, Some(prepayment));
        assert_eq!(builder.credit_model.default_spec, Some(default));
        // Unset deterministic fields stay None rather than adopting a default.
        assert_eq!(builder.credit_model.recovery_spec, None);
        let err = builder
            .credit_model
            .clone()
            .finish("StructuredCreditBuilder")
            .expect_err("missing recovery_spec must fail");
        assert!(err.to_string().contains("recovery_spec"), "{err}");

        // `credit_model` replaces the whole staged configuration.
        let replacement = CreditModelConfig {
            prepayment_spec: PrepaymentModelSpec::constant_cpr(0.05).expect("valid model"),
            default_spec: DefaultModelSpec::constant_cdr(0.01).expect("valid model"),
            recovery_spec: recovery,
            stochastic_prepay_spec: None,
            stochastic_default_spec: None,
            stochastic_recovery_spec: None,
            factor_mean_reversion: None,
            correlation_structure: None,
            delinquency: None,
            card: None,
        };
        let replaced = builder.credit_model(replacement.clone());
        assert_eq!(
            replaced.credit_model.prepayment_spec,
            Some(replacement.prepayment_spec)
        );
        assert_eq!(
            replaced.credit_model.default_spec,
            Some(replacement.default_spec)
        );
        assert_eq!(
            replaced.credit_model.recovery_spec,
            Some(replacement.recovery_spec)
        );
    }
}
