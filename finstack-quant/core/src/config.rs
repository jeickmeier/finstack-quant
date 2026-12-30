//! Numeric precision, rounding rules, and IO metadata for `finstack-quant-core`.
//!
//! Requests declare optional IO policies. Result metadata records only
//! facts supplied by a producer, independent of requested configuration.
//!
//! # When to use
//! - to determine ingest/output decimal scales for [`crate::money::Money`]
//! - to stamp result envelopes with the numeric configuration via `results_meta`
//! - to snapshot the rounding policy that produced an output
//!
//! # Examples
//! ```rust
//! use finstack_quant_core::config::{FinstackConfig, RoundingMode};
//! use finstack_quant_core::currency::Currency;
//!
//! let mut cfg = FinstackConfig::default();
//! cfg = cfg.with_rounding_mode(Some(RoundingMode::MidpointAwayFromZero)).expect("valid mode");
//! cfg = cfg.with_output_scale(Currency::JPY, 0).expect("valid decimal scale");
//! cfg = cfg.with_ingest_scale(Currency::JPY, 0).expect("valid decimal scale");
//!
//! assert_eq!(cfg.get_output_scale(Currency::USD), 2);
//! // Ingest rounding applies only where an override is configured.
//! assert_eq!(cfg.get_ingest_scale(Currency::JPY), Some(0));
//! assert_eq!(cfg.get_ingest_scale(Currency::USD), None);
//! ```
//!
//! ## Numeric mode
//!
//! The engine operates in one numeric mode, `"f64"`, exposed as the constant
//! `NUMERIC_MODE_F64` and stamped into every [`ResultsMeta`] as an audit record
//! that non-monetary arithmetic is `f64`.

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use std::collections::BTreeMap;

/// Rounding modes supported by the library (record CORE-CONVENTIONS-012 #8).
///
/// There is no default mode: every financial rounding names one explicitly.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::config::{FinstackConfig, RoundingMode};
///
/// let mut cfg = FinstackConfig::default();
/// assert_eq!(cfg.get_rounding_mode(), None);
/// cfg = cfg.with_rounding_mode(Some(RoundingMode::TowardZero)).expect("valid mode");
/// assert_eq!(cfg.get_rounding_mode(), Some(RoundingMode::TowardZero));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum RoundingMode {
    /// Nearest; an exact midpoint goes to the even coefficient.
    Bankers,
    /// Nearest; an exact midpoint increases absolute magnitude. Other
    /// fractions round to nearest (`1.1` -> `1`), not away from zero.
    MidpointAwayFromZero,
    /// Round toward zero (truncate).
    TowardZero,
    /// Round toward negative infinity.
    Floor,
    /// Round toward positive infinity.
    Ceil,
}

impl std::fmt::Display for RoundingMode {
    /// Writes the snake_case serde label (`bankers`, `midpoint_away_from_zero`, ...).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        serde::Serialize::serialize(self, f)
    }
}

/// Parse the exact serde name (`"bankers"`, `"midpoint_away_from_zero"`,
/// `"toward_zero"`, `"floor"`, `"ceil"`; case-sensitive).
///
/// Delegates to [`crate::wire::serde_parse`], so the serde names are the only
/// spelling table and a new variant is accepted by `FromStr`, serde and every
/// host binding at once.
impl std::str::FromStr for RoundingMode {
    type Err = crate::Error;

    fn from_str(s: &str) -> crate::Result<Self> {
        crate::wire::serde_parse(s)
    }
}

/// Global numeric configuration supplied to valuation components.
///
/// The configuration owns two [`CurrencyScalePolicy`] maps (ingest/output) and
/// the active [`RoundingMode`]. It can be customised at startup and threaded
/// through pricing calculations.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::config::{FinstackConfig, RoundingMode};
/// use finstack_quant_core::currency::Currency;
///
/// let mut cfg = FinstackConfig::default();
/// cfg = cfg.with_rounding_mode(Some(RoundingMode::Bankers)).expect("valid mode");
/// cfg = cfg.with_output_scale(Currency::CHF, 2).expect("valid decimal scale");
/// assert_eq!(cfg.get_output_scale(Currency::CHF), 2);
/// ```
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinstackConfig {
    /// Detailed rounding policy (ingest/output scales by currency).
    rounding: RoundingPolicy,
    /// Optional module-specific configuration sections (versioned, namespaced keys).
    ///
    /// Keys follow `{crate}.{domain}.v{N}`, e.g., `calibration.config.v1`.
    /// Values are validated by the owning crate's strict serde schema.
    #[serde(default, skip_serializing_if = "ConfigExtensions::is_empty")]
    pub extensions: ConfigExtensions,
}

