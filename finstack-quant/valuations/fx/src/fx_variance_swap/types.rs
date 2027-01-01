//! FX variance swap type definitions and pricing logic.

use super::pricer;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_core::validation;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    VariancePayment, VariancePublication, VarianceTheta, validate_ohlc_terms,
    variance_cashflow_schedule, variance_period_cash,
};

/// Wing continuation policy outside the quoted strike strip during Carr-Madan replication.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum VarianceWingPolicy {
    /// Measure only the supplied strike strip, leaving omitted tails unknown.
    FiniteStrip,
    /// Continue each boundary strike's annual Black volatility flat to zero and infinity.
    #[default]
    FlatBlack,
}

impl VarianceWingPolicy {
    /// Map to the replication kernel's wing continuation enum.
    pub(crate) fn to_model_wings(
        self,
    ) -> finstack_quant_models::volatility::variance_replication::VarianceWings {
        match self {
            Self::FiniteStrip => {
                finstack_quant_models::volatility::variance_replication::VarianceWings::FiniteStrip
            }
            Self::FlatBlack => {
                finstack_quant_models::volatility::variance_replication::VarianceWings::FlatBlack
            }
        }
    }
}

impl std::fmt::Display for VarianceWingPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FiniteStrip => write!(f, "finite_strip"),
            Self::FlatBlack => write!(f, "flat_black"),
        }
    }
}

impl std::str::FromStr for VarianceWingPolicy {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "finite_strip" => Ok(Self::FiniteStrip),
            "flat_black" => Ok(Self::FlatBlack),
            other => Err(format!(
                "Unknown variance wing policy: '{other}'. Valid: finite_strip, flat_black"
            )),
        }
    }
}

fn default_observation_business_day_convention() -> BusinessDayConvention {
    BusinessDayConvention::Following
}

/// FX variance swap instrument.
///
/// Payoff: Notional * (Realized Variance - Strike Variance).
///
/// Before the final observation, close-to-close pricing projects Gaussian
/// independent log-return increments using deterministic domestic/foreign
/// rates and smile-replicated cumulative quadratic variation. It includes
/// each return's conditional-mean square and applies the contractual
/// annualization factor divided by the full scheduled return count. This
/// projection is exact for deterministic instantaneous variance in the
/// limit of exact smile integration; it does not model general stochastic
/// volatility/rate joint dynamics. OHLC estimators support fully observed
/// settlement only, because their future path statistics need a separate
/// estimator-specific forecast model.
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
pub struct FxVarianceSwap {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Base currency (foreign)
    pub base_currency: Currency,
    /// Quote currency (domestic)
    pub quote_currency: Currency,
    /// Closing series key unless overridden by `close_series_id`. The live
    /// quote comes from the ordered FX matrix or, without a matrix, the
    /// separate market scalar under this key. The pair name is the default.
    pub spot_id: Option<PriceId>,
    /// Amount in quote currency per 1.0 of annualized decimal variance.
    pub notional: Money,
    /// Annualized strike variance in squared decimal units. A 20% volatility strike is 0.04.
    pub strike_variance: f64,
    /// Start date of observation period
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Contractual end of the observation period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Contractual quote-currency payment date, at or after the final adjusted fixing.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// Official benchmark authority, adjustment basis and event phase at the cutoff.
    pub publication: VariancePublication,
    /// Evidence for the outstanding signed claim or its discharge.
    pub payment: VariancePayment,
    /// Joint business days from fixing to FX value date for both benchmark and live quotes.
    /// Zero denotes a same-day cash quote.
    #[builder(default)]
    #[serde(default)]
    pub fixing_value_lag_days: u32,
    /// Observation frequency
    pub observation_frequency: Tenor,
    /// Base-currency calendar used in the joint observation calendar.
    pub base_calendar_id: finstack_quant_core::types::CalendarId,
    /// Quote-currency calendar used in the joint observation calendar.
    pub quote_calendar_id: finstack_quant_core::types::CalendarId,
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
    /// Series ID for close prices. Defaults to `spot_id` (or currency-pair string) when absent.
    #[serde(default)]
    pub close_series_id: Option<String>,
    /// Contractual closing fixing immediately before the first Yang–Zhang target bar.
    /// Resolved exactly in the same close series as the target bars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub previous_close_date: Option<Date>,
    /// Pay/receive variance
    pub side: PayReceive,
    /// Domestic currency discount curve ID
    pub domestic_discount_curve_id: CurveId,
    /// Foreign currency discount curve ID
    pub foreign_discount_curve_id: CurveId,
    /// FX volatility surface ID
    pub vol_surface_id: CurveId,
    /// Wing continuation policy outside the quoted strike strip during Carr-Madan replication.
    #[builder(default)]
    #[serde(default)]
    pub wing_policy: VarianceWingPolicy,
    /// Day count convention for time calculations.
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
    /// Held quote origin and simulated closes, kept out of the contractual representation.
    #[serde(skip)]
    #[builder(skip)]
    pub(crate) theta_observations: VarianceTheta,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxVarianceSwap);

