//! FX spot-basis conventions, date guards, and forward-rate input collection.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, HolidayCalendar, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_core::types::CurveId;

/// Look up the strict composite holiday calendar for a currency pair.
pub(crate) fn joint_calendar(
    base_calendar_id: &str,
    quote_calendar_id: &str,
) -> finstack_quant_core::Result<&'static dyn HolidayCalendar> {
    finstack_quant_core::dates::calendar_by_id_strict(&format!(
        "{base_calendar_id}+{quote_calendar_id}"
    ))
}

/// Spot date of an FX trade under the product's explicit rule:
/// `trade_date` plus `settlement_days` business days on `calendar`, which
/// must be open on the result (record CORE-CONVENTIONS-011 #6).
pub(crate) fn spot_date_from_lag(
    trade_date: Date,
    settlement_days: u32,
    calendar: &dyn HolidayCalendar,
) -> finstack_quant_core::Result<Date> {
    let lag = i32::try_from(settlement_days).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "FX spot lag {settlement_days} is out of range"
        ))
    })?;
    let spot = trade_date.add_business_days(lag, calendar)?;
    if !calendar.is_business_day(spot)? {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FX spot date {spot} is not a business day of the settlement calendar"
        )));
    }
    Ok(spot)
}

/// Roll `trade_date` to `(spot_date, maturity)` on `calendar` via spot lag and `fx_forward_date`.
pub(crate) fn roll_fx_spot_and_maturity(
    trade_date: Date,
    settlement_days: u32,
    tenor: Tenor,
    calendar: &dyn HolidayCalendar,
    business_day_convention: BusinessDayConvention,
    preserve_business_eom: bool,
) -> finstack_quant_core::Result<(Date, Date)> {
    let spot_date = spot_date_from_lag(trade_date, settlement_days, calendar)?;
    let maturity = finstack_quant_core::dates::fx::fx_forward_date(
        spot_date,
        tenor,
        business_day_convention,
        preserve_business_eom,
        calendar,
    )?;
    Ok((spot_date, maturity))
}

/// Resolve an ordered FX spot quote from an explicit override or the market's `FxMatrix`.
pub(crate) fn resolve_fx_matrix_spot(
    market: &MarketContext,
    from_currency: Currency,
    to_currency: Currency,
    as_of: Date,
    quoted_spot: Option<f64>,
    missing_matrix_message: Option<&str>,
) -> finstack_quant_core::Result<f64> {
    if let Some(spot) = quoted_spot {
        return Ok(spot);
    }
    let matrix = match (market.fx(), missing_matrix_message) {
        (Some(matrix), _) => matrix,
        (None, Some(message)) => {
            return Err(finstack_quant_core::Error::Validation(message.to_string()));
        }
        (None, None) => market.fx_required()?,
    };
    Ok((**matrix)
        .rate(FxQuery::new(
            from_currency,
            to_currency,
            as_of,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))?
        .rate)
}

/// Checked covered-interest-parity forward `spot * df_numerator / df_denominator`.
pub(crate) fn cip_forward_from_dfs(
    spot: f64,
    df_numerator: f64,
    df_denominator: f64,
    context: &str,
) -> finstack_quant_core::Result<f64> {
    if !df_denominator.is_finite() || df_denominator <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} denominator discount factor ({df_denominator}) cannot produce a finite FX forward"
        )));
    }
    if !df_numerator.is_finite() || df_numerator <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} numerator discount factor ({df_numerator}) cannot produce a finite FX forward"
        )));
    }
    // For near-equal factors the subtraction is exact (Sterbenz). Apply
    // the small carry to spot with one rounding so the intermediate spot
    // product cannot introduce a spurious parallel rate sensitivity.
    let forward = if (df_numerator - df_denominator).abs() <= 0.5 * df_denominator {
        let carry = finstack_quant_core::math::proportional_change(df_denominator, df_numerator)?;
        spot.mul_add(carry, spot)
    } else {
        spot * df_numerator / df_denominator
    };
    if !forward.is_finite() || forward <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context} FX forward must be positive and finite, got {forward}"
        )));
    }
    Ok(forward)
}

/// Far-future expiry shared by long-dated FX `example()` constructors (`2030-06-21`).
pub(crate) const FAR_EXPIRY: Date = time::macros::date!(2030 - 06 - 21);

