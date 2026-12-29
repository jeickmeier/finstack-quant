//! BCBS-IOSCO regulatory schedule-based IM calculator.
//!
//! Fallback methodology using grid-based rates applied to notional amounts.
//! Simpler but typically more conservative than SIMM.
//!
//! # Error Handling
//!
//! The constructors
//! [`crate::calculators::im::RegulatorySchedule::from_registry_id`] and
//! [`crate::calculators::im::ScheduleImCalculator::from_registry_id`]
//! return `Result` rather than panicking,
//! allowing callers to handle missing registry data gracefully.

use crate::Marginable;
use crate::calculators::traits::{ImCalculator, ImResult};
use crate::registry::{embedded_registry, margin_registry_from_config};
use crate::types::ImMethodology;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use num_bigint::{BigInt, Sign};
use rust_decimal::Decimal;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Asset class for schedule-based IM calculation.
///
/// On the wire it is a built-in class name (`"interest_rate"`, `"credit"`,
/// `"equity"`, `"commodity"`, `"fx"`, `"other"`) or `"custom_<name>"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ScheduleAssetClassWire", into = "ScheduleAssetClassWire")]
#[derive(schemars::JsonSchema)]
#[schemars(with = "ScheduleAssetClassWire")]
pub enum ScheduleAssetClass {
    /// Interest rate derivatives
    InterestRate,
    /// Credit derivatives
    Credit,
    /// Equity derivatives
    Equity,
    /// Commodity derivatives
    Commodity,
    /// Foreign exchange derivatives
    Fx,
    /// Other derivatives
    Other,
    /// Custom user-defined asset class (from JSON)
    Custom(String),
}

impl ScheduleAssetClass {
    /// Canonical string identifier for this asset class.
    pub fn as_str(&self) -> Cow<'_, str> {
        match self {
            ScheduleAssetClass::InterestRate => Cow::Borrowed("interest_rate"),
            ScheduleAssetClass::Credit => Cow::Borrowed("credit"),
            ScheduleAssetClass::Equity => Cow::Borrowed("equity"),
            ScheduleAssetClass::Commodity => Cow::Borrowed("commodity"),
            ScheduleAssetClass::Fx => Cow::Borrowed("fx"),
            ScheduleAssetClass::Other => Cow::Borrowed("other"),
            ScheduleAssetClass::Custom(name) => Cow::Owned(format!("custom_{name}")),
        }
    }
}

/// Wire form of [`ScheduleAssetClass`]: a built-in class name, or any other
/// string, which must be `custom_` followed by lowercase ASCII letters, digits
/// or underscores (checked by the `TryFrom` conversion).
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
#[derive(schemars::JsonSchema)]
#[schemars(rename = "ScheduleAssetClass")]
enum ScheduleAssetClassWire {
    /// One of the built-in asset classes.
    BuiltIn(BuiltInScheduleAssetClass),
    /// A user-defined class, `custom_` followed by lowercase ASCII letters,
    /// digits or underscores.
    Custom(#[schemars(regex(pattern = r"^custom_[a-z0-9_]+$"))] String),
}

/// Built-in [`ScheduleAssetClass`] spellings.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(schemars::JsonSchema)]
enum BuiltInScheduleAssetClass {
    /// `interest_rate`.
    InterestRate,
    /// `credit`.
    Credit,
    /// `equity`.
    Equity,
    /// `commodity`.
    Commodity,
    /// `fx`.
    Fx,
    /// `other`.
    Other,
}

impl From<ScheduleAssetClass> for ScheduleAssetClassWire {
    fn from(class: ScheduleAssetClass) -> Self {
        let built_in = match class {
            ScheduleAssetClass::InterestRate => BuiltInScheduleAssetClass::InterestRate,
            ScheduleAssetClass::Credit => BuiltInScheduleAssetClass::Credit,
            ScheduleAssetClass::Equity => BuiltInScheduleAssetClass::Equity,
            ScheduleAssetClass::Commodity => BuiltInScheduleAssetClass::Commodity,
            ScheduleAssetClass::Fx => BuiltInScheduleAssetClass::Fx,
            ScheduleAssetClass::Other => BuiltInScheduleAssetClass::Other,
            ScheduleAssetClass::Custom(name) => {
                return ScheduleAssetClassWire::Custom(format!("custom_{name}"));
            }
        };
        ScheduleAssetClassWire::BuiltIn(built_in)
    }
}

impl TryFrom<ScheduleAssetClassWire> for ScheduleAssetClass {
    type Error = String;

    fn try_from(wire: ScheduleAssetClassWire) -> std::result::Result<Self, Self::Error> {
        Ok(match wire {
            ScheduleAssetClassWire::BuiltIn(BuiltInScheduleAssetClass::InterestRate) => {
                ScheduleAssetClass::InterestRate
            }
            ScheduleAssetClassWire::BuiltIn(BuiltInScheduleAssetClass::Credit) => {
                ScheduleAssetClass::Credit
            }
            ScheduleAssetClassWire::BuiltIn(BuiltInScheduleAssetClass::Equity) => {
                ScheduleAssetClass::Equity
            }
            ScheduleAssetClassWire::BuiltIn(BuiltInScheduleAssetClass::Commodity) => {
                ScheduleAssetClass::Commodity
            }
            ScheduleAssetClassWire::BuiltIn(BuiltInScheduleAssetClass::Fx) => {
                ScheduleAssetClass::Fx
            }
            ScheduleAssetClassWire::BuiltIn(BuiltInScheduleAssetClass::Other) => {
                ScheduleAssetClass::Other
            }
            ScheduleAssetClassWire::Custom(text) => return text.parse(),
        })
    }
}

impl std::fmt::Display for ScheduleAssetClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for ScheduleAssetClass {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "interest_rate" => Ok(ScheduleAssetClass::InterestRate),
            "credit" => Ok(ScheduleAssetClass::Credit),
            "equity" => Ok(ScheduleAssetClass::Equity),
            "commodity" => Ok(ScheduleAssetClass::Commodity),
            "fx" => Ok(ScheduleAssetClass::Fx),
            "other" => Ok(ScheduleAssetClass::Other),
            custom if custom.starts_with("custom_") => {
                let name = &custom["custom_".len()..];
                if name.is_empty()
                    || !name.chars().all(|character| {
                        character.is_ascii_lowercase()
                            || character.is_ascii_digit()
                            || character == '_'
                    })
                {
                    return Err(format!("invalid custom schedule asset class {s:?}"));
                }
                Ok(ScheduleAssetClass::Custom(name.to_string()))
            }
            _ => Err(format!("unknown schedule asset class {s:?}")),
        }
    }
}

