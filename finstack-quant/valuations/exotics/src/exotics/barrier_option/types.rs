//! Barrier option instrument definition.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{
    AtHitPayment, Monitoring, PaymentDisposition, Position,
};

use finstack_quant_core::types::{BarrierType, PayoutTiming};

/// Financing carry policy for constant-coefficient analytical and PDE barrier pricing.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FlatCarryPolicy {
    /// Require the discount curve to have a constant continuously-compounded carry
    /// rate on the model clock over `[as_of, expiry]` (reject non-flat term structures).
    #[default]
    ExactConstant,
    /// Explicitly elect the terminal-matched flat rate proxy `r_eff = -ln(DF(as_of, expiry)) / t`
    /// when pricing with constant-coefficient formulas or PDE on a non-flat term structure.
    TerminalMatchedProxy,
}

/// Explicit caller-supplied mesh, truncation, and work-limit controls for 1D log-spot
/// barrier PDE pricing (`VALUATIONS-FX-AND-EXOTICS-ASSET-BARRIER` #5).
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct BarrierPdeConfig {
    /// Minimum number of spatial log-spot nodes (must be `>= 5`).
    pub space_points: usize,
    /// Number of base time steps across `[0, maturity]` (must be `>= 4`).
    pub time_steps: usize,
    /// Number of diffusion standard deviations (`σ√T`) sizing the remote spatial boundary (`> 0`).
    pub truncation_std_devs: f64,
    /// Minimum half-width in log-spot units for the truncation boundary (`> 0`).
    pub min_truncation_half_width: f64,
    /// Sinh grid concentration intensity around the strike or barrier (`> 0`).
    pub grid_concentration: f64,
    /// Hard upper bound on grid-point × time-step updates (`nodes * total_steps`) per solve (`> 0`).
    pub max_grid_work: usize,
}