impl FxVarianceSwap {
    /// Validate static contract invariants shared by builders, JSON, and direct
    /// instrument pricing.
    pub fn validate(&self) -> Result<()> {
        self.validated_observation_dates().map(|_| ())
    }

    pub(crate) fn validated_observation_dates(&self) -> Result<Vec<Date>> {
        for (label, id) in [
            ("id", Some(self.id.as_str())),
            ("spot_id", self.spot_id.as_deref()),
            (
                "domestic_discount_curve_id",
                Some(self.domestic_discount_curve_id.as_str()),
            ),
            (
                "foreign_discount_curve_id",
                Some(self.foreign_discount_curve_id.as_str()),
            ),
            ("vol_surface_id", Some(self.vol_surface_id.as_str())),
            ("base_calendar_id", Some(self.base_calendar_id.as_str())),
            ("quote_calendar_id", Some(self.quote_calendar_id.as_str())),
            ("open_series_id", self.open_series_id.as_deref()),
            ("high_series_id", self.high_series_id.as_deref()),
            ("low_series_id", self.low_series_id.as_deref()),
            ("close_series_id", self.close_series_id.as_deref()),
        ] {
            if let Some(id) = id {
                validation::validate_non_blank(id, label)?;
            }
        }
        if self.base_currency == self.quote_currency {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap base and quote currencies must differ".to_string(),
            ));
        }
        if self.notional.currency() != self.quote_currency {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap notional must be in quote currency".into(),
            ));
        }
        validation::validate_money_gt(self.notional, 0.into(), "FxVarianceSwap notional")?;
        validation::validate_f64_non_negative(
            self.strike_variance,
            "FxVarianceSwap strike_variance",
        )?;
        validation::validate_date_range_strict(
            self.start_date,
            self.maturity,
            "FX variance observation period",
        )?;
        if self.observation_frequency.count() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap observation frequency must be positive".to_string(),
            ));
        }
        validation::validate_f64_positive(
            self.trading_days_per_year,
            "FxVarianceSwap trading_days_per_year",
        )?;
        validation::validate_f64_positive(
            self.annualization_factor(),
            "FxVarianceSwap annualization factor",
        )?;
        self.publication.validate()?;
        let dates = self.observation_dates()?;
        let final_observation = dates.last().copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation("empty FX variance observation schedule".into())
        })?;
        if self.fixing_value_lag_days != 0 {
            crate::market_inputs::spot_date_from_lag(
                final_observation,
                self.fixing_value_lag_days,
                crate::market_inputs::joint_calendar(
                    &self.base_calendar_id,
                    &self.quote_calendar_id,
                )?,
            )?;
        }
        if final_observation > self.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxVarianceSwap '{}' settlement date ({}) precedes final adjusted observation",
                self.id, self.settlement_date,
            )));
        }
        validate_ohlc_terms(self.realized_var_method, &dates, self.previous_close_date)?;
        self.payment.validate(self.settlement_date)?;
        if let VariancePayment::Residual { amount, .. } = &self.payment
            && amount.currency() != self.quote_currency
        {
            return Err(finstack_quant_core::Error::Validation(
                "FxVarianceSwap residual must be in quote currency".into(),
            ));
        }
        Ok(dates)
    }

    fn add_history_dependencies(
        &self,
        deps: &mut finstack_quant_valuations_core::instruments::MarketDependencies,
    ) {
        deps.add_series_id(self.close_series_or_pair_id());
        if self.realized_var_method.requires_ohlc() {
            for id in [
                self.open_series_id.as_deref(),
                self.high_series_id.as_deref(),
                self.low_series_id.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                deps.add_series_id(id);
            }
        }
    }

    fn rolled(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
    ) -> Result<Option<Self>> {
        if rolled_date < as_of {
            return Err(finstack_quant_core::Error::Validation(
                "FX variance cannot roll backwards".into(),
            ));
        }
        let Some((due, _)) = self.payment.resolve(as_of, self.settlement_date)? else {
            self.validate()?;
            return Ok(None);
        };
        let opening = pricer::qualified_schedule(self, market, as_of)?;
        if rolled_date == as_of {
            return Ok(None);
        }
        let mut observed = self.clone();
        observed.publication = self.publication.rolled(rolled_date);
        observed.theta_observations.opening.get_or_insert(as_of);
        let rolled = pricer::prepare_schedule(&observed, rolled_date)?;
        let crossed = rolled
            .completed_dates()
            .strip_prefix(opening.completed_dates())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "FX variance roll lost a qualified observation".into(),
                )
            })?;
        if !crossed.is_empty() {
            if self.realized_var_method.requires_ohlc() {
                return Err(finstack_quant_core::Error::Validation(
                    "FX variance cannot simulate an OHLC bar from a single held quote".into(),
                ));
            }
            pricer::require_live_basis(self)?;
            let spot = self.spot_rate(market, as_of)?;
            observed
                .theta_observations
                .closes
                .extend(crossed.iter().map(|&date| (date, spot)));
        } else if opening.is_complete() && rolled_date <= due {
            return Ok(None);
        }
        if rolled_date > due {
            // Only a simulated roll assumes payment on its due date.
            observed.payment = VariancePayment::Discharged { date: due };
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
        base_currency: Currency,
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
        let amount = settled.base_value(market, due)?;
        variance_period_cash(amount, market, due, base_currency).map(Some)
    }

    /// Create a canonical example FX variance swap (EUR/USD, 1Y).
    pub fn example() -> finstack_quant_core::Result<Self> {
        FxVarianceSwap::builder()
            .id(InstrumentId::new("FXVAR-EURUSD-1Y"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .spot_id(PriceId::new("EURUSD"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike_variance(0.04)
            .start_date(time::macros::date!(2024 - 01 - 02))
            .maturity(time::macros::date!(2025 - 01 - 02))
            .settlement_date(time::macros::date!(2025 - 01 - 02))
            .publication(VariancePublication::released(time::macros::date!(
                2023 - 12 - 28
            )))
            .payment(VariancePayment::Unpaid)
            .observation_frequency(Tenor::daily())
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .observation_business_day_convention(BusinessDayConvention::Following)
            .observation_end_of_month(false)
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .wing_policy(VarianceWingPolicy::FlatBlack)
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    /// Adjusted final observation date, distinct from payment.
    pub fn final_observation_date(&self) -> Result<Date> {
        self.validated_observation_dates()?
            .last()
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "empty FX variance observation schedule".into(),
                )
            })
    }

    pub(crate) fn series_id(&self) -> String {
        if let Some(id) = &self.spot_id {
            id.to_string()
        } else {
            format!("{}{}", self.base_currency, self.quote_currency)
        }
    }

    pub(crate) fn close_series_or_pair_id(&self) -> String {
        self.close_series_id
            .clone()
            .unwrap_or_else(|| self.series_id())
    }

    pub(crate) fn spot_rate(&self, context: &MarketContext, as_of: Date) -> Result<f64> {
        if context.fx().is_some() {
            return crate::market_inputs::resolve_fx_spot(
                context,
                as_of,
                self.base_currency,
                self.quote_currency,
                None,
                "FxVarianceSwap",
            );
        }
        let id = self.series_id();
        let scalar = context.get_price(&id)?;
        if scalar
            .get_price()
            .is_some_and(|cash| cash.currency() != self.quote_currency)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxVarianceSwap '{}' live quote '{id}' must be denominated in {}",
                self.id, self.quote_currency,
            )));
        }
        let level = finstack_quant_valuations_core::metrics::scalar_numeric_value(scalar);
        validation::validate_f64_positive(level, "FX variance live quote")?;
        Ok(level)
    }

    /// Calculate payoff given realized variance.
    ///
    /// # Arguments
    ///
    /// * `realized_variance` - Nonnegative annualized variance in squared decimal units.
    pub fn payoff(&self, realized_variance: f64) -> finstack_quant_core::Result<Money> {
        validation::validate_f64_non_negative(realized_variance, "realized variance")?;
        let variance_diff = realized_variance - self.strike_variance;
        Money::from_model_value(
            self.notional.amount() * variance_diff * self.side.sign(),
            self.notional.currency(),
        )
    }

    /// Adjusted joint base and quote calendar schedule. Day tenors advance
    /// in business days, and longer tenors retain their contractual roll.
    pub fn observation_dates(&self) -> Result<Vec<Date>> {
        pricer::observation_dates(self)
    }

    /// Calculate annualization factor based on observation frequency.
    ///
    /// # Daily Observations
    ///
    /// For daily observations, returns 252 (standard trading days per year).
    /// This is consistent with `observation_dates()` which skips weekends.
    ///
    /// # Other Frequencies
    ///
    /// | Frequency | Factor |
    /// |-----------|--------|
    /// | Monthly   | 12     |
    /// | Quarterly | 4      |
    /// | Semi-annual | 2    |
    /// | Annual    | 1      |
    /// | Weekly    | 52     |
    /// | Bi-weekly | 26     |
    pub fn annualization_factor(&self) -> f64 {
        pricer::annualization_factor(self)
    }

    /// Completed fraction of adjacent return samples or complete OHLC target bars.
    ///
    /// # Arguments
    ///
    /// * `market` - Exact benchmark fixings matching the instrument's authority and basis.
    /// * `as_of` - Valuation cutoff. Today's observation counts only after release.
    pub fn realized_fraction_by_observations(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        pricer::qualified_schedule(self, market, as_of)?.realized_fraction()
    }

    /// Calculate partial realized variance for the elapsed period, returning `None`
    /// before the elected estimator reaches its minimum required sample count.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context holding exact historical fixings or OHLC bars.
    /// * `as_of` - Valuation date. Only released observations count as completed.
    ///
    /// # Returns
    ///
    /// Annualized realized variance on completed contractual samples, or `None` when the
    /// swap has fewer completed observations than the estimator requires.
    ///
    /// # Errors
    ///
    /// Returns an error if required historical series or exact fixings are missing or invalid.
    pub fn partial_realized_variance(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        pricer::partial_realized_variance(self, market, as_of)
    }

    /// Expected annualized variance of the still-unfixed return samples.
    /// Uses the same Gaussian projection and annualization convention as PV,
    /// including a known partial return since the most recent fixing. Returns
    /// `None` once the final observation is fixed; unsupported OHLC forecasts
    /// return a validation error before that date.
    ///
    /// # Arguments
    ///
    /// * `market` - FX spot, exact historical fixings, domestic and foreign
    ///   discount curves, and the strike-smile surface used for replication.
    /// * `as_of` - Valuation date, which must not precede the curves' base dates.
    ///
    /// # Returns
    ///
    /// Annualized forward variance over still-unfixed return intervals, or `None` when all
    /// scheduled observations are complete.
    pub fn remaining_forward_variance(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Option<f64>> {
        pricer::remaining_forward_variance(self, market, as_of)
    }
}

