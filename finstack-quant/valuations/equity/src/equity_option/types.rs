//! Equity option instrument definition and Black–Scholes helpers.
//!
//! # Dividend Handling
//!
//! This implementation uses a **continuous dividend yield** model (parameter `q` in BSM).
//! The dividend yield is provided via `div_yield_id` as a unitless scalar representing
//! the annualized continuous dividend yield.
//!
//! ## Continuous vs Discrete Dividends
//!
//! **Continuous dividend yield** (implemented here) is appropriate for:
//! - Index options (e.g., SPX, NDX) where dividend yield is well-defined
//! - Long-dated options where discrete effects average out
//! - Options on indices with many constituents and frequent ex-dates
//!
//! **Discrete dividends** are important for:
//! - Single-stock options near ex-dividend dates
//! - Short-dated options where discrete jumps are material
//! - High-yield stocks with large dividend payments
//!
//! ## Discrete Dividend Adjustment
//!
//! For stocks with known discrete dividends, use the **spot adjustment method**:
//! ```text
//! S_adj = S - Σ D_i × e^{-r × t_i}  (for all dividends D_i at times t_i before expiry)
//! ```
//!
//! The `discrete_dividends` field selects the model by exercise style:
//! - European pricing uses the escrowed-dividend spot adjustment.
//! - American and Bermudan tree pricing evolves the escrowed stock component
//!   but restores remaining dividend value at each exercise node. This creates
//!   the contractual ex-date jump in the exercise decision while retaining a
//!   stable recombining lattice.
//!
//! When no discrete schedule is provided, pricing uses the continuous `q`
//! model. The one-dimensional PDE pricer rejects American discrete-dividend
//! contracts; select the tree pricer for that combination.
//!
//! ## Example: Manual Discrete Dividend Adjustment
//!
//! ```text
//! // Stock at $100, dividend of $2 in 0.25 years, r = 5%, T = 0.5 years
//! let spot = 100.0;
//! let dividend = 2.0;
//! let t_div = 0.25;
//! let r = 0.05;
//!
//! // Adjusted spot for BSM pricing
//! let s_adj = spot - dividend * (-r * t_div).exp();
//! // s_adj ≈ 98.01
//! ```
//!
//! # Market Data Validation
//!
//! When `div_yield_id` is set, the lookup **must succeed**. A failed lookup returns
//! an error rather than silently defaulting to zero. This prevents market data
//! configuration errors from affecting P&L calculations.
//!
//! # References
//!
//! - Hull, J. C. (2018). *Options, Futures, and Other Derivatives* (10th ed.). Chapter 17. `docs/REFERENCES.md#hull-options-futures`
//! - Haug, E. G. (2007). *The Complete Guide to Option Pricing Formulas* (2nd ed.). Section 2.8. `docs/REFERENCES.md#haug-2007-option-formulas`
//! - QuantLib: `AnalyticEuropeanEngine` with `DividendVanillaOption`

// pricing formulas are implemented in the pricing engine; keep this module free of direct math imports
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::{
    HorizonHold, OptionGreekKind, OptionGreeks, OptionGreeksProvider, OptionGreeksRequest,
    SettlementType,
};
use time::macros::date;

use finstack_quant_core::validation;
use finstack_quant_valuations_core::impl_instrument_base;

/// Observed exercise or expiry state for an equity option.
///
/// From `date` onward the option pricer uses this fixed lifecycle state rather
/// than re-running the live option model. Cash settlement fixes the intrinsic
/// payoff from `spot`; physical settlement retains the marked delivery
/// obligation until `settlement_date`.
#[derive(
    PartialEq, Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct EquityOptionExercise {
    /// Exercise date, or the expiry observation date for an unexercised option.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Observed underlying level used to determine the fixed cash payoff.
    pub spot: f64,
    /// Contractual cash-payment or physical-delivery date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// Whether the option was exercised or automatically assigned.
    pub exercised: bool,
    /// Proof that an exercised obligation has been settled/discharged (required when `as_of > settlement_date`).
    #[serde(default)]
    pub discharged: bool,
}