/// Versioned, namespaced extension map carried alongside the core config.
///
/// Keys must match the `{crate}.{domain}.v{N}` pattern (one or more
/// dot-separated `snake_case` segments followed by a `v{N}` version segment,
/// e.g. `calibration.config.v1` or
/// `valuations.structured_credit.ytm.v1`). Deserialization rejects keys that
/// do not match, so obvious typos fail loudly instead of being silently
/// carried along.
#[derive(Clone, Debug, Default, Serialize, PartialEq, schemars::JsonSchema)]
#[schemars(extend("propertyNames" = {
        "pattern": "^[a-z0-9_]+(\\.[a-z0-9_]+)+\\.v[0-9]+$"
    }))]
pub struct ConfigExtensions {
    #[serde(flatten)]
    pub(crate) inner: BTreeMap<String, JsonValue>,
}

/// Returns true if `key` matches the `{crate}.{domain}.v{N}` extension-key
/// pattern: at least two leading `snake_case` segments and a trailing
/// `v{digits}` version segment.
fn is_valid_extension_key(key: &str) -> bool {
    fn is_ident(s: &str) -> bool {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    }
    let Some((prefix, version)) = key.rsplit_once('.') else {
        return false;
    };
    let version_ok = version
        .strip_prefix('v')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if !version_ok {
        return false;
    }
    let mut ident_count = 0usize;
    for segment in prefix.split('.') {
        if !is_ident(segment) {
            return false;
        }
        ident_count += 1;
    }
    ident_count >= 2
}

fn unique_map<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    K: Deserialize<'de> + Ord,
    V: Deserialize<'de>,
{
    struct Unique<K, V>(std::marker::PhantomData<(K, V)>);
    impl<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>> serde::de::Visitor<'de> for Unique<K, V> {
        type Value = BTreeMap<K, V>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a map with unique keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut values = BTreeMap::new();
            while let Some(key) = map.next_key()? {
                match values.entry(key) {
                    std::collections::btree_map::Entry::Vacant(slot) => {
                        slot.insert(map.next_value()?);
                    }
                    std::collections::btree_map::Entry::Occupied(_) => {
                        return Err(serde::de::Error::custom("duplicate configuration key"));
                    }
                }
            }
            Ok(values)
        }
    }
    deserializer.deserialize_map(Unique(std::marker::PhantomData))
}
impl<'de> Deserialize<'de> for ConfigExtensions {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let inner = unique_map::<_, String, JsonValue>(deserializer)?;
        if let Some(bad) = inner.keys().find(|k| !is_valid_extension_key(k)) {
            return Err(serde::de::Error::custom(format!(
                "invalid config extension key '{bad}': keys must match '{{crate}}.{{domain}}.v{{N}}' (e.g. 'calibration.config.v1')"
            )));
        }
        Ok(Self { inner })
    }
}

impl ConfigExtensions {
    /// Returns true if no extension sections are present.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Get a section by key.
    #[inline]
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.inner.get(key)
    }

    /// Iterate over configured extension keys.
    #[inline]
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.inner.keys().map(String::as_str)
    }

    /// Insert or replace a section by key.
    ///
    /// Extension keys must use a versioned namespace such as
    /// `calibration.config.v1`. The stored JSON is intentionally opaque to
    /// core; the crate that owns the namespace validates its schema when it
    /// consumes the section. The prior value, if any, is returned so a caller
    /// can implement an explicit configuration update policy.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if `key` does not contain at least
    /// two lowercase/digit/underscore namespace segments followed by a `vN`
    /// version segment. On error, this map is unchanged and `value` is not
    /// stored.
    #[inline]
    pub fn insert(
        &mut self,
        key: impl Into<String>,
        value: JsonValue,
    ) -> crate::Result<Option<JsonValue>> {
        let key = key.into();
        if !is_valid_extension_key(&key) {
            return Err(crate::Error::Validation(format!(
                "invalid config extension key '{key}': keys must match \
                 '{{crate}}.{{domain}}.v{{N}}'"
            )));
        }
        Ok(self.inner.insert(key, value))
    }

    /// Remove a section by key.
    #[inline]
    pub fn remove(&mut self, key: &str) -> Option<JsonValue> {
        self.inner.remove(key)
    }
}