/// BCBS-IOSCO regulatory schedule for IM calculation.
///
/// Stores the schedule-grid rates used by the regulatory fallback methodology
/// for uncleared derivatives. Rates are decimals, so `0.04` means 4% of the
/// regulatory notional or other proxy exposure base.
///
/// # References
///
/// - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
#[derive(Debug, Clone)]
pub struct RegulatorySchedule {
    /// IM rates by asset class and maturity bucket
    pub rates: FxHashMap<(ScheduleAssetClass, MaturityBucket), f64>,
    /// Short/medium bucket boundary in years.
    pub short_to_medium: f64,
    /// Medium/long bucket boundary in years.
    pub medium_to_long: f64,
    /// Default rate when no explicit bucket is available.
    pub default_rate: f64,
}

/// Maturity bucket for schedule IM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaturityBucket {
    /// Less than 2 years
    Short,
    /// 2-5 years
    Medium,
    /// Greater than 5 years
    Long,
}

/// Default schedule IM registry id for the BCBS-IOSCO grid (`schedule_im.v1.json`).
pub const BCBS_IOSCO_SCHEDULE_ID: &str = "bcbs_iosco";

/// Single trade input to [`ScheduleImCalculator::calculate_netting_set_with_ngr`].
///
/// Uses named fields so signed mark-to-market (`mtm`) and gross exposure
/// (`notional`) cannot be accidentally transposed.
#[derive(Debug, Clone, PartialEq)]
pub struct ScheduleNettingPosition {
    /// Signed mark-to-market value of the trade used for the netting-set NGR.
    pub mtm: Money,
    /// Gross notional or exposure base (absolute value scaled by the schedule rate).
    pub notional: Money,
    /// Regulatory schedule asset class selecting the rate grid row.
    pub asset_class: ScheduleAssetClass,
    /// Finite nonnegative residual maturity in years selecting the maturity bucket.
    pub maturity_years: f64,
}

impl ScheduleNettingPosition {
    /// Create a schedule netting-set position from explicit trade inputs.
    ///
    /// # Arguments
    ///
    /// * `mtm` - Signed mark-to-market value in the netting-set reporting currency.
    /// * `notional` - Gross notional in the same currency (absolute value is scaled by the schedule rate).
    /// * `asset_class` - Regulatory schedule asset class for rate lookup.
    /// * `maturity_years` - Finite nonnegative residual maturity in years.
    #[must_use]
    pub const fn new(
        mtm: Money,
        notional: Money,
        asset_class: ScheduleAssetClass,
        maturity_years: f64,
    ) -> Self {
        Self {
            mtm,
            notional,
            asset_class,
            maturity_years,
        }
    }
}

/// Look up a schedule IM grid by id in `registry`.
fn schedule_entry<'a>(
    registry: &'a crate::registry::MarginRegistry,
    schedule_id: &str,
) -> Result<&'a crate::registry::ScheduleImSchedule> {
    registry.schedule_im.get(schedule_id).ok_or_else(|| {
        finstack_quant_core::InputError::NotFound {
            id: format!("schedule_im '{schedule_id}'"),
        }
        .into()
    })
}

impl RegulatorySchedule {
    /// Load a named schedule IM grid from the embedded registry (no hard-coded rates).
    ///
    /// # Arguments
    ///
    /// * `schedule_id` - Key of the `schedule_im` entry in the embedded margin
    ///   registry (for example [`BCBS_IOSCO_SCHEDULE_ID`]); matched exactly, with
    ///   no fallback to another schedule.
    ///
    /// # Errors
    ///
    /// Returns an error if the registry cannot be loaded or `schedule_id` is absent.
    pub fn from_registry_id(schedule_id: &str) -> Result<Self> {
        Ok(Self::from_registry(
            schedule_entry(embedded_registry()?, schedule_id)?.clone(),
        ))
    }

    /// Build from a registry entry.
    #[must_use]
    pub(crate) fn from_registry(entry: crate::registry::ScheduleImSchedule) -> Self {
        Self {
            rates: entry.rates,
            short_to_medium: entry.boundaries.short_to_medium,
            medium_to_long: entry.boundaries.medium_to_long,
            default_rate: entry.default_rate,
        }
    }

    /// Get the IM rate for an asset class and maturity.
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Regulatory schedule class; absent entries use the contractual default rate.
    /// * `maturity_years` - Finite nonnegative residual maturity in years.
    ///
    /// # Errors
    ///
    /// Rejects invalid maturity or a selected rate outside the finite [0, 1] range.
    pub fn rate(&self, asset_class: ScheduleAssetClass, maturity_years: f64) -> Result<f64> {
        validate_maturity(maturity_years)?;
        let bucket = if maturity_years < self.short_to_medium {
            MaturityBucket::Short
        } else if maturity_years < self.medium_to_long {
            MaturityBucket::Medium
        } else {
            MaturityBucket::Long
        };

        let rate = *self
            .rates
            .get(&(asset_class, bucket))
            .unwrap_or(&self.default_rate);
        if !rate.is_finite() || !(0.0..=1.0).contains(&rate) {
            return Err(finstack_quant_core::Error::Validation(
                "schedule IM rate must be finite and in [0, 1]".into(),
            ));
        }
        Ok(rate)
    }
}

