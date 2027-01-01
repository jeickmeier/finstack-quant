//! Lookback option instrument definition.
//!
//! # Monitoring Convention
//!
//! **Important**: This implementation uses **continuous monitoring** formulas
//! (Goldman-Sosin-Gatto closed-form solutions). Real-world lookback options are
//! typically monitored discretely (e.g., daily closes), which affects pricing.
//!
//! ## Continuous vs Discrete Monitoring
//!
//! | Aspect | Continuous | Discrete |
//! |--------|------------|----------|
//! | Monitoring | Every instant | At specific times (e.g., daily) |
//! | Pricing | Analytical formulas | Monte Carlo or numerical |
//! | Value | Higher (more observations) | Lower (fewer opportunities) |
//! | Greeks | Closed-form | Numerical |
//!
//! ## Discrete Monitoring Adjustment
//!
//! For daily-monitored lookbacks, the continuous price can be adjusted using
//! the Broadie-Glasserman-Kou correction factor:
//!
//! ```text
//! M_discrete ≈ M_continuous × exp(0.5826 × σ × √Δt)  [for max]
//! m_discrete ≈ m_continuous × exp(-0.5826 × σ × √Δt) [for min]
//! ```
//!
//! where:
//! - `σ` = volatility
//! - `Δt` = monitoring interval (e.g., 1/252 for daily)
//! - `0.5826 = -ζ(1/2)/√(2π)` (Riemann zeta constant)
//!
//! ## Production Recommendation
//!
//! Discretely-monitored lookbacks set `monitoring` to
//! `Monitoring::Discrete { observation_dates }`. They are priced by Monte
//! Carlo, which observes the extremum only on those contractual dates, rather
//! than by the continuous analytical formulas.
//!
//! # References
//!
//! - Goldman, M. B., Sosin, H. B., & Gatto, M. A. (1979). "Path Dependent Options."
//! - Broadie, M., Glasserman, P., & Kou, S. G. (1997). "A Continuity Correction
//!   for Discrete Barrier Options." `docs/REFERENCES.md#glasserman-2004-monte-carlo` `docs/REFERENCES.md#broadie-glasserman-kou-1997`

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::scalars::SeriesAuthority;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{Monitoring, PaymentDisposition, Position};

/// Financing carry policy for constant-coefficient continuous analytical lookback pricing.
pub use crate::exotics::barrier_option::FlatCarryPolicy;

/// Lookback option type.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LookbackType {
    /// Fixed strike lookback: payoff depends on max/min relative to fixed strike
    FixedStrike,
    /// Floating strike lookback: strike is determined by path extremum
    FloatingStrike,
}

/// Lookback option instrument.
///
/// # Monitoring Convention
///
/// This instrument uses **continuous monitoring** for analytical pricing. Real-world
/// lookback options are typically monitored discretely (daily closes). The continuous
/// formulas provide an upper bound; for accurate discrete pricing, use Monte Carlo.
///
/// See module-level documentation for details on discrete monitoring adjustments.
///
/// # Observed Extrema
///
/// For seasoned options (where some monitoring has already occurred), provide:
/// - `observed_min`: Minimum spot observed so far (for floating calls / fixed puts)
/// - `observed_max`: Maximum spot observed so far (for floating puts / fixed calls)
///
/// Without elapsed history, continuous pricing requires `monitoring_start`
/// equal to the valuation date. Discrete eligibility comes from the schedule.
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
pub struct LookbackOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying asset ticker symbol
    pub underlying_ticker: String,
    /// Strike price (None for floating strike lookbacks)
    pub strike: Option<f64>, // None for floating strike
    /// Option type (call or put)
    pub option_type: OptionType,
    /// Holder position direction (`long` receives the payoff; `short` pays it).
    pub position: Position,
    /// Lookback type (fixed or floating strike)
    pub lookback_type: LookbackType,
    /// Option expiry (determination) date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional contractual cash payment date (must be on or after `expiry`; defaults to `expiry`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Settlement disposition for the terminal cash claim. Required on and after the payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Publication authority and adjustment basis for `observed_min`, `observed_max`,
    /// and `expiry_fixing`. Required whenever observations have elapsed or recorded values are set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_authority: Option<SeriesAuthority>,
    /// Financing carry policy for `LookbackOptionAnalyticalPricer` (defaults to `exact_constant`,
    /// requiring explicit `terminal_matched_proxy` election on non-flat curves).
    #[builder(default)]
    #[serde(default)]
    pub flat_carry_policy: FlatCarryPolicy,
    /// Terminal underlying fixing observed at expiry, in the same quote units
    /// as `strike`.
    ///
    /// Required when valuing after expiry so the realized payoff cannot move
    /// with a later market spot snapshot. At expiry itself, the current market
    /// spot is treated as the terminal fixing when this field is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiry_fixing: Option<f64>,
    /// Number of underlying units the option is written on; PV and Greeks scale linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Spot price identifier
    pub spot_id: PriceId,
    /// Volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID
    pub div_yield_id: Option<PriceId>,
    /// Contractual monitoring of the path extremum.
    ///
    /// `continuous` prices with the Goldman-Sosin-Gatto closed form.
    /// `discrete` observes the extremum only on the strictly increasing
    /// `observation_dates` (no later than expiry) and prices by Monte Carlo.
    pub monitoring: Monitoring,
    /// Date of the first continuous observation. An absent date requires
    /// an observed prior extremum. Discrete monitoring uses its own schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub monitoring_start: Option<Date>,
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
    /// Observed minimum underlying level since inception, in the same quote
    /// units as `strike` (required for Floating Call / Fixed Put once seasoned).
    pub observed_min: Option<f64>,
    /// Observed maximum underlying level since inception, in the same quote
    /// units as `strike` (required for Floating Put / Fixed Call once seasoned).
    pub observed_max: Option<f64>,
    /// Attributes for scenario selection and grouping
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(LookbackOption);

