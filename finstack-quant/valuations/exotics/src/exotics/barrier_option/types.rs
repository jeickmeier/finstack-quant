//! Barrier option instrument definition.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Monitoring;

use finstack_quant_core::types::{BarrierType, PayoutTiming};

/// Barrier option with a total trade rebate and explicit contractual monitoring.
/// Continuous monitoring uses closed-form pricing by default. Discrete monitoring
/// observes only the supplied dates and uses Monte Carlo by default.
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
pub struct BarrierOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying asset ticker symbol
    pub underlying_ticker: String,
    /// Strike price
    pub strike: f64,
    /// Barrier level: the absolute underlying price that triggers the
    /// knock-in/out, in the same quote units as `strike`.
    pub barrier: f64,
    /// Total contractual trade rebate in the payoff currency, independent of
    /// notional. Knock-outs pay on a hit according to `rebate_timing`;
    /// knock-ins pay at expiry only if no hit occurred.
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
    /// Option type (call or put)
    pub option_type: OptionType,
    /// Barrier type (up/down, in/out)
    pub barrier_type: BarrierType,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Terminal underlying fixing observed at expiry, in the same quote units
    /// as `strike`.
    ///
    /// Required when valuing after expiry so the realized intrinsic value is
    /// invariant to later market spot updates. At expiry, the current market
    /// spot is used when this field is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiry_fixing: Option<f64>,
    /// First eligible continuous observation date. An absent date requires
    /// prior state evidence. Discrete eligibility follows the schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub monitoring_start_date: Option<Date>,
    /// Processed breach history. A prior hit does not establish payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_barrier_breached: Option<bool>,
    /// Dated evidence for nonzero at-hit cash earned by an observed hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_hit_payment: Option<finstack_quant_valuations_core::instruments::AtHitPayment>,
    /// Number of underlying units the option is written on; PV and Greeks scale linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Contractual monitoring: continuous or an explicit, strictly increasing
    /// set of observation dates no later than expiry. Discrete pricing does not
    /// interpolate hits between those dates.
    pub monitoring: Monitoring,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Spot price identifier
    pub spot_id: PriceId,
    /// Volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID
    pub div_yield_id: Option<PriceId>,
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

finstack_quant_valuations_core::validate_on_deserialize!(BarrierOption);

impl BarrierOption {
    /// Create a canonical example barrier option (up-and-out call).
    ///
    /// Uses continuous contractual monitoring by default.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use time::macros::date;
        BarrierOption::builder()
            .id(InstrumentId::new("BAR-SPX-UO-CALL"))
            .underlying_ticker("SPX".to_string())
            .strike(4500.0)
            .barrier(5000.0)
            .rebate(Money::from((50_i64, Currency::USD)))
            .rebate_timing(PayoutTiming::AtHit)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .barrier_type(BarrierType::UpAndOut)
            .expiry(date!(2024 - 12 - 20))
            .monitoring_start_date_opt(Some(date!(2023 - 12 - 28)))
            .expiry_fixing_opt(None)
            .observed_barrier_breached_opt(None)
            .quantity(100_000.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .monitoring(Monitoring::Continuous)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
    }