/// Schedule-based IM calculator.
///
/// Implements the BCBS-IOSCO schedule fallback for uncleared derivatives.
/// The schedule itself is a percentage grid keyed by asset class and maturity
/// bucket, with rates stored in decimal form.
///
/// There are two distinct entry points:
/// - [`Self::calculate_for_notional`] applies the schedule to an explicit
///   notional amount supplied by the caller.
/// - [`ImCalculator::calculate`] requires [`Marginable::regulatory_notional`] to
///   supply a regulatory notional. It fails closed when that input is absent.
///
/// # Formula
///
/// ```text
/// Explicit notional helper:
/// IM = |Notional| × Schedule_Rate(asset_class, maturity)
///
/// Trait-based path:
/// IM = |Regulatory_Notional| × Schedule_Rate(default_asset_class, default_maturity)
/// ```
///
/// # Conventions
///
/// - `Schedule_Rate` is a decimal fraction, not basis points.
/// - Maturity is supplied as a year fraction.
/// - The embedded BCBS-IOSCO grid uses the schedule boundaries carried in the
///   registry entry rather than hard-coded bucket cutoffs.
///
/// # Example
///
/// ```
/// use finstack_quant_core::{currency::Currency, money::Money};
/// # fn main() -> finstack_quant_core::Result<()> {
/// use finstack_quant_margin::calculators::im::{
///     BCBS_IOSCO_SCHEDULE_ID, ScheduleAssetClass, ScheduleImCalculator,
/// };
/// let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)?;
/// let notional = Money::from((100_000_000_i64, Currency::USD));
/// let im = calc.calculate_for_notional(
///     notional, ScheduleAssetClass::InterestRate, 5.0, time::macros::date!(2025-01-02)
/// )?;
/// // BCBS-IOSCO gross 5Y interest-rate schedule, 4%.
/// assert_eq!(im.amount, Money::from((4_000_000_i64, Currency::USD)));
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
#[derive(Debug, Clone)]
pub struct ScheduleImCalculator {
    /// Regulatory schedule
    pub schedule: RegulatorySchedule,
    /// Default asset class to assume
    pub default_asset_class: ScheduleAssetClass,
    /// Default maturity in years
    pub default_maturity_years: f64,
    /// Margin period of risk in business days
    pub mpor_days: u32,
}

impl ScheduleImCalculator {
    /// Create calculator from a schedule grid id in the embedded or merged registry.
    ///
    /// # Arguments
    ///
    /// * `schedule_id` - Registry identifier such as [`BCBS_IOSCO_SCHEDULE_ID`]
    ///
    /// # Errors
    ///
    /// Returns an error if the registry cannot be loaded or `schedule_id` is not found.
    pub fn from_registry_id(schedule_id: &str) -> Result<Self> {
        Ok(Self::from_entry(schedule_entry(
            embedded_registry()?,
            schedule_id,
        )?))
    }

    fn from_entry(entry: &crate::registry::ScheduleImSchedule) -> Self {
        Self {
            schedule: RegulatorySchedule::from_registry(entry.clone()),
            default_asset_class: entry.default_asset_class.clone(),
            default_maturity_years: entry.default_maturity_years,
            mpor_days: entry.mpor_days,
        }
    }

    /// Create calculator resolved from a provided `FinstackConfig`.
    ///
    /// Loads the schedule entry identified by [`BCBS_IOSCO_SCHEDULE_ID`] after
    /// applying any margin-registry overlay in the config.
    ///
    /// # Arguments
    ///
    /// * `cfg` - Config whose `margin.registry.v1` extension (if any) overlays
    ///   the embedded margin registry, replacing schedule rates and defaults.
    ///
    /// # Errors
    ///
    /// Returns an error if the registry cannot be loaded from the config or if the
    /// "bcbs_iosco" schedule entry is missing.
    pub fn from_finstack_config(cfg: &finstack_quant_core::config::FinstackConfig) -> Result<Self> {
        let registry = margin_registry_from_config(cfg)?;
        Ok(Self::from_entry(schedule_entry(
            &registry,
            BCBS_IOSCO_SCHEDULE_ID,
        )?))
    }

    /// Set the default asset class used by [`ImCalculator::calculate`].
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Asset class used when the trait-based fallback path
    ///   cannot infer a more specific regulatory schedule bucket
    ///
    /// # Returns
    ///
    /// The updated calculator.
    #[must_use]
    pub fn with_asset_class(mut self, asset_class: ScheduleAssetClass) -> Self {
        self.default_asset_class = asset_class;
        self
    }

    /// Set the default maturity used by [`ImCalculator::calculate`].
    ///
    /// # Arguments
    ///
    /// * `years` - Finite nonnegative residual maturity expressed as a year fraction
    ///
    /// # Returns
    ///
    /// The updated calculator.
    ///
    /// # Errors
    ///
    /// Rejects negative or non-finite maturity.
    pub fn with_maturity(mut self, years: f64) -> Result<Self> {
        validate_maturity(years)?;
        self.default_maturity_years = years;
        Ok(self)
    }

