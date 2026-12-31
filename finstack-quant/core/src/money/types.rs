//! Money type, conversions, formatting, and arithmetic operations.
//!
//! [`Money`] stores amounts as decimals to preserve decimal precision while
//! retaining ergonomic APIs for arithmetic and formatting.
//! Instances retain their [`Currency`] tag and refuse to mix currencies unless
//! explicitly converted via [`super::fx::FxProvider`].
//!
//! Note: Formatting is intentionally non-locale. Separators are ASCII and
//! currency code precedes the amount (e.g., "USD 1,234.56"). Use
//! [`Money::format_with`] or wrap at the UI layer if locale-aware
//! presentation is required; the numeric representation remains deterministic
//! and stable for pipelines.
//!
//! # Examples
//! ```rust
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::currency::Currency;
//!
//! let amt = Money::from((100_i64, Currency::USD));
//! assert_eq!(amt.currency(), Currency::USD);
//! assert_eq!(format!("{}", amt), "USD 100.00");
//! ```

use crate::config::{FinstackConfig, RoundingMode};
use crate::currency::Currency;
use crate::decimal::{decimal_to_f64_nearest, f64_to_decimal, f64_to_decimal_model_value};
use crate::{Error, InputError};
use core::fmt;

use super::rounding::{
    repr_add, repr_div, repr_div_f64, repr_mul, repr_mul_f64, repr_scale_decimal, repr_scale_pct,
    repr_sub, round_decimal, validate_rounding_scale,
};

/// Stream an integer digit string (optionally prefixed by `-`) with thousands
/// separator `sep` into `w` in a single forward pass with zero intermediate allocation.
fn write_grouped_int(w: &mut impl fmt::Write, int_str: &str, sep: char) -> fmt::Result {
    let digits = match int_str.strip_prefix('-') {
        Some(rest) => {
            w.write_char('-')?;
            rest
        }
        None => int_str,
    };
    let len = digits.len();
    if len <= 3 {
        return w.write_str(digits);
    }
    let first = match len % 3 {
        0 => 3,
        r => r,
    };
    w.write_str(&digits[..first])?;
    let mut pos = first;
    while pos < len {
        w.write_char(sep)?;
        w.write_str(&digits[pos..pos + 3])?;
        pos += 3;
    }
    Ok(())
}

/// Formatting options for [`Money::format_with`].
///
/// Configuration-aware formatting and Display delegate to this canonical formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOpts {
    /// Number of fractional digits. `None` means "use currency default" (from
    /// [`Currency::decimals`]).
    pub(super) decimals: Option<usize>,
    /// Whether to prepend the ISO-4217 currency code.
    pub(super) show_currency: bool,
    /// Optional thousands separator (e.g., `Some(',')`). `None` disables grouping.
    pub(super) group: Option<char>,
    /// Rounding mode for the displayed value.
    pub(super) rounding: RoundingMode,
}

impl Default for FormatOpts {
    /// Declared presentation defaults (record 012 #10), matching `Display`:
    /// currency minor-unit decimals, currency code shown, no grouping and
    /// nearest-even display rounding. This is not a financial rounding default.
    fn default() -> Self {
        Self {
            decimals: None,
            show_currency: true,
            group: None,
            rounding: RoundingMode::Bankers,
        }
    }
}

impl FormatOpts {
    /// Maximum supported display precision: Decimal's scale ceiling (28).
    pub const MAX_DECIMALS: usize = 28;

    /// Build checked formatting options, rejecting an excessive precision bound.
    ///
    /// # Arguments
    ///
    /// * `decimals` - Fractional digits to display; `None` selects the
    ///   currency's ISO-4217 minor units. Must lie in `0..=Self::MAX_DECIMALS`.
    /// * `show_currency` - Whether to prepend the ISO-4217 currency code;
    ///   `None` selects `true`.
    /// * `group` - Optional single-character thousands separator (e.g.
    ///   `Some(',')`); `None` disables grouping.
    /// * `rounding` - Rounding mode applied to the displayed value; `None`
    ///   selects the declared presentation default, nearest-even (Bankers).
    ///
    /// # Returns
    ///
    /// A validated [`FormatOpts`] carrying the supplied display options.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `decimals` exceeds
    /// [`Self::MAX_DECIMALS`] or `group` is not exactly one character.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::config::RoundingMode;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::{FormatOpts, Money};
    ///
    /// let opts = FormatOpts::new(Some(2), Some(true), Some(","), Some(RoundingMode::Bankers))
    ///     .expect("bounded precision");
    /// let amount = Money::new(1234.5, Currency::USD).expect("valid amount");
    /// assert_eq!(amount.format_with(opts), "USD 1,234.50");
    /// assert!(FormatOpts::new(None, None, Some(", "), None).is_err());
    /// ```
    pub fn new(
        decimals: Option<usize>,
        show_currency: Option<bool>,
        group: Option<&str>,
        rounding: Option<RoundingMode>,
    ) -> Result<Self, Error> {
        let show_currency = show_currency.unwrap_or(true);
        let rounding = rounding.unwrap_or(RoundingMode::Bankers);
        if decimals.is_some_and(|precision| precision > Self::MAX_DECIMALS) {
            return Err(Error::Validation(format!(
                "formatting precision exceeds {}",
                Self::MAX_DECIMALS
            )));
        }
        let group = match group {
            None => None,
            Some(separator) => {
                let mut chars = separator.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Some(c),
                    _ => {
                        return Err(Error::Validation(
                            "group must be a single character such as ','".to_string(),
                        ));
                    }
                }
            }
        };
        Ok(Self {
            decimals,
            show_currency,
            group,
            rounding,
        })
    }
}