impl EquityOptionExercise {
    /// Create an observed exercise or expiry state.
    ///
    /// # Arguments
    ///
    /// * `date` - Exercise date, or expiry date for an unexercised observation.
    /// * `spot` - Positive finite observed underlying level in strike-price units.
    /// * `settlement_date` - Cash-payment or physical-delivery date, on or after `date`.
    /// * `exercised` - Whether exercise or assignment occurred.
    #[must_use]
    pub fn new(date: Date, spot: f64, settlement_date: Date, exercised: bool) -> Self {
        Self {
            date,
            spot,
            settlement_date,
            exercised,
            discharged: false,
        }
    }

    /// Mark this exercise record as discharged after settlement completed.
    #[must_use]
    pub fn with_discharged(mut self, discharged: bool) -> Self {
        self.discharged = discharged;
        self
    }
}

/// Equity option instrument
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
pub struct EquityOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying equity ticker symbol
    pub underlying_ticker: String,
    /// Strike price
    pub strike: f64,
    /// Option type (call or put)
    pub option_type: OptionType,
    /// Exercise style. American exercise includes both sides of an interior cash-dividend transfer.
    #[serde(default)]
    #[builder(default)]
    pub exercise_style: ExerciseStyle,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional contractual cash payment date `P >= expiry` (defaults to `expiry` when unset).
    ///
    /// European models discount the payoff fixed at `expiry` using `D(as_of, P)` instead of `D(as_of, expiry)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Number of underlying units the option is written on; PV and Greeks scale linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// Model year fraction for volatility, dividend carry and exercise times. Discount factors retain the curve's own date convention.
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Settlement type (physical or cash)
    pub settlement: SettlementType,
    /// Observed exercise or expiry state.
    ///
    /// Required from expiry onward. It fixes cash-settled intrinsic value or
    /// identifies a physical-delivery obligation through its settlement date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exercise: Option<EquityOptionExercise>,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Equity spot price identifier
    pub spot_id: PriceId,
    /// Strike-indexed Black volatility surface with an expiry clock anchored on the valuation date.
    pub vol_surface_id: CurveId,
    /// Optional continuous dividend yield identifier.
    ///
    /// The dividend yield should be a unitless scalar representing the annualized
    /// continuous dividend yield (e.g., 0.02 for 2%). This is used in the BSM model
    /// as the `q` parameter: `d1 = (ln(S/K) + (r - q + σ²/2)T) / (σ√T)`.
    ///
    /// # Semantics by value
    ///
    /// - **`Some(id)`** — the lookup MUST succeed. A missing market scalar
    ///   (or a non-unitless type) returns a hard error rather than silently
    ///   defaulting to zero, preventing market-data configuration errors
    ///   from quietly distorting P&L.
    /// - **`None`** — there is *no implicit default curve*. The pricer treats
    ///   the underlying as having **zero continuous dividend yield**. This is
    ///   correct for non-dividend-paying single stocks; for index options
    ///   (typically ~2% yield) callers should set `div_yield_id` explicitly.
    ///
    /// With live cash distributions, American and Bermudan lattices require
    /// this yield to exclude the scheduled cash. European Black pricing and
    /// physical exercise delivery reject combining `div_yield_id` with future
    /// `discrete_dividends`; callers must elect a single carry mode.
    pub div_yield_id: Option<PriceId>,
    /// Optional explicit discrete cash dividend events (`event_id`, `ex_date`, `pay_date`, `amount`).
    ///
    /// # Reference
    ///
    /// - Haug, Haug, Lewis (2003). "Back to Basics: a new approach to the
    ///   discrete dividend problem"
    #[builder(default)]
    #[serde(default)]
    pub discrete_dividends: Vec<finstack_quant_core::market_data::dividends::DividendEvent>,
    /// Exercise schedule for Bermudan options.
    ///
    /// Required when `exercise_style` is `Bermudan`. Each date represents a time
    /// at which early exercise is permitted. Dates before as_of or after expiry
    /// are filtered out automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<finstack_quant_core::wire::DateWire>>")]
    /// A date-only Bermudan opportunity is exercised on the ex-dividend stock when dates coincide.
    pub exercise_dates: Option<Vec<Date>>,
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

finstack_quant_valuations_core::validate_on_deserialize!(EquityOption);

