//! FX option instrument implementation using Garman–Kohlhagen model.
//!
//! # ATM Convention
//!
//! **Important**: This implementation does not include an ATM strike calculation.
//! When constructing FX options, the strike must be provided explicitly.
//!
//! In professional FX option markets, "ATM" typically refers to the **Delta-Neutral
//! Straddle (DNS)** strike, not the forward rate. The DNS strike is defined as the
//! strike where the call delta equals the negative of the put delta:
//!
//! ```text
//! ATM DNS: Strike where Δ_call = -Δ_put
//! ```
//!
//! For forward delta (interbank convention), this gives a strike slightly different
//! from the forward rate due to vol smile effects.
//!
//! If you need to construct an ATM option, you should:
//! 1. Compute the forward rate: `F = S × DF_foreign / DF_domestic`
//! 2. Use the forward rate as the strike for approximate ATM (ATMF convention)
//! 3. For precise ATM DNS, solve for the strike where `Δ_call = -Δ_put`
//!
//! # Delta Convention
//!
//! The calculator provides both:
//! - **Spot delta** (`delta`): Bloomberg default, includes foreign rate discounting
//! - **Forward delta** (`delta_forward`): Interbank convention, no discounting
//!
//! Use `delta_forward` for professional FX option hedging and vol surface interpolation.
//!
//! # Volatility Surface Parameterization
//!
//! **Important**: The vol surface lookup in this implementation uses **absolute strike**
//! as the moneyness dimension (via `finstack_quant_models::volatility::get_surface_vol_clamped(&vol_surface, t, strike)`). This is
//! a simpler parameterization than the delta-based quoting convention used in
//! professional FX interbank markets, where the vol surface is typically quoted in
//! terms of delta (e.g., 25Δ put, ATM DNS, 25Δ call) and interpolated in delta space.
//!
//! For most use cases (flat or moderately shaped surfaces), strike-based lookup is
//! adequate. For precise smile-sensitive pricing with market-standard FX vol surfaces,
//! a delta-to-strike conversion layer may be needed on top of the surface provider.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::types::Attributes;
use finstack_quant_models::types::OptionType;
// Pricing/greeks live in pricing engine; keep types minimal.
use finstack_quant_core::Result;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::pricer;
use finstack_quant_valuations_core::impl_instrument_base;

/// Pair/venue FX delta quoting convention selected by the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FxDeltaConventionKind {
    /// Unadjusted spot delta.
    Spot,
    /// Unadjusted forward delta.
    Forward,
    /// Premium-adjusted spot delta.
    PremiumAdjustedSpot,
    /// Premium-adjusted forward delta.
    PremiumAdjustedForward,
}

impl std::fmt::Display for FxDeltaConventionKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Spot => "spot",
            Self::Forward => "forward",
            Self::PremiumAdjustedSpot => "premium_adjusted_spot",
            Self::PremiumAdjustedForward => "premium_adjusted_forward",
        })
    }
}

impl std::str::FromStr for FxDeltaConventionKind {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "spot" => Ok(Self::Spot),
            "forward" => Ok(Self::Forward),
            "premium_adjusted_spot" => Ok(Self::PremiumAdjustedSpot),
            "premium_adjusted_forward" => Ok(Self::PremiumAdjustedForward),
            _ => Err(format!(
                "invalid FX delta convention '{value}'; expected spot, forward, \
                 premium_adjusted_spot, or premium_adjusted_forward"
            )),
        }
    }
}
/// Explicit venue and premium-currency convention for FX delta reporting.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct FxDeltaConvention {
    /// Delta convention quoted by the venue.
    pub kind: FxDeltaConventionKind,
    /// Currency in which the option premium is paid.
    pub premium_currency: Currency,
    /// Non-empty market venue or quoting-source identifier.
    pub venue: String,
}

