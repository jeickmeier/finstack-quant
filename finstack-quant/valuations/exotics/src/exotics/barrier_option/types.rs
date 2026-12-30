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
    /// only determined at expiry, so it must be `at_expiry`; `at_hit` is
    /// rejected. The analytical pricer values at-hit knock-out rebates via
    /// the discounted first-passage closed form; Monte Carlo applies at-hit
    /// timing via `with_rebate_at_hit`.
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
    /// Processed monitoring history before the current spot observation.
    ///
    /// A recorded hit activates a knock-in or ends a knock-out. The latter
    /// assumes any at-hit rebate has settled. An unpaid at-hit receivable
    /// must be tracked separately. An at-expiry rebate remains due.
    /// Supply history after a past discrete observation and at expiry.
    /// Continuous monitoring has no start date on this contract. Supply
    /// known history explicitly for a seasoned continuous position.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_barrier_breached: Option<bool>,
    /// Number of underlying units the option is written on; PV and Greeks scale linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Contractual monitoring: continuous or an explicit, strictly increasing
    /// set of observation dates no later than expiry. Discrete pricing does not
    /// interpolate hits between those dates.
    #[builder(default)]
    #[serde(default)]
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
        if let Monitoring::Discrete { observation_dates } = &self.monitoring
            && observation_dates.iter().any(|date| *date < as_of)
            && self.observed_barrier_breached.is_none()
        {
            return Err(finstack_quant_core::Error::Validation(
                "BarrierOption requires observed_barrier_breached for past observation dates"
                    .to_string(),
            ));
        }
        Ok(())
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for BarrierOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::BarrierOption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;
        // Strike and barrier must satisfy the closed-form model domain
        // (`validate_barrier_inputs` rejects non-positive values with a NaN
        // sentinel); rejecting them here surfaces a `Validation` error at the
        // instrument boundary instead of panicking inside `Money::new`.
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
        let monitored = expires
            || matches!(
                &self.monitoring,
                Monitoring::Discrete { observation_dates }
                    if observation_dates.iter().any(|date| *date < rolled_date)
            );
        let state_known = self.observed_barrier_breached.is_some();
        // An expiry fixing on the instrument is dated after this opening.
        let fixes_expiry = expires && self.expiry_fixing.is_some();
        if (!monitored || state_known) && !fixes_expiry {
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
        if !state_known {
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

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    BarrierOption,
    finstack_quant_cashflows::builder::CashflowRepresentation::Placeholder
);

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