/// Inputs of [`EquityOption::european`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityOptionParams {
    /// Trade identifier stored on the option and used in results and serialization.
    pub id: InstrumentId,
    /// Underlying equity ticker; the spot id is `{ticker}-SPOT` and the
    /// volatility surface id is `{ticker}-VOL`.
    pub ticker: String,
    /// Option strike in `currency` per underlying unit.
    pub strike: f64,
    /// Option expiry date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Number of underlying units; PV scales linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// `call` (pays on the underlying finishing above the strike) or `put`.
    pub option_type: OptionType,
    /// Exact identifier of the discount curve in `currency`. No curve id is
    /// inferred from the currency code.
    pub discount_curve_id: CurveId,
}

impl EquityOption {
    /// Validate structural and lifecycle invariants.
    ///
    /// Checks strike/quantity validity and, when an exercise observation is
    /// present, verifies its date, spot, settlement date, and exercise-style
    /// compatibility.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        validation::validate_f64_finite(self.strike, "equity option strike")?;
        validation::validate_f64_positive(self.strike, "equity option strike")?;
        validation::validate_f64_finite(self.quantity, "equity option quantity")?;
        if self.quantity == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityOption.quantity must be non-zero".into(),
            ));
        }
        if let Some(payment_date) = self.payment_date
            && payment_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityOption '{}' payment_date ({payment_date}) must be on or after expiry ({})",
                self.id, self.expiry
            )));
        }
        crate::underlying::validate_dividend_events(
            &self.discrete_dividends,
            self.currency,
            &format!("EquityOption '{}'", self.id),
        )?;
        for event in &self.discrete_dividends {
            validation::validate_f64_positive(
                event.get_amount().amount(),
                "equity option discrete dividend",
            )?;
        }
        if self.exercise_style == ExerciseStyle::Bermudan {
            let Some(dates) = self.exercise_dates.as_deref() else {
                return Err(finstack_quant_core::Error::Validation(
                    "Bermudan equity option requires exercise_dates".into(),
                ));
            };
            if dates.is_empty() {
                return Err(finstack_quant_core::Error::Validation(
                    "Bermudan equity option exercise_dates must be non-empty".into(),
                ));
            }
            if dates.windows(2).any(|window| window[0] >= window[1]) {
                return Err(finstack_quant_core::Error::Validation(
                    "Bermudan equity option exercise_dates must be strictly increasing".into(),
                ));
            }
            if dates.iter().any(|&date| date > self.expiry) {
                return Err(finstack_quant_core::Error::Validation(
                    "Bermudan equity option exercise_dates must not exceed expiry".into(),
                ));
            }
        }
        if let Some(exercise) = self.exercise {
            if exercise.exercised && self.settlement == SettlementType::Cash {
                validation::validate_f64_finite(exercise.spot, "equity option exercise spot")?;
                validation::validate_f64_positive(exercise.spot, "equity option exercise spot")?;
            }
            if exercise.date > self.expiry {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Equity option exercise date {} is after expiry {}",
                    exercise.date, self.expiry
                )));
            }
            if exercise.settlement_date < exercise.date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Equity option settlement date {} precedes exercise date {}",
                    exercise.settlement_date, exercise.date
                )));
            }
            if !exercise.exercised && exercise.date != self.expiry {
                return Err(finstack_quant_core::Error::Validation(
                    "An unexercised equity option observation must be dated at expiry".into(),
                ));
            }
            match self.exercise_style {
                ExerciseStyle::European if exercise.date != self.expiry => {
                    return Err(finstack_quant_core::Error::Validation(
                        "European equity option exercise must occur on expiry".into(),
                    ));
                }
                ExerciseStyle::Bermudan
                    if exercise.exercised
                        && self
                            .exercise_dates
                            .as_ref()
                            .is_none_or(|dates| !dates.contains(&exercise.date)) =>
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "Bermudan equity option exercise date is not in exercise_dates".into(),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Create a canonical example equity option for testing and documentation.
    ///
    /// Returns an at-the-money SPX call option with 6 months to expiry.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("SPX-CALL-4500"))
            .underlying_ticker("SPX".to_string())
            .strike(4500.0)
            .option_type(OptionType::Call)
            .exercise_style(ExerciseStyle::European)
            .expiry(date!(2024 - 06 - 21))
            .quantity(100.0)
            .currency(Currency::USD)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id(PriceId::new("EQUITY-SPOT"))
            .vol_surface_id(CurveId::new("EQUITY-VOL"))
            .div_yield_id_opt(Some(PriceId::new("EQUITY-DIVYIELD")))
            .attributes(Attributes::new())
            .build()
    }

    /// Create a cash-settled European option with the generic default market-data ids.
    ///
    /// The discount curve is `params.discount_curve_id` exactly; spot uses
    /// `{ticker}-SPOT` and volatility uses `{ticker}-VOL`. The default has
    /// zero continuous dividend yield. Use [`Self::builder`] to designate
    /// other market inputs.
    ///
    /// # Errors
    ///
    /// Returns an error if the builder fails validation.
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, ticker, strike, expiry, quantity, currency,
    ///   call/put and discount curve; see [`EquityOptionParams`].
    pub fn european(params: EquityOptionParams) -> finstack_quant_core::Result<Self> {
        let EquityOptionParams {
            id,
            ticker,
            strike,
            expiry,
            quantity,
            currency,
            option_type,
            discount_curve_id,
        } = params;
        let spot_id = format!("{ticker}-SPOT");
        let vol_id = format!("{ticker}-VOL");
        Self::builder()
            .id(id)
            .underlying_ticker(ticker)
            .strike(strike)
            .option_type(option_type)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .quantity(quantity)
            .currency(currency)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(discount_curve_id)
            .spot_id(PriceId::new(spot_id))
            .vol_surface_id(CurveId::new(vol_id))
            .attributes(Attributes::new())
            .build()
    }

    /// Black-Scholes inputs for one unit of this option, resolved from the
    /// market as the Black pricer reads them.
    ///
    /// European Black uses spot net of live cash dividends. Early exercise
    /// uses quoted spot and the residual yield alongside the option's same-day
    /// cash schedule. Rate and volatility are those of the
    /// option's discount curve and volatility surface (or quoted override)
    /// at the model time to expiry.
    ///
    /// # Arguments
    ///
    /// * `market` - Spot, dividend, discount and volatility inputs named by the option.
    /// * `as_of` - Valuation date; the time to expiry runs from it on the option's day count.
    ///
    /// # Errors
    ///
    /// Propagates missing market data and the input validation of the Black pricer.
    pub fn option_market_params(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_models::types::OptionMarketParams> {
        let inputs = super::pricing::collect_inputs(self, market, as_of)?;
        Ok(finstack_quant_models::types::OptionMarketParams {
            spot: inputs.spot,
            strike: self.strike,
            rate: inputs.r,
            dividend_yield: inputs.q,
            volatility: inputs.sigma,
            time_to_expiry: inputs.t_vol,
            option_type: self.option_type,
        })
    }

    /// Recover decimal annual volatility for a live European Black–Scholes option
    /// using the shared bounded solver with explicit [`IvControls`].
    ///
    /// # Arguments
    ///
    /// * `market` - Spot, dividend and discount inputs; the solver uses `black_scholes` carry and payment discounting.
    /// * `as_of` - Valuation date, strictly before expiry and any observed exercise.
    /// * `target_price` - Observed option premium: finite total trade PV in the notional currency, including the signed contract multiplier (non-negative for long positions, non-positive for short positions).
    /// * `controls` - Explicit volatility search bounds, iteration budget, and paired gross + OTM time-value replay tolerances.
    ///
    /// # Errors
    ///
    /// Returns a validation error for non-European exercise, non-finite or zero quantity, settled exercise, non-finite or sign-mismatched prices, or replay failures; propagates market and convergence errors.
    pub fn implied_vol(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        target_price: f64,
        controls: &finstack_quant_models::closed_form::IvControls,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::Error;
        use finstack_quant_models::closed_form::{OptionModel, implied_vol as solve_iv};
        if self.exercise_style != ExerciseStyle::European {
            return Err(Error::Validation(
                "equity implied_vol requires a live European Black-Scholes option".into(),
            ));
        }
        let quantity = self.quantity;
        if !target_price.is_finite() || !quantity.is_finite() || quantity == 0.0 {
            return Err(Error::Validation(
                "equity implied vol requires finite PV and finite non-zero quantity".into(),
            ));
        }
        let target_unit = target_price / quantity;
        if !target_unit.is_finite() || target_unit < 0.0 {
            return Err(Error::Validation(
                "equity implied vol requires target_price to match the sign of quantity".into(),
            ));
        }
        if as_of >= self.expiry || self.exercise.is_some_and(|exercise| as_of >= exercise.date) {
            return Err(Error::Validation(
                "equity implied vol requires a live, unexercised option".into(),
            ));
        }
        let inputs = super::pricing::collect_base_inputs_for_iv(self, market, as_of)?;
        let payment_scale = inputs.payment_scale();
        if !payment_scale.is_finite() || payment_scale <= 0.0 {
            return Err(Error::Validation(
                "equity implied vol requires positive finite payment_scale (D(V,P) / D(V,E))"
                    .into(),
            ));
        }
        // Convert observed payment-date premium back to expiry-date Black-Scholes premium.
        let target_fixing = target_unit / payment_scale;
        let scaled_controls = finstack_quant_models::closed_form::IvControls::new(
            controls.get_max_vol(),
            controls.get_vol_tol(),
            controls.get_max_iterations(),
            controls.get_price_abs_tol() / (quantity.abs() * payment_scale),
            controls.get_price_rel_tol(),
        )?;
        let model = OptionModel::BlackScholes {
            spot: inputs.spot,
            strike: self.strike,
            rate: inputs.r,
            div_yield: inputs.q,
            expiry: inputs.t_vol,
            is_call: self.option_type == OptionType::Call,
        };
        solve_iv(&model, target_fixing, &scaled_controls)
    }
}

