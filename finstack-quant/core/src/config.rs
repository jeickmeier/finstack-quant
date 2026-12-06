//! Numeric precision, rounding rules, and IO metadata for `finstack-quant-core`.
//!
//! FinStack opts into *explicit* configuration: there is no global state and all
//! helpers in this module expect a `FinstackConfig` supplied by the caller. The
//! config captures per-currency rounding scales, the active numeric engine, and
//! helper utilities for stamping outputs.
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
//! cfg.rounding.mode = Some(RoundingMode::MidpointAwayFromZero);
//! cfg.rounding.output_scale.set_scale(Currency::JPY, 0).expect("valid decimal scale");
//! cfg.rounding.ingest_scale.set_scale(Currency::JPY, 0).expect("valid decimal scale");
//!
//! assert_eq!(cfg.output_scale(Currency::USD), 2);
//! // Ingest rounding applies only where an override is configured.
//! assert_eq!(cfg.ingest_scale(Currency::JPY), Some(0));
//! assert_eq!(cfg.ingest_scale(Currency::USD), None);
//! ```
//!
//! ## Numeric mode
//!
//! The engine currently operates in a single numeric mode: `"f64"`.
//! To make this explicit and avoid unnecessary function calls, the active mode
//! is exposed as a constant: `NUMERIC_MODE_F64`. Future releases may introduce
//! additional modes (e.g., alternative numeric strategies) or feature-gated switching; in that case
//! the constant will remain stable and reflect the compile-time choice.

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
/// assert_eq!(cfg.rounding.mode, None);
/// cfg.rounding.mode = Some(RoundingMode::TowardZero);
/// assert_eq!(cfg.rounding.mode, Some(RoundingMode::TowardZero));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
        crate::wire::write_serde_label(self, f)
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
/// cfg.rounding.mode = Some(RoundingMode::Bankers);
/// cfg.rounding.output_scale.set_scale(Currency::CHF, 2).expect("valid decimal scale");
/// assert_eq!(cfg.output_scale(Currency::CHF), 2);
/// ```
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FinstackConfig {
    /// Detailed rounding policy (ingest/output scales by currency).
    pub rounding: RoundingPolicy,
    /// Numerical tolerance settings for floating-point comparisons.
    #[serde(default)]
    pub tolerances: ToleranceConfig,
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
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "json-schema",
    schemars(extend("propertyNames" = {
        "pattern": "^[a-z0-9_]+(\\.[a-z0-9_]+)+\\.v[0-9]+$"
    }))
)]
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

impl<'de> Deserialize<'de> for ConfigExtensions {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let inner = BTreeMap::<String, JsonValue>::deserialize(deserializer)?;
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
/// use finstack_quant_core::config::{CurrencyScalePolicy, FinstackConfig};
/// use finstack_quant_core::currency::Currency;
/// use std::collections::BTreeMap;
///
/// let mut cfg = FinstackConfig::default();
/// cfg.rounding.output_scale = CurrencyScalePolicy::new(
///     BTreeMap::from([(Currency::KWD, 3)]),
/// ).expect("supported decimal scale");
///
/// assert_eq!(cfg.output_scale(Currency::KWD), 3);
/// ```
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CurrencyScalePolicy {
    /// Explicit currency overrides, each within Decimal's supported 0..=28 scale.
    #[serde(deserialize_with = "deserialize_currency_scales")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(extend("additionalProperties" = {
            "type": "integer",
            "minimum": 0,
            "maximum": 28
        }))
    )]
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
    let overrides = BTreeMap::deserialize(deserializer)?;
    CurrencyScalePolicy::new(overrides)
        .map(|policy| policy.overrides)
        .map_err(serde::de::Error::custom)
}

/// Full rounding policy used at IO boundaries and normalization steps.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RoundingPolicy {
    /// Explicitly selected rounding mode; `None` (absent on the wire) means no
    /// mode was selected. A configured ingest scale without a mode is an
    /// incomplete policy and errors at use instead of inferring Bankers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<RoundingMode>,
    /// Decimal places applied when normalizing inbound values by currency.
    /// A currency without an override is not ingest-rounded.
    pub ingest_scale: CurrencyScalePolicy,
    /// Decimal places used at output/serialization for each currency.
    pub output_scale: CurrencyScalePolicy,
}