    /// Calculate gross schedule IM from an explicit notional amount.
    ///
    /// # Arguments
    ///
    /// * `notional` - Regulatory notional or caller-supplied exposure base in
    ///   the reporting currency. The calculation uses `abs(notional)`.
    /// * `asset_class` - Schedule asset class used for the rate lookup and
    ///   result breakdown key.
    /// * `maturity_years` - Finite nonnegative residual maturity as a year fraction.
    /// * `as_of` - Calculation date stored on the returned result.
    ///
    /// # Returns
    ///
    /// An [`ImResult`] with methodology [`ImMethodology::Schedule`], the
    /// calculator's registry-backed MPOR, and one breakdown entry keyed by
    /// `asset_class`. The amount is `|notional| × rate`, with the rate taken
    /// from the configured schedule grid. This is the **gross** IM — no netting
    /// benefit is applied. For portfolios with offsetting positions use
    /// [`calculate_netting_set_with_ngr`](Self::calculate_netting_set_with_ngr)
    /// which implements the BCBS-IOSCO NGR reduction factor.
    pub fn calculate_for_notional(
        &self,
        notional: Money,
        asset_class: ScheduleAssetClass,
        maturity_years: f64,
        as_of: Date,
    ) -> Result<ImResult> {
        if self.mpor_days == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "schedule IM mpor_days must be greater than zero".into(),
            ));
        }
        let rate = self.schedule.rate(asset_class.clone(), maturity_years)?;
        let amount = notional.abs().checked_mul_f64(rate)?;
        Ok(self.result_from_amount(amount, as_of, asset_class.to_string()))
    }

    /// Calculate trade-specific gross schedule IM, then apply one netting-set NGR.
    ///
    /// # Arguments
    ///
    /// * `positions` - Trade inputs carrying signed MtM, gross notional, schedule
    ///   asset class, and finite nonnegative residual maturity in years. All
    ///   money must share one reporting currency. Each trade receives its own
    ///   schedule rate.
    /// * `as_of` - Calculation date stored on the result.
    ///
    /// # Returns
    ///
    /// No result for an empty set or zero gross notional. Otherwise the sum of
    /// trade gross IM multiplied by `0.4 + 0.6 * NGR`, where NGR is positive net
    /// MtM `N` divided by gross positive MtM `P` (`1.0` — retaining 100% gross IM
    /// per BCBS-IOSCO / CFTC §23.154 / EU RTS 2016/2251 Annex IV — when `P` is
    /// zero on a nonempty netting set, and `0.0` when `P > 0` and net MtM is
    /// zero or negative). For `0 < N < P`, the set-level net charge evaluates
    /// `G * (2P + 3N) / (5P)` in exact rational arithmetic with one final
    /// bounded half-even `Decimal` rounding (and no premature NGR rounding).
    ///
    /// # Errors
    ///
    /// Rejects mixed currencies, invalid maturities, non-finite amounts, or
    /// results that overflow or underflow the `Decimal` domain.
    pub fn calculate_netting_set_with_ngr(
        &self,
        positions: &[ScheduleNettingPosition],
        as_of: Date,
    ) -> Result<Option<ImResult>> {
        if self.mpor_days == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "schedule IM mpor_days must be greater than zero".into(),
            ));
        }
        let Some(first) = positions.first() else {
            return Ok(None);
        };
        let currency = first.mtm.currency();
        let mut all_gross_terms = Vec::with_capacity(positions.len());
        let mut gross_by_class: BTreeMap<String, Vec<Money>> = BTreeMap::new();
        let mut any_nonzero_notional = false;
        let mut mtms = Vec::with_capacity(positions.len());
        let mut positive_mtms = Vec::with_capacity(positions.len());
        for pos in positions {
            let mtm = pos.mtm;
            let notional = pos.notional;
            let maturity = pos.maturity_years;
            if mtm.currency() != currency
                || notional.currency() != currency
                || !maturity.is_finite()
                || maturity < 0.0
            {
                return Err(finstack_quant_core::Error::Validation("schedule IM requires finite amounts in one currency and nonnegative finite maturities".into()));
            }
            let abs_notional = notional.abs();
            if !abs_notional.amount_decimal().is_zero() {
                any_nonzero_notional = true;
            }
            let rate = self.schedule.rate(pos.asset_class.clone(), maturity)?;
            let gross = abs_notional.checked_mul_f64(rate)?;
            all_gross_terms.push(gross);
            gross_by_class
                .entry(Self::ngr_breakdown_key(&pos.asset_class))
                .or_default()
                .push(gross);
            mtms.push(mtm);
            if mtm.amount_decimal().is_sign_positive() && !mtm.amount_decimal().is_zero() {
                positive_mtms.push(mtm);
            }
        }
        if !any_nonzero_notional {
            return Ok(None);
        }
        let total_gross = Money::zero(currency).checked_sum(all_gross_terms)?;
        let signed_mtm = Money::zero(currency).checked_sum(mtms)?;
        let positive_mtm = Money::zero(currency).checked_sum(positive_mtms)?;
        let reduction = if positive_mtm.amount_decimal().is_zero()
            || signed_mtm.amount_decimal() >= positive_mtm.amount_decimal()
        {
            NgrReduction::Identity
        } else if signed_mtm.amount_decimal().is_sign_negative()
            || signed_mtm.amount_decimal().is_zero()
        {
            NgrReduction::Rational {
                numerator: BigInt::from(2_u8),
                denominator: BigInt::from(5_u8),
            }
        } else {
            let p_dec = positive_mtm.amount_decimal();
            let n_dec = signed_mtm.amount_decimal();
            let common_scale = p_dec.scale().max(n_dec.scale());
            let p_int = BigInt::from(p_dec.mantissa()) * pow10_bigint(common_scale - p_dec.scale());
            let n_int = BigInt::from(n_dec.mantissa()) * pow10_bigint(common_scale - n_dec.scale());
            let numerator = &p_int * 2_u8 + &n_int * 3_u8;
            let denominator = &p_int * 5_u8;
            NgrReduction::Rational {
                numerator,
                denominator,
            }
        };
        let amount = apply_ngr_reduction(total_gross, &reduction)?;
        let mut breakdown = BTreeMap::new();
        for (key, gross_terms) in gross_by_class {
            let gross = Money::zero(currency).checked_sum(gross_terms)?;
            breakdown.insert(key, apply_ngr_reduction(gross, &reduction)?);
        }
        Ok(Some(ImResult::with_breakdown(
            amount,
            ImMethodology::Schedule,
            as_of,
            self.mpor_days,
            breakdown,
        )))
    }

    #[must_use]
    fn ngr_breakdown_key(asset_class: &ScheduleAssetClass) -> String {
        format!("{asset_class}_ngr")
    }

    /// Get the decimal schedule rate for an asset class and maturity.
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Regulatory schedule asset class
    /// * `maturity_years` - Remaining maturity as a year fraction
    ///
    /// # Returns
    ///
    /// A decimal rate such as `0.01` for 1%.
    pub fn rate(&self, asset_class: ScheduleAssetClass, maturity_years: f64) -> Result<f64> {
        self.schedule.rate(asset_class, maturity_years)
    }

    fn result_from_amount(
        &self,
        amount: Money,
        as_of: Date,
        breakdown_key: impl Into<String>,
    ) -> ImResult {
        ImResult::with_single_breakdown(
            amount,
            ImMethodology::Schedule,
            as_of,
            self.mpor_days,
            breakdown_key,
        )
    }
}