impl serde::Serialize for FxDeltaConvention {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for FxDeltaConvention {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = Self::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl FxDeltaConvention {
    /// Create an explicit FX delta convention.
    ///
    /// # Arguments
    ///
    /// * `kind` - Spot, forward, or premium-adjusted quoting convention.
    /// * `premium_currency` - Currency in which premium is paid.
    /// * `venue` - Non-empty venue or quoting-source identifier.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `venue` is blank (see [`Self::validate`]).
    pub fn new(
        kind: FxDeltaConventionKind,
        premium_currency: Currency,
        venue: impl Into<String>,
    ) -> finstack_quant_core::Result<Self> {
        let convention = Self {
            kind,
            premium_currency,
            venue: venue.into(),
        };
        convention.validate()?;
        Ok(convention)
    }

    /// Check the convention's own invariant: the venue is not blank.
    ///
    /// [`Self::new`] runs this; call it on a value deserialized from its
    /// serde form, which does not. Whether the premium currency belongs to an
    /// option's pair is checked by [`FxOption::validate`].
    ///
    /// # Errors
    ///
    /// Returns a validation error when `venue` is empty or only whitespace.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.venue.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "FX delta convention venue must not be blank".to_string(),
            ));
        }
        Ok(())
    }
}

/// Holder direction of a physically delivered FX option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FxOptionPosition {
    /// Holder receives the exercised option exchange.
    Long,
    /// Writer owes the opposite exchange when exercised.
    Short,
}

/// Settlement profile of the FX option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FxOptionDelivery {
    /// Cash-settled benchmark option whose intrinsic payoff is due at expiry.
    CashAtExpiry,
    /// Deliverable option with a fixed native cash exchange on exercise.
    Physical {
        /// Booked value date of both currency legs, on or after expiry.
        #[cfg_attr(
            feature = "json-schema",
            schemars(with = "finstack_quant_core::wire::DateWire")
        )]
        date: Date,
        /// Signed holder position with positive base notional.
        position: FxOptionPosition,
        /// Confirmed expiry outcome. The live option has no known outcome.
        exercised: Option<bool>,
    },
}

impl FxOptionDelivery {
    pub(crate) fn position_sign(self) -> f64 {
        match self {
            Self::Physical {
                position: FxOptionPosition::Short,
                ..
            } => -1.0,
            _ => 1.0,
        }
    }

    pub(crate) fn value_date(self, expiry: Date) -> Date {
        match self {
            Self::CashAtExpiry => expiry,
            Self::Physical { date, .. } => date,
        }
    }
}

/// European FX option with an explicit cash or physical settlement profile.
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct FxOption {
    /// Selected spot quote's fixed value-date basis.
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Booked payoff and settlement profile.
    pub delivery: FxOptionDelivery,
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Base currency (foreign currency)
    pub base_currency: Currency,
    /// Quote currency (domestic currency)
    pub quote_currency: Currency,
    /// Strike exchange rate (quote per base).
    ///
    /// **Note on ATM convention**: Professional FX markets define ATM as the
    /// Delta-Neutral Straddle (DNS) strike, not the forward rate. See module
    /// documentation for details. If constructing an "ATM" option, compute
    /// the forward rate or DNS strike externally.
    pub strike: f64,
    /// Option type (call or put on base currency)
    pub option_type: OptionType,
    /// Pair/venue delta convention and premium currency.
    pub delta_convention: FxDeltaConvention,
    /// Option expiry date
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub expiry: Date,
    /// Day count convention
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::day_count_act365f")]
    #[builder(default = finstack_quant_core::dates::DayCount::Act365F)]
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Notional amount in base currency
    pub notional: Money,
    /// Domestic currency discount curve ID
    pub domestic_discount_curve_id: CurveId,
    /// Foreign currency discount curve ID
    pub foreign_discount_curve_id: CurveId,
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
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxOption);

/// Inputs of [`FxOption::european`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FxOptionParams {
    /// Selected spot quote's fixed value-date basis.
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Booked payoff and settlement profile.
    pub delivery: FxOptionDelivery,
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Base (foreign) currency: the notional currency.
    pub base_currency: Currency,
    /// Quote (domestic) currency: the strike and PV currency.
    pub quote_currency: Currency,
    /// Strike exchange rate, quote currency per unit of base currency.
    pub strike: f64,
    /// Date anchoring expiry and the option volatility clock.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub expiry: Date,
    /// Notional in `base_currency`.
    pub notional: Money,
    /// FX volatility surface identifier.
    pub vol_surface_id: CurveId,
    /// `call` or `put` on the base currency.
    pub option_type: OptionType,
    /// Delta quoting convention: kind, premium currency (base or quote) and venue.
    pub delta_convention: FxDeltaConvention,
}