/// Currency-tagged monetary amount with safe arithmetic.
///
/// Values retain decimal precision independently of ISO 4217 display precision.
///
/// When you need configurable rounding during ingestion, use
/// [`Money::new_with_config`].
///
/// # Examples
/// ```rust
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::currency::Currency;
///
/// let notional = Money::from((1_000_000_i64, Currency::EUR));
/// assert_eq!(notional.currency(), Currency::EUR);
/// assert_eq!(notional.amount(), 1_000_000.0);
/// ```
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
#[serde(deny_unknown_fields)]
pub struct Money {
    /// Monetary amount, carried on the wire as an exact decimal string rather
    /// than a JSON number so no precision is lost in transit. Construction with
    /// configuration applies the selected ingest scale; raw construction does not.
    #[serde(with = "crate::wire::decimal")]
    #[schemars(with = "crate::wire::DecimalWire")]
    amount: rust_decimal::Decimal,
    /// ISO 4217 currency of `amount`. Arithmetic between two `Money` values
    /// requires this to match; there is no implicit conversion.
    currency: Currency,
}

impl Money {
    /// Format an amount with explicit precision, currency display, grouping, and rounding.
    ///
    /// # Arguments
    ///
    /// * `opts` - Display precision (currency minor units when omitted), currency-prefix flag, optional thousands separator, and rounding mode; does not change the stored amount.
    pub fn format_with(&self, opts: FormatOpts) -> String {
        let mut out = String::with_capacity(48);
        let _ = self.write_formatted(&mut out, opts);
        out
    }

    /// Stream formatted money directly into `w` with zero heap allocations.
    fn write_formatted(&self, w: &mut impl fmt::Write, opts: FormatOpts) -> fmt::Result {
        use core::fmt::Write as _;

        let dp = opts
            .decimals
            .unwrap_or_else(|| usize::from(self.currency.decimals()));
        // `dp` is at most `FormatOpts::MAX_DECIMALS` (28) by construction.
        let mut rounded = round_decimal(self.amount, dp as u32, opts.rounding);
        // A displayed zero carries no sign (`-0.001` at 2 places is `0.00`).
        if rounded.is_zero() {
            rounded.set_sign_positive(true);
        }
        if opts.show_currency {
            w.write_str(self.currency.code())?;
            w.write_char(' ')?;
        }
        // Decimal's fixed-size formatter can overflow when padding a large
        // integer. Render its own scale and pad the fraction on the output.
        let mut raw_buf = crate::decimal::StackBuf::<64>::new();
        write!(raw_buf, "{rounded}")?;
        let raw = raw_buf.as_str()?;
        let (integer, fraction) = raw.split_once('.').unwrap_or((raw, ""));
        match opts.group {
            Some(sep) => write_grouped_int(w, integer, sep)?,
            None => w.write_str(integer)?,
        }
        if dp > 0 {
            write!(w, ".{fraction:0<dp$}")?;
        }
        Ok(())
    }

    /// Construct from a finite f64 without ingest rounding.
    ///
    /// Ingests the `f64` exactly through its shortest round-trip decimal text
    /// ([`f64_to_decimal`]). Use [`Self::from_decimal`] when the caller already
    /// holds an exact Decimal, and [`Self::from_model_value`] for a pricer's
    /// model output.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NonFiniteValue` for NaN or infinity, or
    /// `InputError::ConversionOverflow` when the shortest text is outside the
    /// Decimal domain (too large, or nonzero below `1e-28`).
    ///
    /// # Arguments
    ///
    /// * `amount` - Finite monetary quantity in major currency units before rounding
    /// * `currency` - ISO-4217 currency that defines scale, rounding, and display units
    pub fn new(amount: f64, currency: Currency) -> Result<Self, Error> {
        Self::try_new_impl(amount, currency, None)
    }