impl ImCalculator for ScheduleImCalculator {
    fn calculate(
        &self,
        instrument: &dyn Marginable,
        _context: &MarketContext,
        as_of: Date,
    ) -> Result<ImResult> {
        let notional = instrument.regulatory_notional()?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Schedule IM for instrument '{}' requires a regulatory notional; refusing to use current MtM as a notional proxy",
                instrument.id()
            ))
        })?;

        self.calculate_for_notional(
            notional,
            self.default_asset_class.clone(),
            self.default_maturity_years,
            as_of,
        )
    }
}

fn validate_maturity(years: f64) -> Result<()> {
    if !years.is_finite() || years < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "schedule IM maturity must be finite and nonnegative".into(),
        ));
    }
    Ok(())
}

/// Largest magnitude of a `rust_decimal::Decimal` coefficient (`2^96 - 1`).
const MAX_DECIMAL_COEFFICIENT: u128 = (1_u128 << 96) - 1;

enum NgrReduction {
    Identity,
    Rational {
        numerator: BigInt,
        denominator: BigInt,
    },
}

fn pow10_bigint(exponent: u32) -> BigInt {
    BigInt::from(10_u8).pow(exponent)
}

fn apply_ngr_reduction(amount: Money, reduction: &NgrReduction) -> Result<Money> {
    match reduction {
        NgrReduction::Identity => Ok(amount),
        NgrReduction::Rational {
            numerator,
            denominator,
        } => scale_money_by_rational(amount, numerator, denominator),
    }
}

