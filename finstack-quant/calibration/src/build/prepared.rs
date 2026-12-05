//! Prepared quote envelopes for calibration pipelines.

use crate::build::BuildCtx;
use crate::build::cds::build_cds_instrument;
use crate::build::rates::build_rate_instrument_with_dates;
use crate::build::xccy::build_xccy_instrument;
use crate::quotes::CdsQuote;
use crate::quotes::RateQuote;
use crate::quotes::XccyQuote;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use finstack_quant_valuations_rates::ir_future::InterestRateFuture;
use std::fmt;
use std::sync::Arc;

/// A quote accompanied by its constructed instrument and precomputed time pillar.
///
/// This structure is the primary input for calibration solvers. It decouples the solver
/// from the details of quote parsing, convention resolution, and instrument construction.
/// The precomputed `pillar_time` allows solvers to efficiently sort and group quotes by
/// maturity without recalculating time-to-maturity for each iteration.
///
/// # Invariants
///
/// - `pillar_time` is calculated using the day-count convention chosen by the calibration target
/// - `pillar_date` corresponds to the maturity date of the instrument's pillar
/// - `instrument` is fully configured and ready for pricing
///
/// # Note
///
/// This is ephemeral and valid only for the `as_of` date used during construction.
/// If the valuation date changes, a new `PreparedQuote` must be created.
#[derive(Clone)]
pub(crate) struct PreparedQuote<Q> {
    /// The original market quote.
    ///
    /// Stored as `Arc` to allow sharing across multiple solver iterations without cloning.
    pub(crate) quote: Arc<Q>,
    /// The constructed instrument, fully configured for pricing.
    ///
    /// The instrument is ready to be priced and includes all necessary curve references,
    /// dates, and market conventions resolved from the quote.
    pub(crate) instrument: Arc<dyn Instrument>,
    /// The maturity date of the pillar (used for sorting / time axis).
    ///
    /// This is the resolved maturity date from the quote's pillar (either from a tenor
    /// calculation or a direct date specification).
    pub(crate) pillar_date: Date,
    /// The time-to-maturity of the pillar (in years), precomputed for the solver.
    ///
    /// This value is calculated once during construction and reused by calibration solvers
    /// for sorting, grouping, and time-axis calculations.
    pub(crate) pillar_time: f64,
}

impl<Q: fmt::Debug> fmt::Debug for PreparedQuote<Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedQuote")
            .field("quote", &self.quote)
            .field("pillar_date", &self.pillar_date)
            .field("pillar_time", &self.pillar_time)
            .field("instrument", &"<Instrument>")
            .finish()
    }
}

impl<Q> PreparedQuote<Q> {
    /// Create a new prepared quote.
    ///
    /// # Arguments
    ///
    /// * `quote` - The original market quote (wrapped in `Arc` for sharing)
    /// * `instrument` - The constructed instrument ready for pricing
    /// * `pillar_date` - The resolved maturity date of the pillar
    /// * `pillar_time` - The time-to-maturity in years, calculated from `as_of` to `pillar_date`
    pub(crate) fn new(
        quote: Arc<Q>,
        instrument: Arc<dyn Instrument>,
        pillar_date: Date,
        pillar_time: f64,
    ) -> Self {
        Self {
            quote,
            instrument,
            pillar_date,
            pillar_time,
        }
    }
}

impl PreparedQuote<RateQuote> {
    /// A swap with externally fixed projections and only one cash date cannot constrain
    /// discounting: its PV is a constant net cash amount times one positive factor.
    pub(crate) fn require_discount_cash_dates(&self) -> Result<()> {
        if let Some(swap) =
            self.instrument
                .as_any()
                .downcast_ref::<finstack_quant_valuations_rates::irs::InterestRateSwap>()
        {
            let (first, last) = crate::build::rates::swap_payment_span(swap)?;
            if first == last {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Independently projected swap {} has one payment date {first} and cannot identify a discount knot",
                    self.quote.id()
                )));
            }
        }
        Ok(())
    }

    /// Compute the unrounded present value for solver residual evaluation.
    ///
    /// Deposit quotes bypass `Decimal`/`Money` rounding via [`Deposit::npv_raw`].
    pub(crate) fn calibration_value_raw(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        if matches!(self.quote.as_ref(), RateQuote::Deposit { .. })
            && let Some(deposit) = self.instrument.as_any().downcast_ref::<Deposit>()
        {
            return deposit.npv_raw(context, as_of);
        }
        self.instrument.value_raw(context, as_of)
    }
}

/// Prepare a rate quote into an instrument + pillar time.
pub(crate) fn prepare_rate_quote(
    quote: RateQuote,
    build_ctx: &BuildCtx,
    curve_day_count: DayCount,
    base_date: Date,
) -> Result<PreparedQuote<RateQuote>> {
    let (instrument, maturity_date) = build_rate_instrument_with_dates(&quote, build_ctx)?;
    if maturity_date <= base_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Rate quote {} cannot identify a live curve pillar at {maturity_date} on {base_date}",
            quote.id()
        )));
    }
    if let Some(future) = instrument.as_any().downcast_ref::<InterestRateFuture>()
        && (future.terms.last_trading_date < base_date
            || (future.compounding == FloatingLegCompounding::Simple
                && future.resolve_dates()?.0 < base_date))
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Futures quote {} has no live benchmark observations on {base_date}",
            quote.id()
        )));
    }
    if let Some(fra) = instrument.as_any().downcast_ref::<ForwardRateAgreement>()
        && (fra.start_date <= base_date || fra.resolved_fixing_date()? < base_date)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FRA quote {} has no live projected fixing or settlement on {base_date}",
            quote.id()
        )));
    }
    let instrument: Arc<dyn Instrument> = instrument.into();

    let pillar_time =
        curve_day_count.year_fraction(base_date, maturity_date, DayCountContext::default())?;

    Ok(PreparedQuote::new(
        Arc::new(quote),
        instrument,
        maturity_date,
        pillar_time,
    ))
}