/// Policy mapping that determines decimal places for each currency at ingest/output.
///
/// The policy stores currency-specific overrides only.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::config::FinstackConfig;
/// use finstack_quant_core::currency::Currency;
///
/// let mut cfg = FinstackConfig::default();
/// cfg = cfg.with_output_scale(Currency::KWD,3).expect("supported decimal scale");
///
/// assert_eq!(cfg.get_output_scale(Currency::KWD), 3);
/// ```
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurrencyScalePolicy {
    /// Explicit currency overrides, each within Decimal's supported 0..=28 scale.
    #[serde(deserialize_with = "deserialize_currency_scales")]
    #[schemars(extend("additionalProperties" = {
            "type": "integer",
            "minimum": 0,
            "maximum": 28
        }))]
    overrides: BTreeMap<crate::currency::Currency, u32>,
}

impl CurrencyScalePolicy {
    /// Create a policy from validated decimal-place overrides.
    ///
    /// # Arguments
    ///
    /// * `overrides` - Owned map of currency codes to decimal places in `0..=28`.
    ///   Missing currencies retain the ingest or output policy's default scale.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a scale exceeds Decimal's precision limit.
    pub fn new(overrides: BTreeMap<crate::currency::Currency, u32>) -> crate::Result<Self> {
        for (&ccy, &scale) in &overrides {
            validate_currency_scale(ccy, scale)?;
        }
        Ok(Self { overrides })
    }

    /// Set a currency's decimal places, leaving the policy unchanged on error.
    ///
    /// # Arguments
    ///
    /// * `ccy` - Currency whose ingest or output decimal-place override is replaced.
    /// * `scale` - Number of decimal places in `0..=28`, matching Decimal's range.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `scale` exceeds 28.
    pub fn set_scale(&mut self, ccy: crate::currency::Currency, scale: u32) -> crate::Result<()> {
        validate_currency_scale(ccy, scale)?;
        self.overrides.insert(ccy, scale);
        Ok(())
    }

    /// Borrow the validated overrides without allowing unvalidated mutation.
    pub fn get_overrides(&self) -> &BTreeMap<crate::currency::Currency, u32> {
        &self.overrides
    }
}

fn validate_currency_scale(ccy: crate::currency::Currency, scale: u32) -> crate::Result<()> {
    if scale > rust_decimal::Decimal::MAX_SCALE {
        return Err(crate::Error::Validation(format!(
            "decimal scale for {ccy} must be in 0..=28, got {scale}"
        )));
    }
    Ok(())
}

fn deserialize_currency_scales<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<crate::currency::Currency, u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let overrides = unique_map(deserializer)?;
    CurrencyScalePolicy::new(overrides)
        .map(|policy| policy.overrides)
        .map_err(serde::de::Error::custom)
}

/// Full rounding policy used at IO boundaries and normalization steps.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields, try_from = "PolicyWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct RoundingPolicy {
    /// Required whenever the ingest map has any entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<RoundingMode>,
    ingest_scale: CurrencyScalePolicy,
    output_scale: CurrencyScalePolicy,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyWire {
    mode: Option<RoundingMode>,
    ingest_scale: CurrencyScalePolicy,
    output_scale: CurrencyScalePolicy,
}

fn check_mode(
    mode: Option<RoundingMode>,
    ingest: &BTreeMap<crate::currency::Currency, u32>,
) -> crate::Result<()> {
    if mode.is_none() && !ingest.is_empty() {
        return Err(crate::Error::Validation(
            "an ingest scale requires an explicit rounding mode".into(),
        ));
    }
    Ok(())
}

