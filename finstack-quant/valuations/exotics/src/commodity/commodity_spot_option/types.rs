//! Commodity option instrument definition and builder methods.

use super::valuation::{CommoditySpotOptionInputs, implied_carry};
use crate::commodity::CommodityUnderlyingParams;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::engine::McPricingInputs;
use finstack_quant_models::monte_carlo::process::schwartz_smith::SchwartzSmithParams;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position, SettlementType};

/// Monte Carlo configuration for European commodity spot-option pricing under
/// one exact joint Gaussian terminal Schwartz–Smith transition.
///
/// Requires explicit pricing-measure parameters, authored initial short-term
/// log deviation `X_0`, path budget, and Philox seed. Uncalibrated defaults
/// and implicit seeds are never substituted.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommodityMcParams {
    /// Risk-neutral Schwartz-Smith two-factor process parameters.
    pub params: SchwartzSmithParams,
    /// Authored initial short-term log deviation `X_0`; `Y_0 = ln(S_0) - X_0`.
    pub initial_short_deviation: f64,
    /// Number of independent Monte Carlo paths (estimators); must be positive.
    pub num_paths: usize,
    /// Explicit Philox random seed for reproducibility.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
}

impl CommodityMcParams {
    /// Validate explicit factor split and simulation path budget.
    pub fn validate(&self) -> Result<()> {
        if !self.initial_short_deviation.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommodityMcParams initial_short_deviation must be finite, got {}",
                self.initial_short_deviation
            )));
        }
        if self.num_paths == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "CommodityMcParams num_paths must be strictly positive".into(),
            ));
        }
        Ok(())
    }
}

/// Recorded exercise or expiry of a spot commodity option.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CommoditySpotOptionExercise {
    /// Exercise date, or expiry observation date for an unexercised option.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Positive observed commodity spot price in strike units.
    pub spot: f64,
    /// Actual cash-payment or physical-delivery date, on or after exercise.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// True for exercise/assignment; false records expiration without exercise.
    pub exercised: bool,
}

