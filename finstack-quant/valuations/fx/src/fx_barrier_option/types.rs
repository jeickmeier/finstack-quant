//! FX barrier option instrument definition.
//!
//! Strike and barrier are plain `f64` exchange rates (quote-per-base), consistent
//! with all other FX option modules (`fx_option`, `fx_digital_option`,
//! `fx_touch_option`).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Monitoring;
/// FX barrier option instrument.
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct FxBarrierOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Strike exchange rate (quote per base, dimensionless)
    pub strike: f64,
    /// Barrier level (exchange rate that triggers knock-in/out, dimensionless)
    pub barrier: f64,
    /// Total contractual trade rebate, paid in the quote (settlement)
    /// currency and independent of notional. Knock-outs pay on a hit according
    /// to `rebate_timing`; knock-ins pay at expiry only if no hit occurred.
    pub rebate: Option<Money>,
    /// Payment timing of the rebate. Required exactly when `rebate` is set.
    ///
    /// For a knock-out, `at_hit` pays the rebate at the first qualifying hit
    /// and `at_expiry` defers it to expiry. A knock-in (no-hit) rebate is
    /// only determined at expiry and must use `at_expiry`. The analytical
    /// pricer discounts first-passage cash. Monte Carlo samples the payment
    /// curve at simulation knots for the hit-time discount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebate_timing: Option<PayoutTiming>,
    /// Option type (call or put on foreign currency)
    pub option_type: OptionType,
    /// Barrier type (up/down, in/out)
    pub barrier_type: BarrierType,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// First date on which barrier monitoring is active. When set, a live
    /// valuation after this date requires `observed_barrier_breached`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub monitoring_start_date: Option<Date>,
    /// Processed breach history. A prior hit does not establish payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_barrier_breached: Option<bool>,
    /// Dated evidence for nonzero at-hit cash earned by an observed hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_hit_payment: Option<finstack_quant_valuations_core::instruments::AtHitPayment>,
    /// Notional amount in foreign currency
    pub notional: Money,
    /// Base currency (the currency being priced, formerly foreign_currency)
    pub base_currency: Currency,
    /// Quote currency (the pricing/settlement currency, formerly domestic_currency)
    pub quote_currency: Currency,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Contractual barrier-monitoring convention.
    ///
    /// Continuous monitoring uses the analytical Reiner-Rubinstein pricer by
    /// default. Discrete monitoring requires explicit observation dates and
    /// uses Monte Carlo without interpolating barrier hits between those dates.
    pub monitoring: Monitoring,
    /// Domestic discount curve ID
    pub domestic_discount_curve_id: CurveId,
    /// Foreign discount curve ID
    pub foreign_discount_curve_id: CurveId,
    /// Optional FX spot scalar identifier.
    ///
    /// If omitted, pricing falls back to `FxMatrix(base_currency, quote_currency)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_spot_id: Option<PriceId>,
    /// FX volatility surface ID
    pub vol_surface_id: CurveId,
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
    /// Attributes for scenario selection and grouping
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxBarrierOption);

// FxBarrierOption uses both domestic and foreign curves for FX carry calculation
impl FxBarrierOption {
    /// Rebate in quote currency per base unit for the expiry payoff breakdown.
    pub(crate) fn rebate_per_unit(&self) -> Option<f64> {
        self.rebate
            .map(|rebate| rebate.amount() / self.notional.amount())
    }

    /// Rebate per unit of base notional together with its payment timing;
    /// `None` when the option has no rebate.
    pub(crate) fn rebate_terms_per_unit(&self) -> Option<(f64, PayoutTiming)> {
        self.rebate_per_unit().zip(self.rebate_timing)
    }