// FxOption uses both domestic and foreign curves for Garman-Kohlhagen pricing
impl FxOption {
    /// Validate FX option currency invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxOption",
        )?;
        finstack_quant_core::validation::require_with(
            self.delivery.value_date(self.expiry) >= self.expiry,
            || "FX option delivery must be on or after expiry".to_owned(),
        )?;
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.base_currency,
                actual: self.notional.currency(),
            });
        }
        if !matches!(
            self.delta_convention.premium_currency,
            currency if currency == self.base_currency || currency == self.quote_currency
        ) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxOption premium currency {} must be either base {} or quote {} currency",
                self.delta_convention.premium_currency, self.base_currency, self.quote_currency
            )));
        }
        self.delta_convention.validate()?;
        if !self.strike.is_finite() || self.strike < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxOption strike must be finite and non-negative, got {}",
                self.strike
            )));
        }
        if matches!(self.delivery, FxOptionDelivery::Physical { .. }) {
            finstack_quant_core::validation::validate_f64_positive(
                self.strike,
                "deliverable FX strike",
            )?;
        }
        finstack_quant_core::validation::validate_money_gt(
            self.notional,
            0.0,
            "FxOption notional",
        )?;
        Ok(())
    }

    /// Create a canonical example FX option for testing and documentation.
    ///
    /// Returns an EUR/USD call expiring on the stable FX example epoch (`crate::market_inputs::FAR_EXPIRY`). The
    /// example is intentionally future-dated so docs and demos hit the live
    /// pricing path rather than the expired-option intrinsic-only branch.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .delivery(FxOptionDelivery::CashAtExpiry)
            .id(InstrumentId::new("FXOPT-EURUSD-CALL"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.12)
            .option_type(OptionType::Call)
            .delta_convention(FxDeltaConvention::new(
                FxDeltaConventionKind::Forward,
                Currency::USD,
                "generic_interbank",
            )?)
            .expiry(crate::market_inputs::FAR_EXPIRY)
            .day_count(DayCount::Act365F)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }

    /// Create a European FX option on a pair with standard conventions.
    ///
    /// The model day count is ACT/365F and the discount curves are
    /// `<QUOTE>-OIS` (domestic) and `<BASE>-OIS` (foreign).
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, currency pair, strike, expiry, notional,
    ///   volatility surface, call/put and delta convention; see
    ///   [`FxOptionParams`].
    ///
    /// # Errors
    ///
    /// Returns an error if the builder fails validation.
    pub fn european(params: FxOptionParams) -> finstack_quant_core::Result<Self> {
        let FxOptionParams {
            spot_basis,
            delivery,
            id,
            base_currency,
            quote_currency,
            strike,
            expiry,
            notional,
            vol_surface_id,
            option_type,
            delta_convention,
        } = params;
        Self::builder()
            .spot_basis(spot_basis)
            .delivery(delivery)
            .id(id)
            .base_currency(base_currency)
            .quote_currency(quote_currency)
            .strike(strike)
            .option_type(option_type)
            .delta_convention(delta_convention)
            .expiry(expiry)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .notional(notional)
            .domestic_discount_curve_id(CurveId::new(format!("{quote_currency}-OIS")))
            .foreign_discount_curve_id(CurveId::new(format!("{base_currency}-OIS")))
            .vol_surface_id(vol_surface_id)
            .attributes(Attributes::new())
            .build()
    }

    /// Solve for implied volatility.
    pub fn implied_vol(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        target_price: f64,
    ) -> Result<f64> {
        pricer::implied_vol(self, market, as_of, target_price)
    }

    /// Calculate the Delta-Neutral Straddle (DNS) strike.
    ///
    /// The DNS strike is the strike where the call delta equals the negative of
    /// the put delta. This is the interbank convention for "ATM" options.
    ///
    /// For unadjusted spot or forward delta conventions:
    /// ```text
    /// K_DNS = F × exp(0.5 × σ² × T)
    /// ```
    ///
    /// For premium-adjusted spot or forward delta conventions:
    /// ```text
    /// K_DNS = F × exp(-0.5 × σ² × T)
    /// ```
    ///
    /// # Arguments
    ///
    /// * `forward` - Forward FX rate `S · DF_foreign / DF_domestic`
    /// * `vol` - ATM volatility (decimal, e.g., 0.10 for 10%)
    /// * `time_to_expiry` - Time to expiry in years
    /// * `convention` - Delta convention kind (usually `option.delta_convention.kind`);
    ///   only whether it is premium-adjusted changes the DNS formula
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_valuations_fx::fx_option::{
    ///     FxDeltaConventionKind, FxOption,
    /// };
    ///
    /// let forward = 1.111;
    /// let vol = 0.10; // 10% vol
    /// let t = 0.5; // 6 months
    ///
    /// // Spot delta DNS (Bloomberg default)
    /// let k_dns_spot = FxOption::atm_dns_strike_for_convention(
    ///     forward, vol, t, FxDeltaConventionKind::Spot,
    /// );
    ///
    /// // Forward delta DNS (interbank standard)
    /// let k_dns_fwd = FxOption::atm_dns_strike_for_convention(
    ///     forward, vol, t, FxDeltaConventionKind::Forward,
    /// );
    ///
    /// // Both DNS strikes sit above the forward by half the variance.
    /// assert!(k_dns_spot > forward);
    /// assert!(k_dns_fwd > forward);
    /// ```
    ///
    /// # References
    ///
    /// - Wystup, U. (2006). *FX Options and Structured Products*. Chapter 2. `docs/REFERENCES.md#wystup-fx-options`
    /// - Clark, I. J. (2011). *Foreign Exchange Option Pricing*. Chapter 3. `docs/REFERENCES.md#clark-fx-options`
    pub fn atm_dns_strike_for_convention(
        forward: f64,
        vol: f64,
        time_to_expiry: f64,
        convention: FxDeltaConventionKind,
    ) -> f64 {
        let variance = vol * vol * time_to_expiry;
        match convention {
            FxDeltaConventionKind::Spot | FxDeltaConventionKind::Forward => {
                forward * (0.5_f64 * variance).exp()
            }
            FxDeltaConventionKind::PremiumAdjustedSpot
            | FxDeltaConventionKind::PremiumAdjustedForward => {
                forward * (-0.5_f64 * variance).exp()
            }
        }
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxOption,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    /// `ModelKey::Black76` is the library-wide registry key for lognormal
    /// option pricing. The FX option pricer registered under this key is the
    /// Garman-Kohlhagen *spot-form* model (BSM with domestic rate `r_d` and
    /// foreign rate `r_f` as the carry), which is Black-76 applied to the
    /// CIP forward `F = S·e^{(r_d−r_f)T}` — the key is kept for wire-format
    /// stability, not because pricing uses the forward-form Black-76 inputs.
    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                None,
                Some(self.strike),
            ),
        );
        deps.add_fx_pair(self.base_currency, self.quote_currency);
        Ok(deps)
    }

    #[tracing::instrument(
        name = "fx_option.base_value",
        level = "debug",
        skip(self, curves),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        pricer::compute_pv(self, curves, as_of)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    /// Before expiry a Black roll holds the opening effective volatility.
    ///
    /// The opening quote is read in model units at the opening date (a
    /// delta-quoted surface prices only on its own clock date) and held as the
    /// implied volatility over the shortened horizon, as an equity option
    /// holds its opening quote. An option that already carries an implied
    /// volatility, a roll to or past expiry, and a non-Black model keep `self`.
    ///
    /// # Arguments
    ///
    /// * `market` - Opening market supplying the volatility quote, spot and curves.
    /// * `as_of` - Opening valuation date at which the quote is read.
    /// * `rolled_date` - Horizon date the prepared copy will be priced at.
    /// * `model` - Model selected for horizon pricing; only Black holds a quote.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if rolled_date >= self.expiry
            || self
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
                .is_some()
            || !matches!(
                model,
                finstack_quant_valuations_core::pricer::ModelKey::Black76
            )
        {
            return Ok(None);
        }
        let sigma = crate::market_inputs::collect_fx_option_inputs(pricer::input_request(
            self, market, as_of,
        ))?
        .sigma;
        let mut held = self.clone();
        held.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(sigma);
        Ok(Some(Box::new(held)))
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Option<Date>> {
        Ok(Some(match pricer::option_state(self, as_of)? {
            pricer::OptionState::Exchange { date, .. } => date,
            _ => self.expiry,
        }))
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        // FxOption always resolves its spot through the FX matrix.
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            false,
        ))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for FxOption {
    // Batch the six standard greeks through one canonical pricer call; the
    // metric layer's caching then makes follow-up greek requests free.
    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        request: &finstack_quant_valuations_core::instruments::OptionGreeksRequest,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::OptionGreeks>
    {
        use finstack_quant_valuations_core::instruments::{OptionGreekKind, OptionGreeks};

        match request.greek {
            OptionGreekKind::Delta
            | OptionGreekKind::Gamma
            | OptionGreekKind::Vega
            | OptionGreekKind::Theta
            | OptionGreekKind::Rho
            | OptionGreekKind::ForeignRho => {
                let greeks = pricer::compute_greeks(self, market, as_of)?;
                Ok(OptionGreeks {
                    delta: Some(greeks.delta),
                    gamma: Some(greeks.gamma),
                    vega: Some(greeks.vega),
                    // The dated theta calculator owns exercised exchanges.
                    theta: (as_of < self.expiry || self.delivery == FxOptionDelivery::CashAtExpiry)
                        .then_some(greeks.theta),
                    rho_bp: Some(greeks.rho_domestic_bp),
                    foreign_rho_bp: Some(greeks.rho_foreign_bp),
                    ..OptionGreeks::default()
                })
            }
            OptionGreekKind::Vanna => Ok(OptionGreeks {
                vanna: self.option_vanna(market, as_of, request.bumps)?,
                ..OptionGreeks::default()
            }),
            OptionGreekKind::Volga => Ok(OptionGreeks {
                volga: self.option_volga(
                    market,
                    as_of,
                    request.require_base_pv()?,
                    request.bumps,
                )?,
                ..OptionGreeks::default()
            }),
        }
    }
}
type FxOptionVolScenarios = (
    f64,
    (
        FxOption,
        finstack_quant_core::market_data::context::MarketContext,
    ),
    (
        FxOption,
        finstack_quant_core::market_data::context::MarketContext,
    ),
);