/// Option on spot commodity. Options on a specified futures contract use
/// [`crate::commodity::commodity_future_option::CommodityFutureOption`], including futures delivery.
///
/// # Pricing
///
/// - **European options**: Black-76 model using the forward price from the `PriceCurve`
/// - **American options**: Binomial tree (Leisen-Reimer) with cost-of-carry derived from
///   the forward/spot relationship
///
/// Analytical delta measures currency per unit change in the resolved forward,
/// holding discount factors and volatility fixed. The live Black-76 Greek
/// bundle is unavailable at zero volatility or zero time to expiry. The price
/// still reflects discounted intrinsic value. After an exercise or fixing is
/// observed, exposure follows the resulting cash or physical settlement.
///
/// # American Option Assumptions
///
/// For American exercise, the model requires a spot price to build the binomial tree.
/// `spot_id` must identify an observed spot for early exercise and Monte Carlo.
/// A numeric scalar is in the underlying currency; a Money scalar must carry
/// that same currency.
/// The commodity forward is never substituted for the spot underlying.
/// The convenience yield (cost-of-carry) is implied from the forward/spot ratio:
/// `q = r - ln(F/S)/T`
///
/// Bermudan exercise uses the configured exercise schedule and a binomial
/// tree. The schedule must contain at least one strictly future date when the
/// option is priced before expiry.
///
/// # Forward Price Retrieval
///
/// Forward prices are retrieved from a `PriceCurve` (not a `ForwardCurve`).
/// The curve must be added via `MarketContext::insert_price_curve()`.
/// If `quoted_forward` is provided, it overrides the curve lookup.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[schemars(deny_unknown_fields)]
#[serde(remote = "Self")]
pub struct CommoditySpotOption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Commodity underlying parameters (commodity_type, underlying_ticker, unit, currency).
    #[serde(flatten)]
    pub underlying: CommodityUnderlyingParams,
    /// Strike price per unit.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub strike: f64,
    /// Option type (call or put).
    pub option_type: OptionType,
    /// Holder position direction (long or short); required on wire.
    #[builder(default = Position::Long)]
    pub position: Position,
    /// Exercise style (European or American).
    #[serde(default)]
    #[builder(default)]
    pub exercise_style: ExerciseStyle,
    /// Optional Bermudan exercise schedule.
    ///
    /// Required when `exercise_style == ExerciseStyle::Bermudan`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<finstack_quant_core::wire::DateWire>>")]
    pub exercise_dates: Option<Vec<Date>>,
    /// Option expiry date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional explicit cash payment date (on or after `expiry`).
    ///
    /// Used for live European Black-76 / Schwartz–Smith discounting and cash
    /// settlement. Defaults to `expiry` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Optional explicit physical commodity delivery date (on or after `expiry`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub delivery_date: Option<Date>,
    /// Optional explicit physical strike invoice payment date (on or after `expiry`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub invoice_date: Option<Date>,
    /// True once physical commodity delivery after exercise has been fulfilled,
    /// leaving only any unpaid strike invoice.
    #[builder(default)]
    #[serde(default)]
    pub delivery_fulfilled: bool,
    /// Recorded disposition of cash settlement or physical strike invoice payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Optional explicit Schwartz–Smith Monte Carlo configuration for pricing
    /// under `ModelKey::MonteCarloSchwartzSmith`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mc_params: Option<CommodityMcParams>,
    /// Contract quantity in units.
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub quantity: f64,
    /// Contract multiplier (typically 1.0 for OTC options).
    #[serde(
        serialize_with = "finstack_quant_core::wire::serialize_positive_f64",
        deserialize_with = "finstack_quant_core::wire::deserialize_positive_f64"
    )]
    #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
    pub multiplier: f64,
    /// Settlement type (physical or cash).
    ///
    /// Cash fixes the payoff on exercise; physical retains the marked delivery
    /// claim until its recorded settlement date.
    pub settlement: SettlementType,
    /// Recorded exercise or expiry; required after expiry while settlement remains unpaid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exercise: Option<CommoditySpotOptionExercise>,
    /// Forward/futures curve ID for price interpolation.
    pub forward_curve_id: CurveId,
    /// Discount curve ID for present value.
    pub discount_curve_id: CurveId,
    /// Volatility surface ID for implied vol.
    pub vol_surface_id: CurveId,
    /// Optional spot price ID (for spot-based pricing and American options).
    /// Numeric prices use the underlying currency; Money prices must match it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot_id: Option<PriceId>,
    /// Optional quoted forward price (overrides curve lookup).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_forward: Option<f64>,
    /// Day count convention for time to expiry.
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
    /// Attributes for tagging and selection.
    #[builder(default)]
    #[serde(default)]
    /// Attributes for scenario selection and tagging
    pub attributes: Attributes,
    /// Rejects unknown JSON fields (restores `deny_unknown_fields` despite the
    /// `#[serde(flatten)]` on `underlying`).
    #[serde(flatten)]
    #[schemars(skip)]
    #[builder(default)]
    pub(crate) unknown_fields: finstack_quant_core::serde_guard::UnknownFieldGuard,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    CommoditySpotOption,
    CommoditySpotOption::validate
);