/// Numerical tolerance configuration for floating-point comparisons.
///
/// Provides the configurable epsilon for generic floating-point zero-checks.
/// The default is chosen to balance numerical stability with practical
/// precision requirements.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::config::ToleranceConfig;
///
/// let mut tol = ToleranceConfig::default();
/// assert_eq!(tol.generic_epsilon, 1e-10);
///
/// // Customize for stricter comparisons
/// tol.generic_epsilon = 1e-12;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "json-schema", schemars(deny_unknown_fields))]
pub struct ToleranceConfig {
    /// Epsilon for generic floating-point comparisons (default: 1e-10).
    ///
    /// Used for general numerical comparisons where higher tolerance is acceptable.
    #[serde(
        default = "default_generic_epsilon",
        serialize_with = "crate::wire::serialize_positive_f64",
        deserialize_with = "crate::wire::deserialize_positive_f64"
    )]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "crate::wire::PositiveF64Wire")
    )]
    pub generic_epsilon: f64,
}

impl ToleranceConfig {
    /// Create a validated numerical tolerance for generic comparisons.
    ///
    /// # Arguments
    ///
    /// * `generic_epsilon` - Absolute (not relative) tolerance for generic
    ///   floating-point zero-checks. Use the default unless a documented
    ///   numerical policy requires a different threshold, because changing it
    ///   alters zero tests and equality-like decisions throughout downstream
    ///   calculations.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if `generic_epsilon` is `NaN`,
    /// infinite, zero, or negative. A successful configuration stores the
    /// value without further normalization.
    pub fn new(generic_epsilon: f64) -> crate::Result<Self> {
        if !generic_epsilon.is_finite() || generic_epsilon <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "generic_epsilon must be finite and positive, got {generic_epsilon}"
            )));
        }
        Ok(Self { generic_epsilon })
    }
}

/// Default epsilon for generic floating-point comparisons: 1e-10.
///
/// # Rationale
///
/// - Generic calculations may accumulate rounding error
/// - Used for quantities like prices, notionals and PVs
/// - Still tight enough to catch actual numerical errors vs. expected values
///
/// At 1e-10, a $1M notional would need to match within $0.0001 (0.01 cents),
/// which is below any practical settlement precision.
fn default_generic_epsilon() -> f64 {
    1e-10
}

impl Default for ToleranceConfig {
    fn default() -> Self {
        Self {
            generic_epsilon: default_generic_epsilon(),
        }
    }
}

/// Snapshot of active rounding settings used for result stamping.
///
/// Instances are produced from a [`FinstackConfig`] via `RoundingContext::from` and persisted
/// alongside valuation results.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RoundingContext {
    /// Explicitly selected rounding mode; absent when none was selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<RoundingMode>,
    /// Validated ingest scale snapshot by currency code, with values in `0..=28`.
    #[serde(deserialize_with = "deserialize_currency_scales")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(extend("additionalProperties" = {
            "type": "integer",
            "minimum": 0,
            "maximum": 28
        }))
    )]
    ingest_scale_by_currency: BTreeMap<crate::currency::Currency, u32>,
    /// Validated output scale snapshot by currency code, with values in `0..=28`.
    #[serde(deserialize_with = "deserialize_currency_scales")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(extend("additionalProperties" = {
            "type": "integer",
            "minimum": 0,
            "maximum": 28
        }))
    )]
    output_scale_by_currency: BTreeMap<crate::currency::Currency, u32>,
    /// Tolerance settings snapshot for floating-point comparisons.
    #[serde(default)]
    pub tolerances: ToleranceConfig,
    /// Schema version for forward compatibility.
    pub version: u32,
}

/// Zero-kind classification for tolerance checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ZeroKind {
    /// Money-like magnitudes (use currency scale).
    Money(crate::currency::Currency),
    /// Generic floating-point comparisons.
    Generic,
}