impl TryFrom<PolicyWire> for RoundingPolicy {
    type Error = crate::Error;
    fn try_from(raw: PolicyWire) -> crate::Result<Self> {
        check_mode(raw.mode, &raw.ingest_scale.overrides)?;
        Ok(Self {
            mode: raw.mode,
            ingest_scale: raw.ingest_scale,
            output_scale: raw.output_scale,
        })
    }
}

/// Immutable version 2 snapshot of declared IO controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, try_from = "ContextWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct RoundingContext {
    /// Explicitly selected rounding mode; absent when none was selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<RoundingMode>,
    /// Validated ingest scale snapshot by currency code, with values in `0..=28`.
    #[serde(deserialize_with = "deserialize_currency_scales")]
    #[schemars(extend("additionalProperties" = {
            "type": "integer",
            "minimum": 0,
            "maximum": 28
        }))]
    ingest_scale_by_currency: BTreeMap<crate::currency::Currency, u32>,
    /// Validated output scale snapshot by currency code, with values in `0..=28`.
    #[serde(deserialize_with = "deserialize_currency_scales")]
    #[schemars(extend("additionalProperties" = {
            "type": "integer",
            "minimum": 0,
            "maximum": 28
        }))]
    output_scale_by_currency: BTreeMap<crate::currency::Currency, u32>,

    #[schemars(extend("const" = 2))]
    version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContextWire {
    mode: Option<RoundingMode>,
    #[serde(deserialize_with = "deserialize_currency_scales")]
    ingest_scale_by_currency: BTreeMap<crate::currency::Currency, u32>,
    #[serde(deserialize_with = "deserialize_currency_scales")]
    output_scale_by_currency: BTreeMap<crate::currency::Currency, u32>,
    version: u32,
}

impl TryFrom<ContextWire> for RoundingContext {
    type Error = crate::Error;
    fn try_from(raw: ContextWire) -> crate::Result<Self> {
        if raw.version != 2 {
            return Err(crate::Error::Validation(
                "expected rounding snapshot version 2".into(),
            ));
        }
        check_mode(raw.mode, &raw.ingest_scale_by_currency)?;
        Ok(Self {
            mode: raw.mode,
            ingest_scale_by_currency: raw.ingest_scale_by_currency,
            output_scale_by_currency: raw.output_scale_by_currency,
            version: raw.version,
        })
    }
}

#[inline]
fn output_scale_from_map(
    overrides: &BTreeMap<crate::currency::Currency, u32>,
    ccy: crate::currency::Currency,
) -> u32 {
    overrides
        .get(&ccy)
        .copied()
        .unwrap_or_else(|| ccy.decimals() as u32)
}

impl RoundingContext {
    /// Explicit mode, absent when no financial mode was selected.
    pub fn get_rounding_mode(&self) -> Option<RoundingMode> {
        self.mode
    }
    /// Ingest scale, absent for currencies with no ingest rounding.
    ///
    /// # Arguments
    /// * `ccy` - Currency whose explicit ingest scale is requested.
    pub fn get_ingest_scale(&self, ccy: crate::currency::Currency) -> Option<u32> {
        self.ingest_scale_by_currency.get(&ccy).copied()
    }
    /// Display scale, falling back to the currency's minor units.
    ///
    /// # Arguments
    /// * `ccy` - Currency whose display decimal places are requested.
    pub fn get_output_scale(&self, ccy: crate::currency::Currency) -> u32 {
        output_scale_from_map(&self.output_scale_by_currency, ccy)
    }
}
/// Numeric engine mode compiled into the crate, as stamped into
/// [`ResultsMeta::get_numeric_mode`].
///
/// # What the stamp asserts (and what it does not)
///
/// `"f64"` asserts that **curve, rate, and analytics arithmetic** (discounting,
/// interpolation, risk metrics, scenario math, FX rates as scalars) runs on
/// 64-bit IEEE 754 floating point. It does **not** describe the [`Money`]
/// layer: monetary amounts are stored and combined on a Decimal-backed
/// representation (`rust_decimal::Decimal`) regardless of this stamp, with
/// f64 appearing only at ingest/accessor boundaries. Auditors reading
/// `numeric_mode: "f64"` in [`ResultsMeta`] should therefore interpret it as
/// "non-monetary numerics are f64", not "monetary amounts were accumulated
/// in floating point".
///
/// [`Money`]: crate::money::Money
pub const NUMERIC_MODE_F64: &str = "f64";