impl CommoditySpotOption {
    /// Validate the static economic inputs shared by builders and JSON loads.
    pub fn validate(&self) -> Result<()> {
        self.underlying.validate("CommoditySpotOption")?;
        finstack_quant_core::validation::validate_f64_positive(
            self.strike,
            "CommoditySpotOption strike",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.quantity,
            "CommoditySpotOption quantity",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.multiplier,
            "CommoditySpotOption multiplier",
        )?;
        if !matches!(self.exercise_style, ExerciseStyle::European) && self.spot_id.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "Spot early exercise requires spot_id; futures options use CommodityFutureOption"
                    .into(),
            ));
        }
        if let Some(pay) = self.payment_date
            && pay < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpotOption '{}' payment_date {pay} cannot precede expiry {}",
                self.id, self.expiry
            )));
        }
        if let Some(deliv) = self.delivery_date
            && deliv < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpotOption '{}' delivery_date {deliv} cannot precede expiry {}",
                self.id, self.expiry
            )));
        }
        if let Some(inv) = self.invoice_date
            && inv < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpotOption '{}' invoice_date {inv} cannot precede expiry {}",
                self.id, self.expiry
            )));
        }
        if self.delivery_fulfilled && self.settlement != SettlementType::Physical {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CommoditySpotOption '{}' delivery_fulfilled applies only to physical settlement",
                self.id
            )));
        }
        if let Some(mc) = &self.mc_params {
            mc.validate()?;
        }
        if let Some(exercise) = &self.exercise {
            finstack_quant_core::validation::validate_f64_positive(
                exercise.spot,
                "commodity exercise spot",
            )?;
            if exercise.date > self.expiry
                || exercise.settlement_date < exercise.date
                || (!exercise.exercised && exercise.date != self.expiry)
                || (matches!(self.exercise_style, ExerciseStyle::European)
                    && exercise.date != self.expiry)
                || (matches!(self.exercise_style, ExerciseStyle::Bermudan)
                    && exercise.date != self.expiry
                    && !self
                        .exercise_dates
                        .as_ref()
                        .is_some_and(|dates| dates.contains(&exercise.date)))
            {
                return Err(finstack_quant_core::Error::Validation(
                    "Commodity spot exercise and settlement dates conflict with the contract"
                        .into(),
                ));
            }
        }
        if let Some(schedule) = &self.exercise_dates {
            if schedule.windows(2).any(|w| w[0] >= w[1]) {
                return Err(finstack_quant_core::Error::Validation(
                    "CommoditySpotOption exercise_dates must be strictly increasing".to_string(),
                ));
            }
            if schedule.iter().any(|date| *date > self.expiry) {
                return Err(finstack_quant_core::Error::Validation(
                    "CommoditySpotOption exercise_dates cannot extend beyond expiry".to_string(),
                ));
            }
        }
        if matches!(self.exercise_style, ExerciseStyle::Bermudan)
            && self.exercise_dates.as_ref().is_none_or(Vec::is_empty)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Commodity Bermudan option requires exercise_dates".to_string(),
            ));
        }
        Ok(())
    }

    /// Create a canonical example commodity option for testing and documentation.
    ///
    /// Returns a WTI European call option.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("WTI-OPT-2025M06"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(75.0)
            .option_type(OptionType::Call)
            .position(Position::Long)
            .exercise_style(ExerciseStyle::European)
            .expiry(time::macros::date!(2025 - 06 - 15))
            .quantity(1000.0)
            .multiplier(1.0)
            .settlement(SettlementType::Cash)
            .forward_curve_id(CurveId::new("WTI-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("WTI-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
    }

    pub(super) fn required_spot(&self, market: &MarketContext) -> Result<f64> {
        let spot = self.spot_price(market)?.ok_or_else(|| finstack_quant_core::Error::Validation(
            "CommoditySpotOption requires observed spot_id for spot exercise or simulation; use CommodityFutureOption for futures".into()
        ))?;
        finstack_quant_core::validation::validate_f64_positive(spot, "commodity spot")?;
        Ok(spot)
    }

    /// Price that decides exercise at expiry: the observed spot when the
    /// contract names one, else the forward for expiry.
    pub(super) fn expiry_price(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        if self.spot_id.is_some() {
            self.required_spot(market)
        } else {
            self.forward_price(market, as_of)
        }
    }

    /// Effective cash payment date (`payment_date` if set, otherwise `expiry`).
    pub fn effective_payment_date(&self) -> Date {
        self.payment_date.unwrap_or(self.expiry)
    }

    pub(super) fn cash_is_payable(&self, due: Date, as_of: Date) -> Result<bool> {
        if self.payment_status.is_some() {
            PaymentDisposition::payable(self.payment_status, due, as_of)
        } else {
            Ok(as_of <= due)
        }
    }

    pub(super) fn physical_direction(&self) -> f64 {
        let opt_sign = if self.option_type == OptionType::Call {
            1.0
        } else {
            -1.0
        };
        self.position.sign() * opt_sign
    }

    /// Value only the remaining exercise settlement claim, when resolved.
    pub(super) fn resolved_claim(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Option<Money>> {
        let Some(exercise) = self
            .exercise
            .filter(|observation| observation.date <= as_of)
        else {
            if as_of > self.expiry {
                return Err(finstack_quant_core::Error::Validation(
                    "CommoditySpotOption requires recorded expiry observation after expiry".into(),
                ));
            }
            if as_of == self.expiry {
                let spot = self.expiry_price(market, as_of)?;
                let pay_date = self.effective_payment_date();
                if !self.cash_is_payable(pay_date, as_of)? {
                    return Money::from_model_value(0.0, self.underlying.currency).map(Some);
                }
                let df = if as_of == pay_date {
                    1.0
                } else {
                    market
                        .get_discount(&self.discount_curve_id)?
                        .df_between_dates(as_of, pay_date)?
                };
                return Money::from_model_value(
                    self.position.sign()
                        * self.intrinsic_value(spot)
                        * df
                        * self.quantity
                        * self.multiplier,
                    self.underlying.currency,
                )
                .map(Some);
            }
            return Ok(None);
        };
        if !exercise.exercised {
            return Money::from_model_value(0.0, self.underlying.currency).map(Some);
        }
        let unit = match self.settlement {
            SettlementType::Cash => {
                let due = self.payment_date.unwrap_or(exercise.settlement_date);
                if !self.cash_is_payable(due, as_of)? {
                    0.0
                } else {
                    let df = if as_of == due {
                        1.0
                    } else {
                        market
                            .get_discount(&self.discount_curve_id)?
                            .df_between_dates(as_of, due)?
                    };
                    self.position.sign() * self.intrinsic_value(exercise.spot) * df
                }
            }
            SettlementType::Physical => {
                let deliv_date = self.delivery_date.unwrap_or(exercise.settlement_date);
                let inv_date = self.invoice_date.unwrap_or(exercise.settlement_date);
                let inv_payable = self.cash_is_payable(inv_date, as_of)?;
                let dir = self.physical_direction();
                if self.delivery_fulfilled {
                    if !inv_payable {
                        0.0
                    } else {
                        let df_inv = if as_of == inv_date {
                            1.0
                        } else {
                            market
                                .get_discount(&self.discount_curve_id)?
                                .df_between_dates(as_of, inv_date)?
                        };
                        -dir * self.strike * df_inv
                    }
                } else if as_of > deliv_date && !inv_payable {
                    0.0
                } else if as_of > deliv_date {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CommoditySpotOption '{}' physical delivery on {} is overdue at {as_of} without delivery_fulfilled",
                        self.id, deliv_date
                    )));
                } else {
                    let disc = market.get_discount(&self.discount_curve_id)?;
                    let df_deliv = if as_of == deliv_date {
                        1.0
                    } else {
                        disc.df_between_dates(as_of, deliv_date)?
                    };
                    let df_inv = if !inv_payable {
                        0.0
                    } else if as_of == inv_date {
                        1.0
                    } else {
                        disc.df_between_dates(as_of, inv_date)?
                    };
                    let delivery_forward = market
                        .get_price_curve(&self.forward_curve_id)?
                        .price_on_date(deliv_date)?;
                    dir * (delivery_forward * df_deliv - self.strike * df_inv)
                }
            }
        };
        Money::from_model_value(
            unit * self.quantity * self.multiplier,
            self.underlying.currency,
        )
        .map(Some)
    }

    pub(super) fn intrinsic_value(&self, underlying: f64) -> f64 {
        match self.option_type {
            OptionType::Call => (underlying - self.strike).max(0.0),
            OptionType::Put => (self.strike - underlying).max(0.0),
        }
    }

    pub(super) fn time_to_expiry(&self, as_of: Date) -> Result<f64> {
        self.day_count
            .year_fraction(as_of, self.expiry, DayCountContext::default())
            .map(|t| t.max(0.0))
    }

    pub(super) fn collect_inputs(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CommoditySpotOptionInputs> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let t = self.time_to_expiry(as_of)?;
        let df_expiry = disc.df_between_dates(as_of, self.expiry)?;
        let payment_date = self.effective_payment_date();
        let df = if payment_date == self.expiry {
            df_expiry
        } else {
            disc.df_between_dates(as_of, payment_date)?
        };
        let r =
            finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
                df_expiry,
                t,
                "commodity-option model rate",
            )?;

        let sigma =
            finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
                &self.instrument_pricing_overrides.market_quotes,
                market,
                self.vol_surface_id.as_str(),
                t,
                self.strike,
                self.instrument_pricing_overrides
                    .model_config
                    .vol_surface_extrapolation,
                Some((as_of, self.expiry)),
            )?;

        let forward = self.forward_price(market, as_of)?;
        let spot = if matches!(self.exercise_style, ExerciseStyle::European) {
            // European pricing uses the expiry forward directly; this local
            // coordinate is unused by its payoff and does not define a spot.
            forward
        } else {
            self.required_spot(market)?
        };
        let q = implied_carry(spot, forward, r, t)?;

        Ok(CommoditySpotOptionInputs {
            forward,
            spot,
            r,
            q,
            sigma,
            t,
            df,
        })
    }

    pub(super) fn spot_price(&self, market: &MarketContext) -> Result<Option<f64>> {
        let Some(spot_id) = &self.spot_id else {
            return Ok(None);
        };
        let scalar = market.get_price(spot_id)?;
        let spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                scalar,
                self.underlying.currency,
            )?;
        Ok(Some(spot))
    }

    /// Get the forward price for this option.
    ///
    /// Uses `quoted_forward` when supplied, otherwise the price curve at expiry.
    /// A missing curve is an error; spot alone cannot establish commodity carry.
    ///
    /// # Arguments
    ///
    /// * `market` - Market containing the dated commodity price curve unless overridden.
    /// * `_as_of` - Valuation date; the curve retains its own base date and the contract's expiry.
    pub fn forward_price(&self, market: &MarketContext, _as_of: Date) -> Result<f64> {
        let validate = |price: f64| {
            if price.is_finite() && price > 0.0 {
                Ok(price)
            } else {
                Err(finstack_quant_core::Error::Validation(format!(
                    "CommoditySpotOption '{}' requires a finite positive forward for its lognormal model, got {price}",
                    self.id
                )))
            }
        };
        validate(match self.quoted_forward {
            Some(forward) => forward,
            None => market
                .get_price_curve(&self.forward_curve_id)?
                .price_on_date(self.expiry)?,
        })
    }

    pub(crate) fn price_mc(
        &self,
        mc_params: &CommodityMcParams,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(
        Money,
        Option<(
            finstack_quant_valuations_core::results::MonteCarloValuationDetails,
            finstack_quant_models::monte_carlo::results::MoneyEstimate,
        )>,
    )> {
        use finstack_quant_core::math::time_grid::TimeGrid;
        use finstack_quant_models::monte_carlo::discretization::schwartz_smith::ExactSchwartzSmith;
        use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig};
        use finstack_quant_models::monte_carlo::payoff::vanilla::European;
        use finstack_quant_models::monte_carlo::process::schwartz_smith::SchwartzSmithProcess;
        use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;

        self.validate()?;
        mc_params.validate()?;
        if let Some(claim) = self.resolved_claim(market, as_of)? {
            return Ok((claim, None));
        }
        if !matches!(self.exercise_style, ExerciseStyle::European) {
            return Err(finstack_quant_core::Error::Validation(
                "CommoditySpotOption Monte Carlo supports European exercise only".into(),
            ));
        }
        let t = self.time_to_expiry(as_of)?;

        // One exact joint Gaussian terminal transition under the supplied
        // pricing law and authored initial factor split. Solve effective long
        // drift directly in log space to match the fixing-basis forward.
        const PIN_RELATIVE_TOLERANCE: f64 = 1e-12;
        let process = SchwartzSmithProcess::from_spot(
            mc_params.params.clone(),
            self.required_spot(market)?,
            mc_params.initial_short_deviation,
        )?
        .pin_expected_spot(
            t,
            self.forward_price(market, as_of)?,
            PIN_RELATIVE_TOLERANCE,
        )?;
        let disc_scheme = ExactSchwartzSmith::new();

        // Discount once to the actual payment date.
        let payment_date = self.effective_payment_date();
        let df = if as_of == payment_date {
            1.0
        } else {
            market
                .get_discount(self.discount_curve_id.as_str())?
                .df_between_dates(as_of, payment_date)?
        };

        let seed = mc_params.seed;
        let time_grid = TimeGrid::uniform(t, 1)?;
        let time_grid_values = time_grid.get_times().to_vec();
        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                self.expiry,
                [],
            );
        // This registered pricer selects its execution mode. WASM runs the
        // same independent Philox path streams serially.
        let mut engine_config = McEngineConfig::new(
            mc_params.num_paths,
            time_grid,
            !cfg!(target_arch = "wasm32"),
            false,
        )
        .with_process(&process);
        engine_config.seed = Some(seed);
        engine_config.settlement_date = Some(payment_date);
        if let Some(metadata) = &mut engine_config.process_params {
            // Payoffs and their PVs are per unit. Retain the position conversion
            // separately so capture cannot alter numerical scaling or reduction.
            metadata.basis = Some("per_unit".into());
            metadata.add_param("quantity", self.quantity);
            metadata.add_param("multiplier", self.multiplier);
            metadata.add_param("position_sign", self.position.sign());
            metadata.add_param("initial_short_deviation", mc_params.initial_short_deviation);
        }
        let engine = McEngine::new(engine_config);

        let rng = PhiloxRng::with_stream(seed, 0);
        let initial_state = process.initial_state().to_vec();
        let maturity_step = 1usize;

        let payoff = European::new(self.option_type, self.strike, 1.0, maturity_step)?
            .with_observation_dates(dates);
        let estimate = engine
            .price(McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc_scheme,
                initial_state: &initial_state,
                payoff: &payoff,
                currency: self.underlying.currency,
                discount_factor: df,
            })?
            .estimate;

        // The engine prices one unit; the position estimate scales the mean,
        // its confidence bounds (reordered for a short) and the dispersion
        // statistics by the signed position size.
        let scale = self.position.sign() * self.quantity * self.multiplier;
        let currency = self.underlying.currency;
        let pv = Money::from_model_value(estimate.mean.amount() * scale, currency)?;
        let ci_95 = match estimate.ci_95 {
            Some((lo, hi)) => {
                let (a, b) = (lo.amount() * scale, hi.amount() * scale);
                Some((
                    Money::from_model_value(a.min(b), currency)?,
                    Money::from_model_value(a.max(b), currency)?,
                ))
            }
            None => None,
        };
        let position = finstack_quant_models::monte_carlo::results::MoneyEstimate {
            mean: pv,
            stderr: estimate.stderr.map(|se| se * scale.abs()),
            ci_95,
            std_dev: estimate.std_dev.map(|sd| sd * scale.abs()),
            ..estimate.clone()
        };
        Ok((
            pv,
            Some((
                finstack_quant_valuations_core::results::MonteCarloValuationDetails {
                    model_key:
                        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloSchwartzSmith,
                    standard_error: position.stderr,
                    training_paths: 0,
                    training_simulated_paths: 0,
                    make_whole_training_paths: 0,
                    make_whole_training_simulated_paths: 0,
                    estimator_paths: estimate.num_paths,
                    simulated_paths: estimate.num_simulated_paths,
                    seed,
                    time_grid: time_grid_values,
                    sampling: estimate.sampling,
                },
                position,
            )),
        ))
    }
}