impl Default for RoundingContext {
    fn default() -> Self {
        RoundingContext::from(&FinstackConfig::default())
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
    /// Effective output scale for the provided currency within this context.
    #[inline]
    pub fn output_scale(&self, ccy: crate::currency::Currency) -> u32 {
        output_scale_from_map(&self.output_scale_by_currency, ccy)
    }

    /// Money epsilon derived from the currency output scale (half ULP at that scale).
    #[inline]
    fn money_epsilon(&self, ccy: crate::currency::Currency) -> f64 {
        let scale = self.output_scale(ccy) as i32;
        // Half of one unit in the last place at the configured scale.
        0.5 * 10f64.powi(-scale)
    }

    /// Returns true if a floating value is effectively zero for the specified kind.
    ///
    /// Uses tolerance values from the context's [`ToleranceConfig`]:
    /// - Generic: uses [`ToleranceConfig::generic_epsilon`] (default: 1e-10)
    /// - Money: uses half ULP at the currency's configured output scale
    #[inline]
    pub fn is_effectively_zero(&self, x: f64, kind: ZeroKind) -> bool {
        match kind {
            ZeroKind::Money(ccy) => x.abs() <= self.money_epsilon(ccy),
            ZeroKind::Generic => x.abs() <= self.tolerances.generic_epsilon,
        }
    }
}

/// Numeric engine mode compiled into the crate, as stamped into
/// [`ResultsMeta::numeric_mode`].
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

/// Metadata bundle that accompanies valuation outputs.
///
/// The metadata is intentionally small so it can be attached to reports and
/// downstream data stores for reproducibility and audit trails.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::config::{results_meta, FinstackConfig, NUMERIC_MODE_F64};
///
/// let meta = results_meta(&FinstackConfig::default());
/// assert_eq!(meta.numeric_mode, NUMERIC_MODE_F64);
/// assert!(meta.timestamp.is_none()); // deterministic by default
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ResultsMeta {
    /// Numeric engine mode used to produce the results.
    ///
    /// Always [`NUMERIC_MODE_F64`] today; a plain string so result
    /// envelopes stay wire-compatible across host languages.
    pub numeric_mode: String,
    /// Rounding context snapshot applied to IO boundaries.
    pub rounding: RoundingContext,
    /// Optional FX policy applied by the computing layer (human-readable key).
    #[serde(default)]
    pub fx_policy_applied: Option<String>,
    /// Whether the producing computation ran in parallel.
    ///
    /// Serial results omit the field entirely so existing payloads and golden
    /// files stay byte-identical.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    /// Timestamp when result was computed (ISO 8601 format).
    /// Useful for audit trails and reproducibility.
    #[serde(
        skip_serializing_if = "Option::is_none",
        default,
        with = "time::serde::iso8601::option"
    )]
    #[cfg_attr(feature = "json-schema", schemars(with = "Option<String>"))]
    pub timestamp: Option<time::OffsetDateTime>,
    /// Finstack Quant library version used to produce the result.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub version: Option<String>,
}

impl ResultsMeta {
    /// Overlay request-owned defaults without discarding execution metadata.
    ///
    /// Field ownership is explicit:
    /// - `numeric_mode` and `rounding` come from the request configuration.
    /// - model/execution stamps (`fx_policy_applied`, `parallel`, `timestamp`,
    ///   and `version`) are preserved when already present.
    /// - `parallel` is combined with logical OR because either the model or the
    ///   enclosing request may execute concurrently.
    ///
    /// # Arguments
    ///
    /// * `request` - Metadata generated from the effective pricing request.
    #[must_use]
    pub fn overlay_request(self, request: Self) -> Self {
        Self {
            numeric_mode: request.numeric_mode,
            rounding: request.rounding,
            fx_policy_applied: self.fx_policy_applied.or(request.fx_policy_applied),
            parallel: self.parallel || request.parallel,
            timestamp: self.timestamp.or(request.timestamp),
            version: self.version.or(request.version),
        }
    }
}

impl Default for ResultsMeta {
    fn default() -> Self {
        results_meta(&FinstackConfig::default())
    }
}