    /// Construct from a pricer's model value, rounding explicitly to
    /// Decimal's 28-digit scale (half-even).
    ///
    /// The named model-value boundary (owner decision on
    /// CORE-CONVENTIONS-012 B2b, [`f64_to_decimal_model_value`]): a model
    /// value below `0.5e-28` becomes an exact zero. Use it only for model
    /// outputs (PVs, expected losses, projected cashflows); input admission
    /// uses [`Self::new`].
    ///
    /// # Errors
    ///
    /// Returns `InputError::NonFiniteValue` for NaN or infinity, or
    /// `InputError::ConversionOverflow` when the magnitude is too large for
    /// the internal Decimal type.
    ///
    /// # Arguments
    ///
    /// * `amount` - Finite model value in major currency units
    /// * `currency` - ISO-4217 currency of the amount
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    ///
    /// assert!(Money::new(1e-30, Currency::USD).is_err());
    /// assert_eq!(Money::from_model_value(1e-30, Currency::USD)?.amount(), 0.0);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn from_model_value(amount: f64, currency: Currency) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            f64_to_decimal_model_value(amount)?,
            currency,
        ))
    }

    /// An exact zero amount in `currency`.
    ///
    /// # Arguments
    ///
    /// * `currency` - ISO-4217 currency tag of the zero amount.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    ///
    /// let zero = Money::zero(Currency::USD);
    /// assert_eq!(zero.amount(), 0.0);
    /// assert_eq!(zero.currency(), Currency::USD);
    /// ```
    #[must_use]
    pub fn zero(currency: Currency) -> Self {
        Self::from_decimal(rust_decimal::Decimal::ZERO, currency)
    }

    /// Construct from a `Decimal` amount, preserving full precision.
    ///
    /// Unlike [`Money::new`], this constructor never goes
    /// through `f64`, so it is the preferred entry point when the caller already
    /// has a high-precision value (e.g., a Python `decimal.Decimal` rendered to
    /// exact decimal text and parsed via [`crate::decimal::parse_decimal`]).
    /// Use this for notionals where IEEE 754 rounding of the input would be
    /// unacceptable. A negative zero is normalized to zero.
    ///
    /// Every `Decimal` has a finite `f64` view for [`Self::amount`], so
    /// construction cannot fail.
    ///
    /// # Arguments
    ///
    /// * `amount` - Finite monetary quantity in major currency units before rounding
    /// * `currency` - ISO-4217 currency that defines scale, rounding, and display units
    #[must_use]
    pub fn from_decimal(amount: rust_decimal::Decimal, currency: Currency) -> Self {
        let amount = if amount.is_zero() {
            rust_decimal::Decimal::ZERO
        } else {
            amount
        };
        Self { amount, currency }
    }

    /// Construct from exact decimal text, rejecting any inexact representation.
    ///
    /// `amount` is parsed directly as a `rust_decimal::Decimal` — fixed-point
    /// text such as `"1234.56"` or scientific text such as `"1.2345e3"` —
    /// without converting through `f64`. The text must be exactly
    /// representable within Decimal's 96-bit coefficient and its maximum
    /// fractional scale of 28 digits; values needing more precision are
    /// rejected rather than silently rounded. The grammar and exponent rules
    /// are those of [`crate::decimal::parse_decimal`], which also restores
    /// Money's wire amount.
    ///
    /// The currency is a display/arithmetic tag only: no FX conversion is
    /// performed.
    ///
    /// # Arguments
    ///
    /// * `amount` - Exact decimal amount text in major currency units, in
    ///   fixed-point or scientific notation.
    /// * `currency` - ISO-4217 currency tag stored with the amount.
    ///
    /// # Returns
    ///
    /// A `Money` whose stored Decimal equals the supplied text exactly.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the text cannot be represented
    /// exactly as a `Decimal` (malformed input, non-finite tokens, mantissa
    /// precision beyond 96 bits, a malformed exponent, or an exponent whose
    /// application would exceed the 28-digit scale or 96-bit mantissa).
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let money = Money::from_decimal_str("1.245", Currency::USD).expect("exact amount");
    /// assert_eq!(money.amount_decimal().to_string(), "1.245");
    /// ```
    pub fn from_decimal_str(amount: &str, currency: Currency) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            crate::decimal::parse_decimal(amount)?,
            currency,
        ))
    }

    /// Construct from an exact Decimal using the configured ingest rounding policy.
    ///
    /// Without an ingest scale override for `currency` the amount is kept
    /// exactly (record 012 #9); with one, it is rounded once to that scale in
    /// the policy's selected mode.
    ///
    /// # Arguments
    ///
    /// * `amount` - Exact monetary amount in major currency units, rounded without conversion through f64.
    /// * `currency` - ISO-4217 currency whose ingest override, if any, selects the scale.
    /// * `cfg` - Configuration supplying the optional currency scale override and the rounding mode it requires.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `currency` has an ingest scale override
    /// but `cfg` selects no rounding mode.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::config::{FinstackConfig, RoundingMode};
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal::Decimal;
    ///
    /// let mut cfg = FinstackConfig::default();
    /// let exact = Decimal::new(1, 3); // 0.001
    /// // No override: preserved exactly even though a config is supplied.
    /// let kept = Money::from_decimal_with_config(exact, Currency::USD, &cfg).expect("exact");
    /// assert_eq!(kept.amount_decimal(), exact);
    ///
    /// assert!(cfg.with_ingest_scale(Currency::USD,2).is_err());
    /// cfg=cfg.with_rounding_mode(Some(RoundingMode::Ceil)).expect("mode").with_ingest_scale(Currency::USD,2).expect("scale");
    /// let rounded = Money::from_decimal_with_config(exact, Currency::USD, &cfg).expect("rounded");
    /// assert_eq!(rounded.amount_decimal(), Decimal::new(1, 2));
    /// ```
    pub fn from_decimal_with_config(
        amount: rust_decimal::Decimal,
        currency: Currency,
        cfg: &FinstackConfig,
    ) -> Result<Self, Error> {
        let amount = match cfg.ingest_rounding(currency)? {
            Some((scale, mode)) => round_decimal(amount, scale, mode),
            None => amount,
        };
        Ok(Self::from_decimal(amount, currency))
    }

    /// Fallible constructor using an explicit configuration for rounding.
    ///
    /// The `f64` is first admitted exactly as [`Self::new`] does; only then is
    /// the configured ingest rounding applied (see
    /// [`Self::from_decimal_with_config`]), so configuration cannot rescue an
    /// unrepresentable input.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NonFiniteValue` for NaN or infinity,
    /// `InputError::ConversionOverflow` when the value is outside the Decimal
    /// domain, or `Error::Validation` when `currency` has an ingest scale
    /// override but `cfg` selects no rounding mode.
    ///
    /// # Arguments
    ///
    /// * `amount` - Finite monetary quantity in major currency units before rounding
    /// * `currency` - ISO-4217 currency that defines scale, rounding, and display units
    /// * `cfg` - Configuration supplying the optional currency ingest override and the rounding mode it requires
    pub fn new_with_config(
        amount: f64,
        currency: Currency,
        cfg: &FinstackConfig,
    ) -> Result<Self, Error> {
        Self::try_new_impl(amount, currency, Some(cfg))
    }

    #[inline]
    fn try_new_impl(
        amount: f64,
        currency: Currency,
        cfg: Option<&FinstackConfig>,
    ) -> Result<Self, Error> {
        // IEEE negative zero would become the Decimal "-0", which serializes
        // as "-0" and re-parses as "0"; normalize so wire round trips are
        // identities. `f64_to_decimal` rejects NaN / ±Inf and out-of-range
        // magnitudes, and uses the shortest round-trip conversion so `0.1_f64`
        // ingests as `0.1`, not the 28-digit IEEE expansion.
        let amount = if amount == 0.0 { 0.0 } else { amount };
        let exact = f64_to_decimal(amount)?;
        match cfg {
            Some(cfg) => Self::from_decimal_with_config(exact, currency, cfg),
            None => Ok(Self::from_decimal(exact, currency)),
        }
    }

    /// Amount accessor (by value).
    ///
    /// This converts the internal [`Decimal`](rust_decimal::Decimal)
    /// representation to binary64 using exact decimal-to-binary single rounding
    /// (ties to even). Values needing full fixed-point precision should keep
    /// using [`Self::amount_decimal`].
    #[inline]
    pub fn amount(&self) -> f64 {
        decimal_to_f64_nearest(self.amount)
    }

    /// Lossless amount accessor as the internal [`rust_decimal::Decimal`].
    ///
    /// Unlike [`Money::amount`], no `Decimal -> f64` conversion happens, so
    /// the full accounting-grade precision of the stored amount is preserved.
    /// Prefer this accessor when feeding downstream Decimal-based pipelines
    /// (e.g. Python `decimal.Decimal`, database fixed-point columns).
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let m = Money::new(1234.56, Currency::USD).expect("valid money fixture");
    /// assert_eq!(m.amount_decimal().to_string(), "1234.56");
    /// ```
    #[inline]
    pub const fn amount_decimal(&self) -> rust_decimal::Decimal {
        self.amount
    }

    /// Currency accessor.
    #[inline]
    pub const fn currency(&self) -> Currency {
        self.currency
    }

    /// Compare exact Decimal amounts after requiring the same currency.
    ///
    /// No conversion through floating point or FX conversion is performed.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Money in the same currency to compare with this amount.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when the currencies differ.
    #[inline]
    pub fn checked_cmp(self, rhs: Self) -> Result<core::cmp::Ordering, Error> {
        ensure_same_currency(&self, &rhs)?;
        Ok(self.amount.cmp(&rhs.amount))
    }

    // Checked arithmetic

    /// Add two amounts, returning an error when currencies do not match.
    ///
    /// `Money` intentionally does **not** implement [`std::ops::Add`]: cross-currency
    /// addition must be fallible, so the currency-checked sum is exposed through this
    /// method rather than a `+` operator that could silently mismatch currencies.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let lhs = Money::from((50_i64, Currency::USD));
    /// let rhs = Money::from((25_i64, Currency::USD));
    ///
    /// let sum = lhs.checked_add(rhs).expect("Currency match should succeed");
    /// assert_eq!(sum.amount(), 75.0);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when the currencies differ, or
    /// `InputError::ConversionOverflow` when the sum cannot keep every digit
    /// down to the currency's minor unit (`1e28 + 0.01` USD is an error, not
    /// `1e28`). Digits below the minor unit that do not fit in Decimal's 28-29
    /// digits are rounded once, half-even; a representable sum is exact.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Right-hand operand combined with this value under the documented arithmetic rules.
    #[must_use = "returns new Money if currencies match"]
    #[inline]
    pub fn checked_add(self, rhs: Self) -> Result<Self, Error> {
        ensure_same_currency(&self, &rhs)?;
        Ok(Self::from_decimal(
            repr_add(self.amount, rhs.amount, u32::from(self.currency.decimals()))?,
            self.currency,
        ))
    }

    /// Add same-currency amounts exactly or return a representability error.
    /// Offset amounts may exceed the Decimal range before the final sum.
    ///
    /// # Arguments
    ///
    /// * `amounts` - Admitted monetary amounts in the receiver's currency.
    ///   Every stored decimal digit contributes to the final reporting total.
    ///
    /// # Errors
    ///
    /// Returns a currency mismatch or an error if the exact net total does not fit.
    pub fn checked_sum_exact(self, amounts: impl IntoIterator<Item = Self>) -> Result<Self, Error> {
        self.sum_to_scale(amounts, rust_decimal::Decimal::MAX_SCALE)
    }

    /// Add same-currency amounts exactly, then round the total once.
    ///
    /// The many-term form of [`Self::checked_add`]: a representable total is
    /// exact; otherwise digits below the currency's minor unit that do not fit
    /// are rounded once, half-even. The result does not depend on term order,
    /// and offsetting amounts may exceed the Decimal range before the final sum.
    ///
    /// # Arguments
    ///
    /// * `amounts` - Monetary amounts in the receiver's currency, added to it
    ///   with no rounding between terms.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when a currency differs, or
    /// `InputError::ConversionOverflow` when the total cannot keep every digit
    /// down to the currency's minor unit.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let usd = |text| Money::from_decimal_str(text, Currency::USD);
    /// // The exact total needs 30 digits, two more than fit.
    /// let total = usd("5000000.0000000000000000000001")?
    ///     .checked_sum([usd("5000000.0000000000000000000002")?])?;
    /// assert_eq!(total, usd("10000000")?);
    /// // A cent is never dropped.
    /// assert!(usd("10000000000000000000000000000")?.checked_sum([usd("0.01")?]).is_err());
    /// # Ok(())
    /// # }
    /// ```
    pub fn checked_sum(self, amounts: impl IntoIterator<Item = Self>) -> Result<Self, Error> {
        self.sum_to_scale(amounts, u32::from(self.currency.decimals()))
    }

    /// Sum exactly, then restore once without losing a digit at or above
    /// `kept_scale` decimal places.
    fn sum_to_scale(
        self,
        amounts: impl IntoIterator<Item = Self>,
        kept_scale: u32,
    ) -> Result<Self, Error> {
        let mut movements = amounts.into_iter();
        let Some(first) = movements.next() else {
            return Ok(self);
        };
        ensure_same_currency(&self, &first)?;
        let Some(second) = movements.next() else {
            let total = repr_add(self.amount, first.amount, kept_scale)?;
            return Ok(Self::from_decimal(total, self.currency));
        };
        ensure_same_currency(&self, &second)?;
        let mut values = vec![self.amount, first.amount, second.amount];
        for amount in movements {
            ensure_same_currency(&self, &amount)?;
            values.push(amount.amount);
        }
        Ok(Self::from_decimal(
            super::rounding::repr_sum(values, kept_scale)?,
            self.currency,
        ))
    }

    /// Subtract two amounts, returning an error when currencies do not match.
    ///
    /// `Money` intentionally does **not** implement [`std::ops::Sub`]: cross-currency
    /// subtraction must be fallible, so the currency-checked difference is exposed
    /// through this method rather than a `-` operator that could silently mismatch
    /// currencies.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let lhs = Money::from((50_i64, Currency::USD));
    /// let rhs = Money::from((25_i64, Currency::USD));
    ///
    /// let diff = lhs.checked_sub(rhs).expect("Currency match should succeed");
    /// assert_eq!(diff.amount(), 25.0);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when the currencies differ, or
    /// `InputError::ConversionOverflow` when the difference cannot keep every
    /// digit down to the currency's minor unit. Digits below the minor unit
    /// that do not fit are rounded once, half-even; a representable
    /// difference is exact.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Right-hand operand combined with this value under the documented arithmetic rules.
    #[must_use = "returns new Money if currencies match"]
    #[inline]
    pub fn checked_sub(self, rhs: Self) -> Result<Self, Error> {
        ensure_same_currency(&self, &rhs)?;
        Ok(Self::from_decimal(
            repr_sub(self.amount, rhs.amount, u32::from(self.currency.decimals()))?,
            self.currency,
        ))
    }

    /// Multiply by a Decimal scalar (record 012 #7).
    ///
    /// The product is exact when representable; otherwise it is the exact
    /// product rounded once, half-even, at the greatest scale (at most 28
    /// decimal places) whose coefficient fits. Signed and zero factors are
    /// allowed. No currency minor-unit rounding is applied.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal::Decimal;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let m = Money::from_decimal_str("100.10", Currency::USD)?;
    /// assert_eq!(m.checked_mul(Decimal::new(25, 1))?.amount_decimal().to_string(), "250.250");
    /// // A nonzero product below 1e-28 is an underflow error, not zero.
    /// let tiny = Money::from_decimal_str("0.0000000000000000000000000001", Currency::USD)?;
    /// assert!(tiny.checked_mul(Decimal::new(1, 1)).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Arguments
    ///
    /// * `factor` - Signed dimensionless Decimal multiplier; zero gives zero.
    ///
    /// # Errors
    ///
    /// Returns `InputError::ConversionOverflow` when the product's magnitude
    /// exceeds the Decimal range, or `InputError::DecimalUnderflow` when a
    /// nonzero product rounds to zero.
    #[must_use = "returns new Money on success"]
    pub fn checked_mul(self, factor: rust_decimal::Decimal) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            repr_mul(self.amount, factor)?,
            self.currency,
        ))
    }

    /// Multiply by a decimal factor and an integer ratio, rounding once.
    ///
    /// Neither the full product nor the ratio has to fit in a Decimal.
    /// The final amount uses half-even rounding at the greatest fitting scale.
    ///
    /// # Arguments
    ///
    /// * `factor` - Signed dimensionless multiplier applied before rounding.
    /// * `numerator` - Exact number of participating units, including zero.
    /// * `denominator` - Positive unit count defining the fraction.
    ///
    /// # Errors
    ///
    /// Rejects a zero denominator, overflow or a nonzero result rounding to zero.
    pub fn checked_mul_fraction(
        self,
        factor: rust_decimal::Decimal,
        numerator: usize,
        denominator: usize,
    ) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            super::rounding::repr_mul_fraction(self.amount, factor, numerator, denominator)?,
            self.currency,
        ))
    }

    /// Multiply by an `f64` scalar: the named float adapter for
    /// [`Self::checked_mul`].
    ///
    /// The scalar is admitted by its shortest round-trip decimal text
    /// (record 012 #4), so `0.1` multiplies by exactly `0.1`; the product then
    /// follows [`Self::checked_mul`].
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    /// # fn main() -> finstack_quant_core::Result<()> {
    ///
    /// let m = Money::from((100_i64, Currency::USD));
    /// let doubled = m.checked_mul_f64(2.0)?;
    /// assert_eq!(doubled.amount(), 200.0);
    ///
    /// assert!(m.checked_mul_f64(f64::NAN).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `InputError::NonFiniteValue` for a NaN or infinite scalar,
    /// `InputError::ConversionOverflow` when the product's magnitude exceeds
    /// the Decimal range, or `InputError::DecimalUnderflow` when a nonzero
    /// product rounds to zero at 28 decimal places.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Finite dimensionless binary64 multiplier, admitted exactly by its shortest round-trip text.
    #[must_use = "returns new Money on success"]
    #[inline]
    pub fn checked_mul_f64(self, rhs: f64) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            repr_mul_f64(self.amount, rhs)?,
            self.currency,
        ))
    }

    /// Scale this amount by a percentage change `pct` (`1 + pct / 100`) with a
    /// single half-even `Decimal` rounding.
    ///
    /// Evaluates `self * (1 + pct / 100)` using `pct`'s shortest round-trip
    /// decimal text in arbitrary precision before rounding once at the greatest
    /// fitting scale in `0..=28`. This avoids intermediate delta rounding and
    /// spurious underflow on small amounts while preserving tiny shocks on
    /// large amounts.
    ///
    /// # Arguments
    ///
    /// * `pct` - Finite percentage change in percentage points (`10.0` is
    ///   `+10%`, `-100.0` scales to zero).
    ///
    /// # Errors
    ///
    /// Returns `InputError::NonFiniteValue` for NaN or infinite `pct`,
    /// `InputError::ConversionOverflow` when the scaled magnitude exceeds the
    /// `Decimal` range, or `InputError::DecimalUnderflow` when a nonzero
    /// scaled result rounds to zero at 28 decimal places.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    /// # fn main() -> finstack_quant_core::Result<()> {
    ///
    /// let m = Money::from_decimal_str("0.0000000000000000000000000005", Currency::USD)?;
    /// let scaled = m.checked_scale_pct(30.0)?;
    /// assert_eq!(scaled.amount_decimal().to_string(), "0.0000000000000000000000000006");
    /// assert!(Money::from((100_i64, Currency::USD)).checked_scale_pct(-100.0)?.amount_decimal().is_zero());
    /// # Ok(())
    /// # }
    /// ```
    #[must_use = "returns new Money on success"]
    #[inline]
    pub fn checked_scale_pct(self, pct: f64) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            repr_scale_pct(self.amount, pct)?,
            self.currency,
        ))
    }

    /// Scale this amount by a decimal relative change `delta` (`1 + delta`) with
    /// a single half-even `Decimal` rounding.
    ///
    /// Evaluates `self * (1 + delta)` using `delta`'s shortest round-trip
    /// decimal text in arbitrary precision before rounding once at the greatest
    /// fitting scale in `0..=28`. Zero is a literal identity and `-1.0` returns
    /// exact zero.
    ///
    /// # Arguments
    ///
    /// * `delta` - Finite decimal relative shock (`0.10` is `+10%`, `-1.0` scales to zero).
    ///
    /// # Errors
    ///
    /// Returns `InputError::NonFiniteValue` for NaN or infinite `delta`,
    /// `InputError::ConversionOverflow` when the scaled magnitude exceeds the
    /// `Decimal` range, or `InputError::DecimalUnderflow` when a nonzero
    /// scaled result rounds to zero at 28 decimal places.
    #[must_use = "returns new Money on success"]
    #[inline]
    pub fn checked_scale_f64(self, delta: f64) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            repr_scale_decimal(self.amount, delta)?,
            self.currency,
        ))
    }

    /// Negate the amount, preserving the currency.
    ///
    /// Negation is exact on the internal `Decimal` representation (it never
    /// round-trips through `f64`) and cannot overflow for any value that was
    /// already constructed, so this method is infallible.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let m = Money::from((100_i64, Currency::USD));
    /// assert_eq!(m.checked_neg().amount(), -100.0);
    /// assert_eq!(m.checked_neg().checked_neg(), m);
    /// ```
    #[must_use = "returns the negated Money"]
    #[inline]
    pub fn checked_neg(self) -> Self {
        // Zero stays the canonical unsigned zero (record 012 #1).
        Self::from_decimal(-self.amount, self.currency)
    }

    /// Divide by a nonzero Decimal scalar (record 012 #7).
    ///
    /// The quotient follows the same bounded rule as [`Self::checked_mul`]:
    /// exact when representable, otherwise rounded once, half-even, at the
    /// greatest scale whose coefficient fits.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal::Decimal;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let m = Money::from((1_i64, Currency::USD));
    /// let third = m.checked_div(Decimal::from(3))?;
    /// assert_eq!(third.amount_decimal().to_string(), "0.3333333333333333333333333333");
    /// assert!(m.checked_div(Decimal::ZERO).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Arguments
    ///
    /// * `divisor` - Nonzero signed dimensionless Decimal divisor.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation("division by zero")` for a zero divisor,
    /// `InputError::ConversionOverflow` when the quotient's magnitude exceeds
    /// the Decimal range, or `InputError::DecimalUnderflow` when a nonzero
    /// quotient rounds to zero.
    #[must_use = "returns new Money on success"]
    pub fn checked_div(self, divisor: rust_decimal::Decimal) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            repr_div(self.amount, divisor)?,
            self.currency,
        ))
    }

    /// Divide by an `f64` scalar: the named float adapter for
    /// [`Self::checked_div`].
    ///
    /// The scalar is admitted by its shortest round-trip decimal text
    /// (record 012 #4) before the Decimal division.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    /// # fn main() -> finstack_quant_core::Result<()> {
    ///
    /// let m = Money::from((100_i64, Currency::USD));
    /// let half = m.checked_div_f64(2.0)?;
    /// assert_eq!(half.amount(), 50.0);
    ///
    /// assert!(m.checked_div_f64(0.0).is_err());
    /// assert!(m.checked_div_f64(f64::INFINITY).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation("division by zero")` for `0.0` or `-0.0`,
    /// `InputError::NonFiniteValue` for NaN or infinity,
    /// `InputError::ConversionOverflow` when the scalar's text is outside the
    /// Decimal domain or the quotient overflows, or
    /// `InputError::DecimalUnderflow` when a nonzero quotient rounds to zero.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Finite nonzero dimensionless binary64 divisor, admitted exactly by its shortest round-trip text.
    #[must_use = "returns new Money on success"]
    #[inline]
    pub fn checked_div_f64(self, rhs: f64) -> Result<Self, Error> {
        Ok(Self::from_decimal(
            repr_div_f64(self.amount, rhs)?,
            self.currency,
        ))
    }

    /// Dimensionless binary64 ratio of two same-currency amounts
    /// (record 012 #5).
    ///
    /// Each exact amount is rounded once to the nearest binary64 and the two
    /// are divided in binary64, so the relative error against the exact
    /// Decimal ratio is at most about `1.5 * f64::EPSILON`. No Decimal
    /// quotient is formed, so a ratio outside Decimal's range is still
    /// returned. A zero numerator returns `0.0`.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let a = Money::from((3_i64, Currency::USD));
    /// let b = Money::from((4_i64, Currency::USD));
    /// assert_eq!(a.ratio(b)?, 0.75);
    /// assert!(a.ratio(Money::zero(Currency::USD)).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Arguments
    ///
    /// * `rhs` - Nonzero denominator in the same currency; no FX conversion is performed.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when the currencies differ, or
    /// `Error::Validation("division by zero")` for a zero denominator.
    pub fn ratio(self, rhs: Self) -> Result<f64, Error> {
        ensure_same_currency(&self, &rhs)?;
        if rhs.amount.is_zero() {
            return Err(Error::Validation("division by zero".into()));
        }
        if self.amount.is_zero() {
            return Ok(0.0);
        }
        Ok(decimal_to_f64_nearest(self.amount) / decimal_to_f64_nearest(rhs.amount))
    }

    /// Return the exact fractional change `(self - baseline) / baseline` in the same currency.
    ///
    /// Evaluates `(self - baseline)` in `Decimal` via `checked_sub` when representable and
    /// converts the numerator and denominator cleanly to `f64`, falling back to `f64`
    /// difference only when opposite-signed extreme `Decimal` values exceed `Decimal::MAX`.
    /// Rejects zero baselines even when `self` is also zero.
    ///
    /// # Arguments
    /// - `baseline` - Non-zero baseline money amount in the same currency as `self`.
    ///
    /// # Errors
    /// Returns [`Error::CurrencyMismatch`] if currencies
    /// differ, or [`Error::Validation`] if `baseline` is zero or
    /// the resulting ratio is non-finite or underflows to zero for distinct amounts.
    pub fn proportional_change(self, baseline: Self) -> Result<f64, Error> {
        ensure_same_currency(&self, &baseline)?;
        if baseline.amount.is_zero() {
            return Err(Error::Validation("division by zero".into()));
        }
        if self.amount == baseline.amount {
            return Ok(0.0);
        }
        let denom = decimal_to_f64_nearest(baseline.amount);
        let ratio = match self.amount.checked_sub(baseline.amount) {
            Some(delta) => decimal_to_f64_nearest(delta) / denom,
            None => (decimal_to_f64_nearest(self.amount) - denom) / denom,
        };
        if !ratio.is_finite() || ratio == 0.0 {
            return Err(Error::Validation(
                "proportional change ratio overflowed or underflowed f64".into(),
            ));
        }
        Ok(ratio)
    }

    /// Return the absolute amount in the same currency without rounding.
    pub fn abs(self) -> Self {
        Self {
            amount: self.amount.abs(),
            currency: self.currency,
        }
    }

    /// Financially round the exact amount to its currency's minor units with
    /// an explicit mode, preserving its currency.
    ///
    /// The scale is the ISO 4217 minor-unit exponent of the currency
    /// ([`Currency::decimals`]): two for USD and EUR, zero for JPY. Use
    /// [`Self::round_to_scale`] for another scale. The mode has no default.
    ///
    /// # Arguments
    ///
    /// * `mode` - Rounding rule applied at the currency's minor unit.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::config::RoundingMode;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    ///
    /// let m = Money::from_decimal_str("2.345", Currency::USD).expect("exact");
    /// assert_eq!(m.round(RoundingMode::Bankers).amount_decimal().to_string(), "2.34");
    /// let yen = Money::from_decimal_str("1234.5", Currency::JPY).expect("exact");
    /// assert_eq!(yen.round(RoundingMode::MidpointAwayFromZero).amount_decimal().to_string(), "1235");
    /// ```
    #[must_use]
    pub fn round(self, mode: RoundingMode) -> Self {
        Self::from_decimal(
            round_decimal(self.amount, u32::from(self.currency.decimals()), mode),
            self.currency,
        )
    }

    /// Round amounts to the currency's minor unit so that they add up to this one.
    ///
    /// Each part is rounded down, and the units left over go one at a time to the
    /// parts with the largest remainder. Among equal remainders the earlier part
    /// is first.
    ///
    /// # Arguments
    ///
    /// * `parts` - Nonnegative amounts in the receiver's currency that add up to
    ///   the receiver before rounding.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when a currency differs, and a validation
    /// error when a part is negative or no rounding of the parts gives the
    /// receiver, as when it is not a whole number of minor units.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let usd = |text| Money::from_decimal_str(text, Currency::USD);
    /// let thirds = [usd("33.3333")?, usd("33.3333")?, usd("33.3334")?];
    /// assert_eq!(
    ///     usd("100")?.round_parts(&thirds)?,
    ///     [usd("33.33")?, usd("33.33")?, usd("33.34")?]
    /// );
    /// # Ok(())
    /// # }
    /// ```
    pub fn round_parts(self, parts: &[Self]) -> Result<Vec<Self>, Error> {
        let mut rounded = Vec::with_capacity(parts.len());
        let mut remainders = Vec::with_capacity(parts.len());
        for (index, part) in parts.iter().enumerate() {
            ensure_same_currency(&self, part)?;
            if part.amount < rust_decimal::Decimal::ZERO {
                return Err(Error::Validation(format!(
                    "parts to round cannot be negative, got {part}"
                )));
            }
            let down = part.round(RoundingMode::Floor);
            remainders.push((part.checked_sub(down)?.amount, index));
            rounded.push(down);
        }
        remainders.sort_by_key(|(remainder, _)| std::cmp::Reverse(*remainder));

        let unit = Self::from_decimal(
            rust_decimal::Decimal::new(1, u32::from(self.currency.decimals())),
            self.currency,
        );
        let mut left_over =
            self.checked_sub(Self::zero(self.currency).checked_sum(rounded.iter().copied())?)?;
        // A part without a remainder is already a whole unit and stays as it is.
        for (remainder, index) in remainders {
            if remainder.is_zero() || left_over.amount < unit.amount {
                break;
            }
            rounded[index] = rounded[index].checked_add(unit)?;
            left_over = left_over.checked_sub(unit)?;
        }
        if !left_over.amount.is_zero() {
            return Err(Error::Validation(format!(
                "parts do not round to a total of {self}"
            )));
        }
        Ok(rounded)
    }

    /// Financially round the exact amount to an explicit scale and mode
    /// (record 012 #8), preserving its currency.
    ///
    /// Neither argument has a default; [`Self::round`] rounds to the
    /// currency's minor units. An explicit round may intentionally produce
    /// zero (`1e-28` at scale 2 is `0`), which is normalized like any other
    /// zero.
    ///
    /// # Arguments
    ///
    /// * `scale` - Decimal places in major currency units, in `0..=28`.
    /// * `mode` - Rounding rule applied at that decimal quantum.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `scale` exceeds 28.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::config::RoundingMode;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    ///
    /// let m = Money::from_decimal_str("2.5", Currency::USD).expect("exact");
    /// assert_eq!(m.round_to_scale(0, RoundingMode::Bankers).expect("scale 0").amount_decimal().to_string(), "2");
    /// assert_eq!(m.round_to_scale(0, RoundingMode::MidpointAwayFromZero).expect("scale 0").amount_decimal().to_string(), "3");
    /// assert!(m.round_to_scale(29, RoundingMode::Bankers).is_err());
    /// ```
    pub fn round_to_scale(self, scale: u32, mode: RoundingMode) -> Result<Self, Error> {
        validate_rounding_scale(scale)?;
        Ok(Self::from_decimal(
            round_decimal(self.amount, scale, mode),
            self.currency,
        ))
    }

    /// Convert this amount with an already-resolved FX rate (record 012 #11).
    ///
    /// `rate` is the exact number of target units per one source unit and must
    /// be strictly positive. For the same source and target currency the rate
    /// must be exactly one; a nonunit rate is rejected rather than ignored.
    /// The rate is validated before any shortcut. For distinct currencies the
    /// amount is multiplied by [`Self::checked_mul`]'s bounded rule and
    /// relabelled; no target minor-unit rounding is applied (round at the
    /// reporting boundary instead).
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal::Decimal;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let eur = Money::from_decimal_str("100.00", Currency::EUR)?;
    /// let usd = eur.convert_at_rate(Currency::USD, Decimal::new(10825, 4))?;
    /// assert_eq!(usd.amount_decimal().to_string(), "108.250000");
    /// assert!(eur.convert_at_rate(Currency::EUR, Decimal::new(101, 2)).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Arguments
    ///
    /// * `to` - Target currency of the converted amount.
    /// * `rate` - Strictly positive Decimal FX rate in target units per one source unit; exactly `1` when `to` equals the source currency.
    ///
    /// # Errors
    ///
    /// Returns `InputError::InvalidFxRate` for a rate that is not strictly
    /// positive, a validation error for a same-currency rate other than one,
    /// or the [`Self::checked_mul`] overflow/underflow errors.
    pub fn convert_at_rate(self, to: Currency, rate: rust_decimal::Decimal) -> crate::Result<Self> {
        if rate <= rust_decimal::Decimal::ZERO {
            return Err(InputError::InvalidFxRate {
                from: self.currency,
                to,
                rate: decimal_to_f64_nearest(rate),
            }
            .into());
        }
        if self.currency == to {
            if rate != rust_decimal::Decimal::ONE {
                return Err(crate::Error::Validation(format!(
                    "Same-currency conversion for {to} requires rate exactly 1, got {rate}"
                )));
            }
            return Ok(self);
        }
        Ok(Self::from_decimal(repr_mul(self.amount, rate)?, to))
    }

    /// Convert with an `f64` FX rate: the named float adapter for
    /// [`Self::convert_at_rate`].
    ///
    /// The rate must be finite and strictly positive; it is admitted by its
    /// shortest round-trip decimal text (record 012 #4) and then delegated, so
    /// a same-currency rate must be exactly `1.0`.
    ///
    /// # Examples
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let eur = Money::from((100_i64, Currency::EUR));
    /// assert_eq!(eur.convert_at_rate_f64(Currency::USD, 1.1)?.amount(), 110.0);
    /// assert!(eur.convert_at_rate_f64(Currency::USD, f64::NAN).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Arguments
    ///
    /// * `to` - Target currency of the converted amount.
    /// * `rate` - Finite, strictly positive binary64 FX rate in target units per one source unit; exactly `1.0` when `to` equals the source currency.
    ///
    /// # Errors
    ///
    /// Returns `InputError::InvalidFxRate` for a non-finite or non-positive
    /// rate, `InputError::ConversionOverflow` when its text is outside the
    /// Decimal domain, and otherwise the [`Self::convert_at_rate`] errors.
    pub fn convert_at_rate_f64(self, to: Currency, rate: f64) -> crate::Result<Self> {
        let rate = crate::money::fx::validate_fx_rate(self.currency, to, rate)?;
        self.convert_at_rate(to, f64_to_decimal(rate)?)
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Default formatting uses ISO-4217 minor units and bankers rounding.
        // Route through the canonical formatter so `Display` always agrees with
        // `format(currency_decimals, true)` (a raw `{:.prec$}` on the Decimal
        // would truncate instead of round).
        self.write_formatted(f, FormatOpts::default())
    }
}

// Generic tuple conversions for common numeric primitives.
//
// Integer conversions route through `Decimal::from`, which is exact for the
// full i64/u64 range; casting through `as f64` would silently lose precision
// above 2^53 .
macro_rules! from_integer_tuple {
    ($($t:ty),+) => { $(
        impl From<($t, Currency)> for Money {
            #[inline]
            fn from(value: ($t, Currency)) -> Self {
                Self {
                    amount: rust_decimal::Decimal::from(value.0),
                    currency: value.1,
                }
            }
        }
    )+ };
}

from_integer_tuple!(i64, u64);

/// Ensure two `Money` values share the same currency.
#[inline]
fn ensure_same_currency(lhs: &Money, rhs: &Money) -> Result<(), Error> {
    if lhs.currency != rhs.currency {
        return Err(Error::CurrencyMismatch {
            expected: lhs.currency,
            actual: rhs.currency,
        });
    }
    Ok(())
}
