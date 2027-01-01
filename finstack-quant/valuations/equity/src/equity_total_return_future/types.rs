//! Listed equity total-return futures using exchange clearing notation.

use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{InstrumentId, PriceId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::ListedFutureTerms;

/// Exchange-listed equity or index total-return future.
///
/// The clearing price follows the Eurex-style decomposition
/// `TRF = spot + accrued_distributions - accrued_funding + basis`, where
/// `basis = spot × spread_basis_points × 1e-4 × year_fraction(as_of, settlement)`.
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
pub struct EquityTotalReturnFuture {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Equity or equity-index ticker.
    pub underlying_ticker: String,
    /// Standard listed position and lifecycle terms.
    pub terms: ListedFutureTerms,
    /// Current underlying close or exchange-prescribed reference level.
    pub spot_id: PriceId,
    /// Cumulative distribution points published by the exchange.
    pub accrued_distributions_id: PriceId,
    /// Cumulative funding points published by the exchange.
    pub accrued_funding_id: PriceId,
    /// Current annualized TRF spread scalar expressed in basis points.
    pub spread_bp_id: PriceId,
    /// Day-count basis used to convert the annualized spread into index points.
    pub spread_day_count: DayCount,
    /// Optional holiday calendar ID used to adjust spread-clock endpoints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread_calendar_id: Option<String>,
    /// Business-day convention applied when adjusting spread-clock endpoints.
    #[builder(default = finstack_quant_core::dates::BusinessDayConvention::Following)]
    #[serde(default = "default_spread_bdc")]
    pub spread_business_day_convention: finstack_quant_core::dates::BusinessDayConvention,
    /// Settlement lag in calendar/business days added to the valuation endpoint of the spread clock.
    #[builder(default)]
    #[serde(default)]
    pub spread_settlement_lag_days: i64,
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

fn default_spread_bdc() -> finstack_quant_core::dates::BusinessDayConvention {
    finstack_quant_core::dates::BusinessDayConvention::Following
}

finstack_quant_valuations_core::validate_on_deserialize!(EquityTotalReturnFuture);

/// Model price and analytical first-order risks for one TRF mark.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TrfProjection {
    price: f64,
    spot_derivative: f64,
    spread_bp_derivative: f64,
}

impl EquityTotalReturnFuture {
    /// Validate contract and listed-position invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.terms.validate()?;
        if self.underlying_ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "EquityTotalReturnFuture underlying_ticker must not be empty".to_string(),
            ));
        }
        Ok(())
    }

    /// Create a canonical Eurex EURO STOXX 50 TRF example.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_valuations_core::instruments::Position;
        use time::macros::date;

        Self::builder()
            .id(InstrumentId::new("EUREX-TESX-DEC27"))
            .underlying_ticker("SX5E".to_string())
            .terms(ListedFutureTerms::new(
                100.0,
                10.0,
                Currency::EUR,
                5_250.0,
                date!(2027 - 12 - 16),
                date!(2027 - 12 - 17),
                Position::Long,
            )?)
            .spot_id(PriceId::new("SX5E-CLOSE"))
            .accrued_distributions_id(PriceId::new("TESX-ACCRUED-DISTRIBUTIONS"))
            .accrued_funding_id(PriceId::new("TESX-ACCRUED-FUNDING"))
            .spread_bp_id(PriceId::new("TESX-SPREAD-BPS"))
            .spread_day_count(DayCount::Act360)
            .attributes(Attributes::new())
            .build()
    }

    fn point_scalar(
        &self,
        market: &MarketContext,
        id: &PriceId,
        label: &str,
    ) -> finstack_quant_core::Result<f64> {
        let value =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(id)?,
                self.terms.currency,
            )?;
        if !value.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTotalReturnFuture {label} must be finite"
            )));
        }
        Ok(value)
    }

    fn unitless_scalar(
        market: &MarketContext,
        id: &PriceId,
        label: &str,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::pricing::market_inputs::get_unitless_scalar_strict(
            market,
            id.as_str(),
            &format!("EquityTotalReturnFuture {label}"),
        )
    }

    fn projection(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<TrfProjection> {
        self.validate()?;
        if as_of > self.terms.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTotalReturnFuture '{}' cannot project fair price after settlement_date {}",
                self.id, self.terms.settlement_date
            )));
        }
        let spot = self.point_scalar(market, &self.spot_id, "spot")?;
        if spot <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityTotalReturnFuture spot must be positive".to_string(),
            ));
        }
        let distributions = self.point_scalar(
            market,
            &self.accrued_distributions_id,
            "accrued distributions",
        )?;
        let funding = self.point_scalar(market, &self.accrued_funding_id, "accrued funding")?;
        let (clock_start, clock_end) = if let Some(cal_id) = &self.spread_calendar_id {
            let cal = finstack_quant_core::dates::calendar_by_id_strict(cal_id)?;
            let lag = i32::try_from(self.spread_settlement_lag_days).map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "EquityTotalReturnFuture '{}' spread_settlement_lag_days ({}) exceeds supported range",
                    self.id, self.spread_settlement_lag_days
                ))
            })?;
            let adj_start = finstack_quant_core::dates::adjust(
                as_of,
                self.spread_business_day_convention,
                cal,
            )?;
            let adj_end = finstack_quant_core::dates::adjust(
                self.terms.settlement_date,
                self.spread_business_day_convention,
                cal,
            )?;
            let start = adj_start.add_business_days(lag, cal)?;
            let end = adj_end.add_business_days(lag, cal)?;
            (start, end)
        } else {
            (
                as_of + time::Duration::days(self.spread_settlement_lag_days),
                self.terms.settlement_date + time::Duration::days(self.spread_settlement_lag_days),
            )
        };
        let year_fraction = if clock_end <= clock_start {
            0.0
        } else {
            self.spread_day_count.year_fraction(
                clock_start,
                clock_end,
                DayCountContext::default(),
            )?
        };
        let (spread_decimal, spread_bp_derivative) = if year_fraction == 0.0 {
            (0.0, 0.0)
        } else {
            let spread_basis_points =
                Self::unitless_scalar(market, &self.spread_bp_id, "spread basis points")?;
            (spread_basis_points * 1.0e-4, spot * 1.0e-4 * year_fraction)
        };
        Ok(TrfProjection {
            price: spot + distributions - funding + spot * spread_decimal * year_fraction,
            spot_derivative: 1.0 + spread_decimal * year_fraction,
            spread_bp_derivative,
        })
    }

    /// Calculate the exchange clearing price in index points.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing spot, cumulative distributions, funding, and spread.
    /// * `as_of` - Valuation date used for the remaining spread accrual fraction.
    pub fn fair_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.projection(market, as_of)?.price)
    }

    /// Resolve the live quote, model mark, or official final settlement price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing TRF clearing inputs when a live model mark is needed.
    /// * `as_of` - Valuation date controlling live versus post-trading state.
    pub fn mark_price(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.terms
            .resolve_mark(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// Calculate variation-margin P&L versus the entry clearing price.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing TRF clearing inputs.
    /// * `as_of` - Valuation date controlling lifecycle and remaining spread accrual.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.terms
            .npv_from_model_price(self.id.as_str(), as_of, || self.fair_price(market, as_of))
    }

    /// P&L sensitivity to a one-point increase in the underlying index level.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the current TRF spread.
    /// * `as_of` - Valuation date for the remaining spread accrual.
    pub fn spot_delta(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.last_trading_date || self.terms.quoted_price.is_some() {
            return Ok(0.0);
        }
        Ok(self.terms.point_delta()? * self.projection(market, as_of)?.spot_derivative)
    }

    /// P&L sensitivity to a one-basis-point increase in the quoted TRF spread.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the current underlying level.
    /// * `as_of` - Valuation date for the remaining spread accrual.
    pub fn spread01(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if as_of > self.terms.last_trading_date || self.terms.quoted_price.is_some() {
            return Ok(0.0);
        }
        Ok(self.terms.point_delta()? * self.projection(market, as_of)?.spread_bp_derivative)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for EquityTotalReturnFuture {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::EquityTotalReturnFuture,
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
        dependencies.add_market_scalar_id(self.spot_id.as_str());
        dependencies.add_market_scalar_id(self.accrued_distributions_id.as_str());
        dependencies.add_market_scalar_id(self.accrued_funding_id.as_str());
        dependencies.add_market_scalar_id(self.spread_bp_id.as_str());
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

impl finstack_quant_cashflows::CashflowScheduleSource for EquityTotalReturnFuture {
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
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations_core::instruments::Position;
    use time::macros::date;

    #[test]
    fn clearing_price_and_risks_match_exchange_decomposition() {
        let as_of = date!(2026 - 01 - 01);
        let settlement = date!(2027 - 01 - 01);
        let market = MarketContext::new()
            .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar"))
            .insert_price("DIST", MarketScalar::unitless(8.0).expect("valid scalar"))
            .insert_price("FUND", MarketScalar::unitless(3.0).expect("valid scalar"))
            .insert_price(
                "SPREAD",
                MarketScalar::unitless(50.0).expect("valid scalar"),
            );
        let future = EquityTotalReturnFuture::builder()
            .id(InstrumentId::new("TESX"))
            .underlying_ticker("SX5E".to_string())
            .terms(
                ListedFutureTerms::new(
                    2.0,
                    10.0,
                    Currency::EUR,
                    100.0,
                    date!(2026 - 12 - 31),
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .spot_id(PriceId::new("SPOT"))
            .accrued_distributions_id(PriceId::new("DIST"))
            .accrued_funding_id(PriceId::new("FUND"))
            .spread_bp_id(PriceId::new("SPREAD"))
            .spread_day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("future");

        let expected_price = 105.5; // Spot, accrued distributions, funding and 50 bp spread.
        assert!(
            (future.fair_price(&market, as_of).expect("fair") - expected_price).abs() < 1.0e-12
        );
        assert!((future.spot_delta(&market, as_of).expect("spot delta") - 20.1).abs() < 1.0e-12);
        assert!((future.spread01(&market, as_of).expect("spread01") - 0.20).abs() < 1.0e-12);
    }

    #[test]
    fn spread_rejects_money_scalar() {
        let as_of = date!(2026 - 01 - 01);
        let future = EquityTotalReturnFuture::example().expect("example future");
        let market = MarketContext::new()
            .insert_price(
                "SX5E-CLOSE",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "TESX-ACCRUED-DISTRIBUTIONS",
                MarketScalar::unitless(8.0).expect("valid scalar"),
            )
            .insert_price(
                "TESX-ACCRUED-FUNDING",
                MarketScalar::unitless(3.0).expect("valid scalar"),
            )
            .insert_price(
                "TESX-SPREAD-BPS",
                MarketScalar::price(Money::from((50_i64, Currency::EUR))),
            );

        let error = future
            .fair_price(&market, as_of)
            .expect_err("money-valued spread must fail");
        assert!(error.to_string().contains("unitless"));
    }

    #[test]
    fn delta_and_spread01_are_zero_for_frozen_quoted_price() {
        let as_of = date!(2026 - 01 - 01);
        let mut future = EquityTotalReturnFuture::example().expect("example future");
        future.terms.quoted_price = Some(5_260.0);
        assert_eq!(
            future
                .spot_delta(&MarketContext::new(), as_of)
                .expect("delta"),
            0.0
        );
        assert_eq!(
            future
                .spread01(&MarketContext::new(), as_of)
                .expect("spread01"),
            0.0
        );
    }

    #[test]
    fn spread_clock_uses_business_day_lag_and_skips_spread_at_zero_fraction() {
        // Friday 2026-12-11 + 2 business days = Tuesday 2026-12-15.
        // Settlement Friday 2026-12-18 + 2 business days = Tuesday 2026-12-22 (7 days).
        let friday = date!(2026 - 12 - 11);
        let settlement = date!(2026 - 12 - 18);
        let future = EquityTotalReturnFuture::builder()
            .id(InstrumentId::new("TESX-BUS-LAG"))
            .underlying_ticker("SX5E".to_string())
            .terms(
                ListedFutureTerms::new(
                    1.0,
                    10.0,
                    Currency::EUR,
                    100.0,
                    settlement,
                    settlement,
                    Position::Long,
                )
                .expect("terms"),
            )
            .spot_id(PriceId::new("SPOT"))
            .accrued_distributions_id(PriceId::new("DIST"))
            .accrued_funding_id(PriceId::new("FUND"))
            .spread_bp_id(PriceId::new("SPREAD"))
            .spread_day_count(DayCount::Act360)
            .spread_calendar_id_opt(Some("weekends_only".into()))
            .spread_settlement_lag_days(2)
            .attributes(Attributes::new())
            .build()
            .expect("future");

        let market = MarketContext::new()
            .insert_price("SPOT", MarketScalar::unitless(360.0).expect("spot"))
            .insert_price("DIST", MarketScalar::unitless(0.0).expect("dist"))
            .insert_price("FUND", MarketScalar::unitless(0.0).expect("fund"))
            .insert_price("SPREAD", MarketScalar::unitless(100.0).expect("spread"));
        // 360 * 100e-4 * (7 / 360) = 0.07
        let fair = future.fair_price(&market, friday).expect("fair");
        assert!((fair - 360.07).abs() < 1e-12, "got {fair}");

        // At settlement, year_fraction == 0.0 so missing SPREAD must not be fetched.
        let no_spread = MarketContext::new()
            .insert_price("SPOT", MarketScalar::unitless(360.0).expect("spot"))
            .insert_price("DIST", MarketScalar::unitless(0.0).expect("dist"))
            .insert_price("FUND", MarketScalar::unitless(0.0).expect("fund"));
        let fair_settle = future
            .fair_price(&no_spread, settlement)
            .expect("zero fraction skips spread lookup");
        assert_eq!(fair_settle, 360.0);
    }

    #[test]
    fn spread_clock_honors_business_day_convention_on_weekend_with_zero_lag() {
        use finstack_quant_core::dates::BusinessDayConvention;
        // Saturday 2026-12-12 adjusts Following -> Monday 2026-12-14, Preceding -> Friday 2026-12-11.
        // Settlement Friday 2026-12-18 (already business day).
        let saturday = date!(2026 - 12 - 12);
        let settlement = date!(2026 - 12 - 18);
        let build = |convention: BusinessDayConvention| {
            EquityTotalReturnFuture::builder()
                .id(InstrumentId::new("TESX-BDC"))
                .underlying_ticker("SX5E".to_string())
                .terms(
                    ListedFutureTerms::new(
                        1.0,
                        10.0,
                        Currency::EUR,
                        100.0,
                        settlement,
                        settlement,
                        Position::Long,
                    )
                    .expect("terms"),
                )
                .spot_id(PriceId::new("SPOT"))
                .accrued_distributions_id(PriceId::new("DIST"))
                .accrued_funding_id(PriceId::new("FUND"))
                .spread_bp_id(PriceId::new("SPREAD"))
                .spread_day_count(DayCount::Act360)
                .spread_calendar_id_opt(Some("weekends_only".into()))
                .spread_business_day_convention(convention)
                .spread_settlement_lag_days(0)
                .attributes(Attributes::new())
                .build()
                .expect("future")
        };
        let market = MarketContext::new()
            .insert_price("SPOT", MarketScalar::unitless(360.0).expect("spot"))
            .insert_price("DIST", MarketScalar::unitless(0.0).expect("dist"))
            .insert_price("FUND", MarketScalar::unitless(0.0).expect("fund"))
            .insert_price("SPREAD", MarketScalar::unitless(100.0).expect("spread"));

        // Following: 2026-12-14 -> 2026-12-18 = 4 days -> 360 * 0.01 * (4/360) = 0.04.
        let following = build(BusinessDayConvention::Following)
            .fair_price(&market, saturday)
            .expect("following");
        assert!((following - 360.04).abs() < 1e-12, "got {following}");

        // Preceding: 2026-12-11 -> 2026-12-18 = 7 days -> 360 * 0.01 * (7/360) = 0.07.
        let preceding = build(BusinessDayConvention::Preceding)
            .fair_price(&market, saturday)
            .expect("preceding");
        assert!((preceding - 360.07).abs() < 1e-12, "got {preceding}");
    }
}
