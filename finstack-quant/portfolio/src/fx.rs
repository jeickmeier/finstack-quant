//! Portfolio-level FX conversion helpers.
//!
//! This module centralizes the "convert a `Money` amount into the portfolio
//! base currency using the FX matrix from a `MarketContext`" pattern that is
//! otherwise duplicated across valuation, metrics, attribution, margin, and
//! cashflow aggregation. Callers that need the same behaviour should call
//! [`convert_to_base`] rather than re-implementing the FxMatrix lookup and
//! error mapping.
//!
//! The implementation intentionally stays narrow:
//!
//! - Same-currency inputs short-circuit without consulting the FX matrix.
//! - Missing FX matrices surface as [`Error::MissingMarketData`].
//! - Missing rates for a specific pair surface as [`Error::FxConversionFailed`].
//!
//! [`convert_to_base`] is the spot path (NAV, metrics, attribution, factor
//! endpoints). [`convert_to_base_forward`] wraps that spot lookup and applies
//! covered-interest-parity forwards for cashflows with `payment_date > as_of`.
//! Do not re-implement matrix lookup in those wrappers.

use finstack_quant_core::market_data::traits::Discounting;
use std::collections::HashMap;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxQuery, FxRateResult};
use finstack_quant_core::types::CurveId;

use crate::error::{Error, Result};

/// Discount factors at or below this threshold are treated as non-positive/missing.
const DF_NEAR_ZERO: f64 = 1e-14;

/// Convert a monetary amount into `base_currency` using the market FX matrix.
///
/// Returns the input unchanged when it is already denominated in `base_currency`.
///
/// # Arguments
///
/// * `amount` - Monetary amount to convert.
/// * `as_of` - Date used for the FX rate lookup.
/// * `market` - Market context supplying the FX matrix.
/// * `base_currency` - Target reporting currency.
///
/// # Errors
///
/// * [`Error::MissingMarketData`] - The market context has no FX matrix.
/// * [`Error::FxConversionFailed`] - The requested currency pair is not
///   available in the FX matrix.
pub(crate) fn convert_to_base(
    amount: Money,
    as_of: Date,
    market: &MarketContext,
    base_currency: Currency,
) -> Result<Money> {
    Ok(convert_to_base_with_rate(amount, as_of, market, base_currency)?.0)
}

/// Translate native Money once and retain the actual FX query result.
///
/// # Arguments
///
/// * `amount` - Signed, sized position mark in its native currency.
/// * `as_of` - Portfolio valuation cut for the dated cash quote.
/// * `market` - Selected market containing the ordered FX matrix.
/// * `base_currency` - Reporting currency, unchanged without a query for a native mark.
pub(crate) fn convert_to_base_with_rate(
    amount: Money,
    as_of: Date,
    market: &MarketContext,
    base_currency: Currency,
) -> Result<(Money, Option<FxRateResult>)> {
    if amount.currency() == base_currency {
        return Ok((amount, None));
    }
    let fx = spot_fx_to_base(amount.currency(), as_of, market, base_currency)?;
    Ok((
        amount.convert_at_rate_f64(base_currency, fx.rate)?,
        Some(fx),
    ))
}

/// Resolve the spot FX factor from `from_currency` into `base_currency`.
///
/// Returns `1.0` for a same-currency conversion without consulting the market.
///
/// # Arguments
///
/// * `from_currency` - Native currency whose units the factor converts.
/// * `as_of` - Date used for the FX matrix lookup.
/// * `market` - Market context supplying the FX matrix.
/// * `base_currency` - Target reporting currency.
///
/// # Errors
///
/// * [`Error::MissingMarketData`] - The market context has no FX matrix.
/// * [`Error::FxConversionFailed`] - The requested currency pair is not
///   available in the FX matrix.
pub(crate) fn spot_rate_to_base(
    from_currency: Currency,
    as_of: Date,
    market: &MarketContext,
    base_currency: Currency,
) -> Result<f64> {
    if from_currency == base_currency {
        return Ok(1.0);
    }

    spot_fx_to_base(from_currency, as_of, market, base_currency).map(|result| result.rate)
}