impl FxOption {
    /// Central volatility scenarios for vanna and volga.
    ///
    /// The half-width is `requested_bump_abs` capped at half the resolved
    /// volatility (the implied-volatility override, else the surface at
    /// expiry and strike). Returns `None` once expired or when that
    /// volatility is not positive, where both Greeks are reported as zero.
    fn vol_scenarios(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        requested_bump_abs: f64,
    ) -> finstack_quant_core::Result<Option<FxOptionVolScenarios>> {
        if crate::market_inputs::greeks_expired(self.day_count, as_of, self.expiry)? {
            return Ok(None);
        }

        let sigma = if let Some(iv) = self
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility
        {
            finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma(iv)?
        } else {
            crate::market_inputs::collect_fx_option_inputs(
                crate::fx_option::pricer::input_request(self, market, as_of),
            )?
            .sigma
        };
        if sigma <= 0.0 {
            return Ok(None);
        }
        let delta_sigma = requested_bump_abs.min(sigma * 0.5);
        let up = finstack_quant_valuations_core::metrics::bump_active_volatility(
            self,
            market,
            self.vol_surface_id.as_str(),
            delta_sigma,
        )?;
        let down = finstack_quant_valuations_core::metrics::bump_active_volatility(
            self,
            market,
            self.vol_surface_id.as_str(),
            -delta_sigma,
        )?;
        Ok(Some((delta_sigma, up, down)))
    }