impl OptionGreeksProvider for EquityOption {
    fn selected_model_greek(
        &self,
        kind: OptionGreekKind,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> finstack_quant_core::Result<Option<f64>> {
        super::metrics::selected_model::selected_equity_greek(kind, context).map(Some)
    }

    fn option_greeks_with_context(
        &self,
        context: &finstack_quant_valuations_core::metrics::MetricContext,
        request: &OptionGreeksRequest,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        let overrides = context.get_metric_pricing_overrides();
        let theta_period =
            finstack_quant_valuations_core::metrics::sensitivities::theta::theta_period(context);
        self.native_greeks(
            &context.curves,
            context.as_of,
            request,
            NativeGreeksSeeds {
                tree: context.ext(),
                european: context.ext(),
                context_overrides: overrides,
                theta_period: Some(theta_period),
            },
        )
    }

    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        request: &OptionGreeksRequest,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        self.native_greeks(market, as_of, request, NativeGreeksSeeds::default())
    }
}

#[derive(Default)]
struct NativeGreeksSeeds<'a> {
    tree: Option<&'a super::pricing::TreeValuation>,
    european: Option<&'a super::pricing::EuropeanValuation>,
    context_overrides: Option<
        &'a finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    >,
    theta_period: Option<finstack_quant_core::dates::Tenor>,
}

