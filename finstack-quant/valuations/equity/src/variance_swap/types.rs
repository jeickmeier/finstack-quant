//! Variance swap type definitions.

use finstack_quant_core::{
    Result,
    dates::{BusinessDayConvention, Date, DayCount, Tenor},
    market_data::context::MarketContext,
    math::stats::RealizedVarMethod,
    money::Money,
    types::{CurveId, InstrumentId, PriceId},
};
use time::macros::date;

use super::pricer;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::MarketDependencies;

use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    VariancePayment, VariancePublication, VarianceTheta, validate_ohlc_terms, variance_period_cash,
};

fn default_observation_business_day_convention() -> BusinessDayConvention {
    BusinessDayConvention::Following
}

/// Variance swap instrument.
///
/// A variance swap is a forward contract on realized variance with payoff:
/// ```text
/// Payoff = Notional_variance × (σ²_realized - K²_variance)
/// ```
///
/// # Notional Conventions
///
/// Variance swaps use **variance notional** (in variance units), not vega notional.
/// The notional scales variance expressed in decimal-squared units.
///
/// ## Variance Notional vs Vega Notional
///
/// Traders often quote positions in **vega notional** (sensitivity to 1% vol change).
/// The conversion between notional types is:
///
/// ```text
/// Notional_variance = Notional_vega / (2 × σ_strike × 0.01)
/// ```
///
/// where `σ_strike` is the strike volatility (square root of strike variance).
///
/// ### Example
///
/// For a variance swap with strike vol of 20% (strike variance = 0.04):
/// - Vega notional of $100,000 → Variance notional = $100,000 / (2 × 0.20 × 0.01) = $25,000,000
/// - If realized variance is 0.05 (22.4% vol) vs strike 0.04:
///   - Payoff = $25,000,000 × (0.05 - 0.04) = $250,000
///
/// # Realized Variance Calculation
///
/// Uses **log returns** (not simple returns) per market standard:
/// ```text
/// σ²_realized = (252/N) × Σ [ln(S_i / S_{i-1})]²
/// ```
///
/// where 252 is the standard trading days per year for equity markets.
///
/// # References
///
/// - Demeterfi, K. et al. (1999). "More Than You Ever Wanted to Know About Volatility Swaps." `docs/REFERENCES.md#demeterfi-1999-volatility-swaps`
/// - Carr, P. & Madan, D. (1998). "Towards a Theory of Volatility Trading."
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
pub struct VarianceSwap {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying symbol (equity/index). A label only; market data is read
    /// through `spot_id`, `vol_surface_id` and `div_yield_id`.
    pub underlying_ticker: String,
    /// Market-scalar id (`MarketContext::get_price`) of the underlying spot
    /// level. It is also the default close-price series id.
    pub spot_id: PriceId,
    /// Volatility surface used to replicate the unobserved variance.
    pub vol_surface_id: CurveId,
    /// Optional unitless continuous dividend-yield scalar id (decimal,
    /// 0.02 = 2%). `None` means a zero dividend yield.
    #[serde(default)]
    pub div_yield_id: Option<PriceId>,
    /// Amount in settlement currency per 1.0 of annualized decimal variance.
    pub notional: Money,
    /// Annualized strike variance in squared decimal units. A 20% volatility strike is 0.04.
    pub strike_variance: f64,
    /// Start date of observation period
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Contractual end of the observation period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Contractual payment date on or after the last adjusted observation.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// Official observation authority and dated publication phase. Live pricing
    /// and simulated closes require raw levels. Adjusted histories support
    /// realized statistics and settlement when their basis matches exactly.
    pub publication: VariancePublication,
    /// Evidence of payment or the remaining claim.
    pub payment: VariancePayment,
    /// Observation frequency
    pub observation_frequency: Tenor,
    /// Exchange/fixing calendar used for every realized-variance observation.
    pub observation_calendar_id: finstack_quant_core::types::CalendarId,
    /// Business-day convention applied to observation dates.
    #[serde(default = "default_observation_business_day_convention")]
    #[builder(default = BusinessDayConvention::Following)]
    pub observation_business_day_convention: BusinessDayConvention,
    /// Preserve month-end rolls for month/year observation frequencies.
    #[serde(default)]
    #[builder(default)]
    pub observation_end_of_month: bool,
    /// Contractual estimator for annualized realized variance.
    pub realized_var_method: RealizedVarMethod,
    /// Explicit contractual annualization factor in target samples per year.
    ///
    /// Used directly across holidays, stubs, and partial realization without
    /// deriving a divisor from `observation_frequency`. Must be finite and
    /// positive (for example, `126.0` for two-business-day sampling on a
    /// 252-day convention).
    pub trading_days_per_year: f64,
    /// Series ID for open prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
    #[serde(default)]
    pub open_series_id: Option<String>,
    /// Series ID for high prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
    #[serde(default)]
    pub high_series_id: Option<String>,
    /// Series ID for low prices (required for Parkinson, GarmanKlass, RogersSatchell, YangZhang).
    #[serde(default)]
    pub low_series_id: Option<String>,
    /// Series ID for close prices. Defaults to `spot_id` when absent.
    #[serde(default)]
    pub close_series_id: Option<String>,
    /// Contractual closing fixing immediately before the first Yang–Zhang target bar.
    /// Resolved exactly in the same close series as the target bars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub previous_close_date: Option<Date>,
    /// Pay/receive variance
    pub side: PayReceive,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Day count convention for time calculations
    pub day_count: DayCount,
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
    /// Frozen quote origin and held opening spot for closes crossed on a theta roll.
    #[serde(skip)]
    #[builder(skip)]
    pub(crate) theta_observations: VarianceTheta,
}

