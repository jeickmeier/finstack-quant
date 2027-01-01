//! FX digital (binary) option instrument definition.

use super::pricer;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::MarketDependencies;

/// Payout type for digital (binary) options.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DigitalPayoutType {
    /// Pays a fixed cash amount in the payout currency if ITM at expiry.
    CashOrNothing,
    /// Pays one unit of the foreign (base) currency if ITM at expiry.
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
/// Pays a fixed cash amount if the option expires in-the-money.
/// Two payout types:
/// - Cash-or-nothing: pays a fixed amount in the payout currency
/// - Asset-or-nothing: pays the spot rate (one unit of foreign currency)
///
/// # Pricing
///
/// Uses Garman-Kohlhagen adapted formulas:
///
/// **Cash-or-nothing call**: `PV = e^{-r_d T} × N(d2) × payout_amount`
/// **Cash-or-nothing put**: `PV = e^{-r_d T} × N(-d2) × payout_amount`
/// **Asset-or-nothing call**: `PV = S × e^{-r_f T} × N(d1) × payout_amount`
/// **Asset-or-nothing put**: `PV = S × e^{-r_f T} × N(-d1) × payout_amount`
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
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Base currency (foreign currency)
    pub base_currency: Currency,
    /// Quote currency (domestic currency)
    pub quote_currency: Currency,
    /// Strike exchange rate (quote per base)
    pub strike: f64,
    /// Option type (call or put on base currency)
    pub option_type: OptionType,
    /// Payout type (cash-or-nothing or asset-or-nothing)
    pub payout_type: DigitalPayoutType,
    /// Fixed payout amount (used for cash-or-nothing; for asset-or-nothing this
    /// is the notional of foreign currency delivered)
    pub payout_amount: Money,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Day count convention.
    pub day_count: DayCount,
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
            self.notional,
            0.into(),
            "FxDigitalOption notional",
        )?;
        if self.notional.currency() != self.base_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.base_currency,
                actual: self.notional.currency(),
            });
        }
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
        Ok(())
    }

    /// Create a canonical example FX digital option for testing and documentation.
    ///
    /// Returns an EUR/USD cash-or-nothing digital call expiring on the
    /// project-wide stable example epoch.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("FXDIG-EURUSD-CALL"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.12)
            .option_type(OptionType::Call)
            .payout_type(DigitalPayoutType::CashOrNothing)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .expiry(crate::market_inputs::FAR_EXPIRY)
            .day_count(DayCount::Act365F)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FxDigitalOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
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
    /// option does. The payoff has no observation before expiry.
    ///
    /// # Arguments
    ///
    /// * `market` - Opening market supplying the volatility quote, spot and curves.
    /// * `as_of` - Opening valuation date at which the quote is read.
    /// * `rolled_date` - Horizon date the prepared copy will be priced at.
    /// * `_model` - Selected pricing model. Every model reads the same volatility.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let Some(sigma) = crate::market_inputs::held_volatility(
            pricer::input_request(self, market, as_of),
            rolled_date,
        )?
        else {
            return Ok(None);
        };
        let mut held = self.clone();
        held.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(sigma);
        Ok(Some(Box::new(held)))
    }

    fn horizon_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        hold: finstack_quant_valuations_core::instruments::HorizonHold,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if !hold.volatility {
            return Ok(None);
        }
        self.theta_observed_state(market, as_of, rolled_date, model)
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
    // Batch the five closed-form greeks through one pricer call; the metric
    // layer reads the requested field.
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
        if as_of > self.expiry {
            return crate::market_inputs::settled_schedule();
        }
        if as_of < self.expiry {
            return Err(finstack_quant_core::Error::Validation(
                "FxDigitalOption complete contractual cashflow schedule is unavailable before expiry fixing"
                    .into(),
            ));
        }
        let spot = crate::market_inputs::resolve_fx_matrix_spot(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            None,
            None,
        )?;
        let itm = match self.option_type {
            OptionType::Call => spot > self.strike,
            OptionType::Put => spot < self.strike,
        };
        if !itm || self.payout_amount.amount() == 0.0 {
            return crate::market_inputs::settled_schedule();
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            vec![
                finstack_quant_core::cashflow::CashFlowParams::new(
                    self.expiry,
                    None,
                    self.payout_amount,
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

    // Validation tests

    fn base_digital_builder() -> crate::fx_digital_option::types::FxDigitalOptionBuilder {
        use finstack_quant_core::types::{CurveId, InstrumentId};
        FxDigitalOption::builder()
            .id(InstrumentId::new("FXDIG-VALID"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.12)
            .option_type(OptionType::Call)
            .payout_type(DigitalPayoutType::CashOrNothing)
            .payout_amount(Money::from((1_000_000_i64, Currency::USD)))
            .expiry(time::macros::date!(2027 - 01 - 15))
            .day_count(DayCount::Act365F)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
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
        // Cash-or-nothing pays quote currency (USD); reject base currency (EUR).
        let result = base_digital_builder()
            .payout_amount(Money::from((1_000_000_i64, Currency::EUR)))
            .build();
        assert!(
            result.is_err(),
            "CashOrNothing must reject a payout_amount not in the quote currency"
        );

        // Asset-or-nothing delivers base currency (EUR); reject quote currency (USD).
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
    fn cashflow_schedule_covers_lifecycle_and_matrix_spot() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use std::sync::Arc;

        let market_at = |rate: f64| {
            let provider = SimpleFxProvider::new();
            provider
                .set_quotes(&[(Currency::EUR, Currency::USD, rate)])
                .expect("quote");
            MarketContext::new().insert_fx(FxMatrix::new(Arc::new(provider), None))
        };

        let expiry = time::macros::date!(2027 - 01 - 15);
        let market = market_at(1.20);

        let cash_call = base_digital_builder().build().expect("cash call");
        // Pre-expiry contingent export is unavailable.
        assert!(
            cash_call
                .raw_cashflow_schedule(&market, expiry - time::Duration::days(1))
                .is_err()
        );
        // Post-expiry schedule is settled/empty.
        let post = cash_call
            .raw_cashflow_schedule(&market, expiry + time::Duration::days(1))
            .expect("post expiry");
        assert!(post.get_flows().is_empty());

        // Expiry ITM (1.20 > 1.12) emits DerivativeSettlement in quote currency.
        let itm = cash_call
            .raw_cashflow_schedule(&market, expiry)
            .expect("itm schedule");
        assert_eq!(itm.get_flows().len(), 1);
        assert_eq!(itm.get_flows()[0].get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(itm.get_flows()[0].get_amount(), cash_call.payout_amount);

        // Exact expiry tie (1.12 == 1.12) pays zero (empty residual).
        let tie_sched = cash_call
            .raw_cashflow_schedule(&market_at(1.12), expiry)
            .expect("tie");
        assert!(tie_sched.get_flows().is_empty());

        // Expiry OTM (1.05 < 1.12) pays zero (empty residual).
        let otm_sched = cash_call
            .raw_cashflow_schedule(&market_at(1.05), expiry)
            .expect("otm");
        assert!(otm_sched.get_flows().is_empty());

        // AssetOrNothing expiry ITM emits base-currency payout_amount.
        let asset_call = base_digital_builder()
            .payout_type(DigitalPayoutType::AssetOrNothing)
            .payout_amount(Money::from((250_000_i64, Currency::EUR)))
            .build()
            .expect("asset call");
        let asset_sched = asset_call
            .raw_cashflow_schedule(&market, expiry)
            .expect("asset itm");
        assert_eq!(asset_sched.get_flows().len(), 1);
        assert_eq!(
            asset_sched.get_flows()[0].get_kind(),
            CFKind::DerivativeSettlement
        );
        assert_eq!(
            asset_sched.get_flows()[0].get_amount(),
            Money::from((250_000_i64, Currency::EUR))
        );
    }

    #[test]
    fn validation_rejects_same_currencies() {
        let result = base_digital_builder()
            .base_currency(Currency::USD)
            .quote_currency(Currency::USD)
            // notional must match base_currency — set both to USD to get a clean test
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .build();
        assert!(
            result.is_err(),
            "FxDigitalOption must reject identical base and quote currencies"
        );
    }

    #[test]
    fn validation_rejects_non_positive_strike() {
        let result = base_digital_builder().strike(0.0).build();
        assert!(result.is_err(), "FxDigitalOption must reject strike = 0");
        let result = base_digital_builder().strike(-1.0).build();
        assert!(
            result.is_err(),
            "FxDigitalOption must reject negative strike"
        );
    }

    #[test]
    fn validation_rejects_nan_strike() {
        let result = base_digital_builder().strike(f64::NAN).build();
        assert!(result.is_err(), "FxDigitalOption must reject NaN strike");
    }

    #[test]
    fn validation_rejects_inf_strike() {
        let result = base_digital_builder().strike(f64::INFINITY).build();
        assert!(
            result.is_err(),
            "FxDigitalOption must reject infinite strike"
        );
    }

    #[test]
    fn validation_rejects_zero_notional() {
        let result = base_digital_builder()
            .notional(Money::from((0_i64, Currency::EUR)))
            .build();
        assert!(result.is_err(), "FxDigitalOption must reject zero notional");
    }

    #[test]
    fn validation_rejects_negative_notional() {
        let result = base_digital_builder()
            .notional(Money::from((-100_i64, Currency::EUR)))
            .build();
        assert!(
            result.is_err(),
            "FxDigitalOption must reject negative notional"
        );
    }

    #[test]
    fn validation_rejects_notional_currency_mismatch() {
        // Notional in USD but base_currency = EUR
        let result = base_digital_builder()
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .build();
        assert!(
            result.is_err(),
            "FxDigitalOption must reject notional currency != base_currency"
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
}