/// Execution facts supplied by the producer. Omitted facts are unknown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultsMeta {
    #[serde(deserialize_with = "numeric_profile")]
    #[schemars(with = "String", extend("const" = "f64"))]
    numeric_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rounding_applied: Option<RoundingContext>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "optional_label"
    )]
    #[schemars(with = "Option<String>")]
    fx_policy_applied: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parallel: Option<bool>,
    /// Timestamp when result was computed (ISO 8601 format).
    /// Useful for audit trails and reproducibility.
    #[serde(
        skip_serializing_if = "Option::is_none",
        default,
        with = "time::serde::iso8601::option"
    )]
    #[schemars(with = "Option<String>")]
    timestamp: Option<time::OffsetDateTime>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "optional_label"
    )]
    #[schemars(with = "Option<String>")]
    version: Option<String>,
}

fn numeric_profile<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let label = String::deserialize(deserializer)?;
    if label != NUMERIC_MODE_F64 {
        return Err(serde::de::Error::custom("unsupported numeric profile"));
    }
    Ok(label)
}

fn optional_label<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let label = Option::<String>::deserialize(deserializer)?;
    if label.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return Err(serde::de::Error::custom("blank metadata label"));
    }
    Ok(label)
}

impl ResultsMeta {
    /// Compiled non-monetary numeric profile.
    pub fn get_numeric_mode(&self) -> &str {
        &self.numeric_mode
    }
    /// Producer-reported rounding policy, when known.
    pub fn get_rounding_applied(&self) -> Option<&RoundingContext> {
        self.rounding_applied.as_ref()
    }
    /// Producer-reported FX policy, when known.
    pub fn get_fx_policy_applied(&self) -> Option<&str> {
        self.fx_policy_applied.as_deref()
    }
    /// Execution mode, with false indicating known serial execution.
    pub fn get_parallel(&self) -> Option<bool> {
        self.parallel
    }
    /// Original production time, if supplied.
    pub fn get_timestamp(&self) -> Option<time::OffsetDateTime> {
        self.timestamp
    }
    /// Original package version, if supplied.
    pub fn get_version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// Record execution mode and reject conflicting evidence for the same scope.
    ///
    /// # Arguments
    /// * `parallel` - True for parallel execution, false for serial.
    pub fn set_parallel(&mut self, parallel: bool) -> crate::Result<()> {
        if self
            .parallel
            .as_ref()
            .is_some_and(|value| value != &parallel)
        {
            return Err(crate::Error::Validation(
                "invalid or conflicting execution mode".into(),
            ));
        }
        self.parallel = Some(parallel);
        Ok(())
    }

    /// Record FX policy and reject conflicting evidence for the same scope.
    ///
    /// # Arguments
    /// * `fx_policy_applied` - Nonblank policy identifier used for actual conversions.
    pub fn set_fx_policy_applied(&mut self, fx_policy_applied: String) -> crate::Result<()> {
        if fx_policy_applied.trim().is_empty()
            || self
                .fx_policy_applied
                .as_ref()
                .is_some_and(|value| value != &fx_policy_applied)
        {
            return Err(crate::Error::Validation(
                "invalid or conflicting FX policy".into(),
            ));
        }
        self.fx_policy_applied = Some(fx_policy_applied);
        Ok(())
    }

    /// Record production time and reject conflicting evidence for the same scope.
    ///
    /// # Arguments
    /// * `timestamp` - Actual production instant including its UTC offset.
    pub fn set_timestamp(&mut self, timestamp: time::OffsetDateTime) -> crate::Result<()> {
        if self
            .timestamp
            .as_ref()
            .is_some_and(|value| value != &timestamp)
        {
            return Err(crate::Error::Validation(
                "invalid or conflicting production time".into(),
            ));
        }
        self.timestamp = Some(timestamp);
        Ok(())
    }