impl Instrument for FxVarianceSwap {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxVarianceSwap,
        crate::FX
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn expiry(&self) -> Option<Date> {
        Some(match self.payment {
            VariancePayment::Residual { due, .. } => due,
            _ => self.settlement_date,
        })
    }

    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn Instrument>>> {
        Ok(self
            .rolled(market, as_of, rolled_date)?
            .map(|swap| Box::new(swap) as Box<dyn Instrument>))
    }

    fn recorded_at(&self, as_of: Date) -> Option<Box<dyn Instrument>> {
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
    ) -> Result<Option<Box<dyn Instrument>>> {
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

    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        Some((self.base_currency, self.quote_currency))
    }

    // FX spot observations are carried by theta_observed_state, independently
    // of the projected floating-rate fixing mechanism.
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
        base_currency: Currency,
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
            // Let the standard period-cash collector use the contractual payment.
            return Ok(None);
        }
        if end_date <= due {
            pricer::validate_history(self, curves, &opening)?;
            // The closing valuation includes cash still due on the closing date.
            let zero = Money::from((0_i64, base_currency));
            return Ok(Some(finstack_quant_valuations_core::metrics::PeriodCash {
                total: zero,
                income: zero,
            }));
        }
        // Horizon cash may be simulated under held spot. Such a cash amount
        // is never available from the contractual cashflow export.
        let rolled = if start_date == due
            && self.publication.phase
                == finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase::BeforeClose
        {
            pricer::validate_history(self, curves, &opening)?;
            let mut closed = self.clone();
            closed.publication = self.publication.rolled(due);
            closed.theta_observations.opening.get_or_insert(start_date);
            let next = pricer::prepare_schedule(&closed, due)?;
            let crossed = next
                .completed_dates()
                .strip_prefix(opening.completed_dates())
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "FX variance roll lost a qualified observation".into(),
                    )
                })?;
            if !crossed.is_empty() {
                if self.realized_var_method.requires_ohlc() {
                    return Err(finstack_quant_core::Error::Validation(
                        "FX variance cannot simulate an OHLC bar from a single held quote".into(),
                    ));
                }
                pricer::require_live_basis(self)?;
                let spot = self.spot_rate(curves, start_date)?;
                closed
                    .theta_observations
                    .closes
                    .extend(crossed.iter().map(|&date| (date, spot)));
            }
            Some(closed)
        } else {
            self.rolled(curves, start_date, due)?
        };
        let amount = rolled.as_ref().unwrap_or(self).base_value(curves, due)?;
        variance_period_cash(amount, curves, due, base_currency).map(Some)
    }

    fn cashflow_export_terms(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms>
    {
        use finstack_quant_cashflows::CashflowProvider;
        use finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms;
        let mut terms = CashflowExportTerms::from_schedule(self.cashflow_schedule(market, as_of)?);
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.quote_currency);
        Ok(terms)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        let underlying_id = self.spot_id.clone();
        deps.add_market_scalar_id(self.series_id());
        self.add_history_dependencies(&mut deps);
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                underlying_id,
                None,
            ),
        );
        deps.add_fx_pair(self.base_currency, self.quote_currency);
        Ok(deps)
    }

    fn market_dependencies_at(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        let schedule = pricer::prepare_schedule(self, as_of)?;
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        let Some((due, _)) = self.payment.resolve(as_of, self.settlement_date)? else {
            return Ok(deps);
        };
        if !schedule.is_complete() {
            let mut deps = self.market_dependencies()?;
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
                    if let Some(spot_id) = &self.spot_id {
                        deps.market_scalar_ids.retain(|id| id != spot_id.as_str());
                    }
                    deps.fx_pairs.clear();
                }
            }
            if market.fx().is_some() {
                deps.market_scalar_ids.clear();
            } else {
                deps.fx_pairs.clear();
            }
            return Ok(deps);
        }
        self.add_history_dependencies(&mut deps);
        if due > as_of {
            deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        }
        Ok(deps)
    }

    #[tracing::instrument(
        name = "fx_variance_swap.base_value",
        level = "debug",
        skip(self, context),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(&self, context: &MarketContext, as_of: Date) -> Result<Money> {
        pricer::compute_pv(self, context, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        Ok((
            pricer::compute_pv_raw(self, context, as_of)?,
            self.quote_currency,
        ))
    }

    fn valuation_details(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            market.fx().is_none(),
        ))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

