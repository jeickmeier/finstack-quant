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
//! A positive strike uses either a Black strike surface or the ordered FX
//! pair's delta smile, converted to strikes at the delivery forward. A quoted
//! volatility override bypasses both surfaces. A zero-strike cash call is a
//! discounted foreign balance and a zero-strike put is worthless. Neither
//! needs a volatility quote.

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

/// Premium-currency convention for FX delta reporting.
///
/// The premium currency decides whether premium-adjusted deltas apply; the
/// delta metrics report every quoting convention (spot, forward and their
/// premium-adjusted forms) as separate metrics.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct FxDeltaConvention {
    /// Currency in which the option premium is paid.
    pub premium_currency: Currency,
}

impl FxDeltaConvention {
    /// Create an FX delta convention.
    ///
    /// # Arguments
    ///
    /// * `premium_currency` - Currency in which the option premium is paid;
    ///   [`FxOption::validate`] requires it to be the option's base or quote
    ///   currency.
    pub fn new(premium_currency: Currency) -> Self {
        Self { premium_currency }
    }
}

/// Holder direction of an FX option.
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
pub enum FxOptionPosition {
    /// Holder receives the option payoff or exercised exchange.
    #[default]
    Long,
    /// Writer owes the opposite payoff or exchange when exercised.
    Short,
}

/// Independently booked option premium cashflow.
///
/// Valued separately from the model option premium on its own currency curve
/// and payment date so an unpaid premium survives expiry/non-exercise until
/// discharged (`FX-VANILLA-DELTA` Clause 2).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct FxOptionPremium {
    /// Signed premium cashflow from the holder's perspective (negative when paid by the holder).
    pub amount: Money,
    /// Contractual payment date of the booked premium.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Settlement disposition on or after `payment_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
}

