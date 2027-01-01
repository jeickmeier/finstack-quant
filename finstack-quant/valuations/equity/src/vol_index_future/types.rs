//! Volatility Index Future types and implementation.
//!
//! Defines the `VolatilityIndexFuture` instrument for VIX, VXN, VSTOXX, and
//! similar volatility index futures. These contracts allow market participants
//! to gain exposure to expected future volatility levels.
//!
//! # Contract Specifications
//!
//! VIX futures are traded on CBOE with the following standard specs:
//! - Multiplier: $1,000 per index point
//! - Tick size: 0.05 index points ($50 per tick)
//! - Settlement: Cash-settled to SOQ (Special Opening Quotation)
//!
//! # Pricing
//!
//! The present value of a volatility index future is:
//! ```text
//! NPV = (Mark - Entry_Price) × Multiplier × Contracts × Position_Sign
//! ```
//! where:
//! - Entry_Price = `terms.entry_price`, the traded price of the position
//! - Mark = `terms.quoted_price` when supplied, otherwise the fair level
//!   ([`VolatilityIndexFuture::fair_price`]) interpolated from the vol index
//!   curve; the SOQ `terms.settlement_price` on the settlement date
//! - Multiplier = Contract multiplier (typically 1000 for VIX)
//! - Position_Sign = +1 for long, -1 for short
//!
//! This is standard futures mark-to-market: a long gains when the forward mark
//! rises above its entry price (matching [`EquityFuture`]). The MTM is
//! undiscounted because the position is daily margined.
//!
//! [`EquityFuture`]: crate::equity_future::EquityFuture
//!
//! No convexity adjustment is applied. This is exact only when the vol index
//! curve is built directly from quoted futures/forward vol levels (the curve
//! IS the futures strip). If the curve were instead derived from
//! variance-swap or option-implied *variance* levels, a futures-vs-forward
//! convexity (concavity in variance) adjustment would be required.
//!
//! # References
//!
//! - CBOE (2019). "VIX Futures Contract Specifications." `docs/REFERENCES.md#cboe-vix-white-paper`
//! - Whaley, R. E. (2009). "Understanding the VIX." *Journal of Portfolio Management*. `docs/REFERENCES.md#whaley-2009-vix`

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;