impl EquityOption {
    fn native_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        request: &OptionGreeksRequest,
        seeds: NativeGreeksSeeds<'_>,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        use crate::equity_option::pricing;
        let NativeGreeksSeeds {
            tree,
            european,
            context_overrides,
            theta_period,
        } = seeds;
        let mut greeks = OptionGreeks::default();
        let tree_bumps = context_overrides
            .map(|o| &o.bump_config)
            .unwrap_or(&self.metric_pricing_overrides.bump_config);
        let tree_theta_period = theta_period
            .or(self.metric_pricing_overrides.theta_period)
            .unwrap_or_else(finstack_quant_core::dates::Tenor::daily);
        match request.greek {
            OptionGreekKind::Delta
            | OptionGreekKind::Gamma
            | OptionGreekKind::Vega
            | OptionGreekKind::Theta
            | OptionGreekKind::Rho => {
                if let Some(state) = tree {
                    return state.greek(self, as_of, request.greek, tree_bumps, tree_theta_period);
                }
                if self.exercise_style != ExerciseStyle::European
                    && as_of < self.expiry
                    && self.exercise.is_none_or(|exercise| as_of < exercise.date)
                {
                    return pricing::TreeValuation::new(self, market, as_of)?.greek(
                        self,
                        as_of,
                        request.greek,
                        tree_bumps,
                        tree_theta_period,
                    );
                }
                let computed = if let Some(seed) = european {
                    pricing::compute_european_greeks_from_inputs(
                        self,
                        market,
                        as_of,
                        &seed.inputs,
                        Some(seed.disc_curve.as_ref()),
                    )?
                } else {
                    pricing::compute_greeks(self, market, as_of)?
                };
                greeks.delta = Some(computed.delta);
                greeks.gamma = Some(computed.gamma);
                greeks.vega = Some(computed.vega);
                greeks.theta = Some(computed.theta);
                greeks.rho_bp = Some(computed.rho);
            }
            OptionGreekKind::Vanna => {
                if let Some(value) = pricing::compute_european_fd_second_order(
                    self,
                    market,
                    as_of,
                    request.bumps,
                    OptionGreekKind::Vanna,
                )? {
                    greeks.vanna = Some(value);
                } else {
                    greeks.vanna = self.fd_second_order_greek(
                        market,
                        as_of,
                        OptionGreekKind::Vanna,
                        None,
                        request.bumps,
                    )?;
                }
            }
            OptionGreekKind::Volga => {
                let base_pv = request.require_base_pv()?;
                if let Some(value) = pricing::compute_european_fd_second_order(
                    self,
                    market,
                    as_of,
                    request.bumps,
                    OptionGreekKind::Volga,
                )? {
                    greeks.volga = Some(value);
                } else {
                    greeks.volga = self.fd_second_order_greek(
                        market,
                        as_of,
                        OptionGreekKind::Volga,
                        Some(base_pv),
                        request.bumps,
                    )?;
                }
            }
            OptionGreekKind::ForeignRho => {}
        }
        Ok(greeks)
    }

    fn fd_second_order_greek(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        kind: finstack_quant_valuations_core::instruments::OptionGreekKind,
        base_pv: Option<f64>,
        bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    ) -> finstack_quant_core::Result<Option<f64>> {
        use finstack_quant_core::money::Money;
        use finstack_quant_valuations_core::instruments::OptionGreekKind;
        use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
            GenericFdVanna, GenericFdVolga,
        };
        use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
        use std::sync::Arc;

        if self
            .exercise
            .as_ref()
            .is_some_and(|exercise| exercise.date <= as_of)
        {
            return Ok(Some(0.0));
        }

        let base_money = match base_pv {
            Some(pv) => Money::from_model_value(pv, self.currency)?,
            None => Money::from((0_i64, self.currency)),
        };
        let mut overrides = self.metric_pricing_overrides.clone();
        overrides.bump_config.spot_bump_decimal = Some(bumps.spot_bump_decimal);
        overrides.bump_config.vol_bump_decimal = Some(bumps.vol_bump_decimal);

        let mut context = MetricContext::new(
            Arc::new(self.clone()),
            Arc::new(market.clone()),
            as_of,
            base_money,
            MetricContext::default_config(),
        );
        context.set_metric_pricing_overrides(Some(overrides));

        let value = match kind {
            OptionGreekKind::Vanna => GenericFdVanna.calculate(&mut context)?,
            OptionGreekKind::Volga => GenericFdVolga.calculate(&mut context)?,
            _ => return Ok(None),
        };
        Ok(Some(value))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for EquityOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        crate::EQUITY
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.exercise_style {
            ExerciseStyle::European => {
                finstack_quant_valuations_core::pricer::ModelKey::BlackScholes
            }
            ExerciseStyle::American | ExerciseStyle::Bermudan => {
                finstack_quant_valuations_core::pricer::ModelKey::Tree
            }
        }
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        EquityOption::validate(self)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        Ok(crate::equity_vol_dependencies(
            &self.discount_curve_id,
            &self.spot_id,
            &self.vol_surface_id,
            Some(self.strike),
            self.div_yield_id.as_ref(),
        ))
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        use crate::equity_option::pricing;
        pricing::compute_pv(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::equity_option::pricing;
        Ok((pricing::compute_pv_raw(self, curves, as_of)?, self.currency))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(Some(self.exercise.map_or_else(
            || self.payment_date.unwrap_or(self.expiry),
            |state| state.settlement_date,
        )))
    }

    /// Physical delivery is worth the spot on the delivery date, which the
    /// exercise record does not hold.
    fn has_settlement_record(&self) -> bool {
        self.exercise
            .is_some_and(|state| !state.exercised || self.settlement == SettlementType::Cash)
    }

    /// Before expiry a Black or 1D PDE roll holds the opening effective volatility.
    /// A roll that reaches expiry exercises an in-the-money option at the held spot
    /// and settles it on the recorded settlement date, or at expiry without a record.
    /// An exercise recorded after `as_of` is unknown to the opening valuation, so
    /// the roll ignores it.
    ///
    /// # Arguments
    ///
    /// * `market` - Opening market supplying the active quote and held spot.
    /// * `as_of` - Opening valuation date and calibration date of any Black quote.
    /// * `rolled_date` - Horizon date at which the prepared copy will be priced.
    /// * `model` - Model selected for horizon pricing, determining whether to hold an opening Black quote.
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
            HorizonHold {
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
        model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: HorizonHold,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        use finstack_quant_valuations_core::pricer::ModelKey;
        if self.exercise.is_some_and(|state| state.date <= as_of) {
            return Ok(None);
        }
        let mut held = self.clone();
        if rolled_date < self.expiry {
            let quotes = &mut held.instrument_pricing_overrides.market_quotes;
            let hold_volatility = hold.volatility
                && quotes.implied_volatility.is_none()
                && matches!(model, ModelKey::BlackScholes | ModelKey::PdeCrankNicolson1D);
            let forget_exercise = hold.observations && self.exercise.is_some();
            if !hold_volatility && !forget_exercise {
                return Ok(None);
            }
            if hold_volatility {
                // Freeze the opening quote in model units before shortening the model horizon.
                quotes.implied_volatility =
                    Some(super::pricing::collect_inputs(self, market, as_of)?.sigma);
            }
            if forget_exercise {
                held.exercise = None;
            }
            return Ok(Some(Box::new(held)));
        }
        // Never leak a future realized exercise spot into held-market carry/theta.
        // Do not synthesize an exercise decision when none is recorded on the contract.
        if hold.observations
            && let Some(existing) = self.exercise
            && existing.date > as_of
        {
            held.exercise = None;
            return Ok(Some(Box::new(held)));
        }
        Ok(None)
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

        let Some(exercise) = self.exercise else {
            return Ok(None);
        };
        if !exercise.exercised || !exercise.discharged || self.settlement != SettlementType::Cash {
            return Ok(None);
        }
        self.validate()?;
        let due = exercise.settlement_date;
        if !(due > start && due <= end) {
            return Ok(Some(PeriodCash::zero(currency)));
        }
        let known = curves
            .get_fixings_known_through()
            .is_some_and(|known| known >= due);
        if !known {
            // Let `terminal_settlement` run the held-market roll so future
            // realized exercise observations never leak into opening carry.
            return Ok(None);
        }
        let intrinsic = match self.option_type {
            OptionType::Call => exercise.spot - self.strike,
            OptionType::Put => self.strike - exercise.spot,
        };
        let paid = finstack_quant_core::money::Money::from_model_value(
            intrinsic * self.quantity,
            self.currency,
        )?;
        PeriodCash::paid_on(paid, false, curves, due, currency).map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for EquityOption {
    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        let mut flows = Vec::new();
        let repr = if let Some(exercise) = self.exercise
            && as_of >= exercise.date
            && exercise.exercised
        {
            if as_of > exercise.settlement_date {
                if !exercise.discharged {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "EquityOption '{}' exercised settlement {} is past due on {as_of} without discharge proof (set exercise.discharged = true)",
                        self.id, exercise.settlement_date
                    )));
                }
                finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
            } else if exercise.discharged {
                finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
            } else if self.settlement == SettlementType::Physical {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityOption '{}' exercised physical delivery on {} cannot be represented as a cash-only schedule before discharge",
                    self.id, exercise.settlement_date
                )));
            } else {
                let intrinsic = match self.option_type {
                    OptionType::Call => exercise.spot - self.strike,
                    OptionType::Put => self.strike - exercise.spot,
                };
                let amount = intrinsic * self.quantity;
                if amount != 0.0 {
                    flows.push((
                        exercise.settlement_date,
                        finstack_quant_core::money::Money::from_model_value(amount, self.currency)?,
                    ));
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
                } else {
                    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
                }
            }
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
#[path = "tests/types.rs"]
mod tests;