    fn option_vanna(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    ) -> finstack_quant_core::Result<Option<f64>> {
        let Some((delta_sigma, (up, curves_up), (down, curves_dn))) =
            self.vol_scenarios(market, as_of, bumps.vol_bump_decimal)?
        else {
            return Ok(Some(0.0));
        };

        let delta_up = pricer::compute_greeks(&up, &curves_up, as_of)?.delta;
        let delta_dn = pricer::compute_greeks(&down, &curves_dn, as_of)?.delta;

        // Report vanna per **vol point** on the σ axis (consistent with vega
        // and `MetricId::Vanna`): normalize by the bump width expressed in
        // vol points.
        let width = 2.0
            * delta_sigma
            * finstack_quant_valuations_core::metrics::VOL_POINTS_PER_ABSOLUTE_VOL;
        Ok(Some((delta_up - delta_dn) / width))
    }
    fn option_volga(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        _base_pv: f64,
        bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    ) -> finstack_quant_core::Result<Option<f64>> {
        let Some((delta_sigma, (up, curves_up), (down, curves_dn))) =
            self.vol_scenarios(market, as_of, bumps.vol_bump_decimal)?
        else {
            return Ok(Some(0.0));
        };

        // Volga = d²V/dσ² scaled to "per 1% vol move" convention.
        // The raw second derivative d(vega)/dσ is divided by the bump and then
        // multiplied by 0.01 to express the result per 1 vol-point (1%) change,
        // consistent with the vega convention used across the library (see
        // closed_form::greeks::bs_vega which also scales by 0.01).
        let vega_up = pricer::compute_greeks(&up, &curves_up, as_of)?.vega;
        let vega_dn = pricer::compute_greeks(&down, &curves_dn, as_of)?.vega;
        Ok(Some((vega_up - vega_dn) / (2.0 * delta_sigma) * 0.01))
    }
}

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    FxOption,
    finstack_quant_cashflows::builder::CashflowRepresentation::Placeholder
);

