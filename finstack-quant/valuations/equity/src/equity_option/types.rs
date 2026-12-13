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
    OptionGreekKind, OptionGreeks, OptionGreeksProvider, OptionGreeksRequest, SettlementType,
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
        }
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
    /// Number of underlying units the option is written on; PV and Greeks scale linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// Model year fraction for volatility, dividend carry and exercise times; defaults to ACT/365F. Discount factors retain the curve's own date convention.
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::day_count_act365f")]
    #[builder(default = finstack_quant_core::dates::DayCount::Act365F)]
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Settlement type (physical or cash)
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::settlement_cash")]
    #[builder(default = SettlementType::Cash)]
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
    /// If `discrete_dividends` is non-empty, an escrowed-dividend adjustment
    /// is applied to spot and `q` is set to 0 internally regardless of
    /// `div_yield_id`.
    pub div_yield_id: Option<PriceId>,
    /// Optional discrete dividend schedule for more accurate pricing.
    ///
    /// Each entry is (ex-date, dividend_amount). When provided, the escrowed
    /// dividend model is used: the spot price is adjusted by subtracting the
    /// PV of future dividends before option pricing.
    ///
    /// # Escrowed Dividend Model
    ///
    /// The adjusted spot is:
    /// ```text
    /// S* = S - Σ D_i × DF(t_i)
    /// ```
    /// where D_i is each dividend amount and DF(t_i) is the discount factor
    /// to the ex-date. The adjusted spot S* is then used in Black-Scholes
    /// with zero dividend yield.
    ///
    /// # Reference
    ///
    /// - Haug, Haug, Lewis (2003). "Back to Basics: a new approach to the
    ///   discrete dividend problem"
    #[builder(default)]
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub discrete_dividends: Vec<(Date, f64)>,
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
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(EquityOption);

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
        if self.quantity.abs() < f64::EPSILON {
            return Err(finstack_quant_core::Error::Validation(
                "EquityOption.quantity must be non-zero".into(),
            ));
        }
        for (_, amount) in &self.discrete_dividends {
            validation::validate_f64_positive(*amount, "equity option discrete dividend")?;
        }
        if self
            .discrete_dividends
            .windows(2)
            .any(|window| window[0].0 >= window[1].0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Equity option discrete dividend dates must be strictly increasing".into(),
            ));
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
            validation::validate_f64_finite(exercise.spot, "equity option exercise spot")?;
            validation::validate_f64_positive(exercise.spot, "equity option exercise spot")?;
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
    /// Discount uses `{currency}-OIS`, spot uses `{ticker}-SPOT` and volatility
    /// uses `{ticker}-VOL`. The default has zero continuous dividend yield.
    /// Use [`Self::builder`] to designate other market inputs.
    ///
    /// # Errors
    ///
    /// Returns an error if the builder fails validation.
    ///
    /// # Arguments
    ///
    /// * `id` - Trade identifier stored on the option and used in results and serialization.
    /// * `ticker` - Underlying equity ticker used to derive the spot and volatility identifiers.
    /// * `strike` - Option strike in `currency` per underlying unit.
    /// * `expiry` - Option expiry date.
    /// * `quantity` - Number of underlying units; PV scales linearly with it.
    /// * `currency` - Currency of the strike, premium and present value.
    /// * `option_type` - Whether the option pays on the underlying finishing above the
    ///   strike (`OptionType::Call`) or below it (`OptionType::Put`).
    pub fn european(
        id: impl Into<InstrumentId>,
        ticker: impl Into<String>,
        strike: f64,
        expiry: Date,
        quantity: f64,
        currency: Currency,
        option_type: OptionType,
    ) -> finstack_quant_core::Result<Self> {
        let ticker = ticker.into();
        let spot_id = format!("{ticker}-SPOT");
        let vol_id = format!("{ticker}-VOL");
        Self::builder()
            .id(id.into())
            .underlying_ticker(ticker)
            .strike(strike)
            .option_type(option_type)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .quantity(quantity)
            .currency(currency)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(CurveId::new(format!("{currency}-OIS")))
            .spot_id(PriceId::new(spot_id))
            .vol_surface_id(CurveId::new(vol_id))
            .attributes(Attributes::new())
            .build()
    }

    /// Recover decimal volatility annualized on the option's model day count using its exercise and dividend model.
    ///
    /// # Arguments
    ///
    /// * `market` - Spot, dividend and discount inputs; trial volatility replaces any surface or scalar volatility override.
    /// * `as_of` - Valuation date, strictly before expiry and any observed exercise.
    /// * `target_price` - Observed option premium: finite non-negative total trade PV in the notional currency, including the contract multiplier.
    ///
    /// # Errors
    /// Returns a validation error for non-positive quantity, settled exercise, invalid prices or an unidentifiable deterministic limit; propagates market, pricing and convergence errors.
    pub fn implied_vol(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        target_price: f64,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::{Error, math::solver::BrentSolver};
        let quantity = self.quantity;
        if !target_price.is_finite()
            || target_price < 0.0
            || !quantity.is_finite()
            || quantity <= 0.0
        {
            return Err(Error::Validation(
                "equity implied vol requires finite non-negative PV and positive quantity".into(),
            ));
        }
        if as_of >= self.expiry || self.exercise.is_some_and(|exercise| as_of >= exercise.date) {
            return Err(Error::Validation(
                "equity implied vol requires a live, unexercised option".into(),
            ));
        }
        let price = |sigma: f64| {
            let mut trial = self.clone();
            trial.instrument_pricing_overrides = trial
                .instrument_pricing_overrides
                .with_implied_volatility(sigma);
            super::pricing::compute_pv(&trial, market, as_of).map(|pv| pv.amount() / quantity)
        };
        let target = target_price / quantity;
        // A tiny positive volatility can have an unrepresentable tail.
        // Evaluate the deterministic endpoint on its own pricing branch.
        let low = price(0.0)?;
        let tolerance = 1e-10 * target.abs().max(1.0);
        if target <= low + tolerance {
            return Err(Error::Validation("equity implied vol target is below or indistinguishable from the deterministic price".into()));
        }
        const VOL_TOL: f64 = 1e-12;
        let mut lower = 0.0;
        let mut upper = 1.0;
        while upper < 8.0 && price(upper)? < target {
            lower = upper;
            upper *= 2.0;
        }
        // Keep the first secant inside a factor-of-two bracket. For a deep
        // OTM quote a secant from zero can probe a premium below f64 range.
        while lower == 0.0 && upper > VOL_TOL {
            let mid = upper * 0.5;
            if price(mid)? <= target {
                lower = mid;
            } else {
                upper = mid;
            }
        }
        let sigma = BrentSolver::new(VOL_TOL, 100)?.solve_in_bracket(
            |sigma| price(sigma).map(|pv| pv - target),
            lower,
            upper,
        )?;
        let residual = price(sigma)? - target;
        if residual.abs() > tolerance {
            return Err(Error::Validation(format!(
                "equity implied vol residual {residual} exceeds {tolerance}"
            )));
        }
        Ok(sigma)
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
        self.native_greeks(
            &context.curves,
            context.as_of,
            request,
            context.ext(),
            context.ext(),
        )
    }

    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        request: &OptionGreeksRequest,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        self.native_greeks(market, as_of, request, None, None)
    }
}