/// Prepare an XCCY basis-swap quote into an instrument + pillar time.
///
/// Uses the pair convention (registered via `XccyConventionId`) to construct the
/// underlying [`finstack_quant_valuations_rates::xccy_swap::XccySwap`]. The pillar date is
/// the last contractual foreign payment date, including any final principal. The convention's
/// `notional_exchange` field determines whether the resulting swap is fixed-notional
/// or `MtmResetting` — G10 pairs default to MtM-resetting per dealer convention.
pub(crate) fn prepare_xccy_quote(
    quote: XccyQuote,
    build_ctx: &BuildCtx,
    curve_day_count: DayCount,
    base_date: Date,
) -> Result<PreparedQuote<XccyQuote>> {
    let instrument = build_xccy_instrument(&quote, build_ctx)?;
    let maturity_date = instrument.get_leg_last_cash_date(&instrument.leg1)?;
    let instrument_arc: Arc<dyn Instrument> = Arc::new(instrument);
    let pillar_time =
        curve_day_count.year_fraction(base_date, maturity_date, DayCountContext::default())?;

    Ok(PreparedQuote::new(
        Arc::new(quote),
        instrument_arc,
        maturity_date,
        pillar_time,
    ))
}

/// Prepare a CDS quote into an instrument + pillar time.
pub(crate) fn prepare_cds_quote(
    quote: CdsQuote,
    build_ctx: &BuildCtx,
    day_count: DayCount,
    base_date: Date,
) -> Result<PreparedQuote<CdsQuote>> {
    let instrument = build_cds_instrument(&quote, build_ctx)?;
    let maturity_date = instrument.premium_leg.end;
    let instrument: Arc<dyn Instrument> = Arc::new(instrument);

    let pillar_time =
        day_count.year_fraction(base_date, maturity_date, DayCountContext::default())?;

    Ok(PreparedQuote::new(
        Arc::new(quote),
        instrument,
        maturity_date,
        pillar_time,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotes::RateQuote;
    use crate::quotes::{Pillar, QuoteId};
    use finstack_quant_core::FxHashMap;
    use time::Month;

    #[test]
    fn prepare_rate_quote_uses_future_period_end_as_pillar() {
        let as_of = Date::from_calendar_date(2025, Month::January, 10).expect("valid date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("forward".to_string(), "USD-SOFR".to_string());
        let ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids);

        let quote = RateQuote::Futures {
            id: QuoteId::new("USD-FUT-SEP25"),
            contract: "SR3".into(),
            expiry: Date::from_calendar_date(2025, Month::December, 16).expect("valid expiry"),
            price: 96.50,
            convexity_adjustment: 0.0,
        };

        let prepared = prepare_rate_quote(quote, &ctx, DayCount::Act365F, as_of)
            .expect("prepared futures quote");

        let future = prepared
            .instrument
            .as_any()
            .downcast_ref::<finstack_quant_valuations_rates::ir_future::InterestRateFuture>()
            .expect("expected interest rate future");

        assert_eq!(
            prepared.pillar_date,
            future.period_end.expect("future period_end")
        );
        assert_eq!(
            future.period_start,
            Some(Date::from_calendar_date(2025, Month::September, 17).expect("valid start"))
        );
        assert_eq!(
            future.period_end,
            Some(Date::from_calendar_date(2025, Month::December, 17).expect("valid end"))
        );
    }

    #[test]
    fn prepare_rate_quote_uses_swap_end_as_pillar() {
        let as_of = Date::from_calendar_date(2025, Month::January, 10).expect("valid date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("forward".to_string(), "USD-SOFR".to_string());
        let ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids);

        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-OIS"),
            pillar: crate::quotes::Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: None,
        };

        let prepared =
            prepare_rate_quote(quote, &ctx, DayCount::Act365F, as_of).expect("prepared swap quote");

        assert!(
            prepared.pillar_time > 4.0,
            "5Y swap pillar time should be > 4.0, got {}",
            prepared.pillar_time
        );
        assert!(
            prepared.pillar_date > as_of,
            "swap pillar date should be after as_of"
        );
    }

    #[test]
    fn prepare_cds_quote_uses_resolved_imm_maturity_as_pillar() {
        let as_of = Date::from_calendar_date(2024, Month::January, 2).expect("valid date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("credit".to_string(), "ABC-CORP".to_string());
        let ctx = BuildCtx::new(as_of, 10_000_000.0, curve_ids);

        let explicit_maturity =
            Date::from_calendar_date(2026, Month::June, 20).expect("valid maturity");
        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-TEST-IMM"),
            entity: "Test Corp".to_string(),
            convention: finstack_quant_valuations_core::market::conventions::ids::CdsConventionKey {
                currency: finstack_quant_core::currency::Currency::USD,
                doc_clause:
                    finstack_quant_valuations_core::market::conventions::ids::CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Date(explicit_maturity),
            spread_bp: 100.0,
            recovery_rate: 0.40,
        };

        let prepared =
            prepare_cds_quote(quote, &ctx, DayCount::Act365F, as_of).expect("prepared CDS quote");

        assert_eq!(prepared.pillar_date, explicit_maturity);
        assert!(prepared.pillar_time > 2.0);
    }
}