/// Return whether an FX contractual event is complete under the end-of-day policy.
///
/// FX fixing, expiry, delivery, and settlement cashflows remain live on their
/// event date and are extinguished on the following valuation date.
#[inline]
pub(crate) fn event_has_occurred(event_date: Date, as_of: Date) -> bool {
    event_date < as_of
}

/// Determine whether a contractual FX cashflow due on `due` is payable at `as_of`
/// under the ordinary clean-close vs explicit entitled same-day settlement cut.
///
/// - Before `due` (`due > as_of`): payable unless explicitly `Discharged` (rejected).
/// - On `due` (`due == as_of`): excluded under ordinary clean close (`None`) or
///   `Discharged`; included at factor `1.0` when explicitly `Pending`.
/// - After `due` (`due < as_of`): excluded when `None` or `Discharged`; rejected
///   when `Pending` because overdue/failed settlement requires a residual model.
pub(crate) fn cashflow_payable(
    status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    due: Date,
    as_of: Date,
) -> finstack_quant_core::Result<bool> {
    use finstack_quant_valuations_core::instruments::PaymentDisposition;
    match status {
        None => Ok(due > as_of),
        Some(PaymentDisposition::Pending) if due < as_of => {
            Err(finstack_quant_core::Error::Validation(format!(
                "overdue pending cash due {due} at {as_of} requires a separate residual claim model"
            )))
        }
        Some(PaymentDisposition::Pending) => Ok(true),
        Some(PaymentDisposition::Discharged) if due > as_of => {
            Err(finstack_quant_core::Error::Validation(format!(
                "future cash due {due} cannot be discharged at {as_of}"
            )))
        }
        Some(PaymentDisposition::Discharged) => Ok(false),
    }
}

/// Default long position helper for serde/builder defaults.
#[inline]
pub(crate) fn default_position_long() -> finstack_quant_valuations_core::instruments::Position {
    finstack_quant_valuations_core::instruments::Position::Long
}

/// Shared terminal-payment period-cash helper for FX option-style contracts
/// whose payment cut is governed by `PaymentDisposition`.
pub(crate) fn terminal_period_cash_override<T>(
    instrument: &T,
    curves: &MarketContext,
    (start, end): (Date, Date),
    currency: Currency,
    due: Date,
    payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    set_pending: impl FnOnce(&mut T),
) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
where
    T: finstack_quant_valuations_core::instruments::Instrument + Clone + 'static,
{
    use finstack_quant_valuations_core::instruments::PaymentDisposition;
    use finstack_quant_valuations_core::metrics::PeriodCash;

    let include_start = instrument.includes_cashflows_on(start)?;
    let include_end = !instrument.includes_cashflows_on(end)?;
    let in_window = (due > start || (include_start && due == start))
        && (due < end || (include_end && due == end));
    if !in_window {
        return Ok(Some(PeriodCash::zero(currency)));
    }
    let known = curves
        .get_fixings_known_through()
        .is_some_and(|known| known >= due);
    let mut settled = if due == start {
        instrument.clone()
    } else if !known {
        match instrument.theta_observed_state(curves, start, due, instrument.default_model())? {
            Some(boxed) => boxed
                .as_any()
                .downcast_ref::<T>()
                .cloned()
                .unwrap_or_else(|| instrument.clone()),
            None => instrument.clone(),
        }
    } else if instrument.has_settlement_record() {
        instrument.clone()
    } else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "'{}' settled on {due}, inside the period-cash window {start} to {end}, but it \
             records no settlement observation; supply the observed settlement, or end one \
             window and start the next on {due}",
            instrument.id()
        )));
    };
    if payment_status == Some(PaymentDisposition::Discharged) {
        return Ok(Some(PeriodCash::zero(currency)));
    }
    set_pending(&mut settled);
    let due_market = curves.condition_from(start, due)?;
    let paid = settled.value(&due_market, due)?;
    PeriodCash::paid_on(paid, false, curves, due, currency).map(Some)
}

/// Value-date basis of the selected ordered FX quote.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FxSpotBasis {
    /// The selected quote is cash FX at the valuation date.
    Cash,
    /// The selected outright is quoted for a stated value date.
    ValueDate {
        /// Fixed value date of the spot quote.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        date: Date,
    },
}