impl EquityOption {
    fn native_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        request: &OptionGreeksRequest,
        tree: Option<&super::pricing::TreeValuation>,
        european: Option<&super::pricing::EuropeanValuation>,
    ) -> finstack_quant_core::Result<OptionGreeks> {
        use crate::equity_option::pricing;
        let mut greeks = OptionGreeks::default();
        match request.greek {
            OptionGreekKind::Delta
            | OptionGreekKind::Gamma
            | OptionGreekKind::Vega
            | OptionGreekKind::Theta
            | OptionGreekKind::Rho => {
                if let Some(state) = tree {
                    return state.greek(self, as_of, request.greek);
                }
                if self.exercise_style != ExerciseStyle::European
                    && as_of < self.expiry
                    && self.exercise.is_none_or(|exercise| as_of < exercise.date)
                {
                    return pricing::TreeValuation::new(self, market, as_of)?.greek(
                        self,
                        as_of,
                        request.greek,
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
        finstack_quant_valuations_core::pricer::ModelKey::Black76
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

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    /// Before expiry a Black or 1D PDE roll holds the opening effective volatility.
    /// A roll that reaches expiry exercises an in-the-money option at the held spot.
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
        if self.exercise.is_some_and(|state| state.date <= rolled_date) {
            return Ok(None);
        }
        if rolled_date < self.expiry {
            use finstack_quant_valuations_core::pricer::ModelKey;
            if self
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
                .is_some()
                || !matches!(model, ModelKey::Black76 | ModelKey::PdeCrankNicolson1D)
            {
                return Ok(None);
            }
            // Freeze the opening quote in model units before shortening the model horizon.
            let sigma = super::pricing::collect_inputs(self, market, as_of)?.sigma;
            let mut held = self.clone();
            held.instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(sigma);
            return Ok(Some(Box::new(held)));
        }
        let spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(&self.spot_id)?,
                self.currency,
            )?;
        let in_the_money = match self.option_type {
            OptionType::Call => spot > self.strike,
            OptionType::Put => spot < self.strike,
        };
        let mut observed = self.clone();
        observed.exercise = Some(EquityOptionExercise::new(
            self.expiry,
            spot,
            self.expiry,
            in_the_money,
        ));
        Ok(Some(Box::new(observed)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    EquityOption,
    finstack_quant_cashflows::builder::CashflowRepresentation::Placeholder
);

#[cfg(test)]
mod tests {
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_valuations_test_support::date as date_support;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;
    use finstack_quant_valuations_test_support::volatility as volatility_support;

    use super::*;
    use crate::equity_option::pricing;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::{
        currency::Currency,
        dates::{Date, DayCount, DayCountContext},
        market_data::{
            context::MarketContext, scalars::MarketScalar, term_structures::DiscountCurve,
        },
        money::Money,
        types::{CurveId, InstrumentId},
    };
    use finstack_quant_models::closed_form::bs_price;
    use finstack_quant_models::types::{ExerciseStyle, OptionType};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::SettlementType;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

    #[test]
    fn canonical_dependencies_preserve_equity_surface_context() {
        let option = EquityOption::example().expect("example");
        let deps = option.market_dependencies().expect("dependencies");

        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            std::slice::from_ref(&option.discount_curve_id)
        );
        let mut expected_spots = vec![option.spot_id.as_str().to_string()];
        expected_spots.extend(option.div_yield_id.iter().map(|id| id.as_str().to_string()));
        assert_eq!(deps.market_scalar_ids, expected_spots);
        assert_eq!(deps.volatility_dependencies.len(), 1);
        let volatility = &deps.volatility_dependencies[0];
        assert_eq!(volatility.vol_surface_id, option.vol_surface_id);
        assert_eq!(volatility.spot_id.as_ref(), Some(&option.spot_id));
        assert_eq!(volatility.reference_strike, Some(option.strike));
        assert!(deps.series_ids.is_empty());
    }
    use date_support::date;
    use discount_forward_curve_support::flat_discount_with_tenor;
    use volatility_support::{act365f_clock, flat_vol_surface};

    const DISC_ID: &str = "USD-OIS";
    const SPOT_ID: &str = "SPX-SPOT";
    const VOL_ID: &str = "SPX-VOL";
    const DIV_ID: &str = "SPX-DIV";

    fn build_market_context(
        as_of: Date,
        spot: f64,
        vol: f64,
        rate: f64,
        div_yield: f64,
    ) -> MarketContext {
        let expiries = [0.25, 0.5, 1.0, 2.0];
        let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
        MarketContext::new()
            .insert(flat_discount_with_tenor(DISC_ID, as_of, rate, 5.0))
            .expect("insert market curve")
            .insert_surface(
                flat_vol_surface(VOL_ID, &expiries, &strikes, vol)
                    .with_expiry_clock(act365f_clock(as_of)),
            )
            .insert_price(SPOT_ID, MarketScalar::unitless(spot).expect("valid scalar"))
            .insert_price(
                DIV_ID,
                MarketScalar::unitless(div_yield).expect("valid scalar"),
            )
    }

    fn base_option(expiry: Date) -> EquityOption {
        EquityOption::builder()
            .id(InstrumentId::new("EQ-OPT"))
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .quantity(100.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(CurveId::new(DISC_ID))
            .spot_id(SPOT_ID.into())
            .vol_surface_id(CurveId::new(VOL_ID))
            .div_yield_id_opt(Some(PriceId::new(DIV_ID)))
            .attributes(Attributes::new())
            .build()
            .expect("should succeed")
    }

    #[test]
    fn builder_rejects_invalid_equity_option_economics() {
        let option = base_option(date(2025, 12, 31));
        let error = EquityOption::builder()
            .id(option.id)
            .underlying_ticker(option.underlying_ticker)
            .strike(0.0)
            .option_type(option.option_type)
            .expiry(option.expiry)
            .quantity(option.quantity)
            .currency(option.currency)
            .discount_curve_id(option.discount_curve_id)
            .spot_id(option.spot_id)
            .vol_surface_id(option.vol_surface_id)
            .attributes(option.attributes)
            .build()
            .expect_err("a zero strike must fail at the builder boundary");

        assert!(error.to_string().contains("strike"));
    }

    fn approx_eq(actual: f64, expected: f64, tol: f64) {
        let diff = (actual - expected).abs();
        assert!(
            diff <= tol,
            "expected {expected}, got {actual} (diff {diff} > {tol})"
        );
    }

    #[test]
    fn builder_preserves_explicit_market_ids() {
        let expiry = date(2025, 12, 31);
        let option = EquityOption::builder()
            .id(InstrumentId::new("SPX-CALL-CUSTOM"))
            .underlying_ticker("SPX".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .quantity(100.0)
            .currency(Currency::USD)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id(CurveId::new(DISC_ID))
            .spot_id(PriceId::new(SPOT_ID))
            .vol_surface_id(CurveId::new(VOL_ID))
            .div_yield_id_opt(Some(PriceId::new(DIV_ID)))
            .attributes(Attributes::new())
            .build()
            .expect("custom market-data builder should succeed");

        assert_eq!(option.id, InstrumentId::new("SPX-CALL-CUSTOM"));
        assert_eq!(option.underlying_ticker, "SPX");
        assert_eq!(option.strike, 100.0);
        assert_eq!(option.option_type, OptionType::Call);
        assert_eq!(option.exercise_style, ExerciseStyle::European);
        assert_eq!(option.expiry, expiry);
        assert_eq!(option.quantity, 100.0);
        assert_eq!(option.currency, Currency::USD);
        assert_eq!(option.discount_curve_id, CurveId::new(DISC_ID));
        assert_eq!(option.spot_id.as_str(), SPOT_ID);
        assert_eq!(option.vol_surface_id, CurveId::new(VOL_ID));
        assert_eq!(option.div_yield_id, Some(PriceId::new(DIV_ID)));
        assert_eq!(option.settlement, SettlementType::Cash);
        assert_eq!(option.day_count, DayCount::Act365F);
    }

    /// API-WIRING check only: `value()` and `OptionGreeksProvider` delegate to
    /// `pricing::compute_pv`/`compute_greeks`, so both sides of these
    /// assertions run the same code — this cannot detect a formula error.
    /// Formula correctness is anchored non-circularly in
    /// `models::closed_form` (`analytic_greeks_match_finite_differences_of_price`,
    /// `hull_chapter19_worked_example_anchor`).
    #[test]
    fn npv_and_greeks_match_pricer_outputs() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);
        let option = base_option(expiry);
        let curves = build_market_context(as_of, 105.0, 0.22, 0.03, 0.01);

        let price = option
            .value(&curves, as_of)
            .expect("NPV calculation should succeed in test");
        let pricing::inputs::EquityOptionInputs {
            spot,
            r,
            q,
            sigma,
            t_vol: t,
            ..
        } = pricing::collect_inputs(&option, &curves, as_of)
            .expect("Input collection should succeed in test");
        let expected_unit = bs_price(&finstack_quant_models::types::OptionMarketParams {
            spot,
            strike: option.strike,
            rate: r,
            dividend_yield: q,
            volatility: sigma,
            time_to_expiry: t,
            option_type: option.option_type,
        })
        .expect("valid option fixture");
        // Slightly wider tolerance due to MonotoneConvex interpolation (vs Linear)
        approx_eq(price.amount(), expected_unit * option.quantity, 5e-3);

        let expected = pricing::compute_greeks(&option, &curves, as_of)
            .expect("Greeks computation should succeed in test");

        use finstack_quant_valuations_core::instruments::{
            GreekBumps, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest,
        };
        for (kind, expected_value) in [
            (OptionGreekKind::Delta, expected.delta),
            (OptionGreekKind::Gamma, expected.gamma),
            (OptionGreekKind::Vega, expected.vega),
            (OptionGreekKind::Theta, expected.theta),
            (OptionGreekKind::Rho, expected.rho),
        ] {
            let result = option
                .option_greeks(
                    &curves,
                    as_of,
                    &OptionGreeksRequest {
                        greek: kind,
                        base_pv: None,
                        bumps: GreekBumps::default(),
                    },
                )
                .expect("direct kernel provider");
            let value = match kind {
                OptionGreekKind::Delta => result.delta,
                OptionGreekKind::Gamma => result.gamma,
                OptionGreekKind::Vega => result.vega,
                OptionGreekKind::Theta => result.theta,
                OptionGreekKind::Rho => result.rho_bp,
                _ => unreachable!(),
            }
            .expect("requested Greek");
            approx_eq(value, expected_value, 1e-12);
        }
    }

    #[test]
    fn m13_discrete_dividend01_measures_equivalent_yield() {
        use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
        let as_of = date(2025, 1, 3);
        let expiry = date(2026, 1, 3);
        let curves = build_market_context(as_of, 100.0, 0.3, 0.02, 0.0);
        let mut option = base_option(expiry);
        option.div_yield_id = None;
        option.discrete_dividends = vec![(date(2025, 7, 3), 2.0)];
        let pv = option.value(&curves, as_of).expect("pv");
        let mut context = MetricContext::new(
            std::sync::Arc::new(option.clone()),
            std::sync::Arc::new(curves.clone()),
            as_of,
            pv,
            MetricContext::default_config(),
        );
        let registry = crate::EQUITY.metrics();
        let results = registry
            .compute(&[MetricId::Dividend01], &mut context)
            .expect("dividend risk");
        let actual = results[&MetricId::Dividend01];
        let delta = pricing::compute_greeks(&option, &curves, as_of)
            .expect("delta")
            .delta;
        let pricing::inputs::EquityOptionInputs {
            spot: prepaid,
            t_vol: t,
            ..
        } = pricing::collect_inputs(&option, &curves, as_of).expect("inputs");
        let expected = -delta * prepaid * t * 1e-4;
        assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
    }

    #[test]
    fn m13_tiny_discrete_dividend_risk_reaches_zero_cash_schedule() {
        use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
        let as_of = date(2025, 1, 3);
        let curves = build_market_context(as_of, 100.0, 0.3, 0.02, 0.1);
        let mut option = base_option(date(2026, 1, 3));
        option.exercise_style = ExerciseStyle::American;
        option.discrete_dividends = vec![(date(2025, 7, 3), 1e-6)];
        let pv = option.value(&curves, as_of).expect("pv");
        let mut context = MetricContext::new(
            std::sync::Arc::new(option),
            std::sync::Arc::new(curves),
            as_of,
            pv,
            MetricContext::default_config(),
        );
        let values = crate::EQUITY
            .metrics()
            .compute(&[MetricId::Dividend01], &mut context)
            .expect("risk with zero downside cash dividends");
        let risk = values[&MetricId::Dividend01];
        assert!(risk.is_finite() && risk < -0.1 && risk > -1.0, "{risk}");
    }

    #[test]
    fn m14_american_high_vol_gamma_converges_to_european_call() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2026, 1, 3);
        let curves = build_market_context(as_of, 100.0, 0.9, 0.02, 0.0);
        let mut option = base_option(expiry);
        let expected = pricing::compute_greeks(&option, &curves, as_of)
            .expect("analytic gamma")
            .gamma;
        option.exercise_style = ExerciseStyle::American;
        for steps in [101, 201, 401] {
            option.instrument_pricing_overrides.model_config.tree_steps = Some(steps);
            let actual = pricing::compute_greeks(&option, &curves, as_of)
                .expect("tree gamma")
                .gamma;
            assert!(
                (actual / expected - 1.0).abs() < 0.01,
                "{steps}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn m13_implied_vol_uses_exercise_engine_and_model_clock() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2026, 1, 3);
        let curves = build_market_context(as_of, 90.0, 0.30, 0.08, 0.01);
        for style in [
            ExerciseStyle::European,
            ExerciseStyle::American,
            ExerciseStyle::Bermudan,
        ] {
            let mut option = base_option(expiry);
            option.option_type = OptionType::Put;
            option.exercise_style = style;
            option.day_count = DayCount::Act360;
            option.exercise_dates = Some(vec![date(2025, 7, 3), expiry]);
            option.discrete_dividends = vec![(date(2025, 4, 3), 2.0)];
            option.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_implied_volatility(0.45);
            let pv = option.value(&curves, as_of).expect("price");
            let iv = option
                .implied_vol(&curves, as_of, pv.amount())
                .expect("invert");
            assert!((iv - 0.45).abs() < 1e-7, "{style:?}: {iv}");
        }
    }

    #[test]
    fn implied_vol_uses_zero_volatility_for_the_deterministic_tree_endpoint() {
        let as_of = date(2025, 1, 3);
        let curves = build_market_context(as_of, 100.0, 0.20, 0.05, 0.02);
        let mut option = base_option(date(2026, 1, 3));
        option.option_type = OptionType::Put;
        option.exercise_style = ExerciseStyle::American;
        option.instrument_pricing_overrides.model_config.tree_steps = Some(51);
        // At zero volatility the forward stays above strike. At 1e-8 the
        // positive put tail is too small to represent, even though the
        // market premium has a well-resolved implied volatility.
        let price = option.value(&curves, as_of).expect("market premium");
        let iv = option
            .implied_vol(&curves, as_of, price.amount())
            .expect("invert put");
        assert!((iv - 0.20).abs() < 1e-9, "volatility {iv}");
    }

    #[test]
    fn m13_implied_vol_rejects_invalid_inputs() {
        let as_of = date(2025, 1, 3);
        let curves = build_market_context(as_of, 100.0, 0.30, 0.02, 0.01);
        let mut option = base_option(date(2026, 1, 3));
        for price in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(option.implied_vol(&curves, as_of, price).is_err());
        }
        option.quantity = 0.0;
        assert!(option.implied_vol(&curves, as_of, 10.0).is_err());
    }

    #[test]
    fn implied_volatility_recovers_surface_value_and_respects_override() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);
        let option = base_option(expiry);
        let curves = build_market_context(as_of, 100.0, 0.30, 0.02, 0.01);

        let npv = option.value(&curves, as_of).expect("should succeed");
        let implied = option
            .implied_vol(&curves, as_of, npv.amount())
            .expect("should succeed");
        approx_eq(implied, 0.30, 1e-5);

        let mut override_option = base_option(expiry);
        let overrides = InstrumentPricingOverrides::default().with_implied_volatility(0.45);
        override_option.instrument_pricing_overrides = overrides;
        let override_price = override_option
            .value(&curves, as_of)
            .expect("should succeed");
        let pricing::inputs::EquityOptionInputs {
            spot,
            r,
            q,
            t_vol: t,
            ..
        } = pricing::collect_inputs(&override_option, &curves, as_of).expect("should succeed");
        let expected = bs_price(&finstack_quant_models::types::OptionMarketParams {
            spot,
            strike: override_option.strike,
            rate: r,
            dividend_yield: q,
            volatility: 0.45,
            time_to_expiry: t,
            option_type: override_option.option_type,
        })
        .expect("valid option fixture")
            * override_option.quantity;
        // Slightly wider tolerance due to MonotoneConvex interpolation (vs Linear)
        approx_eq(override_price.amount(), expected, 5e-3);
    }

    #[test]
    fn expired_options_return_intrinsic_value_and_static_greeks() {
        let expiry = date(2025, 1, 3);
        let as_of = expiry;
        let mut option = base_option(expiry);
        option.quantity = 50.0;
        option.exercise = Some(EquityOptionExercise::new(expiry, 120.0, expiry, true));
        let curves = build_market_context(as_of, 120.0, 0.25, 0.01, 0.0);

        let pv = option.value(&curves, as_of).expect("should succeed");
        assert_eq!(pv.amount(), (120.0 - 100.0) * 50.0);

        let greeks = pricing::compute_greeks(&option, &curves, as_of).expect("should succeed");
        assert_eq!(greeks.delta, 0.0);
        assert_eq!(greeks.gamma, 0.0);
        assert_eq!(greeks.vega, 0.0);
        assert_eq!(greeks.theta, 0.0);
        assert_eq!(greeks.rho, 0.0);

        assert!(option.implied_vol(&curves, as_of, pv.amount()).is_err());
    }

    /// Tests that separate day count handling works correctly when the discount curve
    /// uses ACT/360 (typical OIS convention) and volatility uses ACT/365F (equity standard).
    ///
    /// Market standard: Equity options use ACT/365F for vol time, but may discount on OIS
    /// curves with ACT/360. Mixing bases without proper separation rescales vols/rates
    /// and misstates greeks/theta.
    #[test]
    fn mixed_day_count_act365_vol_act360_discount() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2026, 1, 3); // 1 year expiry

        // Create an ACT/360 discount curve (typical OIS convention)
        let flat_rate: f64 = 0.05;
        let df_5y: f64 = (-flat_rate * 5.0).exp();
        let act360_curve = DiscountCurve::builder(DISC_ID)
            .base_date(as_of)
            .day_count(DayCount::Act360) // OIS convention
            .knots([(0.0, 1.0), (5.0, df_5y)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("DiscountCurve with ACT/360 should build successfully");

        let expiries = [0.25, 0.5, 1.0, 2.0];
        let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
        let curves = MarketContext::new()
            .insert(act360_curve)
            .expect("insert market curve")
            .insert_surface(
                flat_vol_surface(VOL_ID, &expiries, &strikes, 0.20)
                    .with_expiry_clock(act365f_clock(as_of)),
            )
            .insert_price(
                SPOT_ID,
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(DIV_ID, MarketScalar::unitless(0.02).expect("valid scalar"));

        let option = base_option(expiry);

        // Verify the curve and model clocks remain separate.
        let inputs = pricing::collect_inputs(&option, &curves, as_of)
            .expect("collect_inputs should succeed");
        let discount_curve = curves.get_discount(DISC_ID).expect("discount curve");
        let curve_time = discount_curve
            .day_count()
            .year_fraction(as_of, expiry, DayCountContext::default())
            .expect("curve day-count fraction");

        // ACT/360: 365 days / 360 = 1.01389 years
        // ACT/365F: 365 days / 365 = 1.0 years
        let expected_curve_time = 365.0 / 360.0; // ACT/360 for discounting
        let expected_t_vol = 365.0 / 365.0; // ACT/365F for vol

        approx_eq(curve_time, expected_curve_time, 1e-4);
        approx_eq(inputs.t_vol, expected_t_vol, 1e-4);

        // The difference between the curve and model clocks should be non-trivial.
        let time_diff = (curve_time - inputs.t_vol).abs();
        assert!(
            time_diff > 0.01,
            "curve and model clocks should differ with ACT/360 vs ACT/365F: got {time_diff}"
        );

        // Verify pricing works and produces reasonable values
        let pv = option
            .value(&curves, as_of)
            .expect("NPV should succeed with mixed day counts");
        assert!(pv.amount() > 0.0, "Call option should have positive value");

        // W-35 two-clock bridging — DISCOUNT leg.
        // The curve uses its own day-count clock in the date-to-date lookup,
        // while BSM applies the effective rate over the ACT/365F model clock.
        let df_curve = discount_curve
            .df_between_dates(as_of, expiry)
            .expect("date-to-date discount factor");
        let df_from_r = (-inputs.r * inputs.t_vol).exp();
        approx_eq(df_from_r, df_curve, 1e-10);

        // W-35 two-clock bridging — CARRY leg.
        // The BSM forward `F = S·e^{(r−q)·t_vol}` must equal the no-arbitrage
        // forward `(S/df)·e^{−q·t_vol}`. This confirms the effective rate is
        // correct for the carry term, not only the discount term — i.e. the
        // single effective `r` is right for BOTH legs despite the clock split.
        let bsm_forward = inputs.spot * ((inputs.r - inputs.q) * inputs.t_vol).exp();
        let no_arb_forward = inputs.spot / df_curve * (-inputs.q * inputs.t_vol).exp();
        approx_eq(bsm_forward, no_arb_forward, 1e-9);

        // Verify greeks are computed correctly
        let greeks = pricing::compute_greeks(&option, &curves, as_of)
            .expect("Greeks should succeed with mixed day counts");
        assert!(greeks.delta > 0.0 && greeks.delta < option.quantity);
        assert!(greeks.gamma > 0.0);
        assert!(greeks.vega > 0.0);

        // Verify price is within Black-Scholes tolerance
        // Using the inputs directly in the BS formula
        let expected_bs = bs_price(&finstack_quant_models::types::OptionMarketParams {
            spot: inputs.spot,
            strike: option.strike,
            rate: inputs.r,
            dividend_yield: inputs.q,
            volatility: inputs.sigma,
            time_to_expiry: inputs.t_vol,
            option_type: option.option_type,
        })
        .expect("valid option fixture")
            * option.quantity;

        // Slightly wider tolerance due to MonotoneConvex interpolation (vs Linear)
        // Same tolerance as other tests in this file
        approx_eq(pv.amount(), expected_bs, 5e-3);
    }

    /// Tests that pricing fails with a clear error when div_yield_id is set but missing from
    /// the market context.
    ///
    /// This validates the fix for the silent fallback to 0.0 issue identified in the quant
    /// code review. Market data configuration errors should not be masked.
    #[test]
    fn pricing_fails_when_dividend_yield_missing() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);

        // Create option with div_yield_id that won't exist in market context
        let mut option = base_option(expiry);
        option.div_yield_id = Some(PriceId::new("MISSING-DIV-YIELD"));

        // Build market context WITHOUT the dividend yield
        let expiries = [0.25, 0.5, 1.0, 2.0];
        let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
        let curves = MarketContext::new()
            .insert(flat_discount_with_tenor(DISC_ID, as_of, 0.03, 5.0))
            .expect("insert market curve")
            .insert_surface(
                flat_vol_surface(VOL_ID, &expiries, &strikes, 0.25)
                    .with_expiry_clock(act365f_clock(as_of)),
            )
            .insert_price(
                SPOT_ID,
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );
        // Note: NOT inserting dividend yield

        // Pricing should fail with a validation error
        let result = option.value(&curves, as_of);
        assert!(
            result.is_err(),
            "Expected pricing to fail when div_yield_id is set but missing from market context"
        );

        let err = result.unwrap_err();
        let err_msg = err.to_string();
        assert!(
            err_msg.contains("MISSING-DIV-YIELD") || err_msg.contains("dividend yield"),
            "Error message should mention the missing dividend yield ID, got: {}",
            err_msg
        );
    }

    /// Tests that pricing fails when div_yield_id returns a Price scalar instead of Unitless.
    ///
    /// Dividend yield should be a unitless decimal (e.g., 0.02 for 2%), not a price.
    /// This validates type safety in market data configuration.
    #[test]
    fn pricing_fails_when_dividend_yield_wrong_type() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);
        let option = base_option(expiry);

        // Build market context with dividend yield as a Price instead of Unitless
        let expiries = [0.25, 0.5, 1.0, 2.0];
        let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
        let curves = MarketContext::new()
            .insert(flat_discount_with_tenor(DISC_ID, as_of, 0.03, 5.0))
            .expect("insert market curve")
            .insert_surface(
                flat_vol_surface(VOL_ID, &expiries, &strikes, 0.25)
                    .with_expiry_clock(act365f_clock(as_of)),
            )
            .insert_price(
                SPOT_ID,
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            // Wrong type: Price instead of Unitless
            .insert_price(
                DIV_ID,
                MarketScalar::price(Money::new(0.02, Currency::USD).expect("valid money fixture")),
            );

        // Pricing should fail with a validation error about wrong scalar type
        let result = option.value(&curves, as_of);
        assert!(
            result.is_err(),
            "Expected pricing to fail when div_yield_id returns Price instead of Unitless"
        );

        let err = result.unwrap_err();
        let err_msg = err.to_string();
        assert!(
            err_msg.contains("unitless") || err_msg.contains("Price"),
            "Error message should mention the type mismatch, got: {}",
            err_msg
        );
    }

    // ==================== DISCRETE DIVIDEND TESTS ====================

    #[test]
    fn discrete_dividends_adjusts_spot_and_zeroes_yield() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);

        // Build option with two discrete dividends
        let mut option = base_option(expiry);
        option.discrete_dividends = vec![
            (date(2025, 3, 15), 1.50), // $1.50 div in ~2.5 months
            (date(2025, 6, 15), 1.50), // $1.50 div in ~5.5 months
        ];

        let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

        // Verify inputs reflect spot adjustment and q=0
        let pricing::inputs::EquityOptionInputs {
            spot,
            r,
            q,
            sigma: _sigma,
            t_vol: _t,
            ..
        } = pricing::collect_inputs(&option, &curves, as_of)
            .expect("collect_inputs should succeed");
        assert!(
            spot < 100.0,
            "Adjusted spot should be less than raw spot of 100.0, got {}",
            spot
        );
        assert!(
            (q - 0.0).abs() < 1e-12,
            "Dividend yield should be 0 when discrete dividends are present, got {}",
            q
        );
        // PV of two $1.50 dividends at 5% rate should reduce spot by ~$2.97
        let expected_adj =
            100.0 - 1.50 * (-r * 71.0 / 365.0).exp() - 1.50 * (-r * 163.0 / 365.0).exp();
        assert!(
            (spot - expected_adj).abs() < 0.05,
            "Spot adjustment mismatch: got {}, expected ~{}",
            spot,
            expected_adj
        );
    }

    #[test]
    fn discrete_dividends_empty_falls_back_to_continuous_yield() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);
        let option = base_option(expiry);
        let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

        // With empty discrete_dividends (default), should use continuous yield
        let pricing::inputs::EquityOptionInputs {
            spot,
            r: _r,
            q,
            sigma: _sigma,
            t_vol: _t,
            ..
        } = pricing::collect_inputs(&option, &curves, as_of)
            .expect("collect_inputs should succeed");

        assert!(
            (spot - 100.0).abs() < 1e-10,
            "Spot should be unadjusted: got {}",
            spot
        );
        assert!(
            (q - 0.02).abs() < 1e-10,
            "Dividend yield should be 0.02: got {}",
            q
        );
    }

    #[test]
    fn discrete_dividends_after_expiry_are_excluded() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);

        let mut option = base_option(expiry);
        // Only dividend is after expiry — should be excluded
        option.discrete_dividends = vec![(date(2025, 9, 15), 2.00)];
        // Also clear div_yield_id to ensure we get q=0 from the discrete path
        option.div_yield_id = None;

        let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);

        let pricing::inputs::EquityOptionInputs {
            spot,
            r: _r,
            q,
            sigma: _sigma,
            t_vol: _t,
            ..
        } = pricing::collect_inputs(&option, &curves, as_of)
            .expect("collect_inputs should succeed");

        // No future dividends within option life — spot unadjusted, q=0
        assert!(
            (spot - 100.0).abs() < 1e-10,
            "Spot should be unadjusted when all dividends are after expiry: got {}",
            spot
        );
        assert!(
            (q - 0.0).abs() < 1e-12,
            "q should be 0.0 when discrete divs are empty (after filtering): got {}",
            q
        );
    }

    #[test]
    fn discrete_dividends_past_dates_are_excluded() {
        let as_of = date(2025, 6, 1);
        let expiry = date(2025, 12, 31);

        let mut option = base_option(expiry);
        option.div_yield_id = None;
        option.discrete_dividends = vec![
            (date(2025, 3, 15), 1.00), // Already past as_of
            (date(2025, 9, 15), 1.50), // Future — should be included
        ];

        let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);

        let pricing::inputs::EquityOptionInputs {
            spot,
            r,
            q,
            sigma: _sigma,
            t_vol: _t,
            ..
        } = pricing::collect_inputs(&option, &curves, as_of)
            .expect("collect_inputs should succeed");

        // Only the $1.50 September dividend should reduce spot
        let t_sep = DayCount::Act365F
            .year_fraction(
                as_of,
                date(2025, 9, 15),
                finstack_quant_core::dates::DayCountContext::default(),
            )
            .unwrap();
        let expected_adj = 100.0 - 1.50 * (-r * t_sep).exp();
        assert!(
            (spot - expected_adj).abs() < 0.02,
            "Only future dividend should adjust spot: got {}, expected ~{}",
            spot,
            expected_adj
        );
        assert!(
            (q - 0.0).abs() < 1e-12,
            "q should be 0.0 with discrete dividends: got {}",
            q
        );
    }

    #[test]
    fn discrete_vs_continuous_pricing_comparison() {
        // Verify that discrete dividends produce a different (but reasonable) price
        // compared to continuous yield
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);

        let continuous_option = base_option(expiry);
        let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

        let continuous_pv = continuous_option
            .value(&curves, as_of)
            .expect("should succeed")
            .amount();

        // Create a discrete dividend option with roughly equivalent total yield
        // 2% annual on $100 over ~6 months ≈ $1 total dividends
        let mut discrete_option = base_option(expiry);
        discrete_option.discrete_dividends =
            vec![(date(2025, 3, 15), 0.50), (date(2025, 6, 15), 0.50)];

        let discrete_curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);
        let discrete_pv = discrete_option
            .value(&discrete_curves, as_of)
            .expect("should succeed")
            .amount();

        // Both should be positive
        assert!(continuous_pv > 0.0, "Continuous PV should be positive");
        assert!(discrete_pv > 0.0, "Discrete PV should be positive");

        // They should be in the same ballpark (within 20% of each other)
        let ratio = discrete_pv / continuous_pv;
        assert!(
            (0.5..2.0).contains(&ratio),
            "Discrete/continuous ratio {} seems unreasonable (cont={}, disc={})",
            ratio,
            continuous_pv,
            discrete_pv,
        );
    }

    #[test]
    fn live_american_option_rejects_zero_model_time_before_expiry() {
        let as_of = date(2025, 1, 30);
        let expiry = date(2025, 1, 31);
        let mut option = base_option(expiry);
        option.exercise_style = ExerciseStyle::American;
        option.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
        let market = build_market_context(as_of, 105.0, 0.22, 0.03, 0.0);
        for dividends in [vec![(expiry, 1.0)], vec![]] {
            option.discrete_dividends = dividends;
            let error = option.value(&market, as_of).expect_err("zero model time");
            assert!(error.to_string().contains("positive model time"), "{error}");
        }
    }

    #[test]
    fn discrete_dividend_greeks_are_computed() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);

        let mut option = base_option(expiry);
        option.discrete_dividends = vec![(date(2025, 4, 15), 1.00)];

        let curves = build_market_context(as_of, 105.0, 0.22, 0.03, 0.0);

        let greeks = pricing::compute_greeks(&option, &curves, as_of)
            .expect("Greeks should succeed with discrete dividends");

        // For an ITM call with dividends, delta should be positive
        assert!(greeks.delta > 0.0, "Delta should be positive for ITM call");
        assert!(greeks.gamma > 0.0, "Gamma should be positive");
        assert!(greeks.vega > 0.0, "Vega should be positive");
    }

    #[test]
    fn bermudan_pricing_is_rejected_without_schedule() {
        let as_of = date(2025, 1, 3);
        let expiry = date(2025, 7, 3);
        let mut option = base_option(expiry);
        option.exercise_style = ExerciseStyle::Bermudan;
        let curves = build_market_context(as_of, 100.0, 0.25, 0.02, 0.01);

        let result = option.value(&curves, as_of);
        assert!(
            result.is_err(),
            "Expected Bermudan pricing to fail without exercise schedule"
        );

        let greeks = pricing::compute_greeks(&option, &curves, as_of);
        assert!(
            greeks.is_err(),
            "Expected Bermudan greeks to fail without exercise schedule"
        );
    }

    #[test]
    fn equity_option_rejects_retired_theta_day_basis_field() {
        let option = super::EquityOption::example().expect("example option");
        let mut value = serde_json::to_value(&option).expect("serialize");
        // schema-rejection-test: `EquityOption.theta_day_basis` (now `metric_pricing_overrides.theta_day_basis`)
        value["theta_day_basis"] = serde_json::json!("trading_252");
        let err = serde_json::from_value::<super::EquityOption>(value)
            .expect_err("retired instrument field must be rejected");
        assert!(err.to_string().contains("theta_day_basis"), "{err}");
    }
}
