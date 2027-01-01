//! Exchange-listed equity futures, including fixed-currency quanto contracts.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;
use finstack_quant_valuations_core::instruments::QuantoSpec;
use finstack_quant_valuations_core::instruments::VolatilityDependency;

/// Exchange-listed future on an equity, equity index, or fixed-currency quanto index.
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
pub struct EquityFuture {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Equity or index ticker.
    pub underlying_ticker: String,
    /// Currency in which the underlying spot and dividends are quoted.
    pub underlying_currency: Currency,
    /// Standard listed position and lifecycle terms.
    pub terms: ListedFutureTerms,
    /// Settlement-currency discount curve. Without `quanto` the settlement and
    /// underlying currencies match, so this curve also carries the equity.
    pub discount_curve_id: CurveId,
    /// Current equity or index level.
    pub spot_id: PriceId,
    /// Optional continuous dividend-yield scalar in decimal annual units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub div_yield_id: Option<PriceId>,
    /// Optional explicit discrete dividend events in `underlying_currency` index points.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discrete_dividends: Vec<finstack_quant_core::market_data::dividends::DividendEvent>,
    /// Equity volatility surface (decimal vol per square-root year). Required
    /// with `quanto`, where it drives the quanto drift.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vol_surface_id: Option<CurveId>,
    /// Required quanto adjustment when settlement and underlying currencies
    /// differ. `quanto.asset_discount_curve_id` is the underlying-currency
    /// carry curve and `quanto.asset_currency` must equal `underlying_currency`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quanto: Option<QuantoSpec>,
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
    /// Attributes for selection and reporting.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(EquityFuture);

impl EquityFuture {
    /// Validate position, currency, dividend, and quanto invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.terms.validate()?;
        if self.underlying_ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "EquityFuture underlying_ticker must not be empty".to_string(),
            ));
        }
        crate::underlying::validate_dividend_events(
            &self.discrete_dividends,
            self.underlying_currency,
            &format!("EquityFuture '{}'", self.id),
        )?;
        if self.div_yield_id.is_some() && !self.discrete_dividends.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityFuture '{}' cannot combine continuous div_yield_id with discrete_dividends; elect exactly one carry mode",
                self.id
            )));
        }
        if self.quanto.is_some() && !self.discrete_dividends.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityFuture '{}' quanto pricing does not support discrete_dividends; use no distributions or continuous div_yield_id",
                self.id
            )));
        }
        for event in &self.discrete_dividends {
            if event.get_amount().amount() <= 0.0
                || event.get_ex_date() > self.terms.settlement_date
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityFuture dividend '{}' ({}, {}) must be positive and no later than settlement {}",
                    event.get_event_id(),
                    event.get_ex_date(),
                    event.get_amount().amount(),
                    self.terms.settlement_date
                )));
            }
        }
        if self.underlying_currency == self.terms.currency {
            if self.quanto.is_some() {
                return Err(finstack_quant_core::Error::Validation(
                    "EquityFuture quanto inputs require different underlying and settlement currencies"
                        .to_string(),
                ));
            }
        } else {
            let quanto = self.quanto.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "EquityFuture requires quanto inputs when underlying and settlement currencies differ"
                        .to_string(),
                )
            })?;
            quanto.validate()?;
            if quanto.asset_currency != self.underlying_currency {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityFuture quanto.asset_currency ({}) must equal underlying_currency ({})",
                    quanto.asset_currency, self.underlying_currency
                )));
            }
            if self.vol_surface_id.is_none() {
                return Err(finstack_quant_core::Error::Validation(
                    "EquityFuture quanto requires vol_surface_id for the equity volatility"
                        .to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Underlying-currency curve used for equity carry: the quanto asset
    /// curve when present, otherwise `discount_curve_id`.
    fn carry_curve_id(&self) -> &CurveId {
        self.quanto
            .as_ref()
            .map_or(&self.discount_curve_id, |quanto| {
                &quanto.asset_discount_curve_id
            })
    }

    /// Create a canonical Eurex EURO STOXX 50 quanto future example.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_valuations_core::instruments::Position;
        use time::macros::date;

        Self::builder()
            .id(InstrumentId::new("EUREX-FESQ-DEC26"))
            .underlying_ticker("SX5E".to_string())
            .underlying_currency(Currency::EUR)
            .terms(ListedFutureTerms::new(
                5.0,
                10.0,
                Currency::USD,
                5_200.0,
                date!(2026 - 12 - 18),
                date!(2026 - 12 - 21),
                Position::Long,
            )?)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id(PriceId::new("SX5E-SPOT"))
            .div_yield_id_opt(Some(PriceId::new("SX5E-DIV")))
            .vol_surface_id_opt(Some(CurveId::new("SX5E-VOL")))
            .quanto_opt(Some(QuantoSpec::new(
                -0.25,
                "EURUSD-VOL",
                Currency::EUR,
                "EUR-OIS",
                "EURUSD-SPOT",
            )?))
            .attributes(Attributes::new())
            .build()
    }

    fn spot(&self, market: &MarketContext) -> finstack_quant_core::Result<f64> {
        let spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(&self.spot_id)?,
                self.underlying_currency,
            )?;
        if !spot.is_finite() || spot <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityFuture '{}' spot must be finite and positive, got {spot}",
                self.id
            )));
        }
        Ok(spot)
    }

    fn dividend_yield(&self, market: &MarketContext) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            market,
            self.div_yield_id.as_ref(),
        )
    }

    fn domestic_projection(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, f64, f64)> {
        self.validate()?;
        if as_of > self.terms.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityFuture '{}' cannot project fair price after settlement_date {}",
                self.id, self.terms.settlement_date
            )));
        }
        let spot = self.spot(market)?;
        let discount = market.get_discount(self.carry_curve_id())?;
        let df = discount.df_between_dates(as_of, self.terms.settlement_date)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityFuture discount factor must be finite and positive".to_string(),
            ));
        }
        let t = DayCount::Act365F
            .year_fraction(
                as_of,
                self.terms.settlement_date,
                DayCountContext::default(),
            )?
            .max(0.0);
        let q_factor = (-self.dividend_yield(market)? * t).exp();
        let mut pv_dividends = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for event in &self.discrete_dividends {
            if event.get_ex_date() > as_of && event.get_ex_date() <= self.terms.settlement_date {
                pv_dividends.add(
                    event.get_amount().amount()
                        * discount.df_between_dates(as_of, event.get_pay_date())?,
                )?;
            }
        }
        let forward = (spot * q_factor - pv_dividends.get_total()?) / df;
        let spot_derivative = q_factor / df;
        if !forward.is_finite() || forward <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityFuture '{}' domestic forward must be finite and positive after dividends, got {forward}",
                self.id
            )));
        }
        Ok((forward, spot_derivative, t))
    }

    fn apply_quanto_adjustment(
        &self,
        market: &MarketContext,
        as_of: Date,
        domestic_forward: f64,
        t: f64,
    ) -> finstack_quant_core::Result<f64> {
        let Some(quanto) = &self.quanto else {
            return Ok(domestic_forward);
        };
        let vol_surface_id = self.vol_surface_id.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "EquityFuture quanto requires vol_surface_id".to_string(),
            )
        })?;
        let equity_surface = market.get_surface(vol_surface_id)?;
        equity_surface.require_quote_type(VolQuoteType::BlackLognormal)?;
        equity_surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        let equity_vol = finstack_quant_models::volatility::get_surface_vol(
            &equity_surface,
            t,
            domestic_forward,
        )?;
        let fx_spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::get_unitless_scalar_strict(
                market,
                quanto.fx_spot_id.as_str(),
                "EquityFuture quanto FX spot",
            )?;
        if !fx_spot.is_finite() || fx_spot <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityFuture quanto FX spot must be finite and positive".to_string(),
            ));
        }
        let underlying_discount = market.get_discount(&quanto.asset_discount_curve_id)?;
        let underlying_df =
            underlying_discount.df_between_dates(as_of, self.terms.settlement_date)?;
        let settlement_discount = market.get_discount(&self.discount_curve_id)?;
        let settlement_df =
            settlement_discount.df_between_dates(as_of, self.terms.settlement_date)?;
        if !settlement_df.is_finite() || settlement_df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityFuture settlement discount factor must be finite and positive".to_string(),
            ));
        }
        let fx_forward = fx_spot * underlying_df / settlement_df;
        let fx_surface = market.get_surface(&quanto.fx_vol_surface_id)?;
        fx_surface.require_quote_type(VolQuoteType::BlackLognormal)?;
        fx_surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
        let fx_vol =
            finstack_quant_models::volatility::get_surface_vol(&fx_surface, t, fx_forward)?;
        if !equity_vol.is_finite() || equity_vol < 0.0 || !fx_vol.is_finite() || fx_vol < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityFuture quanto volatilities must be finite and non-negative".to_string(),
            ));
        }
        let forward = domestic_forward * (-quanto.correlation * equity_vol * fx_vol * t).exp();
        if !forward.is_finite() || forward <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityFuture quanto-adjusted forward must be finite and positive".to_string(),
            ));
        }
        Ok(forward)
    }

    /// Calculate cost-of-carry or quanto-adjusted fair futures price.
    ///
    /// The domestic formula is `(S − PV(dividends)) / DF` or
    /// `S × exp((r − q)T)`. A fixed-currency quanto additionally multiplies
    /// by `exp(−rho × equity_vol × fx_vol × T)`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot, curves, dividends, and quanto surfaces.
    /// * `as_of` - Valuation date used for carry and volatility time.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let (domestic_forward, _, t) = self.domestic_projection(market, as_of)?;
        self.apply_quanto_adjustment(market, as_of, domestic_forward, t)
    }

    /// Resolve the live quote, model mark, or official final settlement price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing carry and quanto inputs when a live model mark is needed.
    /// * `as_of` - Valuation date controlling live versus post-trading state.
    pub fn mark_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Calculate variation-margin P&L versus the entry futures price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing equity carry and quanto inputs.
    /// * `as_of` - Valuation date controlling the contract lifecycle.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.terms
            .npv_from_model_price(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Equity spot delta of the model futures P&L.
    ///
    /// A held observed `quoted_price` has structural zero model spot delta.
    /// For a quanto contract, the equity surface is resampled at the bumped
    /// domestic forward (central 1bp relative spot difference).
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot and carry inputs.
    /// * `as_of` - Valuation date for the fair-price carry ratio.
    pub fn spot_delta(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.last_trading_date || self.terms.quoted_price.is_some() {
            return Ok(0.0);
        }
        if self.quanto.is_some() {
            let spot = self.spot(market)?;
            let rel = 1.0e-4;
            let up_mkt = finstack_quant_valuations_core::metrics::bump_scalar_price(
                market,
                &self.spot_id,
                rel,
            )?;
            let down_mkt = finstack_quant_valuations_core::metrics::bump_scalar_price(
                market,
                &self.spot_id,
                -rel,
            )?;
            let f_up = self.fair_price(&up_mkt, as_of)?;
            let f_down = self.fair_price(&down_mkt, as_of)?;
            let width = 2.0 * spot * rel;
            return Ok(self.terms.point_delta()? * (f_up - f_down) / width);
        }
        let (_, domestic_spot_derivative, _) = self.domestic_projection(market, as_of)?;
        Ok(self.terms.point_delta()? * domestic_spot_derivative)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for EquityFuture {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::EquityFuture,
        crate::EQUITY
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut dependencies =
            finstack_quant_valuations_core::instruments::MarketDependencies::new();
        dependencies.add_discount_curve(self.discount_curve_id.clone());
        dependencies.add_market_scalar_id(self.spot_id.as_str());
        if let Some(id) = &self.div_yield_id {
            dependencies.add_market_scalar_id(id.as_str());
        }
        if let Some(vol_surface_id) = &self.vol_surface_id {
            dependencies.add_volatility_dependency(VolatilityDependency::new(
                vol_surface_id.clone(),
                Some(self.spot_id.clone()),
                None,
            ));
        }
        if let Some(quanto) = &self.quanto {
            dependencies.add_discount_curve(quanto.asset_discount_curve_id.clone());
            dependencies.add_market_scalar_id(quanto.fx_spot_id.as_str());
            dependencies.add_volatility_dependency(VolatilityDependency::new(
                quanto.fx_vol_surface_id.clone(),
                Some(quanto.fx_spot_id.clone()),
                None,
            ));
        }
        Ok(dependencies)
    }

    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Money::from_model_value(self.npv_raw(market, as_of)?, self.terms.currency)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((self.npv_raw(market, as_of)?, self.terms.currency))
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.terms.settlement_date)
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

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for EquityFuture {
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
        if (as_of <= self.terms.last_trading_date && self.terms.settlement_price.is_none())
            || as_of > self.terms.settlement_date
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
        let mut flows = Vec::new();
        let npv = self.npv_raw(curves, as_of)?;
        let repr = if npv != 0.0 {
            flows.push((
                self.terms.settlement_date,
                Money::from_model_value(npv, self.terms.currency)?,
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
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::VolSurface;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Position;
    use time::macros::date;

    fn flat_discount(id: &str, as_of: Date, rate: f64) -> DiscountCurve {
        DiscountCurve::flat(id, as_of, rate, DayCount::Act365F).expect("curve")
    }

    fn flat_vol(id: &str, strike: f64, volatility: f64) -> VolSurface {
        VolSurface::builder(id)
            .expiries(&[1.0])
            .secondary_values(&[strike * 0.5, strike * 2.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[volatility, volatility])
            .build()
            .expect("vol surface")
    }

    #[test]
    fn domestic_equity_future_has_cost_of_carry_pnl_and_spot_delta() {
        let as_of = date!(2026 - 01 - 01);
        let settlement = date!(2027 - 01 - 01);
        let market = MarketContext::new()
            .insert(flat_discount("USD-OIS", as_of, 0.05))
            .expect("insert market curve")
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(0.02).expect("valid scalar"),
            );
        let future = EquityFuture::builder()
            .id(InstrumentId::new("ES"))
            .underlying_ticker("SPX".to_string())
            .underlying_currency(Currency::USD)
            .terms(
                ListedFutureTerms::new(
                    10.0,
                    50.0,
                    Currency::USD,
                    100.0,
                    date!(2026 - 12 - 31),
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id(PriceId::new("SPX-SPOT"))
            .div_yield_id(PriceId::new("SPX-DIV"))
            .attributes(Attributes::new())
            .build()
            .expect("future");

        let fair = 103.045_453_395_351_69; // One year of continuous 3% carry.
        assert!((future.fair_price(&market, as_of).expect("fair") - fair).abs() < 1.0e-12);
        assert!(
            (future.spot_delta(&market, as_of).expect("delta") - 515.227266976758).abs() < 1.0e-10
        );
        assert!((future.npv_raw(&market, as_of).expect("pv") - 1522.72669767585).abs() < 1.0e-10);
    }

    #[test]
    fn quanto_equity_future_applies_drift_and_checks_surface_contracts() {
        let as_of = date!(2026 - 01 - 01);
        let settlement = date!(2027 - 01 - 01);
        let market = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 0.03))
            .expect("insert market curve")
            .insert(flat_discount("USD-OIS", as_of, 0.05))
            .expect("insert market curve")
            .insert_price(
                "SX5E-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "SX5E-DIV",
                MarketScalar::unitless(0.01).expect("valid scalar"),
            )
            .insert_price(
                "EURUSD-SPOT",
                MarketScalar::unitless(1.10).expect("valid scalar"),
            )
            .insert_surface(flat_vol("SX5E-VOL", 100.0, 0.20))
            .insert_surface(flat_vol("EURUSD-VOL", 1.10, 0.10));
        let future = EquityFuture::builder()
            .id(InstrumentId::new("FESQ"))
            .underlying_ticker("SX5E".to_string())
            .underlying_currency(Currency::EUR)
            .terms(
                ListedFutureTerms::new(
                    1.0,
                    10.0,
                    Currency::USD,
                    100.0,
                    date!(2026 - 12 - 31),
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id(PriceId::new("SX5E-SPOT"))
            .div_yield_id(PriceId::new("SX5E-DIV"))
            .vol_surface_id(CurveId::new("SX5E-VOL"))
            .quanto(
                QuantoSpec::new(0.5, "EURUSD-VOL", Currency::EUR, "EUR-OIS", "EURUSD-SPOT")
                    .expect("quanto"),
            )
            .attributes(Attributes::new())
            .build()
            .expect("future");

        let expected = 101.005_016_708_416_79; // One year of quanto-adjusted 1% carry.
        assert!((future.fair_price(&market, as_of).expect("fair") - expected).abs() < 1.0e-12);
        for (id, strike) in [("SX5E-VOL", 100.0), ("EURUSD-VOL", 1.10)] {
            let base = flat_vol(id, strike, 0.2);
            let incompatible = [
                (
                    finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                        &base,
                        VolQuoteType::Normal,
                    )
                    .expect("normal surface"),
                    "black_lognormal",
                ),
                (
                    finstack_quant_core::market_data::surfaces::VolSurface::from_grid(
                        base.id(),
                        base.expiries(),
                        base.secondary_values(),
                        base.vols(),
                        finstack_quant_core::market_data::surfaces::VolGridOpts {
                            secondary_axis: base.secondary_axis(),
                            quote_type: VolQuoteType::ShiftedBlackLognormal,
                            interpolation_mode: base.interpolation_mode(),
                        },
                        Some(&[0.1]),
                    )
                    .expect("shifted surface"),
                    "black_lognormal",
                ),
                (
                    finstack_quant_core::market_data::surfaces::VolSurface::from_grid(
                        base.id(),
                        base.expiries(),
                        base.secondary_values(),
                        base.vols(),
                        finstack_quant_core::market_data::surfaces::VolGridOpts {
                            secondary_axis: VolSurfaceAxis::Tenor,
                            quote_type: base.quote_type(),
                            interpolation_mode: base.interpolation_mode(),
                        },
                        None,
                    )
                    .expect("tenor surface"),
                    "strike",
                ),
            ];
            for (surface, expected) in incompatible {
                let invalid_market = market.clone().insert_surface(surface);
                let error = future
                    .fair_price(&invalid_market, as_of)
                    .expect_err("quanto drift requires unshifted Black strike surfaces");
                let message = error.to_string();
                assert!(message.contains(id), "{message}");
                assert!(message.contains(expected), "{message}");
            }
        }
    }

    #[test]
    fn discrete_dividends_cannot_exhaust_the_spot_prepaid_forward() {
        let as_of = date!(2026 - 01 - 01);
        let settlement = date!(2027 - 01 - 01);
        let market = MarketContext::new()
            .insert(flat_discount("USD-OIS", as_of, 0.05))
            .expect("insert market curve")
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );
        let future = EquityFuture::builder()
            .id(InstrumentId::new("ES-INVALID-DIVIDENDS"))
            .underlying_ticker("SPX".to_string())
            .underlying_currency(Currency::USD)
            .terms(
                ListedFutureTerms::new(
                    1.0,
                    50.0,
                    Currency::USD,
                    100.0,
                    date!(2026 - 12 - 31),
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id(PriceId::new("SPX-SPOT"))
            .discrete_dividends(vec![
                finstack_quant_core::market_data::dividends::DividendEvent::new(
                    "div-0",
                    date!(2026 - 06 - 01),
                    date!(2026 - 06 - 01),
                    finstack_quant_core::money::Money::new(
                        110.0,
                        finstack_quant_core::currency::Currency::USD,
                    )
                    .expect("div money"),
                )
                .expect("div event"),
            ])
            .attributes(Attributes::new())
            .build()
            .expect("future");

        let fair_error = future
            .fair_price(&market, as_of)
            .expect_err("non-positive prepaid forward");
        assert!(
            fair_error
                .to_string()
                .contains("forward must be finite and positive")
        );
        assert!(future.spot_delta(&market, as_of).is_err());
    }

    #[test]
    fn dividend_yield_rejects_money_scalar() {
        let as_of = date!(2026 - 01 - 01);
        let future = EquityFuture::example().expect("example future");
        let market = MarketContext::new()
            .insert(flat_discount("EUR-OIS", as_of, 0.03))
            .expect("insert market curve")
            .insert_price(
                "SX5E-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "SX5E-DIV",
                MarketScalar::price(Money::new(0.02, Currency::EUR).expect("valid money fixture")),
            );

        let error = future
            .fair_price(&market, as_of)
            .expect_err("money-valued dividend yield must fail");
        assert!(error.to_string().contains("unitless"));
    }

    #[test]
    fn validate_rejects_discrete_dividends_with_quanto_or_div_yield() {
        let mut with_div_yield = EquityFuture::example().expect("example future");
        with_div_yield.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date!(2026 - 06 - 01),
                date!(2026 - 06 - 01),
                Money::new(2.0, Currency::EUR).expect("money"),
            )
            .expect("div"),
        ];
        assert!(
            with_div_yield
                .validate()
                .expect_err("cannot combine div_yield_id and discrete_dividends")
                .to_string()
                .contains("cannot combine")
        );
        with_div_yield.div_yield_id = None;
        assert!(
            with_div_yield
                .validate()
                .expect_err("quanto cannot use discrete_dividends")
                .to_string()
                .contains("quanto")
        );
    }

    #[test]
    fn spot_delta_is_zero_for_frozen_quoted_price() {
        let as_of = date!(2026 - 01 - 01);
        let mut future = EquityFuture::example().expect("example future");
        future.terms.quoted_price = Some(5_210.0);
        assert_eq!(
            future
                .spot_delta(&MarketContext::new(), as_of)
                .expect("delta"),
            0.0
        );
    }
}