    /// Record applied rounding and reject conflicting evidence for the same scope.
    ///
    /// # Arguments
    /// * `rounding_applied` - Effective IO policy for the declared production scope.
    pub fn set_rounding_applied(&mut self, rounding_applied: RoundingContext) -> crate::Result<()> {
        if self
            .rounding_applied
            .as_ref()
            .is_some_and(|value| value != &rounding_applied)
        {
            return Err(crate::Error::Validation(
                "invalid or conflicting applied rounding".into(),
            ));
        }
        self.rounding_applied = Some(rounding_applied);
        Ok(())
    }
}
impl Default for ResultsMeta {
    fn default() -> Self {
        results_meta()
    }
}

impl FinstackConfig {
    /// The explicitly selected rounding mode, or `None` when unset.
    #[must_use]
    pub const fn get_rounding_mode(&self) -> Option<RoundingMode> {
        self.rounding.mode
    }

    /// Currency-specific overrides for decimal places on output.
    #[must_use]
    pub fn output_scale_overrides(&self) -> &BTreeMap<crate::currency::Currency, u32> {
        self.rounding.output_scale.get_overrides()
    }

    /// Currency-specific overrides for decimal places on ingest.
    #[must_use]
    pub fn ingest_scale_overrides(&self) -> &BTreeMap<crate::currency::Currency, u32> {
        self.rounding.ingest_scale.get_overrides()
    }

    /// Store or replace a versioned extension section.
    ///
    /// # Arguments
    ///
    /// * `key` - Versioned namespace such as `core.rating_scales.v1`.
    /// * `value` - JSON section the owning crate validates when consumed.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a malformed namespace key. No section
    /// is stored when validation fails.
    pub fn set_extension(&mut self, key: &str, value: JsonValue) -> crate::Result<()> {
        self.extensions.insert(key, value).map(|_| ())
    }

    /// Remove a versioned extension section.
    ///
    /// # Arguments
    ///
    /// * `key` - Exact extension namespace. Returns `true` when a stored
    ///   value was removed and `false` when the key was absent.
    pub fn remove_extension(&mut self, key: &str) -> bool {
        self.extensions.remove(key).is_some()
    }

    /// Iterate over extension namespaces in lexicographic order.
    pub fn extension_keys(&self) -> impl Iterator<Item = &str> {
        self.extensions.keys()
    }

    /// Borrow the JSON section stored under a versioned namespace.
    ///
    /// # Arguments
    ///
    /// * `key` - Exact section namespace. A missing key returns `None`.
    #[must_use]
    pub fn get_extension(&self, key: &str) -> Option<&JsonValue> {
        self.extensions.get(key)
    }

    /// Copy this configuration with a different rounding mode.
    ///
    /// # Arguments
    /// * `mode` - Explicit policy, or `None` to clear the mode when no ingest overrides exist.
    pub fn with_rounding_mode(&self, mode: Option<RoundingMode>) -> crate::Result<Self> {
        check_mode(mode, &self.rounding.ingest_scale.overrides)?;
        let mut next = self.clone();
        next.rounding.mode = mode;
        Ok(next)
    }

    /// Copy this configuration with one output scale override.
    ///
    /// # Arguments
    /// * `currency` - Currency whose display decimal places are overridden.
    /// * `scale` - Number of decimal places in `0..=28`.
    ///
    /// # Errors
    /// Rejects unsupported scales.
    pub fn with_output_scale(
        &self,
        currency: crate::currency::Currency,
        scale: u32,
    ) -> crate::Result<Self> {
        let mut next = self.clone();
        next.rounding.output_scale.set_scale(currency, scale)?;
        Ok(next)
    }

    /// Copy this configuration with one ingest scale override.
    ///
    /// # Arguments
    /// * `currency` - Currency whose input values are rounded using this scale.
    /// * `scale` - Number of decimal places in `0..=28`.
    ///
    /// # Errors
    /// Rejects unsupported scales and absent rounding modes.
    pub fn with_ingest_scale(
        &self,
        currency: crate::currency::Currency,
        scale: u32,
    ) -> crate::Result<Self> {
        let mut next = self.clone();
        next.rounding.ingest_scale.set_scale(currency, scale)?;
        check_mode(next.rounding.mode, &next.rounding.ingest_scale.overrides)?;
        Ok(next)
    }