/// Settlement profile of the FX option.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FxOptionDelivery {
    /// Cash-settled benchmark option with signed holder side and explicit payment date.
    CashAtExpiry {
        /// Signed holder position with positive base notional.
        #[serde(default)]
        position: FxOptionPosition,
        /// Contractual payment date on or after expiry (defaults to `expiry` when omitted).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        payment_date: Option<Date>,
        /// Authoritative observed benchmark fixing at or after expiry (quote per base).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        observed_fixing: Option<f64>,
        /// Explicit settlement disposition on or after the payment date.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    },
    /// Deliverable option with a fixed native cash exchange on exercise.
    Physical {
        /// Booked value date of both currency legs, on or after expiry.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        date: Date,
        /// Signed holder position with positive base notional.
        position: FxOptionPosition,
        /// Confirmed expiry outcome. The live option has no known outcome.
        exercised: Option<bool>,
        /// Explicit settlement disposition on or after the delivery date.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    },
}

impl FxOptionDelivery {
    /// Construct a long cash-settled delivery profile paying at expiry with no recorded fixing.
    pub const fn cash_at_expiry() -> Self {
        Self::CashAtExpiry {
            position: FxOptionPosition::Long,
            payment_date: None,
            observed_fixing: None,
            payment_status: None,
        }
    }

    pub(crate) fn position_sign(self) -> f64 {
        match self {
            Self::CashAtExpiry {
                position: FxOptionPosition::Short,
                ..
            }
            | Self::Physical {
                position: FxOptionPosition::Short,
                ..
            } => -1.0,
            _ => 1.0,
        }
    }

    pub(crate) fn value_date(self, expiry: Date) -> Date {
        match self {
            Self::CashAtExpiry { payment_date, .. } => payment_date.unwrap_or(expiry),
            Self::Physical { date, .. } => date,
        }
    }

    pub(crate) fn payment_status(
        self,
    ) -> Option<finstack_quant_valuations_core::instruments::PaymentDisposition> {
        match self {
            Self::CashAtExpiry { payment_status, .. } | Self::Physical { payment_status, .. } => {
                payment_status
            }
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
    schemars::JsonSchema,
)]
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
    /// Premium-currency convention for the premium-adjusted delta metrics.
    pub delta_convention: FxDeltaConvention,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Notional amount in base currency
    pub notional: Money,
    /// Domestic currency discount curve ID
    pub domestic_discount_curve_id: CurveId,
    /// Foreign currency discount curve ID
    pub foreign_discount_curve_id: CurveId,
    /// FX volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional independently booked option premium obligation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub booked_premium: Option<FxOptionPremium>,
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

finstack_quant_valuations_core::validate_on_deserialize!(FxOption);

/// Inputs of [`FxOption::european`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Notional in `base_currency`.
    pub notional: Money,
    /// Exact identifier of the quote-currency (domestic) discount curve.
    pub domestic_discount_curve_id: CurveId,
    /// Exact identifier of the base-currency (foreign) discount curve.
    pub foreign_discount_curve_id: CurveId,
    /// FX volatility surface identifier.
    pub vol_surface_id: CurveId,
    /// `call` or `put` on the base currency.
    pub option_type: OptionType,
    /// Premium-currency convention: the base or quote currency the premium is paid in.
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
        finstack_quant_core::validation::validate_f64_positive(self.strike, "FxOption strike")?;
        if let FxOptionDelivery::CashAtExpiry {
            observed_fixing: Some(fixing),
            ..
        } = self.delivery
        {
            finstack_quant_core::validation::validate_f64_positive(
                fixing,
                "FxOption observed_fixing",
            )?;
        }
        if let Some(premium) = self.booked_premium {
            if premium.amount.currency() != self.base_currency
                && premium.amount.currency() != self.quote_currency
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxOption booked_premium currency {} must be either base {} or quote {} currency",
                    premium.amount.currency(),
                    self.base_currency,
                    self.quote_currency
                )));
            }
            if !premium.amount.amount().is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "FxOption booked_premium amount must be finite".into(),
                ));
            }
        }
        finstack_quant_core::validation::validate_money_gt(
            self.notional,
            0.into(),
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
            .delivery(FxOptionDelivery::cash_at_expiry())
            .id(InstrumentId::new("FXOPT-EURUSD-CALL"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.12)
            .option_type(OptionType::Call)
            .delta_convention(FxDeltaConvention::new(Currency::USD))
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
    /// The model day count is ACT/365F. Both discount curves are taken from
    /// `params` exactly; none is inferred from a currency code.
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, currency pair, strike, expiry, notional,
    ///   domestic and foreign discount curves, volatility surface, call/put
    ///   and delta convention; see [`FxOptionParams`].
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
            domestic_discount_curve_id,
            foreign_discount_curve_id,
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
            .domestic_discount_curve_id(domestic_discount_curve_id)
            .foreign_discount_curve_id(foreign_discount_curve_id)
            .vol_surface_id(vol_surface_id)
            .attributes(Attributes::new())
            .build()
    }

    /// Recover the annualized decimal Black volatility from a signed cash premium.
    ///
    /// # Arguments
    ///
    /// * `market` - FX spot and domestic and foreign discount curves for this pair.
    /// * `as_of` - Valuation date strictly before expiry, measured on the option day count.
    /// * `target_price` - Total standalone gross option premium in the quote currency, including the position sign.
    /// * `controls` - Explicit bounded implied-volatility solver controls and acceptance tolerances.
    ///
    /// Expired options have no identifiable volatility, even at intrinsic value.
    pub fn implied_vol(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        target_price: f64,
        controls: &finstack_quant_models::closed_form::IvControls,
    ) -> Result<f64> {
        pricer::implied_vol(self, market, as_of, target_price, controls)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxOption {
    fn cashflow_export_terms(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        use finstack_quant_cashflows::CashflowProvider;
        use finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms;

        let schedule = self.cashflow_schedule(market, as_of)?;
        let mut terms = CashflowExportTerms::from_schedule(schedule);
        terms
            .currency_discount_curves
            .insert(self.quote_currency, self.domestic_discount_curve_id.clone());
        terms
            .currency_discount_curves
            .insert(self.base_currency, self.foreign_discount_curve_id.clone());
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.quote_currency);
        if terms.schedule.get_flows().iter().any(|flow| {
            flow.get_amount().currency() == self.base_currency && flow.get_date() >= as_of
        }) {
            let (cash_fx, _, _) = pricer::expiry_spot(self, market, as_of)?;
            terms.reporting_fx_rates.insert(self.base_currency, cash_fx);
        }
        Ok(terms)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        use finstack_quant_valuations_core::instruments::PaymentDisposition;
        self.delivery.payment_status() == Some(PaymentDisposition::Pending)
            || self
                .booked_premium
                .is_some_and(|p| p.payment_status == Some(PaymentDisposition::Pending))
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
        if self
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility
            .is_none()
        {
            deps.add_volatility_dependency(
                finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                    self.vol_surface_id.clone(),
                    None,
                    Some(self.strike),
                ),
            );
        }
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

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            pricer::compute_pv_raw(self, curves, as_of)?,
            self.quote_currency,
        ))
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
        self.roll_observed_state(market, as_of, rolled_date, model, true)
    }

    fn horizon_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        self.roll_observed_state(market, as_of, rolled_date, model, hold.volatility)
    }

    /// The contract records only that a physical option expired unexercised.
    /// A cash payoff at expiry and a delivery exchange both need a spot it
    /// does not hold.
    fn has_settlement_record(&self) -> bool {
        matches!(
            self.delivery,
            FxOptionDelivery::Physical {
                exercised: Some(false),
                ..
            }
        )
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Option<Date>> {
        let option_date = match pricer::option_state(self, as_of)? {
            pricer::OptionState::Exchange { date, .. } | pricer::OptionState::CashDue { date } => {
                date
            }
            _ => self.delivery.value_date(self.expiry),
        };
        let last = match self.booked_premium {
            Some(p) => option_date.max(p.payment_date),
            None => option_date,
        };
        Ok(Some(last))
    }

    fn period_cash_override(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        start: Date,
        end: Date,
        currency: Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_valuations_core::metrics::PeriodCash;

        if start < self.expiry {
            return Ok(None);
        }
        let schedule = self.raw_cashflow_schedule(curves, start)?;
        let include_start = self.includes_cashflows_on(start)?;
        let include_end = !self.includes_cashflows_on(end)?;
        let mut net = PeriodCash::zero(currency);
        for flow in schedule.get_flows() {
            let d = flow.get_date();
            let in_window = (d > start || (include_start && d == start))
                && (d < end || (include_end && d == end));
            if !in_window {
                continue;
            }
            let is_income = matches!(flow.get_kind(), CFKind::Fee);
            let paid = PeriodCash::paid_on(flow.get_amount(), is_income, curves, d, currency)?;
            net = net.checked_add(paid)?;
        }
        Ok(Some(net))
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
                    // The dated theta calculator owns exercised exchanges and deferred cash claims.
                    theta: (as_of < self.expiry
                        || matches!(
                            self.delivery,
                            FxOptionDelivery::CashAtExpiry {
                                payment_date: None,
                                ..
                            }
                        ))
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
    fn roll_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        hold_volatility: bool,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        use finstack_quant_valuations_core::instruments::PaymentDisposition;

        let mut modified = false;
        let mut rolled = self.clone();

        // Any pending payment whose due date has been passed by the horizon roll
        // is already counted in period carry and is discharged at `rolled_date`.
        let due = rolled.delivery.value_date(rolled.expiry);
        if due < rolled_date
            && rolled.delivery.payment_status() == Some(PaymentDisposition::Pending)
        {
            match &mut rolled.delivery {
                FxOptionDelivery::CashAtExpiry { payment_status, .. }
                | FxOptionDelivery::Physical { payment_status, .. } => {
                    *payment_status = Some(PaymentDisposition::Discharged);
                }
            }
            modified = true;
        }
        if let Some(ref mut prem) = rolled.booked_premium
            && prem.payment_date < rolled_date
            && prem.payment_status == Some(PaymentDisposition::Pending)
        {
            prem.payment_status = Some(PaymentDisposition::Discharged);
            modified = true;
        }

        if hold_volatility
            && model == finstack_quant_valuations_core::pricer::ModelKey::Black76
            && let Some(sigma) = crate::market_inputs::held_volatility(
                pricer::input_request(self, market, as_of),
                rolled_date,
            )?
        {
            rolled
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(sigma);
            modified = true;
        }
        if modified {
            Ok(Some(Box::new(rolled)))
        } else {
            Ok(None)
        }
    }

    /// Central volatility scenarios for vanna and volga.
    ///
    /// The half-width is `requested_bump_abs` capped at half the resolved
    /// volatility (the implied-volatility override, else the surface at
    /// expiry and strike). Returns `None` once expired, where both Greeks are
    /// reported as zero. Returns a `Validation` error when a live option has
    /// non-positive volatility or only a one-sided forward bump is admissible.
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
            return Err(finstack_quant_core::Error::Validation(
                "live FX option volatility Greeks are unavailable at zero volatility".into(),
            ));
        }
        match crate::market_inputs::active_vol_scenarios(
            self,
            &self.instrument_pricing_overrides,
            market,
            self.vol_surface_id.as_str(),
            requested_bump_abs.min(sigma * 0.5),
        )? {
            crate::market_inputs::VolScenarios::Central {
                half_width,
                up,
                down,
            } => Ok(Some((half_width, up, *down))),
            crate::market_inputs::VolScenarios::Forward { .. } => {
                Err(finstack_quant_core::Error::Validation(
                    "live FX option vanna and volga require admissible symmetric volatility scenarios"
                        .into(),
                ))
            }
        }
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