/// Multiply `amount` by `numerator / denominator` in exact `BigInt` arithmetic
/// and round once, half-even, at the greatest fitting `Decimal` scale in `0..=28`.
fn scale_money_by_rational(
    amount: Money,
    numerator: &BigInt,
    denominator: &BigInt,
) -> Result<Money> {
    if denominator.sign() != Sign::Plus {
        return Err(finstack_quant_core::Error::Validation(
            "schedule IM NGR rational denominator must be positive".into(),
        ));
    }
    let dec = amount.amount_decimal();
    if dec.is_zero() || numerator.sign() == Sign::NoSign {
        return Ok(Money::zero(amount.currency()));
    }
    let negative = dec.is_sign_negative() ^ (numerator.sign() == Sign::Minus);
    let num_abs = if numerator.sign() == Sign::Minus {
        -numerator
    } else {
        numerator.clone()
    };
    let mag_num = BigInt::from(dec.mantissa().unsigned_abs()) * num_abs;
    let mag_den = denominator * pow10_bigint(dec.scale());
    if mag_num > BigInt::from(MAX_DECIMAL_COEFFICIENT) * &mag_den {
        return Err(finstack_quant_core::InputError::ConversionOverflow.into());
    }
    for target in (0..=Decimal::MAX_SCALE).rev() {
        let scaled_num = &mag_num * pow10_bigint(target);
        let quotient = &scaled_num / &mag_den;
        let remainder = &scaled_num % &mag_den;
        let twice_remainder = remainder * 2_u8;
        let odd = (&quotient % 2_u8).sign() != Sign::NoSign;
        let rounded = if twice_remainder > mag_den || (twice_remainder == mag_den && odd) {
            quotient + 1_u8
        } else {
            quotient
        };
        if let Some(coeff) = u128::try_from(&rounded)
            .ok()
            .filter(|&c| c <= MAX_DECIMAL_COEFFICIENT)
        {
            if coeff == 0 {
                return Err(finstack_quant_core::InputError::DecimalUnderflow.into());
            }
            let signed = coeff as i128;
            let decimal =
                Decimal::from_i128_with_scale(if negative { -signed } else { signed }, target)
                    .normalize();
            return Ok(Money::from_decimal(decimal, amount.currency()));
        }
    }
    Err(finstack_quant_core::InputError::ConversionOverflow.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;

    fn test_date() -> Date {
        Date::from_calendar_date(2024, time::Month::January, 1).expect("valid date")
    }

    fn ir_positions(pairs: &[(Money, Money)]) -> Vec<ScheduleNettingPosition> {
        pairs
            .iter()
            .copied()
            .map(|(mtm, notional)| {
                ScheduleNettingPosition::new(mtm, notional, ScheduleAssetClass::InterestRate, 5.0)
            })
            .collect()
    }

    #[test]
    fn bcbs_schedule_rates() {
        let schedule = RegulatorySchedule::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_iosco schedule should load from embedded registry");

        // Interest rate
        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::InterestRate, 1.0)
                .expect("rate"),
            0.01
        );
        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::InterestRate, 3.0)
                .expect("rate"),
            0.02
        );
        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::InterestRate, 10.0)
                .expect("rate"),
            0.04
        );

        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::Credit, 1.0)
                .expect("rate"),
            0.02
        );
        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::Credit, 10.0)
                .expect("rate"),
            0.10
        );

        // Equity (constant)
        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::Equity, 1.0)
                .expect("rate"),
            0.15
        );
        assert_eq!(
            schedule
                .rate(ScheduleAssetClass::Equity, 10.0)
                .expect("rate"),
            0.15
        );
    }

    #[test]
    fn schedule_im_calculation() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard calculator should load from embedded registry");

        let notional = Money::from((100_000_000_i64, Currency::USD));
        let im = calc
            .calculate_for_notional(notional, ScheduleAssetClass::InterestRate, 5.0, test_date())
            .expect("IM");

        // 5y IR uses long bucket (4%) since maturity >= 5.0
        assert_eq!(im.amount.amount(), 4_000_000.0);
    }

    #[test]
    fn trait_path_fails_closed_without_a_regulatory_notional() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard calculator should load from embedded registry");
        let instrument = crate::calculators::im::inputs::TradeInputs {
            id: "ATM-SWAP",
            mtm: Money::zero(Currency::USD),
            exposure: None,
            sensitivities: crate::types::SimmSensitivities::new(Currency::USD),
        };
        let market = MarketContext::new();
        let as_of = Date::from_calendar_date(2024, time::Month::January, 1).expect("valid date");

        let err = calc
            .calculate(&instrument, &market, as_of)
            .expect_err("schedule IM must not use zero MtM as a notional proxy");

        assert!(
            err.to_string().contains("requires a regulatory notional"),
            "expected missing regulatory-notional error, got {err}"
        );
    }

    #[test]
    fn credit_schedule_im() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard calculator should load from embedded registry")
            .with_asset_class(ScheduleAssetClass::Credit)
            .with_maturity(7.0)
            .expect("maturity");

        let notional = Money::from((50_000_000_i64, Currency::USD));
        let im = calc
            .calculate_for_notional(notional, ScheduleAssetClass::Credit, 7.0, test_date())
            .expect("IM");

        // 7y credit uses long bucket (10%)
        assert_eq!(im.amount.amount(), 5_000_000.0);
    }

    /// Perfectly-offset netting set (Σ MtM = 0 → NGR = 0): IM reduces
    /// to 40% of the gross value. BCBS-IOSCO: `0.4 + 0.6·NGR = 0.4`.
    #[test]
    fn ngr_fully_offset_book_gives_40pct_of_gross() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard loads")
            .with_asset_class(ScheduleAssetClass::InterestRate);

        // Two perfectly-offsetting positions of ±10M MtM, each 100M notional.
        let positions = [
            (
                Money::new(10.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
            ),
            (
                Money::new(-10.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
            ),
        ];
        let im = calc
            .calculate_netting_set_with_ngr(&ir_positions(&positions), test_date())
            .expect("valid netting-set IM fixture")
            .expect("NGR computable");

        // Gross = 200M, 5Y IR rate = 4%, reduction = 0.4.
        let expected = 3_200_000.0;
        assert!(
            (im.amount.amount() - expected).abs() < 1e-6,
            "fully-offset NGR gives 40% reduction, expected {expected}, got {}",
            im.amount.amount()
        );
    }

    /// Fully-directional book (no offsets, all MtMs same sign → NGR=1):
    /// IM equals gross formula `Gross × Rate`. Reduction = 1.0.
    #[test]
    fn ngr_fully_directional_book_gives_gross_im() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard loads")
            .with_asset_class(ScheduleAssetClass::InterestRate);

        let positions = [
            (
                Money::new(10.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
            ),
            (
                Money::new(5.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(50.0e6, Currency::USD).expect("valid money fixture"),
            ),
        ];
        let im = calc
            .calculate_netting_set_with_ngr(&ir_positions(&positions), test_date())
            .expect("valid netting-set IM fixture")
            .expect("NGR computable");

        // Σ MtM = 15M, Σ|MtM| = 15M → NGR = 1.0. Gross = 150M; reduction = 1.0.
        let expected = 6_000_000.0;
        assert!(
            (im.amount.amount() - expected).abs() < 1e-6,
            "NGR = 1 reduces to gross formula, expected {expected}, got {}",
            im.amount.amount()
        );
    }

    /// Partially-offset book: NGR ∈ (0, 1); the reduction factor
    /// interpolates linearly. For Σ MtM = 5M, Σ positive MtM = 10M → NGR = 1/2.
    #[test]
    fn ngr_partial_offset_interpolates_reduction_factor() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard loads")
            .with_asset_class(ScheduleAssetClass::InterestRate);

        let positions = [
            (
                Money::new(10.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
            ),
            (
                Money::new(-5.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(50.0e6, Currency::USD).expect("valid money fixture"),
            ),
        ];
        let im = calc
            .calculate_netting_set_with_ngr(&ir_positions(&positions), test_date())
            .expect("valid netting-set IM fixture")
            .expect("NGR computable");

        let expected = 4_200_000.0; // NGR 50%, schedule reduction factor 70%.
        assert!(
            (im.amount.amount() - expected).abs() < 1e-6,
            "partial NGR = 1/2 -> reduction 0.7, expected {expected}, got {}",
            im.amount.amount()
        );
    }

    #[test]
    fn ngr_zero_positive_mtm_retains_full_gross_im() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard loads")
            .with_asset_class(ScheduleAssetClass::InterestRate);

        // Gross = (100M + 50M) * 4% = 6_000_000. When every mark is <= 0
        // (all negative, all zero, or mixed zero/negative), positive_mtm == 0
        // so NGR = 1.0 and 100% of gross IM is retained.
        for (label, mtm_a, mtm_b) in [
            ("all negative", -10.0e6, -5.0e6),
            ("all zero", 0.0, 0.0),
            ("mixed zero and negative", 0.0, -5.0e6),
        ] {
            let positions = [
                (
                    Money::new(mtm_a, Currency::USD).expect("valid money fixture"),
                    Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
                ),
                (
                    Money::new(mtm_b, Currency::USD).expect("valid money fixture"),
                    Money::new(50.0e6, Currency::USD).expect("valid money fixture"),
                ),
            ];
            let im = calc
                .calculate_netting_set_with_ngr(&ir_positions(&positions), test_date())
                .expect("valid netting-set IM fixture")
                .expect("NGR computable");
            assert!(
                (im.amount.amount() - 6_000_000.0).abs() < 1e-6,
                "{label}: expected full gross IM 6_000_000.0, got {}",
                im.amount.amount()
            );
        }

        // Net-negative book WITH a positive mark: positive_mtm = 2M > 0,
        // signed_mtm = -8M <= 0 -> NGR = 0.0 -> 40% gross IM = 2_400_000.0.
        let net_neg_with_pos = [
            (
                Money::new(2.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
            ),
            (
                Money::new(-10.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(50.0e6, Currency::USD).expect("valid money fixture"),
            ),
        ];
        let im_offset = calc
            .calculate_netting_set_with_ngr(&ir_positions(&net_neg_with_pos), test_date())
            .expect("valid netting-set IM fixture")
            .expect("NGR computable");
        assert!(
            (im_offset.amount.amount() - 2_400_000.0).abs() < 1e-6,
            "net-negative book with positive mark should give 40% gross 2_400_000.0, got {}",
            im_offset.amount.amount()
        );

        // ADR 13 exact 4-case vector: 1M IR 1Y (1% = 10k) + 1M Equity 1Y (15% = 150k) => gross 160k.
        for (label, m1, m2, expected) in [
            ("ratio 0.4", 100.0, -60.0, 102_400.0),
            ("fully offset", 100.0, -100.0, 64_000.0),
            ("all negative", -100.0, -60.0, 160_000.0),
            ("all zero", 0.0, 0.0, 160_000.0),
        ] {
            let book = [
                ScheduleNettingPosition::new(
                    Money::new(m1, Currency::USD).expect("m1"),
                    Money::new(1_000_000.0, Currency::USD).expect("n1"),
                    ScheduleAssetClass::InterestRate,
                    1.0,
                ),
                ScheduleNettingPosition::new(
                    Money::new(m2, Currency::USD).expect("m2"),
                    Money::new(1_000_000.0, Currency::USD).expect("n2"),
                    ScheduleAssetClass::Equity,
                    1.0,
                ),
            ];
            let im = calc
                .calculate_netting_set_with_ngr(&book, test_date())
                .expect("ADR 13 vector calculates")
                .expect("nonempty");
            assert!(
                (im.amount.amount() - expected).abs() < 1e-6,
                "ADR 13 {label}: expected {expected}, got {}",
                im.amount.amount()
            );
        }
    }

    /// Empty or currency-mixed netting sets return None.
    #[test]
    fn ngr_empty_and_mixed_currency_returns_none() {
        let calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard loads")
            .with_asset_class(ScheduleAssetClass::InterestRate);

        assert!(
            calc.calculate_netting_set_with_ngr(&[], test_date())
                .expect("valid netting-set IM fixture")
                .is_none()
        );

        let mixed = [
            (
                Money::new(10.0e6, Currency::USD).expect("valid money fixture"),
                Money::new(100.0e6, Currency::USD).expect("valid money fixture"),
            ),
            (
                Money::new(5.0e6, Currency::EUR).expect("valid money fixture"),
                Money::new(50.0e6, Currency::EUR).expect("valid money fixture"),
            ),
        ];
        assert!(
            calc.calculate_netting_set_with_ngr(&ir_positions(&mixed), test_date())
                .is_err()
        );
    }

    #[test]
    fn schedule_calculator_rejects_zero_mpor_days() {
        let mut calc = ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID)
            .expect("bcbs_standard loads");
        calc.mpor_days = 0;

        let notional = Money::new(10.0e6, Currency::USD).expect("valid money");
        assert!(
            calc.calculate_for_notional(
                notional,
                ScheduleAssetClass::InterestRate,
                5.0,
                test_date(),
            )
            .is_err()
        );
        assert!(
            calc.calculate_netting_set_with_ngr(&[], test_date())
                .is_err()
        );
    }

    #[test]
    fn ngr_multi_asset_class_is_bit_deterministic_under_reordering() {
        let calc =
            ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID).expect("schedule");
        let usd = |amount: f64| Money::new(amount, Currency::USD).expect("valid money");
        let forward = vec![
            ScheduleNettingPosition::new(
                usd(1_250_000.33),
                usd(100_000_000.0),
                ScheduleAssetClass::InterestRate,
                1.0,
            ),
            ScheduleNettingPosition::new(
                usd(-450_000.17),
                usd(25_000_000.0),
                ScheduleAssetClass::Credit,
                3.0,
            ),
            ScheduleNettingPosition::new(
                usd(820_000.41),
                usd(12_000_000.0),
                ScheduleAssetClass::Equity,
                2.0,
            ),
            ScheduleNettingPosition::new(
                usd(-120_000.09),
                usd(40_000_000.0),
                ScheduleAssetClass::Fx,
                0.5,
            ),
            ScheduleNettingPosition::new(
                usd(310_000.11),
                usd(8_000_000.0),
                ScheduleAssetClass::Commodity,
                4.0,
            ),
            ScheduleNettingPosition::new(
                usd(-100_000.03),
                usd(50_000_000.0),
                ScheduleAssetClass::InterestRate,
                7.0,
            ),
        ];
        let mut reversed = forward.clone();
        reversed.reverse();

        let res_fwd = calc
            .calculate_netting_set_with_ngr(&forward, test_date())
            .expect("forward")
            .expect("some");
        let res_rev = calc
            .calculate_netting_set_with_ngr(&reversed, test_date())
            .expect("reversed")
            .expect("some");

        assert_eq!(
            res_fwd.amount.amount().to_bits(),
            res_rev.amount.amount().to_bits()
        );
        assert_eq!(res_fwd.breakdown, res_rev.breakdown);
    }

    #[test]
    fn calculate_for_notional_preserves_exact_decimal_precision() {
        let calc =
            ScheduleImCalculator::from_registry_id("bcbs_iosco").expect("registry should load");
        let notional =
            Money::from_decimal_str("10000000000000000.25", Currency::USD).expect("notional");
        let result = calc
            .calculate_for_notional(
                notional,
                ScheduleAssetClass::InterestRate,
                10.0,
                test_date(),
            )
            .expect("schedule IM calculation");
        assert_eq!(
            result.amount,
            Money::from_decimal_str("400000000000000.01", Currency::USD).expect("exact 4%")
        );
    }

    #[test]
    fn netting_set_total_equals_exact_decimal_sum_of_breakdown() {
        let calc =
            ScheduleImCalculator::from_registry_id("bcbs_iosco").expect("registry should load");
        let positions = [
            ScheduleNettingPosition::new(
                Money::from((100_i64, Currency::USD)),
                Money::from_decimal_str("10000000000000000", Currency::USD).expect("ir"),
                ScheduleAssetClass::InterestRate,
                10.0,
            ),
            ScheduleNettingPosition::new(
                Money::from((100_i64, Currency::USD)),
                Money::from_decimal_str("0.20", Currency::USD).expect("eq"),
                ScheduleAssetClass::Equity,
                1.0,
            ),
        ];
        let result = calc
            .calculate_netting_set_with_ngr(&positions, test_date())
            .expect("calculation ok")
            .expect("non-empty");
        assert_eq!(
            result.breakdown.get("interest_rate_ngr").copied(),
            Some(Money::from_decimal_str("400000000000000", Currency::USD).expect("ir im"))
        );
        assert_eq!(
            result.breakdown.get("equity_ngr").copied(),
            Some(Money::from_decimal_str("0.03", Currency::USD).expect("eq im"))
        );
        assert_eq!(
            result.amount,
            Money::from_decimal_str("400000000000000.03", Currency::USD).expect("exact total")
        );
    }

    #[test]
    fn netting_set_preserves_exact_money_precision_matching_calculate_for_notional() {
        let calc =
            ScheduleImCalculator::from_registry_id("bcbs_iosco").expect("registry should load");
        let notional =
            Money::from_decimal_str("10000000000000000.99", Currency::USD).expect("notional");
        let expected_gross =
            Money::from_decimal_str("400000000000000.0396", Currency::USD).expect("gross");

        let single = calc
            .calculate_for_notional(
                notional,
                ScheduleAssetClass::InterestRate,
                10.0,
                test_date(),
            )
            .expect("single notional");
        let netted = calc
            .calculate_netting_set_with_ngr(
                &[ScheduleNettingPosition::new(
                    Money::zero(Currency::USD),
                    notional,
                    ScheduleAssetClass::InterestRate,
                    10.0,
                )],
                test_date(),
            )
            .expect("netting set ok")
            .expect("non-empty");
        assert_eq!(single.amount, expected_gross);
        assert_eq!(netted.amount, expected_gross);

        // Two-position NGR = 0.5 -> reduction = 0.7: 400000000000000.0396 * 0.7 = 280000000000000.02772.
        let expected_reduced =
            Money::from_decimal_str("280000000000000.02772", Currency::USD).expect("reduced");
        let reduced = calc
            .calculate_netting_set_with_ngr(
                &[
                    ScheduleNettingPosition::new(
                        Money::from((200_i64, Currency::USD)),
                        notional,
                        ScheduleAssetClass::InterestRate,
                        10.0,
                    ),
                    ScheduleNettingPosition::new(
                        Money::from((-100_i64, Currency::USD)),
                        Money::zero(Currency::USD),
                        ScheduleAssetClass::InterestRate,
                        10.0,
                    ),
                ],
                test_date(),
            )
            .expect("reduced ok")
            .expect("non-empty");
        assert_eq!(reduced.amount, expected_reduced);
    }

    #[test]
    fn ngr_repeating_ratio_evaluates_exact_rational_set_charge() {
        let calc =
            ScheduleImCalculator::from_registry_id(BCBS_IOSCO_SCHEDULE_ID).expect("schedule loads");

        // ADR 13 / repeating ratio example: 1Y IR 40,000 (gross 400, MtM +7)
        // + 1Y Equity 2,000 (gross 300, MtM -6) => G = 700, P = 7, N = 1,
        // exact set-level charge = 700 * (2*7 + 3*1) / (5*7) = 700 * 17 / 35 = 340.
        let two_class = [
            ScheduleNettingPosition::new(
                Money::from((7_i64, Currency::USD)),
                Money::from((40_000_i64, Currency::USD)),
                ScheduleAssetClass::InterestRate,
                1.0,
            ),
            ScheduleNettingPosition::new(
                Money::from((-6_i64, Currency::USD)),
                Money::from((2_000_i64, Currency::USD)),
                ScheduleAssetClass::Equity,
                1.0,
            ),
        ];
        let two_res = calc
            .calculate_netting_set_with_ngr(&two_class, test_date())
            .expect("repeating ratio ok")
            .expect("non-empty");
        assert_eq!(two_res.amount, Money::from((340_i64, Currency::USD)));
        assert_eq!(
            two_res.breakdown.get("interest_rate_ngr").copied(),
            Some(
                Money::from_decimal_str("194.28571428571428571428571429", Currency::USD)
                    .expect("ir")
            )
        );
        assert_eq!(
            two_res.breakdown.get("equity_ngr").copied(),
            Some(
                Money::from_decimal_str("145.71428571428571428571428571", Currency::USD)
                    .expect("eq")
            )
        );

        // Three-class split where per-class rounded charges sum below 170, while
        // the exact set-level charge is G * 17 / 35 = 350 * 17 / 35 = 170.
        let three_class = [
            ScheduleNettingPosition::new(
                Money::from((7_i64, Currency::USD)),
                Money::from((10_000_i64, Currency::USD)),
                ScheduleAssetClass::InterestRate,
                1.0,
            ),
            ScheduleNettingPosition::new(
                Money::from((-6_i64, Currency::USD)),
                Money::from((5_000_i64, Currency::USD)),
                ScheduleAssetClass::Credit,
                1.0,
            ),
            ScheduleNettingPosition::new(
                Money::zero(Currency::USD),
                Money::from((1_000_i64, Currency::USD)),
                ScheduleAssetClass::Equity,
                1.0,
            ),
        ];
        let three_res = calc
            .calculate_netting_set_with_ngr(&three_class, test_date())
            .expect("three-class repeating ratio ok")
            .expect("non-empty");
        assert_eq!(three_res.amount, Money::from((170_i64, Currency::USD)));

        // Huge MtM where 5 * P overflows Decimal: P = 5e28, N = 2e28 => (2P + 3N)/(5P) = 16/25 = 0.64.
        let huge_mtm = [
            ScheduleNettingPosition::new(
                Money::from_decimal_str("50000000000000000000000000000", Currency::USD)
                    .expect("5e28"),
                Money::from((10_000_i64, Currency::USD)),
                ScheduleAssetClass::InterestRate,
                1.0,
            ),
            ScheduleNettingPosition::new(
                Money::from_decimal_str("-30000000000000000000000000000", Currency::USD)
                    .expect("-3e28"),
                Money::zero(Currency::USD),
                ScheduleAssetClass::InterestRate,
                1.0,
            ),
        ];
        let huge_res = calc
            .calculate_netting_set_with_ngr(&huge_mtm, test_date())
            .expect("huge MtM ok")
            .expect("non-empty");
        assert_eq!(huge_res.amount, Money::from((64_i64, Currency::USD)));
    }
}