    /// Update a versioned section with JSON merge-patch semantics.
    ///
    /// # Arguments
    /// * `key` - Versioned extension namespace, for example `core.rating_scales.v1`.
    /// * `patch` - Object members to merge recursively. A null member removes the
    ///   member. A non-object patch replaces the section value. An absent
    ///   section starts as null.
    ///
    /// # Errors
    /// Rejects an invalid extension key. The owning module validates its
    /// configuration schema when it consumes the section.
    pub fn patch_extension(&mut self, key: &str, patch: JsonValue) -> crate::Result<()> {
        let current = self.extensions.get(key).cloned().unwrap_or(JsonValue::Null);
        self.extensions
            .insert(key, merge_extension_patch(current, patch))?;
        Ok(())
    }

    /// Effective output scale for a currency. Falls back to ISO-4217 `Currency::decimals()`.
    pub fn get_output_scale(&self, ccy: crate::currency::Currency) -> u32 {
        output_scale_from_map(&self.rounding.output_scale.overrides, ccy)
    }

    /// Configured ingest scale for a currency; `None` when the currency has no
    /// override, which means no ingest rounding (record 012 #9).
    ///
    /// # Arguments
    ///
    /// * `ccy` - Currency whose ingest decimal-place override is looked up.
    pub fn get_ingest_scale(&self, ccy: crate::currency::Currency) -> Option<u32> {
        self.rounding.ingest_scale.overrides.get(&ccy).copied()
    }

    /// Ingest rounding to apply for a currency: `None` when no override is
    /// configured, otherwise the override scale with the selected mode.
    ///
    /// # Arguments
    ///
    /// * `ccy` - Currency whose ingest override and the policy mode are resolved.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] when `ccy` has an ingest scale
    /// override but the policy selects no rounding mode.
    pub fn ingest_rounding(
        &self,
        ccy: crate::currency::Currency,
    ) -> crate::Result<Option<(u32, RoundingMode)>> {
        let Some(scale) = self.get_ingest_scale(ccy) else {
            return Ok(None);
        };
        let mode = self.rounding.mode.ok_or_else(|| {
            crate::Error::Validation(format!(
                "ingest scale {scale} for {ccy} is configured without a rounding mode"
            ))
        })?;
        Ok(Some((scale, mode)))
    }
}

fn merge_extension_patch(current: JsonValue, patch: JsonValue) -> JsonValue {
    let JsonValue::Object(patch) = patch else {
        return patch;
    };
    let mut fields = match current {
        JsonValue::Object(fields) => fields,
        _ => serde_json::Map::new(),
    };
    for (key, value) in patch {
        let current = fields.remove(&key).unwrap_or(JsonValue::Null);
        if !value.is_null() {
            fields.insert(key, merge_extension_patch(current, value));
        }
    }
    JsonValue::Object(fields)
}

impl From<&FinstackConfig> for RoundingContext {
    fn from(cfg: &FinstackConfig) -> Self {
        Self {
            mode: cfg.rounding.mode,
            ingest_scale_by_currency: cfg.rounding.ingest_scale.overrides.clone(),
            output_scale_by_currency: cfg.rounding.output_scale.overrides.clone(),
            version: 2,
        }
    }
}