    pub(crate) fn validate_monitoring_state(&self, as_of: Date) -> finstack_quant_core::Result<()> {
        use finstack_quant_valuations_core::instruments::Instrument;
        self.validate_invariants()?;
        let elapsed = match &self.monitoring {
            Monitoring::Continuous => self.monitoring_start_date.is_none_or(|start| as_of > start),
            Monitoring::Discrete { observation_dates } => {
                observation_dates.iter().any(|date| *date < as_of)
            }
        };
        if elapsed && self.observed_barrier_breached.is_none() {
            return Err(finstack_quant_core::Error::Validation("BarrierOption requires observed_barrier_breached for past observation dates or a continuous monitoring_start_date".into()));
        }
        if self.observed_barrier_breached == Some(true)
            && match &self.monitoring {
                Monitoring::Continuous => self
                    .monitoring_start_date
                    .is_some_and(|start| start > as_of),
                Monitoring::Discrete { observation_dates } => {
                    !observation_dates.iter().any(|d| *d <= as_of)
                }
            }
        {
            return Err(finstack_quant_core::Error::Validation(
                "barrier hit before monitoring start".into(),
            ));
        }
        Ok(())
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for BarrierOption {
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
            self.validate_monitoring_state(as_of)?;
            return payment.outstanding_date(as_of);
        }
        Ok(Some(self.expiry))
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::BarrierOption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;
        // Validate contractual levels even when known cash needs no live model.
        validation::validate_f64_positive(self.strike, "BarrierOption strike")?;
        validation::validate_f64_positive(self.quantity, "BarrierOption quantity")?;
        validation::validate_f64_positive(self.barrier, "BarrierOption barrier")?;
        if let Some(rebate) = self.rebate {
            if rebate.currency() != self.currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.currency,
                    actual: rebate.currency(),
                });
            }
            // A zero rebate is economically identical to `None` and stays
            // accepted; only negative or non-finite amounts are rejected.
            validation::validate_f64_non_negative(rebate.amount(), "BarrierOption rebate")?;
        }
        finstack_quant_models::closed_form::validate_rebate_timing(
            "BarrierOption",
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
        if self.monitoring_start_date.is_some_and(|d| d > self.expiry) {
            return Err(finstack_quant_core::Error::Validation(
                "BarrierOption monitoring_start_date after expiry".into(),
            ));
        }
        if let Monitoring::Discrete { observation_dates } = &self.monitoring {
            validation::require_with(!observation_dates.is_empty(), || {
                "BarrierOption discrete monitoring requires observation_dates".to_string()
            })?;
            validation::validate_sorted_strict(
                observation_dates,
                "BarrierOption observation_dates",
            )?;
            validation::require_with(
                observation_dates.iter().all(|date| *date <= self.expiry),
                || "BarrierOption observation_dates must not be after expiry".to_string(),
            )?;
        }
        if let Some(fixing) = self.expiry_fixing {
            validation::validate_f64_positive(fixing, "BarrierOption expiry_fixing")?;
        }
        Ok(())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM
        } else {
            finstack_quant_valuations_core::pricer::ModelKey::BarrierBSContinuous
        }
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_market_scalar_id(self.spot_id.as_str());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                Some(self.spot_id.clone()),
                Some(self.strike),
            ),
        );
        if let Some(dividend_yield) = &self.div_yield_id {
            deps.add_market_scalar_id(dividend_yield.as_str());
        }
        Ok(deps)
    }

    /// Compute the present value with explicit monitoring semantics.
    ///
    /// Continuous monitoring selects analytical pricing; discrete dates select
    /// the GBM Monte Carlo engine on the contract's exact observation dates.
    /// Rebate Money is the total trade payment, discounted according to its
    /// contractual payment timing.
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            use crate::exotics::barrier_option::pricer::BarrierOptionMcPricer;
            return Ok(BarrierOptionMcPricer::new()
                .price_internal(self, market, as_of)?
                .0);
        }

        use crate::exotics::barrier_option::pricer::BarrierOptionAnalyticalPricer;
        use finstack_quant_valuations_core::pricer::Pricer;

        let pricer = BarrierOptionAnalyticalPricer;
        let result = pricer.price_dyn(self, market, as_of)?;
        Ok(result.value)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::exotics::barrier_option::pricer::{
            BarrierOptionAnalyticalPricer, BarrierOptionMcPricer,
        };
        use finstack_quant_valuations_core::pricer::Pricer;

        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            return Ok(
                BarrierOptionMcPricer::new().price_raw_with_currency_dyn(self, market, as_of)?
            );
        }

        Ok(BarrierOptionAnalyticalPricer.price_raw_with_currency_dyn(self, market, as_of)?)
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    /// Roll the observed barrier state with spot held at its `as_of` level.
    ///
    /// State is recorded when the rolled pricing needs it: a discrete
    /// observation date before `rolled_date`, or a roll to expiry. When no
    /// state is recorded, the copy records the barrier as breached exactly
    /// when the `as_of` spot is at or beyond it. Before expiry, continuous
    /// monitoring needs no recorded state: the pricer reads a breach from the
    /// held spot itself, as it does at `as_of`. A roll to expiry fixes there at
    /// the held spot, also when the instrument records the later expiry fixing.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the `spot_id` level held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at, capped at expiry.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if as_of >= self.expiry {
            return Ok(None);
        }
        let expires = rolled_date >= self.expiry;
        self.validate_monitoring_state(as_of)?;
        let monitored = match &self.monitoring {
            Monitoring::Continuous => self
                .monitoring_start_date
                .is_none_or(|d| d < rolled_date || (expires && d == self.expiry)),
            Monitoring::Discrete { observation_dates } => observation_dates
                .iter()
                .any(|&d| d >= as_of && (d < rolled_date || (expires && d == self.expiry))),
        };
        let state_known = self.observed_barrier_breached == Some(true);
        if (!monitored || state_known) && !expires {
            return Ok(None);
        }
        let spot = crate::exotics::bs_gbm::resolve_positive_spot(
            market,
            &self.spot_id,
            self.currency,
            "BarrierOption",
        )?;
        let breached = if self.barrier_type.is_up() {
            spot >= self.barrier
        } else {
            spot <= self.barrier
        };
        let mut observed = self.clone();
        if monitored && !state_known {
            observed.observed_barrier_breached = Some(breached);
        }
        if expires {
            observed.expiry_fixing = Some(spot);
        }
        Ok(Some(Box::new(observed)))
    }

    fn has_settlement_record(&self) -> bool {
        let knocked_out =
            self.barrier_type.is_knock_out() && self.observed_barrier_breached == Some(true);
        knocked_out || (self.observed_barrier_breached.is_some() && self.expiry_fixing.is_some())
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for BarrierOption {
    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        self.validate_monitoring_state(as_of)?;
        if let Some((payment, cash)) = self.at_hit_payment.zip(self.rebate) {
            return payment.schedule(cash, as_of);
        }
        let known_knockout =
            self.observed_barrier_breached == Some(true) && self.barrier_type.is_knock_out();
        let inactive_knockin = (as_of >= self.expiry || self.monitoring.closed_before(as_of))
            && self.observed_barrier_breached == Some(false)
            && self.barrier_type.is_knock_in();
        if known_knockout || inactive_knockin {
            if as_of > self.expiry {
                return CashFlowSchedule::from_flows(
                    Vec::new(),
                    None,
                    CashFlowMeta::new(CashflowRepresentation::NoResidual),
                );
            }
            let Some(rebate) = self.rebate else {
                return CashFlowSchedule::from_flows(
                    Vec::new(),
                    None,
                    CashFlowMeta::new(CashflowRepresentation::NoResidual),
                );
            };
            if rebate.amount() == 0.0 {
                return CashFlowSchedule::from_flows(
                    Vec::new(),
                    None,
                    CashFlowMeta::new(CashflowRepresentation::NoResidual),
                );
            }
            if self.rebate_timing == Some(finstack_quant_core::types::PayoutTiming::AtExpiry) {
                return CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            self.expiry,
                            None,
                            rebate,
                            CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    ],
                    None,
                    CashFlowMeta::new(CashflowRepresentation::Contractual),
                );
            }
        }
        Err(finstack_quant_core::Error::Validation(
            "BarrierOption cashflow schedule requires a recorded at-hit settlement".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;

    #[test]
    fn rebate_timing_is_required_with_a_rebate_and_rejects_knock_in_at_hit() {
        use finstack_quant_core::types::{BarrierType, PayoutTiming};
        use finstack_quant_valuations_core::instruments::Instrument;

        let base = super::BarrierOption::example().expect("example");
        base.validate_invariants().expect("example is valid");

        let mut missing = base.clone();
        missing.rebate_timing = None;
        assert!(missing.validate_invariants().is_err());

        let mut orphan = base.clone();
        orphan.rebate = None;
        assert!(orphan.validate_invariants().is_err());

        let mut knock_in = base.clone();
        knock_in.barrier_type = BarrierType::DownAndIn;
        assert!(
            knock_in.validate_invariants().is_err(),
            "knock-in at_hit is rejected"
        );
        knock_in.rebate_timing = Some(PayoutTiming::AtExpiry);
        knock_in
            .validate_invariants()
            .expect("knock-in at_expiry is valid");

        let mut json = serde_json::to_value(&base).expect("serialize");
        json.as_object_mut()
            .expect("object")
            .remove("rebate_timing");
        assert!(serde_json::from_value::<super::BarrierOption>(json).is_err());
    }

    #[test]
    fn expired_barrier_requires_observed_state() {
        let mut option = super::BarrierOption::example().expect("BarrierOption example is valid");
        option.monitoring = super::Monitoring::Continuous;
        option.observed_barrier_breached = None;
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(option.expiry)
                    .knots([(0.0, 1.0), (1.0, 1.0)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve")
            .insert_surface(
                VolSurface::from_grid(
                    "SPX-VOL",
                    &[0.01, 1.0],
                    &[4000.0, 6000.0],
                    &[0.2, 0.2, 0.2, 0.2],
                    VolGridOpts {
                        secondary_axis: VolSurfaceAxis::Strike,
                        quote_type: VolQuoteType::BlackLognormal,
                        interpolation_mode: VolInterpolationMode::Vol,
                    },
                    None,
                )
                .expect("surface"),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(0.0).expect("valid scalar"),
            )
            .insert_price(
                "SPX-SPOT",
                MarketScalar::price(Money::from((5100_i64, Currency::USD))),
            );

        let err = finstack_quant_valuations_core::instruments::Instrument::value(
            &option,
            &market,
            option.expiry,
        )
        .expect_err("expired barrier should require observed barrier state");
        assert!(
            format!("{err}").contains("observed_barrier_breached"),
            "unexpected error: {err}"
        );
    }
}