finstack_quant_valuations_core::validate_on_deserialize!(VarianceSwap);

impl VarianceSwap {
    // (builder generated by derive)

    fn validate(&self) -> Result<()> {
        self.validated_observation_dates().map(|_| ())
    }

    pub(super) fn validated_observation_dates(&self) -> Result<Vec<Date>> {
        use finstack_quant_core::validation;

        for (label, id) in [
            ("id", self.id.as_str()),
            ("underlying_ticker", self.underlying_ticker.as_str()),
            ("spot_id", self.spot_id.as_str()),
            ("vol_surface_id", self.vol_surface_id.as_str()),
            ("discount_curve_id", self.discount_curve_id.as_str()),
            (
                "observation_calendar_id",
                self.observation_calendar_id.as_str(),
            ),
        ] {
            if id.trim().is_empty() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VarianceSwap requires a non-empty {label}",
                )));
            }
        }
        validation::validate_money_gt(self.notional, 0.into(), "VarianceSwap notional")?;
        validation::validate_f64_non_negative(
            self.strike_variance,
            "VarianceSwap strike_variance",
        )?;
        validation::validate_date_range_strict(
            self.start_date,
            self.maturity,
            "variance swap observation period",
        )?;
        if !self.trading_days_per_year.is_finite() || self.trading_days_per_year <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap trading_days_per_year must be finite and positive, got {}",
                self.trading_days_per_year
            )));
        }
        if self.observation_frequency.count() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "VarianceSwap observation_frequency must contain at least one tenor unit"
                    .to_string(),
            ));
        }
        finstack_quant_core::dates::calendar_by_id_strict(&self.observation_calendar_id)?;
        for (name, id) in [
            ("open_series_id", self.open_series_id.as_deref()),
            ("high_series_id", self.high_series_id.as_deref()),
            ("low_series_id", self.low_series_id.as_deref()),
            ("close_series_id", self.close_series_id.as_deref()),
        ] {
            if id.is_some_and(|value| value.trim().is_empty()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VarianceSwap {name} must not be empty when supplied"
                )));
            }
        }
        self.publication.validate()?;
        self.payment.validate(self.settlement_date)?;
        if let VariancePayment::Residual { amount, .. } = &self.payment
            && amount.currency() != self.notional.currency()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}' residual currency must match the notional",
                self.id
            )));
        }
        let dates = self.observation_dates()?;
        validate_ohlc_terms(self.realized_var_method, &dates, self.previous_close_date)?;
        let final_observation = dates.last().copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation("variance swap has no observation dates".into())
        })?;
        if self.settlement_date < final_observation {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VarianceSwap '{}' settlement date precedes final observation ({final_observation})",
                self.id
            )));
        }
        Ok(dates)
    }

    /// Close-price series id: `close_series_id`, else `spot_id`.
    pub(crate) fn close_series_id(&self) -> &str {
        self.close_series_id
            .as_deref()
            .unwrap_or(self.spot_id.as_str())
    }

    fn rolled(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
    ) -> Result<Option<Self>> {
        if rolled_date <= as_of {
            return Ok(None);
        }
        let opening = pricer::prepare_schedule(self, as_of)?;
        let Some((due, _)) = self.payment.resolve(as_of, self.settlement_date)? else {
            return Ok(None);
        };
        // Validate the frozen opening set before admitting any projected fixing.
        pricer::validate_history(self, market, &opening)?;
        if opening.is_complete() && rolled_date <= due {
            return Ok(None);
        }
        let mut observed = self.clone();
        observed.publication = self.publication.rolled(rolled_date);
        observed.theta_observations.opening.get_or_insert(as_of);
        if rolled_date > due {
            observed.payment = VariancePayment::Discharged { date: due };
        }
        let rolled = pricer::prepare_schedule(&observed, rolled_date)?;
        let crossed = rolled
            .completed_dates()
            .strip_prefix(opening.completed_dates())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "variance roll lost a qualified observation".into(),
                )
            })?;
        if !crossed.is_empty() {
            if self.realized_var_method.requires_ohlc() {
                return Err(finstack_quant_core::Error::Validation(
                    "variance theta cannot project a contractual OHLC bar".into(),
                ));
            }
            pricer::require_live_basis(self)?;
            let spot = pricer::equity_spot(self, market)?;
            observed
                .theta_observations
                .closes
                .extend(crossed.iter().map(|&date| (date, spot)));
        }
        Ok(Some(observed))
    }

    /// This contract with its publication and payment evidence at `as_of`.
    ///
    /// The copy keeps the record it came from, so that restating it again at
    /// another date gives the same contract as restating the original.
    fn restated(&self, as_of: Date) -> Self {
        let mut restated = self.clone();
        let (publication, payment) = restated
            .theta_observations
            .record
            .get_or_insert_with(|| (self.publication.clone(), self.payment));
        restated.publication = publication.recorded_at(as_of);
        restated.payment = payment.recorded_at(as_of);
        restated
    }

    /// Payoff fixed by the official closes, when `market` knows them through
    /// the payment date and that date falls in `[start_date, end_date)`.
    fn recorded_payment(
        &self,
        market: &MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        let due = self.settlement_date;
        let known = market
            .get_fixings_known_through()
            .is_some_and(|known| known > start_date && known >= due);
        if !known
            || due < start_date
            || due >= end_date
            || matches!(self.payment, VariancePayment::Residual { .. })
        {
            return Ok(None);
        }
        let mut settled = self.restated(due);
        settled.payment = VariancePayment::Unpaid;
        settled.theta_observations = Default::default();
        let amount = pricer::compute_pv(&settled, market, due)?;
        variance_period_cash(amount, market, due, base_currency).map(Some)
    }

    /// Create a canonical example equity variance swap (SPX, 1Y).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-1Y"))
            .underlying_ticker("SPX".to_string())
            .spot_id(PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIVYIELD")))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike_variance(0.04) // 20% vol squared
            .start_date(date!(2024 - 01 - 01))
            .maturity(date!(2025 - 01 - 01))
            .settlement_date(date!(2025 - 01 - 02))
            .publication(VariancePublication::released(date!(2023 - 12 - 28)))
            .payment(VariancePayment::Unpaid)
            .observation_frequency(finstack_quant_core::dates::Tenor::daily())
            .observation_calendar_id("USNY".into())
            .observation_business_day_convention(BusinessDayConvention::Following)
            .observation_end_of_month(false)
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    /// Adjusted final observation/fixing date.
    pub fn final_observation_date(&self) -> Result<Date> {
        self.validated_observation_dates()?
            .last()
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "variance swap has no observation dates".into(),
                )
            })
    }

    /// Calculate the signed cash amount in the notional currency.
    ///
    /// # Arguments
    ///
    /// * `realized_variance` - Annualized variance in squared decimal units, finite and nonnegative.
    pub fn payoff(&self, realized_variance: f64) -> finstack_quant_core::Result<Money> {
        finstack_quant_core::validation::validate_f64_non_negative(
            realized_variance,
            "realized variance",
        )?;
        let variance_diff = realized_variance - self.strike_variance;
        let sign = self.side.sign();
        Money::from_model_value(
            self.notional.amount() * variance_diff * sign,
            self.notional.currency(),
        )
    }
}

