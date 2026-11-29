//! Provider traits and validation helpers for date-specific foreign-exchange rates.
//!
use crate::currency::Currency;
use crate::dates::Date;

use super::types::FxConversionPolicy;

/// Failure stage of the pair-independent reciprocal calculation.
#[derive(Debug)]
pub(super) enum ReciprocalError {
    NonFiniteInput(crate::NonFiniteKind),
    NonPositiveInput,
    InvalidReciprocal(f64),
}

/// Compute a positive finite reciprocal, retaining the failed stage for error adapters.
pub(super) fn checked_reciprocal(rate: f64) -> Result<f64, ReciprocalError> {
    if !rate.is_finite() {
        return Err(ReciprocalError::NonFiniteInput(
            crate::NonFiniteKind::classify(rate),
        ));
    }
    if rate <= 0.0 {
        return Err(ReciprocalError::NonPositiveInput);
    }
    let reciprocal = 1.0 / rate;
    if !reciprocal.is_finite() || reciprocal <= 0.0 {
        return Err(ReciprocalError::InvalidReciprocal(reciprocal));
    }
    Ok(reciprocal)
}

/// Helper to compute reciprocal rate safely, validating the output.
///
/// Returns `1.0 / rate` if the reciprocal is a valid FX rate (finite and
/// strictly positive), otherwise returns an error. Validating the **output**
/// matters: a subnormal input such as `1e-320` passes a finiteness check on
/// the input but its reciprocal overflows to `+inf` (2026-06-09 core quant
/// review). This consolidates the reciprocal logic used across FX providers
/// and matrix lookups.
#[inline]
pub(crate) fn reciprocal_rate_or_err(
    rate: f64,
    from: Currency,
    to: Currency,
) -> crate::Result<f64> {
    checked_reciprocal(rate).map_err(|failure| match failure {
        ReciprocalError::NonFiniteInput(kind) => crate::InputError::NonFiniteValue { kind }.into(),
        ReciprocalError::NonPositiveInput => {
            crate::InputError::InvalidFxRate { from, to, rate }.into()
        }
        ReciprocalError::InvalidReciprocal(reciprocal) => crate::InputError::InvalidFxRate {
            from: to,
            to: from,
            rate: reciprocal,
        }
        .into(),
    })
}

/// Resolve `from → to` from one quote store: the direct quote, otherwise the
/// reciprocal of the opposite orientation.
///
/// A present opposite quote is authoritative for the store, so an invalid
/// reciprocal is an error rather than a fallthrough to a lower-priority store.
/// Direct quotes are returned as stored.
pub(super) fn directional_rate(
    quote: impl Fn(Currency, Currency) -> Option<f64>,
    from: Currency,
    to: Currency,
) -> crate::Result<Option<f64>> {
    if let Some(rate) = quote(from, to) {
        return Ok(Some(rate));
    }
    quote(to, from)
        .map(|rate| reciprocal_rate_or_err(rate, to, from))
        .transpose()
}

#[inline]
pub(crate) fn validate_fx_rate(from: Currency, to: Currency, rate: f64) -> crate::Result<f64> {
    if !rate.is_finite() || rate <= 0.0 {
        return Err(crate::InputError::InvalidFxRate { from, to, rate }.into());
    }
    Ok(rate)
}

/// Admit one stored quote: a distinct ordered pair with a finite, strictly
/// positive rate.
///
/// Identity conversion is exactly 1 without any lookup, so a stored
/// same-currency quote is rejected even when it is 1 (record
/// CORE-CONVENTIONS-013 #4).
///
/// # Arguments
///
/// * `from` - Base currency of the stored pair.
/// * `to` - Quote currency, which must differ from `from`.
/// * `rate` - Finite, strictly positive units of `to` per unit of `from`.
///
/// # Errors
///
/// Returns a validation error for an identity pair or an invalid rate.
pub fn validate_stored_quote(from: Currency, to: Currency, rate: f64) -> crate::Result<f64> {
    if from == to {
        return Err(crate::Error::Validation(format!(
            "stored FX quote {from}->{to} is an identity pair; same-currency conversion is \
             exactly 1 and cannot be quoted"
        )));
    }
    validate_fx_rate(from, to, rate)
}