/// Volatility Index Future instrument.
///
/// Represents a futures contract on a volatility index such as VIX, VXN,
/// or VSTOXX. These contracts provide exposure to expected future volatility.
/// Position size, multiplier, entry price and lifecycle dates live in the
/// shared [`ListedFutureTerms`]; `terms.settlement_price` is the official
/// Special Opening Quotation (SOQ) in index points.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_equity::vol_index_future::VolatilityIndexFuture;
/// use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let settlement = Date::from_calendar_date(2025, Month::March, 19).unwrap();
/// let future = VolatilityIndexFuture::builder()
///     .id(InstrumentId::new("VIX-FUT-2025M03"))
///     .terms(
///         ListedFutureTerms::new(
///             5.0,
///             1_000.0,
///             Currency::USD,
///             21.50,
///             settlement,
///             settlement,
///             Position::Long,
///         )
///         .unwrap(),
///     )
///     .vol_index_curve_id(CurveId::new("VIX"))
///     .build()
///     .expect("Valid future");
/// ```
#[derive(
    Clone,
    Debug,
    PartialEq,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct VolatilityIndexFuture {
    /// Unique identifier.
    pub id: InstrumentId,
    /// Standard listed position and lifecycle terms. `terms.multiplier` is the
    /// settlement-currency value of one index point ($1,000 for CBOE VIX),
    /// `terms.entry_price` is the trade price in index points and
    /// `terms.settlement_date` is the SOQ date on which the final settlement
    /// price is fixed.
    pub terms: ListedFutureTerms,
    /// Volatility index forward curve identifier.
    pub vol_index_curve_id: CurveId,
    /// Optional cash payment date (e.g., Cboe VX T+1 payable date separated from SOQ `settlement_date`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Optional discount curve ID used to discount confirmed unpaid SOQ variation
    /// when `settlement_date <= as_of < payment_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_curve_id: Option<CurveId>,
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
    /// Attributes for scenario selection and tagging
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(VolatilityIndexFuture);

impl VolatilityIndexFuture {
    /// Create a canonical example VIX future for testing and documentation.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_valuations_core::instruments::Position;
        use time::macros::date;

        Self::builder()
            .id(InstrumentId::new("VIX-FUT-2025M03"))
            .terms(ListedFutureTerms::new(
                4.651162790697675,
                1_000.0,
                Currency::USD,
                21.50,
                date!(2025 - 03 - 19),
                date!(2025 - 03 - 19),
                Position::Long,
            )?)
            .vol_index_curve_id(CurveId::new("VIX"))
            .attributes(Attributes::new())
            .build()
    }

    /// Validate listed terms and the positive-price domain of an index level.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.terms.validate()?;
        if let Some(payment_date) = self.payment_date
            && payment_date < self.terms.settlement_date
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VolatilityIndexFuture '{}' payment_date ({payment_date}) must be on or after settlement_date ({})",
                self.id, self.terms.settlement_date
            )));
        }
        for (name, value) in [
            ("entry_price", Some(self.terms.entry_price)),
            ("quoted_price", self.terms.quoted_price),
            ("settlement_price", self.terms.settlement_price),
        ] {
            if value.is_some_and(|price| !price.is_finite() || price <= 0.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VolatilityIndexFuture '{}' terms.{name} must be positive and finite",
                    self.id
                )));
            }
        }
        Ok(())
    }

    /// Calculate the raw present value as f64: the undiscounted
    /// variation-margin P&L `sign × contracts × multiplier × (mark − entry_price)`,
    /// zero after payment (`payment_date`, or `settlement_date` when unset).
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the volatility index curve.
    /// * `as_of` - Valuation date controlling live versus final-settlement state.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        let pay_date = self.payment_date.unwrap_or(self.terms.settlement_date);
        if as_of > pay_date {
            return Ok(0.0);
        }
        let variation = self.terms.mark_to_market(self.mark_price(market, as_of)?)?;
        if as_of >= self.terms.settlement_date && as_of < pay_date {
            let curve_id = self.discount_curve_id.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "VolatilityIndexFuture '{}' requires explicit discount_curve_id when deferred SOQ settlement is unpaid ({} <= {} < {})",
                    self.id, self.terms.settlement_date, as_of, pay_date
                ))
            })?;
            let disc = market.get_discount(curve_id.as_str())?;
            let df = disc.df_between_dates(as_of, pay_date)?;
            return Ok(variation * df);
        }
        Ok(variation)
    }

    /// Model futures level in index points: the volatility index curve read at
    /// `terms.settlement_date`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the volatility index curve.
    /// * `as_of` - Valuation date. The curve's own base date anchors the time
    ///   axis, so the level does not depend on `as_of`; the argument keeps the
    ///   signature of the other listed futures' `fair_price`.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        // The curve's own base date anchors the time axis (see `as_of` above).
        let _ = as_of;
        let vol_curve = market.get_vol_index_curve(&self.vol_index_curve_id)?;
        vol_curve.price_on_date(self.terms.settlement_date)
    }

    /// Resolve the live quote, model level, or official final settlement price.
    ///
    /// On and after `terms.settlement_date` the SOQ in `terms.settlement_price`
    /// is required; before it the listed-future lifecycle rules apply.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the volatility index curve.
    /// * `as_of` - Valuation date controlling live versus final-settlement state.
    pub fn mark_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of >= self.terms.settlement_date {
            return self.terms.settlement_price.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "VolatilityIndexFuture '{}' requires terms.settlement_price on settlement date {}",
                    self.id, self.terms.settlement_date
                ))
            });
        }
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// P&L change for a 1-point increase in the vol index level
    /// (`sign × contracts × multiplier`).
    pub fn delta_vol(&self) -> finstack_quant_core::Result<f64> {
        self.terms.point_delta()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for VolatilityIndexFuture {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        self.discount_curve_id.as_ref()
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::VolatilityIndexFuture,
        crate::EQUITY
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        // The vol-index curve is a volatility input (a forward curve of an
        // implied-volatility index), not a rates projection curve.
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        if let Some(curve_id) = &self.discount_curve_id {
            deps.add_discount_curve(curve_id.clone());
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_index_curve_id.clone(),
                None,
                None,
            ),
        );
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Money::from_model_value(self.npv_raw(curves, as_of)?, self.terms.currency)
    }

    fn base_value_raw(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.npv_raw(curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        Ok((self.npv_raw(curves, as_of)?, self.terms.currency))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.terms.settlement_date)
    }

    fn last_payment_date(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(Some(
            self.payment_date.unwrap_or(self.terms.settlement_date),
        ))
    }

    fn has_settlement_record(&self) -> bool {
        self.terms.settlement_price.is_some()
    }

    fn theta_observed_state(
        &self,
        _market: &MarketContext,
        _as_of: Date,
        _rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        Ok(None)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for VolatilityIndexFuture {
    /// Market-value exposure at the entry price:
    /// `contracts × multiplier × entry_price` in `terms.currency`.
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(Money::new(
            self.terms.contracts * self.terms.multiplier * self.terms.entry_price,
            self.terms.currency,
        )?))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        let pay_date = self.payment_date.unwrap_or(self.terms.settlement_date);
        // Daily-margined live futures carry no contractual future cashflow schedule
        // prior to final settlement; settled futures past payment carry no residual.
        if (as_of < self.terms.settlement_date && self.terms.settlement_price.is_none())
            || as_of > pay_date
        {
            return finstack_quant_cashflows::schedule_from_dated_flows(
                Vec::new(),
                finstack_quant_core::cashflow::CFKind::Fixed,
                None,
                finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual,
                ),
            );
        }
        // Emit undiscounted variation cash at pay_date so cashflow_export discounts once.
        let variation = self.terms.mark_to_market(self.mark_price(curves, as_of)?)?;
        let mut flows = Vec::new();
        let repr = if variation != 0.0 {
            flows.push((
                pay_date,
                Money::from_model_value(variation, self.terms.currency)?,
            ));
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
        } else {
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        };
        finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(repr),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::Position;
    use time::Month;

    fn setup_market() -> MarketContext {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        // Create discount curve
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid discount curve");

        // Create VIX forward curve - contango structure
        let vix = PriceCurve::builder("VIX")
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(base_date)
            .knots([(0.0, 18.0), (0.25, 20.0), (0.5, 21.0), (1.0, 22.0)])
            .build()
            .expect("valid VIX curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(vix)
            .expect("insert market curve")
    }

    /// One VIX contract ($1000/point) settling on 2025-04-01.
    fn listed_terms(entry_price: f64, position: Position) -> ListedFutureTerms {
        let settlement = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
        ListedFutureTerms::new(
            1.0,
            1_000.0,
            Currency::USD,
            entry_price,
            settlement,
            settlement,
            position,
        )
        .expect("terms")
    }

    #[test]
    fn fair_price_rejects_negative_vol_index_extension() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let mut future = VolatilityIndexFuture::example().unwrap();
        future.terms.settlement_date = Date::from_calendar_date(2026, Month::January, 1).unwrap();
        let curve = PriceCurve::builder(future.vol_index_curve_id.clone())
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .knots([(0.0, 30.0), (0.25, 20.0)])
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        assert!(
            future
                .fair_price(
                    &MarketContext::new()
                        .insert(curve)
                        .expect("insert market curve"),
                    as_of
                )
                .is_err()
        );
    }

    #[test]
    fn test_at_market_future() {
        let market = setup_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        // Create a future at the forward price (should have zero NPV)
        let future = VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VIX-ATM"))
            .terms(listed_terms(20.0, Position::Long))
            .vol_index_curve_id(CurveId::new("VIX"))
            .build()
            .expect("valid future");

        let npv = future.value(&market, as_of).expect("value calculation");
        // At forward price, NPV should be approximately zero
        assert!(
            npv.amount().abs() < 100.0,
            "At-market future should have near-zero NPV, got {}",
            npv.amount()
        );
    }

    #[test]
    fn test_long_position_above_forward_has_loss() {
        let market = setup_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        // Long position entered above today's forward mark
        let future = VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VIX-LONG"))
            .terms(listed_terms(22.0, Position::Long))
            .vol_index_curve_id(CurveId::new("VIX"))
            .build()
            .expect("valid future");

        let npv = future.value(&market, as_of).expect("value calculation");
        // Long entered at 22, forward now ~20: mark-to-market loss (bought high).
        assert!(
            npv.amount() < 0.0,
            "Long future entered above the forward should have negative NPV"
        );
    }

    #[test]
    fn test_short_position_benefits_from_low_forward() {
        let market = setup_market();
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

        // Short position with entry price above forward
        let future = VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VIX-SHORT"))
            .terms(listed_terms(22.0, Position::Short))
            .vol_index_curve_id(CurveId::new("VIX"))
            .build()
            .expect("valid future");

        let npv = future.value(&market, as_of).expect("value calculation");
        // Short entered at 22, forward now ~20: mark-to-market gain (sold high).
        assert!(
            npv.amount() > 0.0,
            "Short future entered above the forward should have positive NPV"
        );
    }

    #[test]
    fn test_delta_vol() {
        let future = VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VIX-DELTA"))
            .terms(listed_terms(20.0, Position::Long))
            .vol_index_curve_id(CurveId::new("VIX"))
            .build()
            .expect("valid future");

        let delta = future.delta_vol().expect("delta");
        // Long 1 contract: delta = +1 × 1000 = +1000
        // (NPV increases by $1000 for each 1-point increase in forward vol)
        assert!(
            (delta - 1000.0).abs() < 10.0,
            "Delta should be approximately +1000, got {}",
            delta
        );
    }

    #[test]
    fn test_serde_round_trip() {
        let future =
            VolatilityIndexFuture::example().expect("VolatilityIndexFuture example is valid");
        let json = serde_json::to_string(&future).expect("json serialization");
        let recovered: VolatilityIndexFuture =
            serde_json::from_str(&json).expect("json deserialization");
        assert_eq!(future.id, recovered.id);
        assert_eq!(future, recovered);
    }

    /// On a FLAT vol-index curve the fair future equals the
    /// quoted forward level EXACTLY (the curve IS the futures strip — no
    /// convexity term is added or removed; see the module docs on
    /// `PriceCurve` for why variance-derived inputs are forbidden),
    /// and the MTM is undiscounted variation margin
    /// `(F − entry) × multiplier × contracts × sign` in exact dollars.
    #[test]
    fn flat_curve_future_equals_forward_level_with_exact_variation_margin() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.97)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let vix = PriceCurve::builder("VIX")
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(base_date)
            .knots([(0.0, 21.5), (1.0, 21.5)]) // flat futures strip at 21.5
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(vix)
            .expect("insert market curve");

        let settlement = Date::from_calendar_date(2025, Month::April, 1).expect("valid date");
        // Long 1 contract, entry 20.0, $1000/point.
        let future = VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VIX-PRICER"))
            .terms(
                ListedFutureTerms::new(
                    1.0,
                    1_000.0,
                    Currency::USD,
                    20.0,
                    settlement,
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .vol_index_curve_id(CurveId::new("VIX"))
            .attributes(Attributes::new())
            .build()
            .expect("valid future");

        // Fair forward = curve level exactly (no convexity adjustment).
        let fair = future.fair_price(&market, base_date).expect("forward");
        assert_eq!(fair, 21.5);

        // Long MTM: (21.5 − 20.0) × $1000 × contracts, undiscounted.
        let pv = future.npv_raw(&market, base_date).expect("pv");
        let expected = 1_500.0;
        assert!(
            (pv - expected).abs() < 1e-9,
            "variation-margin MTM must be exact: got {pv}, expected {expected}"
        );
    }

    #[test]
    fn unpaid_soq_variation_survives_until_t_plus_1_payment_date() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        let settlement = Date::from_calendar_date(2025, Month::March, 19).expect("valid date");
        let pay_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
        let after_pay = Date::from_calendar_date(2025, Month::March, 21).expect("valid date");
        let mut future = VolatilityIndexFuture::builder()
            .id(InstrumentId::new("VX-T1"))
            .terms(
                ListedFutureTerms::new(
                    1.0,
                    1_000.0,
                    Currency::USD,
                    20.0,
                    settlement,
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .vol_index_curve_id(CurveId::new("VIX"))
            .payment_date_opt(Some(pay_date))
            .attributes(Attributes::new())
            .build()
            .expect("future");
        future.terms.settlement_price = Some(22.5);

        let market = MarketContext::new();
        // Deferred SOQ payment (settlement_date <= as_of < payment_date) requires an
        // explicit discount_curve_id instead of silently returning undiscounted variation.
        assert!(
            future.npv_raw(&market, settlement).is_err(),
            "deferred SOQ without discount_curve_id must be rejected"
        );
        assert_eq!(
            future.npv_raw(&market, pay_date).expect("payment day"),
            2_500.0
        );
        let sched = future
            .raw_cashflow_schedule(&market, pay_date)
            .expect("schedule on payment date");
        assert_eq!(sched.get_flows().len(), 1);
        assert_eq!(sched.get_flows()[0].get_date(), pay_date);
        assert_eq!(sched.get_flows()[0].get_amount().amount(), 2_500.0);
        assert_eq!(
            future.npv_raw(&market, after_pay).expect("after payment"),
            0.0
        );

        // With a discount curve, unpaid SOQ variation between settlement and T+1 payment is discounted.
        let mut discounted = future;
        discounted.discount_curve_id = Some(CurveId::new("USD-OIS"));
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(settlement)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0 / 365.0, 0.999)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .build()
            .expect("discount curve");
        let disc_market = MarketContext::new().insert(disc).expect("insert disc");
        let pv = discounted
            .npv_raw(&disc_market, settlement)
            .expect("discounted soq");
        assert!((pv - 2_497.5).abs() < 1e-9, "got {pv}");
        assert_eq!(
            discounted
                .npv_raw(&disc_market, pay_date)
                .expect("on payment date"),
            2_500.0
        );
        // Reconciled cashflow export on settlement_date must NOT double-discount (D^2):
        // nominal flow at pay_date is 2,500.0 and single-discounted PV matches 2,497.5.
        let sched_on_soq = discounted
            .raw_cashflow_schedule(&disc_market, settlement)
            .expect("schedule on settlement date");
        assert_eq!(sched_on_soq.get_flows().len(), 1);
        assert_eq!(sched_on_soq.get_flows()[0].get_date(), pay_date);
        assert!(
            (sched_on_soq.get_flows()[0].get_amount().amount() - 2_500.0).abs() < 1e-12,
            "nominal flow must be undiscounted 2500.0, got {}",
            sched_on_soq.get_flows()[0].get_amount().amount()
        );
        let exported =
            finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows(
                &discounted,
                &disc_market,
                "2025-03-19",
                "discounting",
            )
            .expect("reconciled cashflow export");
        // Deferred SOQ Dv01 must capture the discount-curve sensitivity.
        let priced = discounted
            .price_with_metrics(
                &disc_market,
                settlement,
                &[finstack_quant_valuations_core::metrics::MetricId::Dv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("deferred SOQ dv01");
        let dv01 = priced
            .get_measures()
            .get(finstack_quant_valuations_core::metrics::MetricId::Dv01.as_str())
            .copied()
            .expect("dv01 measure");
        // Analytical d/dr [2500 * exp(-r/365)] per +1 bp = -2500 * 0.999 * (1/365) * 1e-4
        // = -0.0006842465753424658 USD/bp.
        let expected_dv01 = -0.000_684_246_575_342_5;
        assert!(
            (dv01 - expected_dv01).abs() < 1e-7,
            "deferred SOQ dv01={dv01} vs {expected_dv01}"
        );
        assert!(exported.reconciles_with_base_value);
        assert_eq!(exported.flows.len(), 1);
        assert!((exported.flows[0].amount - 2_500.0).abs() < 1e-12);
        assert!((exported.total_pv - 2_497.5).abs() < 1e-9);
    }
}
