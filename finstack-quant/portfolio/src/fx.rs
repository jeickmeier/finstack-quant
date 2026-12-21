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

/// Discount factors at or below this magnitude are treated as missing/zero.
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
pub fn convert_to_base(
    amount: Money,
    as_of: Date,
    market: &MarketContext,
    base_currency: Currency,
) -> Result<Money> {
    if amount.currency() == base_currency {
        return Ok(amount);
    }
    let rate = spot_rate_to_base(amount.currency(), as_of, market, base_currency)?;
    Ok(Money::from_model_value(
        amount.amount() * rate,
        base_currency,
    )?)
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
pub fn spot_rate_to_base(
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
/// use [`convert_to_base`] at `as_of` (spot). Later payments use the covered
/// interest-rate parity forward
/// `F(T) = S × DF_from(T) / DF_base(T)`, matching
/// [`finstack_quant_valuations::instruments::fx::fx_forward::FxForward::market_forward_rate`].
/// `from` is the cashflow currency.
///
/// Discount curves are named explicitly by `discount_curves`; a currency code
/// is never taken as a curve id. A currency that needs a discount factor and
/// has no entry in the map, a mapped curve missing from `market`, or a
/// missing/zero discount factor fails closed.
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
/// * [`Error::Core`] - Discount-factor evaluation failed for a resolved curve.
pub fn convert_to_base_forward(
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

    if payment_date <= as_of {
        return convert_to_base(amount, as_of, market, base_currency);
    }

    let spot_converted = convert_to_base(amount, as_of, market, base_currency)?;
    let df_from = discount_factor(
        market,
        amount.currency(),
        as_of,
        payment_date,
        discount_curves,
    )?;
    let df_base = discount_factor(market, base_currency, as_of, payment_date, discount_curves)?;

    Ok(Money::from_model_value(
        spot_converted.amount() * (df_from / df_base),
        base_currency,
    )?)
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
    if !df.is_finite() || df.abs() < DF_NEAR_ZERO {
        return Err(Error::MissingMarketData(format!(
            "discount factor for {currency} from {as_of} to {payment_date} is missing or zero (df={df})"
        )));
    }
    Ok(df)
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
}
