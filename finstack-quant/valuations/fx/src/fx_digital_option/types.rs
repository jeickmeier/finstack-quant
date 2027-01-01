//! FX digital (binary) option instrument definition.

use super::pricer;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{
    MarketDependencies, PaymentDisposition, Position,
};

/// Payout type for digital (binary) options.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DigitalPayoutType {
    /// Pays a fixed cash amount in the quote currency if ITM at expiry.
    CashOrNothing,
    /// Delivers a fixed amount of the base currency if ITM at expiry.
    AssetOrNothing,
}

impl std::fmt::Display for DigitalPayoutType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CashOrNothing => write!(f, "cash_or_nothing"),
            Self::AssetOrNothing => write!(f, "asset_or_nothing"),
        }
    }
}

impl std::str::FromStr for DigitalPayoutType {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "cash_or_nothing" => Ok(Self::CashOrNothing),
            "asset_or_nothing" => Ok(Self::AssetOrNothing),
            _ => Err(format!(
                "Unknown digital payout type: '{}'. Valid: cash_or_nothing, asset_or_nothing",
                s
            )),
        }
    }
}

/// FX digital (binary) option instrument.
///
/// Pays a single fixed native `Money` amount if the option expires strictly
/// in-the-money (`S > K` for a call, `S < K` for a put; equality pays zero):
/// - `CashOrNothing`: fixed positive quote-currency amount (`A_Q`)
/// - `AssetOrNothing`: fixed positive base-currency amount (`A_B`)
///
/// # Pricing
///
/// Uses dated Garman–Kohlhagen formulas on the qualified benchmark forward `F_L`
/// at `benchmark_value_date`, cash FX `X_V` bridged from `spot_basis`, and
/// discounting to `payment_date`:
///
/// - **Cash-or-nothing**: `sign × A_Q × D_Q(V, T) × Φ(φ d₂)`
/// - **Asset-or-nothing**: `sign × A_B × X_V × D_B(V, T) × Φ(φ d₁)`
///
/// # References
///
/// - Reiner, E., & Rubinstein, M. (1991). "Unscrambling the Binary Code."
///   *Risk Magazine*, 4(9), 75-83. `docs/REFERENCES.md#reiner-rubinstein-1991`
/// - Wystup, U. (2006). *FX Options and Structured Products*. Wiley. `docs/REFERENCES.md#wystup-fx-options`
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
pub struct FxDigitalOption {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Holder direction (`long` receives payout, `short` owes payout).
    pub position: Position,
    /// Value-date basis of the selected ordered FX spot quote.
    pub spot_basis: crate::market_inputs::FxSpotBasis,
    /// Base currency (foreign currency).
    pub base_currency: Currency,
    /// Quote currency (domestic currency).
    pub quote_currency: Currency,
    /// Strike exchange rate (quote per base).
    pub strike: f64,
    /// Option type (call or put on base currency).
    pub option_type: OptionType,
    /// Payout type (cash-or-nothing or asset-or-nothing).
    pub payout_type: DigitalPayoutType,
    /// Fixed positive native payout amount (`quote_currency` for cash-or-nothing,
    /// `base_currency` for asset-or-nothing).
    pub payout_amount: Money,
    /// Option expiry observation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Benchmark value date `L` used to project the trigger forward `F_L` (`>= expiry`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub benchmark_value_date: Date,
    /// Contractual settlement / payout date `T` (`>= expiry`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Authorized quote-per-base expiry fixing establishing post-expiry entitlement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_fixing: Option<f64>,
    /// Settlement disposition of the fixed claim on and after `payment_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Day count convention.
    pub day_count: DayCount,
    /// Domestic currency discount curve ID.
    pub domestic_discount_curve_id: CurveId,
    /// Foreign currency discount curve ID.
    pub foreign_discount_curve_id: CurveId,
    /// FX volatility surface ID.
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
    /// Attributes for scenario selection and grouping.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(FxDigitalOption);

impl FxDigitalOption {
    /// Validate FX digital option input invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "FxDigitalOption",
        )?;
        finstack_quant_core::validation::validate_f64_positive(
            self.strike,
            "FxDigitalOption strike",
        )?;
        finstack_quant_core::validation::validate_f64_finite(
            self.strike,
            "FxDigitalOption strike",
        )?;
        finstack_quant_core::validation::validate_money_gt(
            self.payout_amount,
            0.into(),
            "FxDigitalOption payout_amount",
        )?;
        let expected_payout_currency = match self.payout_type {
            DigitalPayoutType::CashOrNothing => self.quote_currency,
            DigitalPayoutType::AssetOrNothing => self.base_currency,
        };
        if self.payout_amount.currency() != expected_payout_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: expected_payout_currency,
                actual: self.payout_amount.currency(),
            });
        }
        if self.benchmark_value_date < self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxDigitalOption benchmark_value_date ({}) must not precede expiry ({})",
                self.benchmark_value_date, self.expiry
            )));
        }
        if self.payment_date < self.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FxDigitalOption payment_date ({}) must not precede expiry ({})",
                self.payment_date, self.expiry
            )));
        }
        if let Some(fixing) = self.observed_fixing {
            finstack_quant_core::validation::validate_f64_positive(
                fixing,
                "FxDigitalOption observed_fixing",
            )?;
        }
        Ok(())
    }

    /// Create a canonical example FX digital option for testing and documentation.
    ///
    /// Returns a long EUR/USD cash-or-nothing digital call expiring on the
    /// project-wide stable example epoch.
    pub fn example() -> finstack_quant_core::Result<Self> {
        let expiry = crate::market_inputs::FAR_EXPIRY;
        Self::builder()
            .id(InstrumentId::new("FXDIG-EURUSD-CALL"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.12)
            .option_type(OptionType::Call)
            .payout_type(DigitalPayoutType::CashOrNothing)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .expiry(expiry)
            .benchmark_value_date(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxDigitalOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status == Some(PaymentDisposition::Pending)
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        self.validate()?;
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return Ok(None);
        }
        Ok(Some(self.payment_date))
    }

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
        if self.payout_type == DigitalPayoutType::AssetOrNothing
            && terms
                .schedule
                .get_flows()
                .iter()
                .any(|flow| flow.get_date() >= as_of && flow.get_kind().is_cash_settlement())
        {
            let cash_fx = pricer::cash_fx_rate(self, market, as_of)?;
            terms.reporting_fx_rates.insert(self.base_currency, cash_fx);
        }
        Ok(terms)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FxDigitalOption,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Black76
    }

    #[tracing::instrument(
        name = "fx_digital_option.base_value",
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

    /// Before expiry a roll holds the opening effective volatility, as an FX
    /// option does. Crossing expiry or payment records held fixing and payment
    /// disposition consistently with the horizon roll.
    ///
    /// # Arguments
    ///
    /// * `market` - Opening market supplying the volatility quote, spot and curves.
    /// * `as_of` - Opening valuation date at which the quote is read.
    /// * `rolled_date` - Horizon date the prepared copy will be priced at.
    /// * `model` - Selected pricing model. Every model reads the same volatility.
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
            finstack_quant_valuations_core::instruments::HorizonHold {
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
        _model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return Ok(None);
        }
        let mut held = self.clone();
        let mut changed = false;
        if hold.observations
            && as_of < self.expiry
            && rolled_date >= self.expiry
            && held.observed_fixing.is_none()
        {
            held.observed_fixing = Some(crate::market_inputs::resolve_fx_matrix_spot(
                market,
                self.base_currency,
                self.quote_currency,
                as_of,
                None,
                None,
            )?);
            changed = true;
        }
        if (rolled_date > self.payment_date
            || (rolled_date == self.payment_date && self.payment_status.is_none()))
            && held.payment_status != Some(PaymentDisposition::Discharged)
        {
            held.payment_status = Some(PaymentDisposition::Discharged);
            changed = true;
        }
        if hold.volatility
            && rolled_date < self.expiry
            && let Some(sigma) = crate::market_inputs::held_volatility(
                pricer::input_request(self, market, as_of),
                rolled_date,
            )?
        {
            held.instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(sigma);
            changed = true;
        }
        Ok(changed.then(|| {
            Box::new(held) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    fn has_settlement_record(&self) -> bool {
        self.observed_fixing.is_some()
    }

    fn period_cash_override(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        start: Date,
        end: Date,
        currency: Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        crate::market_inputs::terminal_period_cash_override(
            self,
            curves,
            (start, end),
            currency,
            self.payment_date,
            self.payment_status,
            |s| s.payment_status = Some(PaymentDisposition::Pending),
        )
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            false,
        ))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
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
}

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for FxDigitalOption {
    // Batch the closed-form greeks through one pricer call; the metric layer
    // reads the requested field.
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
                    theta: Some(greeks.theta),
                    // Rho domestic and foreign per 1bp.
                    rho_bp: Some(greeks.rho_domestic_bp),
                    foreign_rho_bp: Some(greeks.rho_foreign_bp),
                    ..OptionGreeks::default()
                })
            }
            _ => Ok(OptionGreeks::default()),
        }
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for FxDigitalOption {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        if self.payment_status == Some(PaymentDisposition::Discharged) && as_of >= self.payment_date
        {
            return crate::market_inputs::settled_schedule();
        }
        if as_of < self.expiry {
            if self.payment_status == Some(PaymentDisposition::Discharged) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "future cash due {} cannot be discharged at {as_of}",
                    self.payment_date
                )));
            }
            return Err(finstack_quant_core::Error::Validation(
                "FxDigitalOption complete contractual cashflow schedule is unavailable before expiry fixing"
                    .into(),
            ));
        }
        let fixing = pricer::resolve_expiry_fixing(self, market, as_of)?;
        let itm = match self.option_type {
            OptionType::Call => fixing > self.strike,
            OptionType::Put => fixing < self.strike,
        };
        if !itm {
            if self.payment_status == Some(PaymentDisposition::Discharged)
                && self.payment_date > as_of
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "future cash due {} cannot be discharged at {as_of}",
                    self.payment_date
                )));
            }
            return crate::market_inputs::settled_schedule();
        }
        if !PaymentDisposition::payable(self.payment_status, self.payment_date, as_of)? {
            return crate::market_inputs::settled_schedule();
        }
        let signed = Money::from_model_value(
            self.position.sign() * self.payout_amount.amount(),
            self.payout_amount.currency(),
        )?;
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            vec![
                finstack_quant_core::cashflow::CashFlowParams::new(
                    self.payment_date,
                    None,
                    signed,
                    finstack_quant_core::cashflow::CFKind::DerivativeSettlement,
                    0.0,
                    None,
                )
                .build()?,
            ],
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn base_digital_builder() -> crate::fx_digital_option::types::FxDigitalOptionBuilder {
        use finstack_quant_core::types::{CurveId, InstrumentId};
        let expiry = time::macros::date!(2027 - 01 - 15);
        FxDigitalOption::builder()
            .id(InstrumentId::new("FXDIG-VALID"))
            .position(Position::Long)
            .spot_basis(crate::market_inputs::FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.12)
            .option_type(OptionType::Call)
            .payout_type(DigitalPayoutType::CashOrNothing)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .expiry(expiry)
            .benchmark_value_date(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(finstack_quant_core::types::Attributes::new())
    }

    #[test]
    fn validation_valid_digital_option_builds_ok() {
        assert!(base_digital_builder().build().is_ok());
    }

    #[test]
    fn validation_rejects_mismatched_payout_currency() {
        let result = base_digital_builder()
            .payout_amount(Money::from((1_000_000_i64, Currency::EUR)))
            .build();
        assert!(
            result.is_err(),
            "CashOrNothing must reject a payout_amount not in the quote currency"
        );

        let asset_err = base_digital_builder()
            .payout_type(DigitalPayoutType::AssetOrNothing)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .build();
        assert!(
            asset_err.is_err(),
            "AssetOrNothing must reject a payout_amount not in the base currency"
        );

        let asset_ok = base_digital_builder()
            .payout_type(DigitalPayoutType::AssetOrNothing)
            .payout_amount(Money::from((1_000_000_i64, Currency::EUR)))
            .build();
        assert!(
            asset_ok.is_ok(),
            "AssetOrNothing must accept a payout_amount in the base currency"
        );
    }

    #[test]
    fn cashflow_schedule_covers_lifecycle_post_expiry_and_asset_export_terms() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use std::sync::Arc;

        let market_at = |as_of: Date, rate: f64, base_df_1y: f64| {
            let provider = SimpleFxProvider::new();
            provider
                .set_quotes(&[(Currency::EUR, Currency::USD, rate)])
                .expect("quote");
            let usd = DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.96)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("usd");
            let eur = DiscountCurve::builder("EUR-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, base_df_1y)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("eur");
            MarketContext::new()
                .insert(usd)
                .expect("usd")
                .insert(eur)
                .expect("eur")
                .insert_fx(FxMatrix::new(Arc::new(provider), None))
        };

        let expiry = time::macros::date!(2027 - 01 - 15);
        let payment = time::macros::date!(2027 - 01 - 19);
        let market = market_at(expiry, 1.20, 0.99);

        let mut cash_call = base_digital_builder().build().expect("cash call");
        // Pre-expiry contingent export is unavailable.
        assert!(
            cash_call
                .raw_cashflow_schedule(&market, expiry - time::Duration::days(1))
                .is_err()
        );
        // On due date with no payment_status and nonzero ITM payoff -> rejected.
        assert!(cash_call.raw_cashflow_schedule(&market, expiry).is_err());

        // Pending on due date emits signed DerivativeSettlement in quote currency.
        cash_call.payment_status = Some(PaymentDisposition::Pending);
        let itm = cash_call
            .raw_cashflow_schedule(&market, expiry)
            .expect("itm schedule");
        assert_eq!(itm.get_flows().len(), 1);
        assert_eq!(itm.get_flows()[0].get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(itm.get_flows()[0].get_amount(), cash_call.payout_amount);

        // Short position negates the exported flow.
        cash_call.position = Position::Short;
        let short_itm = cash_call
            .raw_cashflow_schedule(&market, expiry)
            .expect("short itm schedule");
        assert_eq!(
            short_itm.get_flows()[0].get_amount(),
            Money::from((-1_000_000_i64, Currency::USD))
        );
        cash_call.position = Position::Long;

        // Discharged post-expiry schedule is settled/empty.
        cash_call.payment_status = Some(PaymentDisposition::Discharged);
        let post = cash_call
            .raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
            .expect("post expiry");
        assert!(post.get_flows().is_empty());

        // Exact expiry tie (1.12 == 1.12) and OTM (1.05 < 1.12) pay zero.
        cash_call.payment_status = None;
        let tie_sched = cash_call
            .raw_cashflow_schedule(&market_at(expiry, 1.12, 0.99), expiry)
            .expect("tie");
        assert!(tie_sched.get_flows().is_empty());
        let otm_sched = cash_call
            .raw_cashflow_schedule(&market_at(expiry, 1.05, 0.99), expiry)
            .expect("otm");
        assert!(otm_sched.get_flows().is_empty());

        // Retained post-expiry AssetOrNothing claim reconciles via cashflow_export_terms:
        // FX-DIGITAL independent check: fixing 1.22 > strike 1.21 retains EUR 10,000,
        // cash FX 1.18, base DF 0.999 -> PV USD 11,788.20.
        let as_of_post = time::macros::date!(2027 - 01 - 17);
        let post_provider = SimpleFxProvider::new();
        post_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.18)])
            .expect("quote");
        let dt_years = DayCount::Act365F
            .year_fraction(
                as_of_post,
                payment,
                finstack_quant_core::dates::DayCountContext::default(),
            )
            .expect("dt");
        let post_eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of_post)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (dt_years, 0.999), (1.0, 0.99)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur");
        let post_usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of_post)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let post_market = MarketContext::new()
            .insert(post_usd)
            .expect("usd")
            .insert(post_eur)
            .expect("eur")
            .insert_fx(FxMatrix::new(Arc::new(post_provider), None));

        let asset_call = base_digital_builder()
            .strike(1.21)
            .payout_type(DigitalPayoutType::AssetOrNothing)
            .payout_amount(Money::from((10_000_i64, Currency::EUR)))
            .payment_date(payment)
            .observed_fixing_opt(Some(1.22))
            .build()
            .expect("asset call");
        let pv_post = finstack_quant_valuations_core::instruments::Instrument::value(
            &asset_call,
            &post_market,
            as_of_post,
        )
        .expect("post-expiry asset PV");
        assert!((pv_post.amount() - 11_788.20).abs() < 1e-8);

        let terms = finstack_quant_valuations_core::instruments::Instrument::cashflow_export_terms(
            &asset_call,
            &post_market,
            as_of_post,
        )
        .expect("cashflow_export_terms");
        assert_eq!(terms.reporting_currency, Some(Currency::USD));
        assert_eq!(terms.discount_curve_id, Some(CurveId::new("USD-OIS")));
        assert_eq!(
            terms.currency_discount_curves.get(&Currency::EUR),
            Some(&CurveId::new("EUR-OIS"))
        );
        assert_eq!(
            terms.currency_discount_curves.get(&Currency::USD),
            Some(&CurveId::new("USD-OIS"))
        );
        assert!((terms.reporting_fx_rates[&Currency::EUR] - 1.18).abs() < 1e-12);
        let flows = terms.schedule.get_flows();
        assert_eq!(flows.len(), 1);
        assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(flows[0].get_date(), payment);
        assert_eq!(
            flows[0].get_amount(),
            Money::from((10_000_i64, Currency::EUR))
        );
    }

    #[test]
    fn validation_rejects_same_currencies() {
        let result = base_digital_builder()
            .base_currency(Currency::USD)
            .quote_currency(Currency::USD)
            .build();
        assert!(
            result.is_err(),
            "FxDigitalOption must reject identical base and quote currencies"
        );
    }

    #[test]
    fn validation_rejects_non_positive_strike_and_payout_and_bad_dates() {
        assert!(base_digital_builder().strike(0.0).build().is_err());
        assert!(base_digital_builder().strike(-1.0).build().is_err());
        assert!(base_digital_builder().strike(f64::NAN).build().is_err());
        assert!(
            base_digital_builder()
                .strike(f64::INFINITY)
                .build()
                .is_err()
        );
        assert!(
            base_digital_builder()
                .payout_amount(Money::from((0_i64, Currency::USD)))
                .build()
                .is_err()
        );
        assert!(
            base_digital_builder()
                .payout_amount(Money::from((-100_i64, Currency::USD)))
                .build()
                .is_err()
        );
        let before_expiry = time::macros::date!(2027 - 01 - 14);
        assert!(
            base_digital_builder()
                .benchmark_value_date(before_expiry)
                .build()
                .is_err()
        );
        assert!(
            base_digital_builder()
                .payment_date(before_expiry)
                .build()
                .is_err()
        );
        assert!(
            base_digital_builder()
                .observed_fixing_opt(Some(0.0))
                .build()
                .is_err()
        );
    }

    #[test]
    fn digital_payout_type_fromstr_display_roundtrip() {
        let variants = [
            DigitalPayoutType::CashOrNothing,
            DigitalPayoutType::AssetOrNothing,
        ];
        for v in variants {
            let s = v.to_string();
            let parsed = DigitalPayoutType::from_str(&s).expect("roundtrip parse should succeed");
            assert_eq!(v, parsed, "roundtrip failed for {s}");
        }
        assert!(DigitalPayoutType::from_str("cashornothing").is_err());
        assert!(DigitalPayoutType::from_str("assetornothing").is_err());
        assert!(DigitalPayoutType::from_str("invalid").is_err());
    }

    #[test]
    fn dated_theta_and_period_cash_preserve_settlement_across_payment() {
        use finstack_quant_core::dates::{DayCount, Tenor};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        use std::sync::Arc;

        let as_of = time::macros::date!(2027 - 01 - 14);
        let expiry = time::macros::date!(2027 - 01 - 15);
        let pay = time::macros::date!(2027 - 01 - 17);
        let build_mkt = |d: Date| {
            let provider = SimpleFxProvider::new();
            provider
                .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
                .expect("quote");
            let usd = DiscountCurve::from_zero_rates(
                "USD-OIS",
                d,
                &[(5.0, 0.04)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::Linear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("usd");
            let eur = DiscountCurve::from_zero_rates(
                "EUR-OIS",
                d,
                &[(5.0, 0.02)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::Linear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("eur");
            let vol = VolSurface::builder("EURUSD-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.001, 1.0])
                .secondary_values(&[0.8, 1.10, 1.5])
                .row(&[0.10, 0.10, 0.10])
                .row(&[0.10, 0.10, 0.10])
                .build()
                .expect("vol");
            MarketContext::new()
                .insert(usd)
                .expect("usd")
                .insert(eur)
                .expect("eur")
                .insert_surface(vol)
                .insert_fx(FxMatrix::new(Arc::new(provider), None))
        };

        let mut opt = base_digital_builder()
            .strike(1.10)
            .expiry(expiry)
            .benchmark_value_date(expiry)
            .payment_date(pay)
            .payout_amount(Money::from((100_000_i64, Currency::USD)))
            .build()
            .expect("digital");
        opt.metric_pricing_overrides.theta_period = Some(Tenor::weekly());

        // Multi-day 1W theta collects the full 100,000 USD digital payoff in ThetaCarry.
        let mkt = build_mkt(as_of);
        let cash = finstack_quant_valuations_core::metrics::collect_period_cash(
            &opt,
            &mkt,
            as_of,
            as_of + time::Duration::days(7),
            Currency::USD,
        )
        .expect("1W period cash");
        assert!((cash.total.amount() - 100_000.0).abs() < 1e-6);
        let res = opt
            .price_with_metrics(
                &mkt,
                as_of,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("1W digital theta across payment");
        let carry = res.metric(MetricId::ThetaCarry).expect("carry");
        assert!((carry - 100_000.0).abs() < 1e-6, "carry={carry}");

        // Deferred dated roll post-expiry (as_of = Jan 16 -> Jan 17 = pay).
        opt.observed_fixing = Some(1.20);
        let post_as_of = time::macros::date!(2027 - 01 - 16);
        let post_mkt = build_mkt(post_as_of);
        let post_cash = finstack_quant_valuations_core::metrics::collect_period_cash(
            &opt,
            &post_mkt,
            post_as_of,
            pay,
            Currency::USD,
        )
        .expect("deferred 1D period cash");
        assert!((post_cash.total.amount() - 100_000.0).abs() < 1e-6);
        let post_res = opt
            .price_with_metrics(
                &post_mkt,
                post_as_of,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("deferred dated roll");
        assert!((post_res.metric(MetricId::ThetaCarry).expect("carry") - 100_000.0).abs() < 1e-6);

        // Due-day Pending rolls past payment_date cleanly with 100,000 carry and theta = 0.
        opt.payment_status = Some(PaymentDisposition::Pending);
        let pay_mkt = build_mkt(pay);
        let due_cash = finstack_quant_valuations_core::metrics::collect_period_cash(
            &opt,
            &pay_mkt,
            pay,
            pay + time::Duration::days(1),
            Currency::USD,
        )
        .expect("due-day pending 1D period cash");
        assert!((due_cash.total.amount() - 100_000.0).abs() < 1e-6);
        let due_res = opt
            .price_with_metrics(
                &pay_mkt,
                pay,
                &[MetricId::Theta, MetricId::ThetaCarry],
                PricingOptions::default(),
            )
            .expect("due-day pending dated theta");
        assert!((due_res.metric(MetricId::ThetaCarry).expect("carry") - 100_000.0).abs() < 1e-6);
        assert!(due_res.metric(MetricId::Theta).expect("theta").abs() < 1e-6);
    }
}