impl FinstackConfig {
    /// The explicitly selected rounding mode, or `None` when unset.
    #[must_use]
    pub const fn rounding_mode(&self) -> Option<RoundingMode> {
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
    /// * `mode` - Explicit policy, or `None` to clear the mode.
    #[must_use]
    pub fn with_rounding_mode(&self, mode: Option<RoundingMode>) -> Self {
        let mut next = self.clone();
        next.rounding.mode = mode;
        next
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
    /// Rejects unsupported scales. Applying this ingest override later requires
    /// that the completed configuration selects a rounding mode.
    pub fn with_ingest_scale(
        &self,
        currency: crate::currency::Currency,
        scale: u32,
    ) -> crate::Result<Self> {
        let mut next = self.clone();
        next.rounding.ingest_scale.set_scale(currency, scale)?;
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
    pub fn output_scale(&self, ccy: crate::currency::Currency) -> u32 {
        output_scale_from_map(&self.rounding.output_scale.overrides, ccy)
    }

    /// Configured ingest scale for a currency; `None` when the currency has no
    /// override, which means no ingest rounding (record 012 #9).
    ///
    /// # Arguments
    ///
    /// * `ccy` - Currency whose ingest decimal-place override is looked up.
    pub fn ingest_scale(&self, ccy: crate::currency::Currency) -> Option<u32> {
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
        let Some(scale) = self.ingest_scale(ccy) else {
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
            tolerances: cfg.tolerances,
            version: 1,
        }
    }
}

/// Construct a [`ResultsMeta`] snapshot for stamping into result envelopes.
///
/// Convenience wrapper that combines [`NUMERIC_MODE_F64`] and
/// `RoundingContext::from`, without a timestamp (deterministic).
///
/// # Examples
/// ```rust
/// use finstack_quant_core::config::{results_meta, FinstackConfig, NUMERIC_MODE_F64};
///
/// let cfg = FinstackConfig::default();
/// let meta = results_meta(&cfg);
/// assert_eq!(meta.numeric_mode, NUMERIC_MODE_F64);
/// assert!(meta.timestamp.is_none());
/// ```
///
/// # Arguments
///
/// * `cfg` - Library configuration used to derive the result's rounding
///   snapshot. The returned metadata has no timestamp.
pub fn results_meta(cfg: &FinstackConfig) -> ResultsMeta {
    ResultsMeta {
        numeric_mode: NUMERIC_MODE_F64.to_owned(),
        rounding: RoundingContext::from(cfg),
        fx_policy_applied: None,
        parallel: false,
        timestamp: None,
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{ConfigExtensions, RoundingMode, ToleranceConfig};

    #[test]
    fn patch_extension_merges_members_and_copy_keeps_source_configuration() {
        use crate::currency::Currency;
        use serde_json::json;

        let original = super::FinstackConfig::default();
        let mut next = original
            .with_rounding_mode(Some(RoundingMode::Bankers))
            .with_output_scale(Currency::JPY, 3)
            .expect("valid scale")
            .with_ingest_scale(Currency::JPY, 2)
            .expect("valid scale");
        assert_eq!(next.output_scale(Currency::JPY), 3);
        assert_eq!(next.ingest_scale(Currency::JPY), Some(2));
        assert_eq!(original.ingest_scale(Currency::JPY), None);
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
    }

    #[test]
    fn tolerance_config_rejects_invalid_values_and_roundtrips() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(ToleranceConfig::new(bad).is_err());
        }
        for json in [
            r#"{"generic_epsilon":0.0}"#,
            r#"{"generic_epsilon":-1.0}"#,
            r#"{"rate_epsilon":1e-12,"generic_epsilon":1e-10}"#,
            r#"{"generic_epsilon":1e-10,"extra":true}"#,
        ] {
            assert!(serde_json::from_str::<ToleranceConfig>(json).is_err());
        }

        let schema =
            serde_json::to_value(schemars::schema_for!(ToleranceConfig)).expect("tolerance schema");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["$defs"]["PositiveF64Wire"]["exclusiveMinimum"], 0.0);

        let valid = ToleranceConfig::new(1e-10).unwrap();
        let json = serde_json::to_string(&valid).unwrap();
        assert_eq!(
            serde_json::from_str::<ToleranceConfig>(&json).unwrap(),
            valid
        );

        let invalid_in_memory = ToleranceConfig {
            generic_epsilon: 0.0,
        };
        assert!(serde_json::to_value(invalid_in_memory).is_err());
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