// Use the macro to implement Instrument with pricing
impl finstack_quant_valuations_core::instruments::Instrument for VarianceSwap {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::VarianceSwap,
        crate::EQUITY
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        pricer::compute_pv(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            pricer::compute_pv_raw(self, curves, as_of)?,
            self.notional.currency(),
        ))
    }

    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(match &self.payment {
            VariancePayment::Residual { due, .. } => *due,
            _ => self.settlement_date,
        })
    }

    // No interest-rate coupon fixings. Equity observations are projected only
    // into the cloned instrument by theta_observed_state.
    fn projected_fixing_observations(
        &self,
        _market: &MarketContext,
        _as_of: Date,
        _horizon: Date,
    ) -> Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        Ok(Vec::new())
    }

    fn period_cash_override(
        &self,
        curves: &MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        if let Some(paid) = self.recorded_payment(curves, start_date, end_date, base_currency)? {
            return Ok(Some(paid));
        }
        let opening = pricer::prepare_schedule(self, start_date)?;
        let Some((due, residual)) = self.payment.resolve(start_date, self.settlement_date)? else {
            return Ok(None);
        };
        if (opening.is_complete() && self.theta_observations.closes.is_empty())
            || residual.is_some()
        {
            // Generic period cash handles the single classified contractual row.
            return Ok(None);
        }
        if end_date <= due {
            // Due-date cash remains in the closing PV. No payment can occur earlier.
            pricer::validate_history(self, curves, &opening)?;
            let zero = Money::from((0_i64, base_currency));
            return Ok(Some(finstack_quant_valuations_core::metrics::PeriodCash {
                total: zero,
                income: zero,
            }));
        }
        // A forward horizon crossing the payment event needs the scenario's
        // undiscounted amount once. Never publish it as a contractual flow.
        let observed = if start_date == due
            && self.publication.phase
                == finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase::BeforeClose
        {
            pricer::validate_history(self, curves, &opening)?;
            let mut closed = self.clone();
            closed.publication = self.publication.rolled(due);
            closed.theta_observations.opening.get_or_insert(start_date);
            let rolled = pricer::prepare_schedule(&closed, due)?;
            let crossed = rolled
                .completed_dates()
                .strip_prefix(opening.completed_dates())
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "variance roll lost a qualified observation".into(),
                    )
                })?;
            if !crossed.is_empty() {
                if self.realized_var_method.requires_ohlc() {
                    return Err(finstack_quant_core::Error::Validation(
                        "variance theta cannot project a contractual OHLC bar".into(),
                    ));
                }
                pricer::require_live_basis(self)?;
                let spot = pricer::equity_spot(self, curves)?;
                closed
                    .theta_observations
                    .closes
                    .extend(crossed.iter().map(|&date| (date, spot)));
            }
            Some(closed)
        } else {
            self.rolled(curves, start_date, due)?
        };
        let amount = observed.as_ref().unwrap_or(self).base_value(curves, due)?;
        variance_period_cash(amount, curves, due, base_currency).map(Some)
    }

    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        Ok(self.rolled(market, as_of, rolled_date)?.map(|swap| {
            Box::new(swap) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    fn recorded_at(
        &self,
        as_of: Date,
    ) -> Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>> {
        let restated = self.restated(as_of);
        (restated.publication != self.publication || restated.payment != self.payment)
            .then(|| Box::new(restated) as _)
    }

    fn horizon_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        let rolled = if hold.observations {
            self.rolled(market, as_of, rolled_date)?
        } else {
            None
        };
        let mut held = match rolled {
            Some(rolled) => rolled,
            None if hold.volatility => self.restated(rolled_date),
            None => return Ok(None),
        };
        // The opening surface keeps its own quote clock. A closing surface
        // is already dated at the horizon.
        held.theta_observations.opening = hold.volatility.then_some(as_of);
        Ok(Some(Box::new(held)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();

    fn market_dependencies_at(
        &self,
        _market: &MarketContext,
        as_of: Date,
    ) -> Result<MarketDependencies> {
        let schedule = pricer::prepare_schedule(self, as_of)?;
        let Some((due, _)) = self.payment.resolve(as_of, self.settlement_date)? else {
            return Ok(MarketDependencies::new());
        };
        let mut deps = self.market_dependencies()?;
        if schedule.is_complete() {
            deps.market_scalar_ids.clear();
            deps.volatility_dependencies.clear();
            if due == as_of {
                deps.curves.discount_curves.clear();
            }
        } else {
            if !schedule.has_started() {
                deps.series_ids.clear();
            }
            if self
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
                .is_some()
            {
                deps.volatility_dependencies.clear();
                if !schedule.has_started() {
                    deps.market_scalar_ids
                        .retain(|id| id != self.spot_id.as_str());
                }
            }
        }
        Ok(deps)
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_market_scalar_id(&self.spot_id);
        if let Some(div_yield_id) = &self.div_yield_id {
            deps.add_market_scalar_id(div_yield_id);
        }
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                Some(self.spot_id.clone()),
                None,
            ),
        );
        if self.realized_var_method.requires_ohlc() {
            for series_id in [
                self.open_series_id.as_deref(),
                self.high_series_id.as_deref(),
                self.low_series_id.as_deref(),
                Some(self.close_series_id()),
            ]
            .into_iter()
            .flatten()
            {
                deps.add_series_id(series_id);
            }
        } else {
            deps.add_series_id(self.close_series_id());
        }
        Ok(deps)
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for VarianceSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        pricer::settlement_schedule(self, context, as_of)
    }
}

#[cfg(test)]
mod dependency_tests {
    use super::*;

    #[test]
    fn market_dependencies_cover_replication_inputs() {
        let swap = VarianceSwap::example().expect("example");
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&swap)
                .expect("dependencies");

        // Every market id comes from a typed field; nothing is derived from
        // `underlying_ticker`.
        assert_eq!(deps.market_scalar_ids, vec!["SPX", "SPX-DIVYIELD"]);
        assert_eq!(
            deps.volatility_dependencies
                .iter()
                .map(|dependency| dependency.vol_surface_id.as_str())
                .collect::<Vec<_>>(),
            vec!["SPX-VOL"]
        );
        assert!(deps.volatility_dependencies.iter().all(|dependency| {
            dependency.spot_id.as_ref().map(|id| id.as_str()) == Some("SPX")
                && dependency.reference_strike.is_none()
        }));
        assert_eq!(deps.series_ids, vec!["SPX"]);
    }
}