// FxVarianceSwap uses both domestic and foreign curves for forward construction
impl finstack_quant_cashflows::CashflowScheduleSource for FxVarianceSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        variance_cashflow_schedule(
            pricer::outstanding_cash(self, context, as_of)?,
            &self.publication,
            self.id.as_str(),
            self.quote_currency,
            as_of,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::TenorUnit;
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid test date")
    }

    #[test]
    fn test_fx_variance_swap_curve_dependencies_includes_both_curves() {
        let swap = FxVarianceSwap::example().expect("example");
        let deps = swap
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        // Should include both domestic and foreign discount curves
        assert_eq!(
            deps.discount_curves.len(),
            2,
            "FxVarianceSwap should depend on both domestic and foreign curves"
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
    fn test_fx_variance_swap_daily_observations_skip_weekends() {
        // Create a swap with daily observations over 1 week
        // Monday 2025-01-06 to Friday 2025-01-10 = 5 weekdays
        let swap = FxVarianceSwap::builder()
            .id(InstrumentId::new("TEST-VARSWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .strike_variance(0.01)
            .start_date(date(2025, Month::January, 6)) // Monday
            .maturity(date(2025, Month::January, 10))
            .settlement_date(date(2025, Month::January, 10))
            .publication(VariancePublication::released(date(
                2025,
                Month::January,
                10,
            )))
            .payment(VariancePayment::Unpaid) // Friday
            .observation_frequency(Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture"))
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .wing_policy(VarianceWingPolicy::FlatBlack)
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let dates = swap.observation_dates().expect("observation schedule");

        // Should be exactly 5 weekdays (Mon-Fri)
        assert_eq!(
            dates.len(),
            5,
            "Should have 5 weekday observations: {:?}",
            dates
        );

        // Verify no weekends
        for d in &dates {
            assert!(
                d.weekday() != time::Weekday::Saturday && d.weekday() != time::Weekday::Sunday,
                "Should not include weekend: {:?}",
                d
            );
        }
    }

    #[test]
    fn test_fx_variance_swap_annualization_consistency() {
        // Create a swap with daily observations
        let swap = FxVarianceSwap::builder()
            .id(InstrumentId::new("TEST-VARSWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .strike_variance(0.01)
            .start_date(date(2025, Month::January, 2))
            .maturity(date(2025, Month::December, 31))
            .settlement_date(date(2025, Month::December, 31))
            .publication(VariancePublication::released(date(
                2025,
                Month::December,
                31,
            )))
            .payment(VariancePayment::Unpaid)
            .observation_frequency(Tenor::new(1, TenorUnit::Days).expect("valid tenor fixture"))
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .wing_policy(VarianceWingPolicy::FlatBlack)
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let dates = swap.observation_dates().expect("observation schedule");
        let annualization = swap.annualization_factor();

        // Daily observations should use 252 annualization
        assert_eq!(annualization, 252.0);

        // A joint TARGET2/USNY schedule is smaller than the 252-day
        // annualization convention because either market's holidays are excluded.
        assert!(
            dates.len() >= 240 && dates.len() <= 252,
            "Daily joint-calendar observations should be plausible: got {}",
            dates.len()
        );
    }

    #[test]
    fn test_fx_variance_swap_weekly_observations_include_all_dates() {
        // Weekly observations should NOT skip weekends (week boundaries may fall on any day)
        let swap = FxVarianceSwap::builder()
            .id(InstrumentId::new("TEST-VARSWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .strike_variance(0.01)
            .start_date(date(2025, Month::January, 4)) // Saturday
            .maturity(date(2025, Month::January, 25))
            .settlement_date(date(2025, Month::January, 27))
            .publication(VariancePublication::released(date(
                2025,
                Month::January,
                25,
            )))
            .payment(VariancePayment::Unpaid) // Saturday
            .observation_frequency(Tenor::new(1, TenorUnit::Weeks).expect("valid tenor fixture"))
            .base_calendar_id("TARGET2".into())
            .quote_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .trading_days_per_year(52.0)
            .side(PayReceive::Receive)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .wing_policy(VarianceWingPolicy::FlatBlack)
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("should build");

        let dates = swap.observation_dates().expect("observation schedule");
        let annualization = swap.annualization_factor();

        // Weekly should use 52 annualization
        assert_eq!(annualization, 52.0);

        // Weekly observations: Jan 4, 11, 18, 25 = 4 dates
        assert_eq!(dates.len(), 4, "Weekly over 3 weeks should have 4 dates");
    }
}