/// Look up the spot FX matrix result from `from_currency` into `base_currency`.
///
/// Unlike [`spot_rate_to_base`], this keeps the matrix's `triangulated` flag
/// and does not short-circuit a same-currency pair; callers handle that case.
///
/// # Arguments
///
/// * `from_currency` - Native currency whose units the rate converts.
/// * `as_of` - Date used for the FX matrix lookup.
/// * `market` - Market context supplying the FX matrix.
/// * `base_currency` - Target reporting currency; the returned rate is units
///   of this currency per one unit of `from_currency`.
///
/// # Errors
///
/// * [`Error::MissingMarketData`] - The market context has no FX matrix.
/// * [`Error::FxConversionFailed`] - The requested currency pair is not
///   available in the FX matrix.
pub(crate) fn spot_fx_to_base(
    from_currency: Currency,
    as_of: Date,
    market: &MarketContext,
    base_currency: Currency,
) -> Result<FxRateResult> {
    let fx_matrix = market
        .fx()
        .ok_or_else(|| Error::MissingMarketData("FX matrix not available".to_string()))?;
    fx_matrix
        .rate(FxQuery::new(
            from_currency,
            base_currency,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .map_err(|_| Error::FxConversionFailed {
            from: from_currency,
            to: base_currency,
        })
}

/// Convert a dated cashflow into `base_currency` using spot or a CIP forward.
///
/// Same-currency amounts are returned unchanged. Payments on or before `as_of`
/// resolve the spot rate at `as_of` via [`spot_rate_to_base`] and apply one
/// exact checked Decimal multiplication. Later payments use the covered
/// interest-rate parity forward
/// `F(T) = S × DF_from(T) / DF_base(T)`, matching
/// [`finstack_quant_valuations::instruments::fx::fx_forward::FxForward::market_forward_rate`],
/// applied through the same single checked Decimal multiplication. `from` is
/// the cashflow currency.
///
/// Discount curves are named explicitly by `discount_curves`; a currency code
/// is never taken as a curve id. A currency that needs a discount factor and
/// has no entry in the map, a mapped curve missing from `market`, or a
/// missing, non-positive, or near-zero discount factor fails closed.
///
/// # Arguments
///
/// * `amount` - Cashflow amount in its native currency.
/// * `as_of` - Valuation date: spot FX is observed here, and discount factors
///   are measured from this date to `payment_date`.
/// * `payment_date` - Cashflow payment date. On or before `as_of` selects
///   spot; after `as_of` selects the CIP forward.
/// * `market` - Market context supplying the FX matrix and discount curves.
/// * `base_currency` - Target reporting currency (`DF_base` in the CIP formula).
/// * `discount_curves` - `Currency → CurveId` map naming the discount curve
///   of each currency in `market`. Read only for a cross-currency flow paid
///   after `as_of`, which needs entries for both the cashflow currency and
///   `base_currency`; there is no fallback to the currency code or to another
///   curve in the same currency.
///
/// # Errors
///
/// * [`Error::MissingMarketData`] - FX matrix, a `discount_curves` entry, the
///   mapped discount curve, or a usable discount factor is missing; the
///   message names the currency.
/// * [`Error::FxConversionFailed`] - The spot pair is not in the FX matrix.
/// * [`Error::NumericalRange`] - The resolved spot or combined forward rate is
///   not finite and positive.
/// * [`Error::Core`] - Discount-factor evaluation or checked monetary scaling
///   failed (for example, overflow or nonzero decimal underflow).
pub(crate) fn convert_to_base_forward(
    amount: Money,
    as_of: Date,
    payment_date: Date,
    market: &MarketContext,
    base_currency: Currency,
    discount_curves: &HashMap<Currency, CurveId>,
) -> Result<Money> {
    if amount.currency() == base_currency {
        return Ok(amount);
    }

    let spot = spot_rate_to_base(amount.currency(), as_of, market, base_currency)?;
    let rate = if payment_date <= as_of {
        spot
    } else {
        let df_from = discount_factor(
            market,
            amount.currency(),
            as_of,
            payment_date,
            discount_curves,
        )?;
        let df_base = discount_factor(market, base_currency, as_of, payment_date, discount_curves)?;
        spot * (df_from / df_base)
    };
    if !rate.is_finite() || rate <= 0.0 {
        return Err(Error::numerical_range(format!(
            "FX rate for {}/{base_currency} from {as_of} to {payment_date} is not finite and positive ({rate})",
            amount.currency()
        )));
    }

    let converted = amount.checked_mul_f64(rate)?;
    Ok(Money::from_decimal(
        converted.amount_decimal(),
        base_currency,
    ))
}

fn validate_discount_factor(
    df: f64,
    currency: Currency,
    as_of: Date,
    payment_date: Date,
) -> Result<f64> {
    if !df.is_finite() || df <= DF_NEAR_ZERO {
        return Err(Error::MissingMarketData(format!(
            "discount factor for {currency} from {as_of} to {payment_date} is missing or non-positive (df={df})"
        )));
    }
    Ok(df)
}

fn discount_factor(
    market: &MarketContext,
    currency: Currency,
    as_of: Date,
    payment_date: Date,
    discount_curves: &HashMap<Currency, CurveId>,
) -> Result<f64> {
    let id = discount_curves.get(&currency).ok_or_else(|| {
        Error::MissingMarketData(format!(
            "no discount curve given for {currency}: map {currency} to its discount curve id in discount_curves"
        ))
    })?;
    let curve = market.get_discount(id.as_str()).map_err(|_| {
        Error::MissingMarketData(format!(
            "discount curve '{id}' given for {currency} is not in the market"
        ))
    })?;
    let df = curve
        .df_between_dates(as_of, payment_date)
        .map_err(Error::Core)?;
    validate_discount_factor(df, currency, as_of, payment_date)
}

/// Price an instrument in its native currency, then convert on `market` at `as_of`.
///
/// Factor-stress, delta and full-reprice endpoints all use this path so FX
/// factors flow through the bumped market's spot matrix rather than an
/// implied PV ratio. Same-currency amounts short-circuit inside
/// the portfolio spot FX helper. Non-finite native PVs are returned
/// unchanged so callers can emit their position-specific validation error
/// without constructing `Money`. Missing FX for a cross-currency position
/// fails the same way NAV does.
///
/// # Arguments
///
/// * `instrument` - Instrument to price in its native currency.
/// * `market` - Market used for both native pricing and the spot FX lookup.
///   Callers must pass the **bumped** market when computing a shocked PV.
/// * `as_of` - Valuation date for pricing and the FX matrix query.
/// * `base_currency` - Reporting currency; same-currency amounts are identity.
///
/// # Errors
///
/// Propagates instrument pricing failures and portfolio spot FX conversion
/// errors (missing FX matrix or missing pair).
pub(crate) fn raw_pv_in_base(
    instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    market: &MarketContext,
    as_of: Date,
    base_currency: Currency,
) -> Result<f64> {
    let (amount, currency) = instrument.value_raw_with_currency(market, as_of)?;
    if !amount.is_finite() {
        return Ok(amount);
    }
    Ok(convert_to_base(
        Money::from_model_value(amount, currency)?,
        as_of,
        market,
        base_currency,
    )?
    .amount())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use std::sync::Arc;
    use time::macros::date;

    fn flat_discount(id: &str, as_of: Date, df_1y: f64) -> DiscountCurve {
        DiscountCurve::builder(id)
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, df_1y)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("test discount curve should build")
    }

    #[test]
    fn convert_to_base_returns_same_currency_amount_unchanged() {
        // 17 significant digits do not survive a Decimal -> f64 -> Decimal trip.
        let amount = Money::from_decimal_str("123456789012.34567", Currency::USD)
            .expect("exact decimal amount");

        let converted = convert_to_base(
            amount,
            date!(2025 - 01 - 01),
            &MarketContext::new(),
            Currency::USD,
        )
        .expect("same-currency conversion needs no market data");

        assert_eq!(converted.amount_decimal(), amount.amount_decimal());
    }

    #[test]
    fn spot_rate_to_base_resolves_direct_and_inverse_pairs() {
        let as_of = date!(2025 - 01 - 01);
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
            .expect("test FX quote should be valid");
        let market = MarketContext::new().insert_fx(FxMatrix::new(provider, None));

        let direct = spot_rate_to_base(Currency::EUR, as_of, &market, Currency::USD)
            .expect("direct quote should resolve");
        let inverse = spot_rate_to_base(Currency::USD, as_of, &market, Currency::EUR)
            .expect("inverse quote should resolve");

        assert!((direct - 1.25).abs() < 1e-12);
        assert!((inverse - 0.8).abs() < 1e-12);
    }

    #[test]
    fn spot_rate_to_base_preserves_missing_market_and_pair_errors() {
        let as_of = date!(2025 - 01 - 01);
        let missing_matrix =
            spot_rate_to_base(Currency::EUR, as_of, &MarketContext::new(), Currency::USD)
                .expect_err("missing matrix should fail");
        assert!(matches!(missing_matrix, Error::MissingMarketData(_)));

        let empty_market =
            MarketContext::new().insert_fx(FxMatrix::new(Arc::new(SimpleFxProvider::new()), None));
        let missing_pair = spot_rate_to_base(Currency::EUR, as_of, &empty_market, Currency::USD)
            .expect_err("missing pair should fail");
        assert!(matches!(
            missing_pair,
            Error::FxConversionFailed {
                from: Currency::EUR,
                to: Currency::USD
            }
        ));
    }

    #[test]
    fn forward_fx_rejects_currency_without_explicit_curve() {
        let as_of = date!(2025 - 01 - 01);
        let payment = date!(2026 - 01 - 01);
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::JPY, Currency::USD, 0.0067)])
            .expect("test FX quote should be valid");
        // Curves stored under the bare ISO codes must not be picked up: the
        // currency code is never a curve id.
        let market = MarketContext::new()
            .insert(flat_discount("JPY", as_of, 0.99))
            .expect("insert market curve")
            .insert(flat_discount("USD", as_of, 0.95))
            .expect("insert market curve")
            .insert_fx(FxMatrix::new(provider, None));
        let mut curves = HashMap::new();
        curves.insert(Currency::USD, CurveId::new("USD"));

        let err = convert_to_base_forward(
            Money::from((100_i64, Currency::JPY)),
            as_of,
            payment,
            &market,
            Currency::USD,
            &curves,
        )
        .expect_err("JPY has no entry in the discount-curve map");

        assert!(
            matches!(&err, Error::MissingMarketData(message) if message.contains("JPY")),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn forward_fx_uses_explicit_curve_ids() {
        let as_of = date!(2025 - 01 - 01);
        let payment = date!(2026 - 01 - 01);
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::JPY, Currency::USD, 0.0067)])
            .expect("test FX quote should be valid");
        let market = MarketContext::new()
            .insert(flat_discount("JPY-OIS", as_of, 0.99))
            .expect("insert market curve")
            .insert(flat_discount("USD-OIS", as_of, 0.95))
            .expect("insert market curve")
            .insert_fx(FxMatrix::new(provider, None));
        let mut curves = HashMap::new();
        curves.insert(Currency::JPY, CurveId::new("JPY-OIS"));
        curves.insert(Currency::USD, CurveId::new("USD-OIS"));

        let converted = convert_to_base_forward(
            Money::from((100_i64, Currency::JPY)),
            as_of,
            payment,
            &market,
            Currency::USD,
            &curves,
        )
        .expect("explicit curve map should resolve JPY-OIS");

        // Covered interest parity for 100 JPY at the stated one-year discount factors.
        let expected = 0.6982105263157895;
        assert!((converted.amount() - expected).abs() < 1e-12);
    }

    #[test]
    fn discount_factor_rejects_non_positive_and_boundary_near_zero() {
        let as_of = date!(2025 - 01 - 01);
        let payment = date!(2026 - 01 - 01);

        for invalid_df in [
            -0.5,
            -1e-12,
            -DF_NEAR_ZERO,
            0.0,
            DF_NEAR_ZERO,
            1e-15,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let err = validate_discount_factor(invalid_df, Currency::EUR, as_of, payment)
                .expect_err("non-positive, boundary, or non-finite DF must fail");
            assert!(
                matches!(err, Error::MissingMarketData(_)),
                "df={invalid_df}: expected MissingMarketData, got {err:?}"
            );
        }

        let valid = validate_discount_factor(2.0 * DF_NEAR_ZERO, Currency::EUR, as_of, payment)
            .expect("DF strictly above DF_NEAR_ZERO should pass");
        assert_eq!(valid, 2.0 * DF_NEAR_ZERO);

        // Integration check: DiscountCurve at exactly DF_NEAR_ZERO fails closed.
        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("valid spot quote");
        let provider: Arc<dyn finstack_quant_core::money::fx::FxProvider> = provider;
        let boundary_market = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, DF_NEAR_ZERO))
            .expect("insert EUR boundary curve")
            .insert(flat_discount("USD-OIS", as_of, 0.95))
            .expect("insert USD curve")
            .insert_fx(FxMatrix::new(Arc::clone(&provider), None));
        let curves = HashMap::from([
            (Currency::EUR, CurveId::new("EUR-OIS")),
            (Currency::USD, CurveId::new("USD-OIS")),
        ]);
        let boundary_err = convert_to_base_forward(
            Money::from((100_i64, Currency::EUR)),
            as_of,
            payment,
            &boundary_market,
            Currency::USD,
            &curves,
        )
        .expect_err("DF equal to DF_NEAR_ZERO must be rejected");
        assert!(matches!(boundary_err, Error::MissingMarketData(_)));

        // Integration check: curve extrapolating to negative DF fails closed.
        let neg_extrap_market = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 0.4))
            .expect("insert EUR steep curve")
            .insert(flat_discount("USD-OIS", as_of, 0.95))
            .expect("insert USD curve")
            .insert_fx(FxMatrix::new(provider, None));
        let payment_2y = date!(2027 - 01 - 01);
        assert!(
            convert_to_base_forward(
                Money::from((100_i64, Currency::EUR)),
                as_of,
                payment_2y,
                &neg_extrap_market,
                Currency::USD,
                &curves,
            )
            .is_err(),
            "negative linearly extrapolated discount factor must fail closed"
        );
    }

    #[test]
    fn forward_fx_applies_single_combined_rate_without_intermediate_overflow_or_underflow() {
        let as_of = date!(2025 - 01 - 01);
        let payment = date!(2026 - 01 - 01);
        let curves = HashMap::from([
            (Currency::EUR, CurveId::new("EUR-OIS")),
            (Currency::USD, CurveId::new("USD-OIS")),
        ]);

        // Case 1: Intermediate spot product (1.6e29) exceeds Decimal::MAX, but
        // combined forward rate 16.0 * (0.125 / 1.0) = 2.0 yields exact 2e28 USD.
        let provider_overflow = Arc::new(SimpleFxProvider::new());
        provider_overflow
            .set_quotes(&[(Currency::EUR, Currency::USD, 16.0)])
            .expect("valid spot");
        let market_overflow = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 0.125))
            .expect("EUR curve")
            .insert(flat_discount("USD-OIS", as_of, 1.0))
            .expect("USD curve")
            .insert_fx(FxMatrix::new(provider_overflow, None));
        let large_eur = Money::from_decimal_str("10000000000000000000000000000", Currency::EUR)
            .expect("1e28 EUR");
        let large_usd = convert_to_base_forward(
            large_eur,
            as_of,
            payment,
            &market_overflow,
            Currency::USD,
            &curves,
        )
        .expect("single combined forward rate must avoid intermediate overflow");
        assert_eq!(
            large_usd,
            Money::from_decimal_str("20000000000000000000000000000", Currency::USD)
                .expect("2e28 USD")
        );

        // Case 2: Intermediate spot product (1e-29) underflows Decimal scale 28,
        // but combined forward rate 0.1 * (1.0 / 0.1) = 1.0 preserves 1e-28 USD.
        let provider_underflow = Arc::new(SimpleFxProvider::new());
        provider_underflow
            .set_quotes(&[(Currency::EUR, Currency::USD, 0.1)])
            .expect("valid spot");
        let market_underflow = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 1.0))
            .expect("EUR curve")
            .insert(flat_discount("USD-OIS", as_of, 0.1))
            .expect("USD curve")
            .insert_fx(FxMatrix::new(provider_underflow, None));
        let tiny_eur = Money::from_decimal_str("0.0000000000000000000000000001", Currency::EUR)
            .expect("1e-28 EUR");
        let tiny_usd = convert_to_base_forward(
            tiny_eur,
            as_of,
            payment,
            &market_underflow,
            Currency::USD,
            &curves,
        )
        .expect("single combined forward rate must avoid intermediate underflow");
        assert_eq!(
            tiny_usd,
            Money::from_decimal_str("0.0000000000000000000000000001", Currency::USD)
                .expect("1e-28 USD")
        );

        // Case 3: Full 21-digit Decimal precision survives single checked_mul_f64.
        let provider_precision = Arc::new(SimpleFxProvider::new());
        provider_precision
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
            .expect("valid spot");
        let market_precision = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 0.96))
            .expect("EUR curve")
            .insert(flat_discount("USD-OIS", as_of, 0.80))
            .expect("USD curve")
            .insert_fx(FxMatrix::new(provider_precision, None));
        let exact_eur =
            Money::from_decimal_str("1000000000000000000.01", Currency::EUR).expect("21-digit EUR");
        let exact_usd = convert_to_base_forward(
            exact_eur,
            as_of,
            payment,
            &market_precision,
            Currency::USD,
            &curves,
        )
        .expect("exact forward scaling");
        assert_eq!(
            exact_usd,
            Money::from_decimal_str("1500000000000000000.015", Currency::USD)
                .expect("exact 1.5x USD")
        );

        // Case 4: Combined forward rate overflowing f64 returns Error::NumericalRange.
        let provider_huge = Arc::new(SimpleFxProvider::new());
        provider_huge
            .set_quotes(&[(Currency::EUR, Currency::USD, 1e300)])
            .expect("valid huge spot");
        let market_huge = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 1.0))
            .expect("EUR curve")
            .insert(flat_discount("USD-OIS", as_of, 1e-10))
            .expect("USD curve")
            .insert_fx(FxMatrix::new(provider_huge, None));
        let range_err = convert_to_base_forward(
            Money::from((1_i64, Currency::EUR)),
            as_of,
            payment,
            &market_huge,
            Currency::USD,
            &curves,
        )
        .expect_err("overflowing combined forward rate must fail with NumericalRange");
        assert!(
            matches!(range_err, Error::NumericalRange(_)),
            "expected NumericalRange, got {range_err:?}"
        );
    }

    #[test]
    fn spot_branch_of_convert_to_base_forward_uses_exact_checked_decimal_scaling() {
        let past = date!(2024 - 06 - 15);
        let as_of = date!(2025 - 01 - 01);
        let no_curves = HashMap::new();

        let unit_provider = Arc::new(SimpleFxProvider::new());
        unit_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.0)])
            .expect("valid unit spot quote");
        let unit_market = MarketContext::new().insert_fx(FxMatrix::new(unit_provider, None));

        // Decimal amounts beyond 53-bit f64 precision must survive spot conversion
        // intact for both past (< as_of) and same-day (== as_of) cashflows.
        let exact_cases = [
            ("1000000000000000.01", "1000000000000000.01"),
            ("1000000000000000000.01", "1000000000000000000.01"),
            (
                "10000000000000000000000000001",
                "10000000000000000000000000001",
            ),
        ];
        for payment_date in [past, as_of] {
            for (eur_text, usd_text) in exact_cases {
                let eur = Money::from_decimal_str(eur_text, Currency::EUR)
                    .expect("valid decimal EUR fixture");
                let expected = Money::from_decimal_str(usd_text, Currency::USD)
                    .expect("valid decimal USD target");
                let converted = convert_to_base_forward(
                    eur,
                    as_of,
                    payment_date,
                    &unit_market,
                    Currency::USD,
                    &no_curves,
                )
                .expect("exact spot conversion must succeed");
                assert_eq!(
                    converted, expected,
                    "payment_date={payment_date}, amount={eur_text}"
                );
            }
        }

        // Nonzero decimal underflow (1e-28 * 0.1 = 1e-29) must fail closed on
        // payment_date <= as_of just like payment_date > as_of.
        let tenth_provider = Arc::new(SimpleFxProvider::new());
        tenth_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 0.1)])
            .expect("valid 0.1 spot quote");
        let tenth_market = MarketContext::new().insert_fx(FxMatrix::new(tenth_provider, None));
        let tiny_eur = Money::from_decimal_str("0.0000000000000000000000000001", Currency::EUR)
            .expect("1e-28 EUR fixture");
        for payment_date in [past, as_of] {
            let err = convert_to_base_forward(
                tiny_eur,
                as_of,
                payment_date,
                &tenth_market,
                Currency::USD,
                &no_curves,
            )
            .expect_err("nonzero decimal underflow must fail closed on spot branch");
            assert!(
                matches!(
                    err,
                    Error::Core(finstack_quant_core::Error::Input(
                        finstack_quant_core::InputError::DecimalUnderflow
                    ))
                ),
                "payment_date={payment_date}: expected DecimalUnderflow, got {err:?}"
            );
        }
    }
}