impl finstack_quant_cashflows::CashflowScheduleSource for FxOption {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let mut flows = Vec::new();
        match pricer::option_state(self, as_of)? {
            pricer::OptionState::Closed => {}
            pricer::OptionState::Live => {
                return Err(finstack_quant_core::Error::Validation(
                    "FxOption complete contractual cashflow schedule is unavailable before expiry"
                        .into(),
                ));
            }
            pricer::OptionState::CashDue { date } => {
                let amount = pricer::cash_settlement_amount(self, market, as_of)?;
                if amount != 0.0 {
                    flows.push(
                        finstack_quant_core::cashflow::CashFlowParams::new(
                            date,
                            None,
                            Money::from_model_value(amount, self.quote_currency)?,
                            finstack_quant_core::cashflow::CFKind::DerivativeSettlement,
                            0.0,
                            None,
                        )
                        .build()?,
                    );
                }
            }
            pricer::OptionState::Exchange { date, base_amount } => {
                let base_flow = Money::from_model_value(base_amount, self.base_currency)?;
                let quote_flow =
                    Money::from_model_value(-base_amount * self.strike, self.quote_currency)?;
                for cash in [base_flow, quote_flow] {
                    flows.push(
                        finstack_quant_core::cashflow::CashFlowParams::new(
                            date,
                            None,
                            cash,
                            finstack_quant_core::cashflow::CFKind::Notional,
                            0.0,
                            None,
                        )
                        .with_principal(cash.checked_neg(), date)
                        .build()?,
                    );
                }
            }
        }
        if let Some(premium) = self.booked_premium
            && crate::market_inputs::cashflow_payable(
                premium.payment_status,
                premium.payment_date,
                as_of,
            )?
            && premium.amount.amount() != 0.0
        {
            flows.push(
                finstack_quant_core::cashflow::CashFlowParams::new(
                    premium.payment_date,
                    None,
                    premium.amount,
                    finstack_quant_core::cashflow::CFKind::Fee,
                    0.0,
                    None,
                )
                .build()?,
            );
        }
        if flows.is_empty() {
            return crate::market_inputs::settled_schedule();
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
    }
}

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
            .delivery(crate::fx_option::FxOptionDelivery::cash_at_expiry())
            .id(InstrumentId::new("FXOPT-USDUSD"))
            .base_currency(Currency::USD)
            .quote_currency(Currency::USD)
            .strike(1.0)
            .option_type(OptionType::Call)
            .delta_convention(FxDeltaConvention::new(Currency::USD))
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

        let retired_keys = serde_json::json!({
            "kind": "forward",
            "premium_currency": "USD",
            "venue": "generic_interbank"
        });
        assert!(serde_json::from_value::<FxDeltaConvention>(retired_keys).is_err());
    }

    #[test]
    fn live_zero_vol_vanna_and_volga_error_explicitly() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::MetricId;
        use std::sync::Arc;

        let as_of = time::macros::date!(2025 - 01 - 01);
        let mut option = FxOption::example().expect("example");
        option.expiry = time::macros::date!(2026 - 01 - 01);
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("fx quote");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("usd curve"),
            )
            .expect("insert usd")
            .insert(
                DiscountCurve::flat("EUR-OIS", as_of, 0.01, DayCount::Act365F).expect("eur curve"),
            )
            .expect("insert eur")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        for metric in [MetricId::Vanna, MetricId::Volga] {
            let err = finstack_quant_valuations_core::instruments::Instrument::price_with_metrics(
                &option,
                &market,
                as_of,
                std::slice::from_ref(&metric),
                PricingOptions::default(),
            )
            .expect_err("live zero-vol volatility Greek must fail explicitly");
            assert!(
                err.to_string().contains("unavailable at zero volatility"),
                "{metric:?}: unexpected error {err}"
            );
        }
    }

    #[test]
    fn fx_option_cashflow_schedule_covers_lifecycle() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_cashflows::builder::CashflowRepresentation;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use std::sync::Arc;

        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("fx quote");
        let market = MarketContext::new().insert_fx(FxMatrix::new(Arc::new(provider), None));

        let mut option = FxOption::example().expect("example");
        option.expiry = time::macros::date!(2026 - 01 - 01);
        option.strike = 1.10;
        option.delivery = FxOptionDelivery::CashAtExpiry {
            position: FxOptionPosition::Long,
            payment_date: None,
            observed_fixing: None,
            payment_status: Some(
                finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
            ),
        };

        let live = option
            .raw_cashflow_schedule(&market, time::macros::date!(2025 - 12 - 31))
            .expect_err("live option contingent");
        assert!(live.to_string().contains("unavailable before expiry"));

        let cash_due = option
            .raw_cashflow_schedule(&market, option.expiry)
            .expect("cash due schedule");
        assert_eq!(
            cash_due.get_meta().representation,
            CashflowRepresentation::Contractual
        );
        let cash_flows = cash_due.get_flows();
        assert_eq!(cash_flows.len(), 1);
        assert_eq!(cash_flows[0].get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(cash_flows[0].get_amount().currency(), Currency::USD);
        assert!((cash_flows[0].get_amount().amount() - 100_000.0).abs() < 1e-9);

        // Clean-close on expiry without Pending returns NoResidual.
        option.delivery = FxOptionDelivery::cash_at_expiry();
        let clean_close = option
            .raw_cashflow_schedule(&MarketContext::new(), option.expiry)
            .expect("clean close schedule");
        assert_eq!(
            clean_close.get_meta().representation,
            CashflowRepresentation::NoResidual
        );

        let closed = option
            .raw_cashflow_schedule(
                &MarketContext::new(),
                option.expiry + time::Duration::days(1),
            )
            .expect("closed schedule");
        assert_eq!(
            closed.get_meta().representation,
            CashflowRepresentation::NoResidual
        );
        assert!(closed.get_flows().is_empty());

        let delivery = option.expiry + time::Duration::days(2);
        option.delivery = FxOptionDelivery::Physical {
            date: delivery,
            position: FxOptionPosition::Long,
            exercised: Some(true),
            payment_status: None,
        };
        let exchange = option
            .raw_cashflow_schedule(&MarketContext::new(), option.expiry)
            .expect("physical exchange schedule");
        let exchange_flows = exchange.get_flows();
        assert_eq!(exchange_flows.len(), 2);
        assert_eq!(exchange_flows[0].get_kind(), CFKind::Notional);
        assert_eq!(exchange_flows[0].get_amount().currency(), Currency::EUR);
        assert_eq!(exchange_flows[0].get_amount().amount(), 1_000_000.0);
        assert_eq!(exchange_flows[1].get_kind(), CFKind::Notional);
        assert_eq!(exchange_flows[1].get_amount().currency(), Currency::USD);
        assert_eq!(exchange_flows[1].get_amount().amount(), -1_100_000.0);
    }

    #[test]
    fn post_expiry_deferred_cash_at_expiry_computes_dated_theta_and_cashflow_export_terms() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;

        let mut option = FxOption::example().expect("example");
        let expiry = option.expiry;
        let pay_date = expiry + time::Duration::days(5);
        option.delivery = FxOptionDelivery::CashAtExpiry {
            position: FxOptionPosition::Long,
            payment_date: Some(pay_date),
            observed_fixing: Some(1.20),
            payment_status: None,
        };
        let disc_dom = DiscountCurve::flat(
            option.domestic_discount_curve_id.clone(),
            expiry,
            0.05,
            DayCount::Act365F,
        )
        .expect("dom curve");
        let disc_for = DiscountCurve::flat(
            option.foreign_discount_curve_id.clone(),
            expiry,
            0.02,
            DayCount::Act365F,
        )
        .expect("for curve");
        let market = MarketContext::new()
            .insert(disc_dom)
            .expect("insert dom")
            .insert(disc_for)
            .expect("insert for");

        // Deferred CashAtExpiry theta must route through GenericThetaAny (not metric_not_found).
        let res = option
            .price_with_metrics(
                &market,
                expiry,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("post-expiry deferred CashAtExpiry theta must succeed");
        let theta = res.metric(MetricId::Theta).expect("theta present");
        // Offline 60-digit Decimal 1-day carry on (1.20 - 1.12) * 1_000_000 = 80,000 USD
        // discounted 5d -> 4d at 5% continuous ACT/365F:
        // 80_000 * (exp(-0.05 * 4 / 365) - exp(-0.05 * 5 / 365)) = 10.952150711061127...
        assert!(
            (theta - 10.952_150_711_061_127).abs() < 1e-9,
            "unexpected deferred CashAtExpiry theta: {theta}"
        );

        // Cashflow export terms must carry both discount curves and reporting currency.
        let terms = option
            .cashflow_export_terms(&market, expiry)
            .expect("cashflow_export_terms");
        assert_eq!(terms.reporting_currency, Some(option.quote_currency));
        assert_eq!(
            terms.discount_curve_id,
            Some(option.domestic_discount_curve_id)
        );
        assert_eq!(terms.schedule.get_flows().len(), 1);
    }
}