/// Validate a batch of `(from, to, on, policy, rate)` quotes and reject duplicate keys.
pub(super) fn validate_pinned_batch(
    quotes: &[(Currency, Currency, Date, FxConversionPolicy, f64)],
    duplicate_prefix: &str,
) -> crate::Result<crate::FxHashMap<(Currency, Currency, Date, FxConversionPolicy), f64>> {
    let mut batch = crate::FxHashMap::default();
    for &(from, to, on, policy, rate) in quotes {
        let rate = validate_stored_quote(from, to, rate)?;
        if batch.insert((from, to, on, policy), rate).is_some() {
            return Err(crate::Error::Validation(format!(
                "{duplicate_prefix} {from}->{to} on {on} ({policy})"
            )));
        }
    }
    Ok(batch)
}

/// Complete stored quote state of a quote-backed [`FxProvider`].
///
/// `quotes` hold pair-global rates (`to` units per `from` unit, every date
/// and policy); `pinned_quotes` hold rates for one exact `(date, policy)`
/// scope, which outrank this provider's global rates for that scope. Both
/// keep the supplied orientation; neither carries live revisions or cache
/// entries.
#[derive(Clone, Debug, PartialEq)]
pub struct FxProviderSnapshot {
    /// Pair-global `(from, to, rate)` quotes.
    pub quotes: Vec<(Currency, Currency, f64)>,
    /// Date/policy-scoped `(from, to, on, policy, rate)` quotes.
    pub pinned_quotes: Vec<(Currency, Currency, Date, FxConversionPolicy, f64)>,
}

/// Trait for obtaining FX rates.
///
/// Implementations can be as simple as hard-coded tables or as complex as
/// feed handlers. Providers should respect the supplied
/// [`FxConversionPolicy`].
///
/// # Required Methods
///
/// Implementors must provide:
/// - [`rate`](Self::rate): Look up an FX rate for a currency pair
///
/// # Implementation Guide
///
/// When implementing this trait:
/// 1. Return `1.0` when `from == to` (identity conversion)
/// 2. Consider supporting reciprocal lookups (if `A→B` exists, compute `B→A = 1/rate`)
/// 3. Validate rates are finite and positive before returning
/// 4. Use the `policy` to select the provider-defined source for the date
///
/// # Errors
///
/// Implementations should return errors when:
/// - [`InputError::NotFound`](crate::InputError::NotFound): No rate available for
///   the requested pair. This is the only error after which an
///   [`FxMatrix`](super::FxMatrix) with a pivot currency routes through that
///   pivot; every other error propagates unchanged.
/// - [`InputError::InvalidFxRate`](crate::InputError::InvalidFxRate): Rate is non-finite or non-positive
/// - [`InputError::NonFiniteValue`](crate::InputError::NonFiniteValue): Computed rate is NaN or infinity
///
/// # Examples
///
/// ## Using the trait
///
/// ```rust
/// use finstack_quant_core::money::fx::{FxConversionPolicy, FxProvider};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use time::Month;
///
/// fn convert_amount<P: FxProvider>(
///     provider: &P,
///     amount: f64,
///     from: Currency,
///     to: Currency,
///     on: Date,
/// ) -> finstack_quant_core::Result<f64> {
///     let rate = provider.rate(from, to, on, FxConversionPolicy::CashflowDate)?;
///     Ok(amount * rate)
/// }
/// ```
///
/// ## Implementing the trait
///
/// ```rust
/// use finstack_quant_core::money::fx::{FxConversionPolicy, FxProvider};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use time::Month;
///
/// struct StaticFx;
/// impl FxProvider for StaticFx {
///     fn rate(
///         &self,
///         _from: Currency,
///         _to: Currency,
///         _on: Date,
///         _policy: FxConversionPolicy,
///     ) -> finstack_quant_core::Result<f64> {
///         Ok(1.25)
///     }
/// }
///
/// let trade_date = Date::from_calendar_date(2024, Month::January, 10).expect("Valid date");
/// let quote = StaticFx.rate(
///     Currency::EUR,
///     Currency::USD,
///     trade_date,
///     FxConversionPolicy::CashflowDate,
/// ).expect("FX rate lookup should succeed");
/// assert_eq!(quote, 1.25);
/// ```
pub trait FxProvider: Send + Sync {
    /// Return an FX rate to convert `from` → `to` applicable on `on` per `policy`.
    ///
    /// # Arguments
    ///
    /// * `from` - Source currency
    /// * `to` - Target currency
    /// * `on` - Valuation date for the rate lookup
    /// * `policy` - Hint for which rate type to use (spot, forward, average)
    ///
    /// # Returns
    ///
    /// The FX rate such that `amount_in_from * rate = amount_in_to`.
    ///
    /// # Errors
    ///
    /// Returns `Err` when:
    /// - No rate is available for the requested currency pair
    /// - The computed rate is non-finite or non-positive
    fn rate(
        &self,
        from: Currency,
        to: Currency,
        on: Date,
        policy: FxConversionPolicy,
    ) -> crate::Result<f64>;