impl BarrierPdeConfig {
    /// Validate that mesh sizes, truncation parameters, concentration, and work limit are admissible.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;
        validation::require_with(self.space_points >= 5, || {
            format!(
                "BarrierPdeConfig space_points must be at least 5, got {}",
                self.space_points
            )
        })?;
        validation::require_with(self.time_steps >= 4, || {
            format!(
                "BarrierPdeConfig time_steps must be at least 4, got {}",
                self.time_steps
            )
        })?;
        validation::validate_f64_positive(
            self.truncation_std_devs,
            "BarrierPdeConfig truncation_std_devs",
        )?;
        validation::validate_f64_positive(
            self.min_truncation_half_width,
            "BarrierPdeConfig min_truncation_half_width",
        )?;
        validation::validate_f64_positive(
            self.grid_concentration,
            "BarrierPdeConfig grid_concentration",
        )?;
        validation::require_with(self.max_grid_work > 0, || {
            "BarrierPdeConfig max_grid_work must be positive".to_string()
        })?;
        Ok(())
    }
}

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
    /// Holder position direction (`long` receives option/rebate cash; `short` pays it).
    pub position: Position,
    /// Barrier type (up/down, in/out)
    pub barrier_type: BarrierType,
    /// Option expiry (determination) date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional contractual cash payment date for earned intrinsic and deferred (`at_expiry`) rebates
    /// (must be on or after `expiry`; defaults to `expiry`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Settlement disposition for deferred (`at_expiry`) intrinsic or rebate claims.
    /// Required on and after the contractual payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Financing carry policy for constant-coefficient analytical and PDE pricing
    /// (defaults to `exact_constant`, requiring explicit `terminal_matched_proxy` on non-flat curves).
    #[builder(default)]
    #[serde(default)]
    pub flat_carry_policy: FlatCarryPolicy,
    /// Explicit caller-supplied PDE mesh, truncation, and work controls required when pricing
    /// with `ModelKey::PdeCrankNicolson1D` via the registry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pde_config: Option<BarrierPdeConfig>,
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
    /// Effective contractual cash payment date for earned intrinsic and deferred rebates
    /// (`payment_date` if set, else `expiry`).
    #[must_use]
    pub fn effective_payment_date(&self) -> Date {
        self.payment_date.unwrap_or(self.expiry)
    }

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
            .position(Position::Long)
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
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.at_hit_payment
            .is_some_and(|payment| matches!(payment, AtHitPayment::Unpaid { .. }))
            || self.payment_status == Some(PaymentDisposition::Pending)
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
        Ok(Some(self.effective_payment_date()))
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
        if let Some(payment_date) = self.payment_date
            && payment_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BarrierOption '{}' payment_date ({payment_date}) must be on or after expiry ({})",
                self.id, self.expiry
            )));
        }
        if let Some(pde_config) = self.pde_config {
            pde_config.validate()?;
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

    fn paired_mc_spot_greek(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>,
    > {
        if model != finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM {
            return Ok(None);
        }
        crate::exotics::barrier_option::pricer::BarrierOptionMcPricer::new().paired_spot_greek(
            self,
            market,
            as_of,
            bump_fraction,
            unit,
        )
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
        let due = self.effective_payment_date();
        if as_of >= due {
            if rolled_date > due && self.payment_status == Some(PaymentDisposition::Pending) {
                let mut observed = self.clone();
                observed.payment_status = Some(PaymentDisposition::Discharged);
                return Ok(Some(Box::new(observed)));
            }
            return Ok(None);
        }
        let expires = as_of < self.expiry && rolled_date >= self.expiry;
        self.validate_monitoring_state(as_of)?;
        let monitored = as_of < self.expiry
            && match &self.monitoring {
                Monitoring::Continuous => self
                    .monitoring_start_date
                    .is_none_or(|d| d < rolled_date || (expires && d == self.expiry)),
                Monitoring::Discrete { observation_dates } => observation_dates
                    .iter()
                    .any(|&d| d >= as_of && (d < rolled_date || (expires && d == self.expiry))),
            };
        let state_known = self.observed_barrier_breached == Some(true);
        let next_payment_status =
            if rolled_date > due || (rolled_date == due && self.payment_status.is_none()) {
                Some(PaymentDisposition::Discharged)
            } else {
                self.payment_status
            };
        let status_changed = next_payment_status != self.payment_status;
        if (!monitored || state_known) && !expires && !status_changed {
            return Ok(None);
        }
        let mut observed = self.clone();
        if (monitored && !state_known) || expires {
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
            if monitored && !state_known {
                observed.observed_barrier_breached = Some(breached);
            }
            if expires {
                observed.expiry_fixing = Some(spot);
            }
        }
        observed.payment_status = next_payment_status;
        Ok(Some(Box::new(observed)))
    }

    fn has_settlement_record(&self) -> bool {
        let knocked_out =
            self.barrier_type.is_knock_out() && self.observed_barrier_breached == Some(true);
        knocked_out || (self.observed_barrier_breached.is_some() && self.expiry_fixing.is_some())
    }

    fn period_cash_override(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        start: Date,
        end: Date,
        currency: Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        use finstack_quant_valuations_core::metrics::PeriodCash;

        if self.at_hit_payment.is_some() {
            return Ok(None);
        }
        let due = self.effective_payment_date();
        let include_start = self.includes_cashflows_on(start)?;
        let include_end = !self.includes_cashflows_on(end)?;
        let in_window = (due > start || (include_start && due == start))
            && (due < end || (include_end && due == end));
        if !in_window {
            return Ok(Some(PeriodCash::zero(currency)));
        }
        let known = curves
            .get_fixings_known_through()
            .is_some_and(|known| known >= due);
        let mut settled = if due == start {
            self.clone()
        } else if !known {
            match self.theta_observed_state(curves, start, due, self.default_model())? {
                Some(boxed) => boxed
                    .as_any()
                    .downcast_ref::<Self>()
                    .cloned()
                    .unwrap_or_else(|| self.clone()),
                None => self.clone(),
            }
        } else if self.has_settlement_record() {
            self.clone()
        } else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "'{}' settled on {due}, inside the period-cash window {start} to {end}, but it \
                 records no settlement observation; supply the observed settlement, or end one \
                 window and start the next on {due}",
                self.id()
            )));
        };
        if self.payment_status == Some(PaymentDisposition::Discharged) {
            return Ok(Some(PeriodCash::zero(currency)));
        }
        settled.payment_status = Some(PaymentDisposition::Pending);
        let due_market = curves.condition_from(start, due)?;
        let paid = settled.value(&due_market, due)?;
        PeriodCash::paid_on(paid, false, curves, due, currency).map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for BarrierOption {
    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        self.validate_monitoring_state(as_of)?;
        let sign = self.position.sign();
        if let Some((payment, cash)) = self.at_hit_payment.zip(self.rebate) {
            let signed_cash = if sign < 0.0 {
                cash.checked_mul_f64(-1.0)?
            } else {
                cash
            };
            return payment.schedule(signed_cash, as_of);
        }
        let due = self.effective_payment_date();
        let known_knockout =
            self.observed_barrier_breached == Some(true) && self.barrier_type.is_knock_out();
        let inactive_knockin = (as_of >= self.expiry || self.monitoring.closed_before(as_of))
            && self.observed_barrier_breached == Some(false)
            && self.barrier_type.is_knock_in();
        if known_knockout || inactive_knockin {
            if !PaymentDisposition::payable(self.payment_status, due, as_of)? {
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
                let signed_rebate = if sign < 0.0 {
                    rebate.checked_mul_f64(-1.0)?
                } else {
                    rebate
                };
                return CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            due,
                            None,
                            signed_rebate,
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
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        if as_of >= self.expiry {
            if !PaymentDisposition::payable(self.payment_status, due, as_of)? {
                return CashFlowSchedule::from_flows(
                    Vec::new(),
                    None,
                    CashFlowMeta::new(CashflowRepresentation::NoResidual),
                );
            }
            let breached = self.observed_barrier_breached.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Expired barrier option requires `observed_barrier_breached` to export realized payoff"
                        .to_string(),
                )
            })?;
            if breached == self.barrier_type.is_knock_in() {
                let spot = if let Some(fixing) = self.expiry_fixing {
                    fixing
                } else if as_of == self.expiry {
                    super::pricer::resolve_spot(self, curves)?
                } else {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "BarrierOption '{}' requires expiry_fixing when valued after expiry {}",
                        self.id, self.expiry
                    )));
                };
                let intrinsic = self.option_type.intrinsic(spot, self.strike) * self.quantity;
                if intrinsic == 0.0 {
                    return CashFlowSchedule::from_flows(
                        Vec::new(),
                        None,
                        CashFlowMeta::new(CashflowRepresentation::NoResidual),
                    );
                }
                let cash = Money::from_model_value(intrinsic * sign, self.currency)?;
                return CashFlowSchedule::from_flows(
                    vec![
                        CashFlowParams::new(
                            due,
                            None,
                            cash,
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
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        Err(finstack_quant_core::Error::Validation(
            "BarrierOption complete contractual cashflow schedule is unavailable while payoff remains contingent"
                .into(),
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