impl FxSpotBasis {
    /// Cash FX, its derivative with respect to the quote, and the discount
    /// factor for the base-currency leg of a spot hedge.
    pub(crate) fn cash_rate(
        self,
        spot: f64,
        domestic: &impl Discounting,
        foreign: &impl Discounting,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, f64, f64)> {
        let (conversion, base_df) = match self {
            Self::Cash => (1.0, 1.0),
            Self::ValueDate { date } => {
                let quote_df = domestic.df_between_dates(as_of, date)?;
                let base_df = foreign.df_between_dates(as_of, date)?;
                (quote_df / base_df, base_df)
            }
        };
        let cash = spot * conversion;
        finstack_quant_core::validation::validate_f64_positive(cash, "FX cash-equivalent rate")?;
        Ok((cash, conversion, base_df))
    }
}

/// Inputs for a covered-interest-parity FX forward rate.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FxForwardRateRequest<'a> {
    /// Market data context.
    pub(crate) market: &'a MarketContext,
    /// Valuation date.
    pub(crate) as_of: Date,
    /// Forward maturity date.
    pub(crate) maturity: Date,
    /// Base currency of the quoted pair.
    pub(crate) base_currency: Currency,
    /// Quote currency of the quoted pair.
    pub(crate) quote_currency: Currency,
    /// Quote-currency discount curve.
    pub(crate) domestic_discount_curve_id: &'a CurveId,
    /// Base-currency discount curve.
    pub(crate) foreign_discount_curve_id: &'a CurveId,
    /// Optional quote-per-base spot override.
    pub(crate) quoted_spot: Option<f64>,
    /// Value-date basis of the spot number.
    pub(crate) spot_basis: FxSpotBasis,
    /// Label included in validation errors.
    pub(crate) context: &'a str,
}

/// Resolved covered-interest-parity inputs shared by forward rate and PV.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FxForwardInputs {
    /// Validated covered-interest-parity rate for the settlement date.
    forward: f64,
    /// Quote-per-base spot at the valuation date.
    pub(crate) spot: f64,
    /// Derivative of cash FX with respect to the active spot quote.
    pub(crate) spot_conversion: f64,
    /// Base-currency discount factor to the spot hedge date.
    pub(crate) spot_base_df: f64,
    /// Quote-currency discount factor to maturity.
    pub(crate) df_domestic: f64,
    /// Base-currency discount factor to maturity.
    pub(crate) df_foreign: f64,
}

impl FxForwardInputs {
    /// Compute the covered-interest-parity forward rate.
    pub(crate) fn forward_rate(self) -> f64 {
        self.forward
    }
}

/// Resolve spot and both discount factors once for CIP calculations.
pub(crate) fn collect_fx_forward_inputs(
    request: FxForwardRateRequest<'_>,
) -> finstack_quant_core::Result<FxForwardInputs> {
    if request.maturity < request.as_of {
        return Err(finstack_quant_core::Error::Validation(
            "FX forward maturity must not precede the valuation date".to_string(),
        ));
    }
    let domestic = request
        .market
        .get_discount(request.domestic_discount_curve_id.as_str())?;
    let foreign = request
        .market
        .get_discount(request.foreign_discount_curve_id.as_str())?;
    let df_domestic = domestic.df_between_dates(request.as_of, request.maturity)?;
    let df_foreign = foreign.df_between_dates(request.as_of, request.maturity)?;
    let raw_spot = resolve_fx_matrix_spot(
        request.market,
        request.base_currency,
        request.quote_currency,
        request.as_of,
        request.quoted_spot,
        None,
    )?;
    if !raw_spot.is_finite() || raw_spot <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{} spot must be finite and positive, got {raw_spot}",
            request.context
        )));
    }
    let (spot, spot_conversion, spot_base_df) = request.spot_basis.cash_rate(
        raw_spot,
        domestic.as_ref(),
        foreign.as_ref(),
        request.as_of,
    )?;
    let forward = cip_forward_from_dfs(spot, df_foreign, df_domestic, request.context)?;
    Ok(FxForwardInputs {
        forward,
        spot,
        spot_conversion,
        spot_base_df,
        df_domestic,
        df_foreign,
    })
}

/// Compute `S × DF_base / DF_quote` with date-based discount factors.
pub(crate) fn covered_interest_parity_forward(
    request: FxForwardRateRequest<'_>,
) -> finstack_quant_core::Result<f64> {
    Ok(collect_fx_forward_inputs(request)?.forward_rate())
}