    /// Return the revision of the provider's current quote state, if cacheable.
    ///
    /// `Some(revision)` permits matrices to reuse observations only while this
    /// revision remains unchanged. Every change that can affect a rate must
    /// publish a different revision before the mutation completes; a revision
    /// must never be reused for different quote state. Immutable providers can
    /// return `Some(0)`.
    ///
    /// The default `None` disables observation caching. Use it for live or
    /// externally updated providers that cannot track every quote change. The
    /// matrix still honors its explicit global quotes and pinned fixings, but
    /// a resolution that needs more than one call to such a provider (a pivot
    /// route) fails, because the calls may observe different quote states.
    fn get_revision(&self) -> Option<u64> {
        None
    }

    /// Return this provider's complete stored quote state.
    ///
    /// `Ok(None)`, the default, means capture is unsupported: the provider
    /// computes or fetches rates that a quote list cannot reproduce, and
    /// [`FxMatrix::get_serializable_state`](super::FxMatrix::get_serializable_state)
    /// fails rather than writing a partial snapshot. `Ok(Some(snapshot))`
    /// must reproduce every rate this provider can return; an empty snapshot
    /// means a provider that holds no quotes. Implementations read stored data
    /// only, without live lookups or reference-date freezing, and must also
    /// report a [`get_revision`](Self::get_revision) so capture can detect
    /// concurrent updates.
    ///
    /// # Errors
    ///
    /// Returns an error when the stored state cannot be expressed as valid
    /// quotes (for example an invalid derived reciprocal).
    fn snapshot(&self) -> crate::Result<Option<FxProviderSnapshot>> {
        Ok(None)
    }
}

#[cfg(test)]
mod reciprocal_tests {
    use super::*;

    #[test]
    fn reciprocal_errors_keep_input_classification_and_pair_direction() {
        for rate in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                reciprocal_rate_or_err(rate, Currency::EUR, Currency::USD),
                Err(crate::Error::Input(
                    crate::InputError::NonFiniteValue { .. }
                ))
            ));
        }
        for rate in [0.0, -0.0, -1.0] {
            assert!(matches!(
                reciprocal_rate_or_err(rate, Currency::EUR, Currency::USD),
                Err(crate::Error::Input(crate::InputError::InvalidFxRate {
                    from: Currency::EUR,
                    to: Currency::USD,
                    ..
                }))
            ));
        }
        assert!(
            matches!(reciprocal_rate_or_err(1e-320, Currency::EUR, Currency::USD),
            Err(crate::Error::Input(crate::InputError::InvalidFxRate {
                from: Currency::USD, to: Currency::EUR, rate
            })) if rate == f64::INFINITY)
        );
        assert_eq!(
            reciprocal_rate_or_err(2.0, Currency::EUR, Currency::USD).expect("valid rate"),
            0.5
        );
    }
}