impl LookbackOption {
    /// Effective contractual cash payment date (`payment_date` if set, else `expiry`).
    #[must_use]
    pub fn effective_payment_date(&self) -> Date {
        self.payment_date.unwrap_or(self.expiry)
    }

    /// Create a canonical example lookback option (fixed strike call).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use time::macros::date;
        LookbackOption::builder()
            .id(InstrumentId::new("LOOKBACK-SPX-FIXED-CALL"))
            .underlying_ticker("SPX".to_string())
            .strike_opt(Some(4500.0))
            .option_type(finstack_quant_models::types::OptionType::Call)
            .position(Position::Long)
            .lookback_type(LookbackType::FixedStrike)
            .expiry(date!(2024 - 12 - 20))
            .fixing_authority_opt(Some(SeriesAuthority {
                source: "official".into(),
                version: "final".into(),
                basis: "close".into(),
            }))
            .monitoring_start_opt(Some(date!(2023 - 12 - 28)))
            .expiry_fixing_opt(None)
            .quantity(100_000.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .monitoring(Monitoring::Continuous)
            .observed_min_opt(None)
            .observed_max_opt(None)
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for LookbackOption {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status == Some(PaymentDisposition::Pending)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::LookbackOption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation;

        if self.underlying_ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "LookbackOption requires a non-empty underlying_ticker".to_string(),
            ));
        }
        validation::validate_f64_positive(self.quantity, "LookbackOption quantity")?;
        match self.lookback_type {
            LookbackType::FixedStrike => match self.strike {
                Some(strike) => validation::validate_f64_positive(strike, "LookbackOption strike")?,
                None => {
                    return Err(finstack_quant_core::Error::Validation(
                        "LookbackOption FixedStrike requires a positive strike".to_string(),
                    ));
                }
            },
            LookbackType::FloatingStrike => {
                if self.strike.is_some() {
                    return Err(finstack_quant_core::Error::Validation(
                        "LookbackOption FloatingStrike cannot specify a strike".to_string(),
                    ));
                }
            }
        }
        if self.monitoring_start.is_some_and(|d| d > self.expiry) {
            return Err(finstack_quant_core::Error::Validation(
                "lookback monitoring_start is after expiry".into(),
            ));
        }
        if let Some(observed_min) = self.observed_min {
            validation::validate_f64_positive(observed_min, "LookbackOption observed_min")?;
        }
        if let Some(observed_max) = self.observed_max {
            validation::validate_f64_positive(observed_max, "LookbackOption observed_max")?;
        }
        if let (Some(observed_min), Some(observed_max)) = (self.observed_min, self.observed_max)
            && observed_min > observed_max
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LookbackOption observed_min ({observed_min}) must not exceed observed_max ({observed_max})"
            )));
        }
        if let Monitoring::Discrete { observation_dates } = &self.monitoring {
            validation::require_with(!observation_dates.is_empty(), || {
                "LookbackOption monitoring.observation_dates must not be empty".to_string()
            })?;
            validation::validate_sorted_strict(
                observation_dates,
                "LookbackOption monitoring.observation_dates",
            )?;
            validation::require_with(
                observation_dates.iter().all(|date| *date <= self.expiry),
                || {
                    "LookbackOption monitoring.observation_dates must not be after expiry"
                        .to_string()
                },
            )?;
        }
        if let Some(fixing) = self.expiry_fixing {
            validation::validate_f64_positive(fixing, "LookbackOption expiry_fixing")?;
        }
        if let Some(payment_date) = self.payment_date
            && payment_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' payment_date ({payment_date}) must be on or after expiry ({})",
                self.id, self.expiry
            )));
        }
        if let Some(authority) = &self.fixing_authority {
            authority.validate()?;
        } else if self.observed_min.is_some()
            || self.observed_max.is_some()
            || self.expiry_fixing.is_some()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' supplies recorded extrema or expiry_fixing without fixing_authority provenance",
                self.id
            )));
        }
        Ok(())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM
        } else {
            finstack_quant_valuations_core::pricer::ModelKey::LookbackBSContinuous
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
        crate::exotics::lookback_option::pricer::LookbackOptionMcPricer::new().paired_spot_greek(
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
                self.strike,
            ),
        );
        if let Some(dividend_yield) = &self.div_yield_id {
            deps.add_market_scalar_id(dividend_yield.as_str());
        }
        Ok(deps)
    }

    /// Compute the present value with explicit monitoring semantics.
    ///
    /// Dispatch rules:
    /// - `monitoring = continuous` -> analytical continuous-monitoring pricer
    /// - `monitoring = discrete` -> MC pricer observing only the contractual dates
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            use crate::exotics::lookback_option::pricer::LookbackOptionMcPricer;
            return Ok(LookbackOptionMcPricer::new()
                .price_internal(self, market, as_of)?
                .0);
        }

        use crate::exotics::lookback_option::pricer::LookbackOptionAnalyticalPricer;
        use finstack_quant_valuations_core::pricer::Pricer;

        let pricer = LookbackOptionAnalyticalPricer;
        let result = pricer.price_dyn(self, market, as_of)?;
        Ok(result.value)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::exotics::lookback_option::pricer::{
            LookbackOptionAnalyticalPricer, LookbackOptionMcPricer,
        };
        use finstack_quant_valuations_core::pricer::Pricer;

        if matches!(self.monitoring, Monitoring::Discrete { .. }) {
            return Ok(
                LookbackOptionMcPricer::new().price_raw_with_currency_dyn(self, market, as_of)?
            );
        }

        Ok(LookbackOptionAnalyticalPricer.price_raw_with_currency_dyn(self, market, as_of)?)
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(Some(self.effective_payment_date()))
    }

    /// Record the held `as_of` spot as the running extremum when theta rolls
    /// across expiry or a discrete observation date without an existing extremum.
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
        let known = market.get_information_date(as_of);
        super::pricer::require_observed_extremum_at(self, known)?;
        let needs_roll_extremum = as_of < self.expiry
            && match &self.monitoring {
                Monitoring::Continuous => rolled_date > as_of,
                Monitoring::Discrete { observation_dates } => observation_dates
                    .iter()
                    .any(|date| *date >= as_of && *date < rolled_date),
            };
        let crosses_expiry = as_of < self.expiry && rolled_date >= self.expiry;
        let next_payment_status =
            if rolled_date > due || (rolled_date == due && self.payment_status.is_none()) {
                Some(PaymentDisposition::Discharged)
            } else {
                self.payment_status
            };
        let status_changed = next_payment_status != self.payment_status;
        if !needs_roll_extremum && !crosses_expiry && !status_changed {
            return Ok(None);
        }
        let mut observed = self.clone();
        if needs_roll_extremum || crosses_expiry {
            let spot = crate::exotics::bs_gbm::resolve_positive_spot(
                market,
                &self.spot_id,
                self.currency,
                "LookbackOption",
            )?;
            if needs_roll_extremum && super::pricer::tracks_max(self) {
                observed.observed_max = Some(self.observed_max.map_or(spot, |prev| prev.max(spot)));
            } else if needs_roll_extremum {
                observed.observed_min = Some(self.observed_min.map_or(spot, |prev| prev.min(spot)));
            }
            if crosses_expiry {
                observed.expiry_fixing = Some(spot);
            }
            if observed.fixing_authority.is_none() {
                observed.fixing_authority = Some(SeriesAuthority {
                    source: "theta_held_spot".into(),
                    version: "hypothetical".into(),
                    basis: "spot".into(),
                });
            }
        }
        observed.payment_status = next_payment_status;
        let changed = observed.observed_max != self.observed_max
            || observed.observed_min != self.observed_min
            || observed.expiry_fixing != self.expiry_fixing
            || observed.payment_status != self.payment_status
            || observed.fixing_authority != self.fixing_authority;
        Ok(changed.then(|| {
            Box::new(observed) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    fn has_settlement_record(&self) -> bool {
        self.expiry_fixing.is_some()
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

impl finstack_quant_cashflows::CashflowScheduleSource for LookbackOption {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams, SettlementSource};

        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(self)?;
        let due = self.effective_payment_date();
        if !PaymentDisposition::payable(self.payment_status, due, as_of)? {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let known = market.get_information_date(as_of);
        if !super::pricer::is_payoff_determined(self, known) {
            return Err(finstack_quant_core::Error::Validation(
                "LookbackOption complete contractual cashflow schedule is unavailable while observations or terminal fixing remain"
                    .into(),
            ));
        }
        super::pricer::require_observed_extremum_at(self, known)?;
        let unit = super::pricer::completed_payoff(self, market, as_of, known)?;
        if unit == 0.0 {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let authority = self.fixing_authority.clone().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "LookbackOption '{}' requires fixing_authority provenance to export settlement",
                self.id
            ))
        })?;
        let mut row = CashFlowParams::new(
            due,
            None,
            finstack_quant_core::money::Money::from_model_value(
                unit * self.quantity * self.position.sign(),
                self.currency,
            )?,
            CFKind::DerivativeSettlement,
            0.0,
            None,
        );
        row.settlement_source = Some(Box::new(SettlementSource {
            id: self.id.as_str().to_owned(),
            authority,
            cutoff: known,
        }));
        CashFlowSchedule::from_flows(
            vec![row.build()?],
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}