/// Record only the known numeric profile and package version.
pub fn results_meta() -> ResultsMeta {
    ResultsMeta {
        numeric_mode: NUMERIC_MODE_F64.to_owned(),
        rounding_applied: None,
        fx_policy_applied: None,
        parallel: None,
        timestamp: None,
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{ConfigExtensions, RoundingMode};

    #[test]
    fn patch_extension_merges_members_and_copy_keeps_source_configuration() {
        use crate::currency::Currency;
        use serde_json::json;

        let original = super::FinstackConfig::default();
        let mut next = original
            .with_rounding_mode(Some(RoundingMode::Bankers))
            .expect("valid mode")
            .with_output_scale(Currency::JPY, 3)
            .expect("valid scale")
            .with_ingest_scale(Currency::JPY, 2)
            .expect("valid scale");
        assert_eq!(next.get_output_scale(Currency::JPY), 3);
        assert_eq!(next.get_ingest_scale(Currency::JPY), Some(2));
        assert_eq!(original.get_ingest_scale(Currency::JPY), None);
        let key = "core.example.v1";
        next.patch_extension(
            key,
            json!({"options": {"keep": 1, "remove": 2}, "array": [1]}),
        )
        .expect("initial patch");
        next.patch_extension(
            key,
            json!({"options": {"remove": null, "add": "null"}, "array": [2, 3]}),
        )
        .expect("revision");
        assert_eq!(
            next.extensions.get(key),
            Some(&json!({"options": {"keep": 1, "add": "null"}, "array": [2, 3]}))
        );
        assert!(
            next.patch_extension("invalid", json!({"value": true}))
                .is_err()
        );
        assert!(original.extensions.get(key).is_none());
    }

    #[test]
    fn config_extensions_accept_valid_versioned_keys() {
        // ): extension keys are validated
        // against `{crate}.{domain}.v{N}` at deserialization.
        for key in [
            "calibration.config.v1",
            "core.dummy_registry.v1",
            "a.b.v0",
            "1._.v01",
            "valuations.structured_credit.ytm.v1",
        ] {
            let json = format!(
                r#"{{"rounding":{{"mode":"bankers","ingest_scale":{{"overrides":{{}}}},"output_scale":{{"overrides":{{}}}}}},"extensions":{{"{key}":{{}}}}}}"#
            );
            let cfg: super::FinstackConfig =
                serde_json::from_str(&json).unwrap_or_else(|e| panic!("{key} rejected: {e}"));
            assert!(cfg.extensions.get(key).is_some());
        }
    }

    #[test]
    fn config_extensions_reject_malformed_keys() {
        for key in [
            "valuationscalibration",     // no namespacing at all
            "valuations.v1",             // missing domain segment
            "calibration.config",        // missing version segment
            "calibration.config.2",      // version missing the `v` prefix
            "calibration.config.vX",     // non-numeric version
            "Valuations.Calibration.v1", // not snake_case
        ] {
            let json = format!(
                r#"{{"rounding":{{"mode":"bankers","ingest_scale":{{"overrides":{{}}}},"output_scale":{{"overrides":{{}}}}}},"extensions":{{"{key}":{{}}}}}}"#
            );
            assert!(
                serde_json::from_str::<super::FinstackConfig>(&json).is_err(),
                "malformed extension key '{key}' must be rejected"
            );
        }
    }

    #[test]
    fn config_extensions_validate_programmatic_insertion() {
        let mut extensions = ConfigExtensions::default();
        assert!(
            extensions
                .insert("calibration.config.v1", serde_json::json!({}))
                .is_ok()
        );
        assert!(
            extensions
                .insert("not namespaced", serde_json::json!({}))
                .is_err()
        );
        assert!(extensions.get("not namespaced").is_none());
        assert_eq!(
            extensions
                .insert("calibration.config.v1", serde_json::json!(false))
                .unwrap(),
            Some(serde_json::json!({}))
        );
    }

    #[test]
    fn rounding_mode_display_roundtrip() {
        let all = [
            RoundingMode::Bankers,
            RoundingMode::MidpointAwayFromZero,
            RoundingMode::TowardZero,
            RoundingMode::Floor,
            RoundingMode::Ceil,
        ];

        for mode in &all {
            let label = mode.to_string();
            assert!(
                matches!(label.parse::<RoundingMode>(), Ok(value) if value == *mode),
                "roundtrip failed for {label}"
            );
            // Display, FromStr and serde share one spelling table.
            assert_eq!(crate::wire::serde_label(mode).expect("serde label"), label);
        }
    }

    #[test]
    fn rounding_mode_from_str_error_names_the_input() {
        let err = "BANKERS"
            .parse::<RoundingMode>()
            .expect_err("case-sensitive");
        assert_eq!(err.kind(), crate::ErrorKind::Validation);
        assert!(err.to_string().contains("\"BANKERS\""), "{err}");
    }

    #[test]
    fn rounding_mode_from_str_rejects_noncanonical_spellings() {
        for rejected in [
            "banker",
            "awayfromzero",
            "away_from_zero",
            "AwayFromZero",
            "towards_zero",
            "ceiling",
            "Bankers",
        ] {
            assert!(rejected.parse::<RoundingMode>().is_err());
        }
    }

    #[test]
    fn rounding_mode_from_str_unknown() {
        assert!("garbage".parse::<RoundingMode>().is_err());
    }
}