    /// Validate FX barrier option currency invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxBarrierOption",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.strike,
            "FxBarrierOption strike",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.barrier,
            "FxBarrierOption barrier",
        )?;
        if self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxBarrierOption notional must be positive".to_string(),
            ));
        }
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.base_currency,
                actual: self.notional.currency(),
            });
        }
        if let Some(rebate) = self.rebate {
            if rebate.currency() != self.quote_currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.quote_currency,
                    actual: rebate.currency(),
                });
            }
            // A zero rebate is economically identical to `None` and stays
            // accepted; only negative or non-finite amounts are rejected.
            finstack_quant_core::validation::validate_f64_non_negative(
                rebate.amount(),
                "FxBarrierOption rebate",
            )?;
        }
        finstack_quant_models::closed_form::validate_rebate_timing(
            "FxBarrierOption",
            self.barrier_type,
            self.rebate.is_some(),
            self.rebate_timing,
        )?;
        finstack_quant_valuations_core::instruments::AtHitPayment::validate(
            self.at_hit_payment,
            self.observed_barrier_breached == Some(true)
                && self.rebate_timing == Some(finstack_quant_core::types::PayoutTiming::AtHit)
                && self.rebate.is_some_and(|m| m.amount() != 0.),
            &self.monitoring,
            self.monitoring_start_date,
            self.expiry,
        )?;
        let start = self.monitoring_start_date.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FxBarrierOption requires monitoring_start_date".to_string(),
            )
        })?;
        if start > self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxBarrierOption monitoring_start_date ({start}) must not be after expiry ({})",
                self.expiry
            )));
        }
        if let Monitoring::Discrete { observation_dates } = &self.monitoring {
            if observation_dates.is_empty() {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption discrete monitoring requires observation_dates".to_string(),
                ));
            }
            if observation_dates.first().copied() != Some(start) {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption monitoring_start_date must equal the first discrete observation date"
                        .to_string(),
                ));
            }
            if observation_dates.iter().any(|date| *date > self.expiry) {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption observation_dates must not be after expiry".to_string(),
                ));
            }
            if observation_dates
                .windows(2)
                .any(|dates| dates[0] >= dates[1])
            {
                return Err(finstack_quant_core::Error::Validation(
                    "FxBarrierOption observation_dates must be strictly increasing".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Create a canonical example FX barrier option (EURUSD up-and-out call).
    ///
    /// # Currency Conventions
    ///
    /// For EUR/USD (foreign=EUR, domestic=USD):
    /// - Strike and barrier are dimensionless exchange rates (USD per EUR)
    /// - Notional is in EUR (the foreign/base currency being bought)
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::DayCount;
        FxBarrierOption::builder()
            .id(InstrumentId::new("FXBAR-EURUSD-UO-CALL"))
            .strike(1.10) // Strike rate (USD per EUR)
            .barrier(1.20) // Barrier rate (USD per EUR)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .expiry(time::macros::date!(2024 - 12 - 20))
            .monitoring_start_date_opt(Some(time::macros::date!(2024 - 01 - 01)))
            .observed_barrier_breached_opt(None)
            .notional(Money::from((1_000_000_i64, Currency::EUR))) // Notional in foreign currency (EUR)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }
}

// Option risk metric providers (metrics adapters)

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for FxBarrierOption {
    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        request: &finstack_quant_valuations_core::instruments::OptionGreeksRequest,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::OptionGreeks>
    {
        let mut greeks = finstack_quant_valuations_core::instruments::OptionGreeks::default();
        match request.greek {
            finstack_quant_valuations_core::instruments::OptionGreekKind::Delta => {
                greeks.delta = crate::market_inputs::option_spot_delta(
                    self,
                    self.spot_greek_spec(request.bumps.spot_bump_decimal),
                    as_of,
                    || crate::fx_barrier_option::pricer::resolve_fx_spot(self, market, as_of),
                    |bump_fraction| self.spot_bumped_market(market, as_of, bump_fraction),
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Gamma => {
                greeks.gamma = crate::market_inputs::option_spot_gamma(
                    self,
                    self.spot_greek_spec(request.bumps.spot_bump_decimal),
                    market,
                    as_of,
                    || crate::fx_barrier_option::pricer::resolve_fx_spot(self, market, as_of),
                    |bump_fraction| self.spot_bumped_market(market, as_of, bump_fraction),
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vega => {
                greeks.vega = crate::market_inputs::option_vega(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.bumps,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho => {
                greeks.rho_bp = crate::market_inputs::discount_rho_greek(
                    self,
                    self.day_count,
                    self.expiry,
                    market,
                    as_of,
                    &self.domestic_discount_curve_id,
                    request.bumps.rate_bump_bp,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::ForeignRho => {
                greeks.foreign_rho_bp = crate::market_inputs::discount_rho_greek(
                    self,
                    self.day_count,
                    self.expiry,
                    market,
                    as_of,
                    &self.foreign_discount_curve_id,
                    request.bumps.rate_bump_bp,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vanna => {
                greeks.vanna = crate::market_inputs::option_vanna(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.bumps,
                    || crate::fx_barrier_option::pricer::resolve_fx_spot(self, market, as_of),
                    |inst, mkt, spot| {
                        crate::market_inputs::spot_delta(
                            inst,
                            as_of,
                            spot,
                            request.bumps.spot_bump_decimal,
                            |bump_fraction| inst.spot_bumped_market(mkt, as_of, bump_fraction),
                        )
                    },
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Volga => {
                greeks.volga = crate::market_inputs::option_volga(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.require_base_pv()?,
                    request.bumps,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta => {
                return Err(crate::market_inputs::theta_not_an_option_greek(
                    "FxBarrierOption",
                    self.id.as_str(),
                ));
            }
        }
        Ok(greeks)
    }
}
impl FxBarrierOption {
    fn spot_greek_spec(&self, bump_fraction: f64) -> crate::market_inputs::FxSpotGreekSpec {
        crate::market_inputs::FxSpotGreekSpec {
            day_count: self.day_count,
            expiry: self.expiry,
            bump_fraction,
        }
    }

    fn vol_greek_spec(&self) -> crate::market_inputs::FxVolGreekSpec<'_> {
        crate::market_inputs::FxVolGreekSpec {
            day_count: self.day_count,
            expiry: self.expiry,
            overrides: &self.instrument_pricing_overrides,
            surface_id: self.vol_surface_id.as_str(),
        }
    }

    /// Market with the FX spot bumped relatively on the source pricing reads:
    /// the `fx_spot_id` scalar when set, else the `FxMatrix` base/quote rate.
    fn spot_bumped_market(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        bump_fraction: f64,
    ) -> finstack_quant_core::Result<finstack_quant_core::market_data::context::MarketContext> {
        match self.fx_spot_id.as_ref() {
            Some(spot_id) => finstack_quant_valuations_core::metrics::bump_scalar_price(
                market,
                spot_id,
                bump_fraction,
            ),
            None => crate::market_inputs::fx_matrix_bumped_market(
                market,
                self.base_currency,
                self.quote_currency,
                as_of,
                bump_fraction,
            ),
        }
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxBarrierOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }

    fn has_only_terminal_payment(&self) -> bool {
        self.at_hit_payment.is_none()
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        if let Some(payment) = self.at_hit_payment {
            self.validate()?;
            return payment.outstanding_date(as_of);
        }
        Ok(Some(self.expiry))
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxBarrierOption,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.monitoring {
            Monitoring::Continuous => {
                finstack_quant_valuations_core::pricer::ModelKey::FxBarrierBSContinuous
            }
            Monitoring::Discrete { .. } => {
                finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM
            }
        }
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        // The spot scalar replaces the FX matrix when it is named.
        match self.fx_spot_id.as_ref() {
            Some(spot_id) => deps.add_market_scalar_id(spot_id.as_str()),
            None => deps.add_fx_pair(self.base_currency, self.quote_currency),
        };
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                self.fx_spot_id.clone(),
                Some(self.strike),
            ),
        );
        Ok(deps)
    }

    /// Compute present value with explicit contractual monitoring semantics.
    ///
    /// Continuous monitoring uses the analytical Reiner-Rubinstein pricer.
    /// Discrete monitoring uses Monte Carlo and observes the barrier only on
    /// the dates carried by [`Monitoring::Discrete`].
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        use crate::fx_barrier_option::pricer::{FxBarrierOptionAnalyticalPricer, compute_pv};
        use finstack_quant_valuations_core::pricer::Pricer;

        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            return compute_pv(self, market, as_of);
        }

        let pricer = FxBarrierOptionAnalyticalPricer;
        let result = pricer
            .price_dyn(self, market, as_of)
            .map_err(finstack_quant_core::Error::from)?;
        Ok(result.value)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::fx_barrier_option::pricer::{
            FxBarrierOptionAnalyticalPricer, FxBarrierOptionMcPricer,
        };
        use finstack_quant_valuations_core::pricer::Pricer;

        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            return FxBarrierOptionMcPricer::new()
                .price_raw_with_currency_dyn(self, market, as_of)
                .map_err(finstack_quant_core::Error::from);
        }

        FxBarrierOptionAnalyticalPricer
            .price_raw_with_currency_dyn(self, market, as_of)
            .map_err(finstack_quant_core::Error::from)
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            self.fx_spot_id.is_some(),
        ))
    }

    /// Roll the observed barrier state and the volatility at their `as_of` levels.
    ///
    /// When the roll enters the monitoring window (continuous monitoring from
    /// `monitoring_start_date`, a discrete observation date before
    /// `rolled_date`, or expiry) and no state is recorded, the copy records
    /// the barrier as breached exactly when the `as_of` FX spot is at or
    /// beyond it. Before expiry the copy also holds the opening effective
    /// volatility.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the FX spot held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at, capped at expiry.
    /// * `model` - Selected pricing model. Every model reads the same held state.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        self.horizon_observed_state(
            market,
            as_of,
            rolled_date,
            model,
            finstack_quant_valuations_core::instruments::HorizonHold {
                observations: true,
                volatility: true,
            },
        )
    }

    fn horizon_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if as_of > self.expiry {
            return Ok(None);
        }
        let mut held = self.clone();
        let mut changed = false;
        let monitored = match &self.monitoring {
            Monitoring::Continuous => self.monitoring_start_date.is_some_and(|start| {
                start < rolled_date || (rolled_date >= self.expiry && start == self.expiry)
            }),
            Monitoring::Discrete { observation_dates } => observation_dates.iter().any(|&d| {
                d >= as_of && (d < rolled_date || (rolled_date >= self.expiry && d == self.expiry))
            }),
        };
        if hold.observations && monitored && self.observed_barrier_breached != Some(true) {
            let spot = super::pricer::resolve_fx_spot(self, market, as_of)?;
            held.observed_barrier_breached = Some(if self.barrier_type.is_up() {
                spot >= self.barrier
            } else {
                spot <= self.barrier
            });
            changed = true;
        }
        if hold.volatility
            && let Some(sigma) = crate::market_inputs::held_volatility(
                super::pricer::input_request(self, market, as_of),
                rolled_date,
            )?
        {
            held.instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(sigma);
            changed = true;
        }
        Ok(changed.then(|| {
            Box::new(held) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    /// The recorded barrier state fixes the payment only when it leaves no
    /// vanilla payoff. Otherwise the payoff needs the spot at expiry, which the
    /// contract does not record.
    fn has_settlement_record(&self) -> bool {
        self.observed_barrier_breached == Some(self.barrier_type.is_knock_out())
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for FxBarrierOption {
    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        if let Some((payment, cash)) = self.at_hit_payment.zip(self.rebate) {
            return payment.schedule(cash, as_of);
        }
        // Known deferred rebate from confirmed knockout or inactive knock-in.
        let known_knockout =
            self.observed_barrier_breached == Some(true) && self.barrier_type.is_knock_out();
        let inactive_knockin = as_of >= self.expiry
            && self.observed_barrier_breached == Some(false)
            && self.barrier_type.is_knock_in();
        if known_knockout || inactive_knockin {
            if as_of > self.expiry {
                return crate::market_inputs::settled_schedule();
            }
            let Some(rebate) = self.rebate else {
                return crate::market_inputs::settled_schedule();
            };
            if rebate.amount() == 0.0 {
                return crate::market_inputs::settled_schedule();
            }
            if self.rebate_timing == Some(finstack_quant_core::types::PayoutTiming::AtExpiry) {
                return finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                    vec![
                        finstack_quant_core::cashflow::CashFlowParams::new(
                            self.expiry,
                            None,
                            rebate,
                            finstack_quant_core::cashflow::CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    ],
                    None,
                    finstack_quant_cashflows::builder::CashFlowMeta::new(
                        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                    ),
                );
            }
        }
        Err(finstack_quant_core::Error::Validation(
            "FxBarrierOption cashflow schedule requires a recorded at-hit or confirmed deferred rebate settlement"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::Instrument;

    #[test]
    fn test_fx_barrier_option_curve_dependencies_includes_both_curves() {
        let option = FxBarrierOption::example().expect("example");
        let deps = option
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        // Should include both domestic and foreign discount curves
        assert_eq!(
            deps.discount_curves.len(),
            2,
            "FxBarrierOption should depend on both domestic and foreign curves"
        );
        assert!(
            deps.discount_curves.iter().any(|c| c.as_str() == "USD-OIS"),
            "Should include domestic curve"
        );
        assert!(
            deps.discount_curves.iter().any(|c| c.as_str() == "EUR-OIS"),
            "Should include foreign curve"
        );
    }

    #[test]
    fn test_fx_barrier_option_example_has_correct_values() {
        let option = FxBarrierOption::example().expect("example");

        // Strike and barrier are f64 exchange rates
        assert!(
            (option.strike - 1.10).abs() < 1e-12,
            "Strike should be 1.10"
        );
        assert!(
            (option.barrier - 1.20).abs() < 1e-12,
            "Barrier should be 1.20"
        );

        // Notional should be in base currency (EUR)
        assert_eq!(
            option.notional.currency(),
            option.base_currency,
            "Notional should be in base currency"
        );
    }

    #[test]
    fn test_fx_barrier_option_creation_with_f64_strike_barrier() {
        use finstack_quant_core::dates::DayCount;
        use time::Month;

        let option = FxBarrierOption::builder()
            .id(InstrumentId::new("TEST-FXBAR"))
            .strike(1.10)
            .barrier(1.20)
            .option_type(OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .monitoring_start_date(
                Date::from_calendar_date(2024, Month::January, 1).expect("valid date"),
            )
            .expiry(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        assert!((option.strike - 1.10).abs() < 1e-12);
        assert!((option.barrier - 1.20).abs() < 1e-12);
        assert_eq!(option.notional.currency(), Currency::EUR);
    }

    #[test]
    fn test_fx_barrier_option_serde_requires_explicit_monitoring() {
        let mut value =
            serde_json::to_value(FxBarrierOption::example().expect("example")).expect("serialize");
        let obj = value
            .as_object_mut()
            .expect("FxBarrierOption should serialize to an object");
        obj.remove("monitoring");
        assert!(
            serde_json::from_value::<FxBarrierOption>(value).is_err(),
            "omitted monitoring must be rejected on deserialization"
        );
    }

    #[test]
    fn discrete_monitoring_requires_strict_contractual_dates() {
        let mut option = FxBarrierOption::example().expect("example");
        let start = option.monitoring_start_date.expect("example start");
        option.monitoring = Monitoring::Discrete {
            observation_dates: vec![start, start],
        };
        let error = option
            .validate()
            .expect_err("duplicate observation dates must fail");
        assert!(error.to_string().contains("strictly increasing"));
    }

    #[test]
    fn test_fx_barrier_option_serde_allows_missing_fx_spot_id() {
        let mut value =
            serde_json::to_value(FxBarrierOption::example().expect("example")).expect("serialize");
        let obj = value
            .as_object_mut()
            .expect("FxBarrierOption should serialize to an object");
        obj.remove("fx_spot_id");
        let option: FxBarrierOption = serde_json::from_value(value).expect("deserialize");
        assert!(option.fx_spot_id.is_none());
    }

    #[test]
    fn rebate_and_timing_are_validated_together() {
        let base = FxBarrierOption::example().expect("example");
        let rebate = Money::from((10_000_i64, Currency::USD));

        let mut missing_timing = base.clone();
        missing_timing.rebate = Some(rebate);
        missing_timing.rebate_timing = None;
        assert!(missing_timing.validate().is_err());

        let mut timing_without_rebate = base.clone();
        timing_without_rebate.rebate = None;
        timing_without_rebate.rebate_timing = Some(PayoutTiming::AtExpiry);
        assert!(timing_without_rebate.validate().is_err());

        let mut knock_in_at_hit = base.clone();
        knock_in_at_hit.barrier_type = BarrierType::UpAndIn;
        knock_in_at_hit.rebate = Some(rebate);
        knock_in_at_hit.rebate_timing = Some(PayoutTiming::AtHit);
        assert!(knock_in_at_hit.validate().is_err());

        let mut knock_in_at_expiry = knock_in_at_hit;
        knock_in_at_expiry.rebate_timing = Some(PayoutTiming::AtExpiry);
        knock_in_at_expiry
            .validate()
            .expect("knock-in at-expiry rebate");

        let mut knock_out_at_hit = base;
        knock_out_at_hit.rebate = Some(rebate);
        knock_out_at_hit.rebate_timing = Some(PayoutTiming::AtHit);
        knock_out_at_hit
            .validate()
            .expect("knock-out at-hit rebate");
    }

    #[test]
    fn json_rebate_without_timing_is_rejected() {
        let mut value =
            serde_json::to_value(FxBarrierOption::example().expect("example")).expect("serialize");
        let obj = value.as_object_mut().expect("object");
        obj.insert(
            "rebate".to_string(),
            serde_json::json!({"amount": "10000", "currency": "USD"}),
        );
        obj.remove("rebate_timing");
        let err = serde_json::from_value::<FxBarrierOption>(value.clone())
            .expect_err("a rebate requires explicit timing");
        assert!(err.to_string().contains("rebate_timing"));

        value["rebate_timing"] = serde_json::json!("AtHit");
        assert!(serde_json::from_value::<FxBarrierOption>(value).is_err());
    }

    #[test]
    fn builder_rejects_same_base_and_quote_currency() {
        use finstack_quant_core::dates::DayCount;
        use time::Month;

        let result = FxBarrierOption::builder()
            .id(InstrumentId::new("FXBAR-USDUSD"))
            .strike(1.0)
            .barrier(1.1)
            .option_type(OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .expiry(Date::from_calendar_date(2025, Month::June, 15).expect("valid date"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .base_currency(Currency::USD)
            .quote_currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("USDUSD-VOL"))
            .attributes(Attributes::new())
            .build();

        assert!(
            result.is_err(),
            "FX barrier option builder must reject identical base and quote currencies"
        );
    }

    #[test]
    fn zero_vol_override_fd_greeks_are_finite() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::{OptionGreeks, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = time::macros::date!(2024 - 01 - 01);
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.941_764_533_584_248_7)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.980_198_673_306_755_3)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve");
        let vol = VolSurface::builder("EURUSD-VOL")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[1.0, 1.2])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.15, 0.15])
            .row(&[0.15, 0.15])
            .build()
            .expect("vol");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(eur)
            .expect("eur")
            .insert_surface(vol)
            .insert_price(
                "EURUSD-SPOT",
                MarketScalar::unitless(1.12).expect("valid scalar"),
            );

        let mut option = FxBarrierOption::example().expect("example");
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);

        let res = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Vega, MetricId::Vanna, MetricId::Volga],
                PricingOptions::default(),
            )
            .expect("zero-vol FD Greeks should not fail");
        let greeks = OptionGreeks {
            vega: res.get_measures().get(&MetricId::Vega).copied(),
            vanna: res.get_measures().get(&MetricId::Vanna).copied(),
            volga: res.get_measures().get(&MetricId::Volga).copied(),
            ..OptionGreeks::default()
        };
        assert!(greeks.vega.is_some_and(f64::is_finite));
        assert!(greeks.vanna.is_some_and(f64::is_finite));
        assert!(greeks.volga.is_some_and(f64::is_finite));
    }

    #[test]
    fn cashflow_schedule_emits_deferred_at_expiry_rebate_and_rejects_contingent() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;

        let market = MarketContext::new();
        let mut opt = FxBarrierOption::example().expect("example");
        opt.barrier_type = BarrierType::UpAndOut;
        opt.rebate = Some(Money::from((5_000_i64, Currency::USD)));
        opt.rebate_timing = Some(finstack_quant_core::types::PayoutTiming::AtExpiry);
        opt.observed_barrier_breached = None;
        let live_date = opt.expiry - time::Duration::days(30);
        // Contingent without observation must error.
        assert!(opt.raw_cashflow_schedule(&market, live_date).is_err());

        // Confirmed knockout with deferred AtExpiry rebate emits DerivativeSettlement.
        opt.observed_barrier_breached = Some(true);
        let sched = opt
            .raw_cashflow_schedule(&market, live_date)
            .expect("deferred rebate schedule");
        assert_eq!(sched.get_flows().len(), 1);
        assert_eq!(
            sched.get_flows()[0].get_kind(),
            CFKind::DerivativeSettlement
        );
        assert_eq!(
            sched.get_flows()[0].get_amount(),
            Money::from((5_000_i64, Currency::USD))
        );

        // Inactive knock-in at expiry emits deferred AtExpiry rebate.
        opt.barrier_type = BarrierType::UpAndIn;
        opt.observed_barrier_breached = Some(false);
        let ki_sched = opt
            .raw_cashflow_schedule(&market, opt.expiry)
            .expect("inactive KI rebate");
        assert_eq!(ki_sched.get_flows().len(), 1);
        assert_eq!(
            ki_sched.get_flows()[0].get_kind(),
            CFKind::DerivativeSettlement
        );

        // Post-expiry settled.
        let post = opt
            .raw_cashflow_schedule(&market, opt.expiry + time::Duration::days(1))
            .expect("post expiry");
        assert!(post.get_flows().is_empty());
    }
}