#[cfg(test)]
mod validation_tests {
    use super::*;

    #[test]
    fn canonical_dependencies_preserve_fx_orientation_and_strike() {
        let option = FxOption::example().expect("example");
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&option)
                .expect("dependencies");

        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            &[
                option.domestic_discount_curve_id.clone(),
                option.foreign_discount_curve_id.clone(),
            ]
        );
        assert_eq!(deps.fx_pairs.len(), 1);
        assert_eq!(deps.fx_pairs[0].base, option.base_currency);
        assert_eq!(deps.fx_pairs[0].quote, option.quote_currency);
        assert_eq!(deps.volatility_dependencies.len(), 1);
        assert_eq!(
            deps.volatility_dependencies[0].reference_strike,
            Some(option.strike)
        );
    }

    #[test]
    fn builder_rejects_same_base_and_quote_currency() {
        let result = FxOption::builder()
            .spot_basis(crate::FxSpotBasis::Cash)
            .delivery(crate::fx_option::FxOptionDelivery::CashAtExpiry)
            .id(InstrumentId::new("FXOPT-USDUSD"))
            .base_currency(Currency::USD)
            .quote_currency(Currency::USD)
            .strike(1.0)
            .option_type(OptionType::Call)
            .delta_convention(
                FxDeltaConvention::new(FxDeltaConventionKind::Forward, Currency::USD, "test")
                    .expect("valid delta convention"),
            )
            .expiry(crate::market_inputs::FAR_EXPIRY)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("USDUSD-VOL"))
            .attributes(Attributes::new())
            .build();

        assert!(
            result.is_err(),
            "FX option builder must reject identical base and quote currencies"
        );
    }

    #[test]
    fn serde_rejects_invalid_fx_option_and_delta_convention() {
        let valid = FxOption::example().expect("example");
        let mut json = serde_json::to_value(&valid).expect("serialize");
        json["strike"] = serde_json::json!(-1.0);
        assert!(serde_json::from_value::<FxOption>(json).is_err());

        let blank_conv = serde_json::json!({
            "kind": "forward",
            "premium_currency": "USD",
            "venue": "   "
        });
        assert!(serde_json::from_value::<FxDeltaConvention>(blank_conv).is_err());
    }
}
