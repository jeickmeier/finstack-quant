//! Quanto option instrument definition.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;

/// Quanto option instrument.
///
/// Quanto options have payoffs that depend on an underlying asset in one currency
/// but are settled in another currency, creating FX exposure.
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
pub struct QuantoOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying equity ticker symbol
    pub underlying_ticker: String,
    /// Per-unit strike of the equity underlying, in `base_currency` price units.
    pub strike: f64,
    /// Option type (call or put)
    pub option_type: OptionType,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Strike-equivalent domestic reference notional.
    ///
    /// Must equal `quantity * payoff_fx_rate * strike`.
    pub notional: Money,
    /// Number of underlying units covered by the option payoff.
    ///
    /// Quanto pricing is performed per unit of the underlying in the base currency.
    /// This quantity converts the per-unit price into contract-level exposure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    /// Fixed payoff FX conversion rate from base-currency payoff into quote currency.
    ///
    /// Example: for a JPY-underlying option settled in USD at a fixed 140 JPY/USD
    /// conversion, `payoff_fx_rate` is `1.0 / 140.0` USD per JPY.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payoff_fx_rate: Option<f64>,
    /// Base currency (equity denomination)
    pub base_currency: Currency,
    /// Quote currency (payment/settlement currency)
    pub quote_currency: Currency,
    /// Correlation between equity price and FX rate
    pub correlation: f64, // Correlation between equity and FX
    /// Day count convention.
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Discount curve ID (domestic currency)
    pub domestic_discount_curve_id: CurveId,
    /// Discount curve ID (foreign currency)
    pub foreign_discount_curve_id: CurveId,
    /// Equity spot price identifier
    pub spot_id: PriceId,
    /// Equity volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID
    pub div_yield_id: Option<PriceId>,
    /// Optional FX rate identifier.
    ///
    /// The referenced scalar must be quoted as **quote currency per unit of
    /// base currency** (e.g. for base JPY / quote USD, USD-per-JPY ≈ 0.0071,
    /// conventionally named `JPYUSD`). The pricer compounds it with
    /// `exp((r_quote − r_base)·t)` to obtain the ATM forward for the FX vol
    /// lookup, so an inverted quote (JPY-per-USD) silently mislocates the
    /// smile. `validate()` rejects ids whose embedded pair name contradicts
    /// this direction.
    pub fx_spot_id: Option<PriceId>,
    /// Optional FX volatility surface ID.
    ///
    /// Must be calibrated in the same **quote-per-base** direction as
    /// `fx_spot_id` so absolute-strike lookups at the CIRP forward land on
    /// the correct smile. `validate()` rejects ids whose embedded pair name
    /// contradicts this direction.
    pub fx_vol_surface_id: Option<CurveId>,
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
    /// Opening equity and FX volatilities on the model clock for a held-market roll.
    #[serde(skip)]
    #[builder(skip)]
    pub(super) theta_volatilities: Option<(f64, f64)>,
}

finstack_quant_valuations_core::validate_on_deserialize!(QuantoOption);

impl QuantoOption {
    /// Create a canonical example quanto equity option (Nikkei in USD)
    /// expiring on the project-wide stable example epoch.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::DayCount;
        QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-NKY-USD-CALL"))
            .underlying_ticker("NKY".to_string())
            .strike(35_000.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .expiry(crate::market_inputs::FAR_EXPIRY)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity_opt(Some(4_000.0))
            .payoff_fx_rate_opt(Some(1.0 / 140.0))
            .base_currency(Currency::JPY)
            .quote_currency(Currency::USD)
            .correlation(-0.2)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
            .spot_id("NKY-SPOT".into())
            .vol_surface_id(CurveId::new("NKY-VOL"))
            .div_yield_id_opt(Some(PriceId::new("NKY-DIV")))
            .fx_spot_id_opt(Some(PriceId::new("JPYUSD-SPOT")))
            .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
            .attributes(Attributes::new())
            .build()
    }

    /// Validate quanto option economics at construction boundaries.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_distinct_currencies(
            self.base_currency,
            self.quote_currency,
            "QuantoOption",
        )?;
        if !self.correlation.is_finite() || !(-1.0..=1.0).contains(&self.correlation) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption correlation must be a finite value in [-1, 1], got {}",
                self.correlation
            )));
        }
        if self.notional.currency() != self.quote_currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption notional currency ({}) must match quote_currency ({})",
                self.notional.currency(),
                self.quote_currency
            )));
        }
        if !self.strike.is_finite() || self.strike <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption strike must be positive and finite; got {}",
                self.strike
            )));
        }
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption notional must be positive and finite; got {}",
                self.notional.amount()
            )));
        }
        match (self.quantity, self.payoff_fx_rate) {
            (Some(quantity), Some(fx_rate)) => {
                if !quantity.is_finite() || quantity <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "QuantoOption quantity must be positive and finite; got {}",
                        quantity
                    )));
                }
                if !fx_rate.is_finite() || fx_rate <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "QuantoOption payoff_fx_rate must be positive and finite; got {}",
                        fx_rate
                    )));
                }
                let expected = quantity * fx_rate * self.strike;
                let tolerance = 1e-8 * expected.abs().max(self.notional.amount().abs()).max(1.0);
                if (self.notional.amount() - expected).abs() > tolerance {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "QuantoOption notional ({}) must match quantity * payoff_fx_rate * strike ({})",
                        self.notional.amount(),
                        expected
                    )));
                }
            }
            _ => {
                return Err(finstack_quant_core::Error::Validation(
                    "QuantoOption requires explicit positive quantity and payoff_fx_rate"
                        .to_string(),
                ));
            }
        }
        if let Some(fx_spot_id) = &self.fx_spot_id {
            self.validate_fx_id_direction(fx_spot_id, "fx_spot_id")?;
        }
        if let Some(fx_vol_surface_id) = &self.fx_vol_surface_id {
            self.validate_fx_id_direction(fx_vol_surface_id.as_str(), "fx_vol_surface_id")?;
        }
        Ok(())
    }

    /// Reject FX market-data ids whose embedded pair name contradicts the
    /// required **quote-per-base** direction.
    ///
    /// The pricer interprets the referenced rate/vol in quote-per-base terms
    /// (conventional pair name `{base}{quote}`, e.g. `JPYUSD` for base JPY /
    /// quote USD). An id embedding the reversed pair (`USDJPY`) is the classic
    /// silent-inversion bug, so it fails validation. Ids that embed neither
    /// ordering are accepted (no naming magic beyond the contradiction check).
    fn validate_fx_id_direction(
        &self,
        fx_id: &str,
        field: &str,
    ) -> finstack_quant_core::Result<()> {
        let base = self.base_currency.to_string().to_uppercase();
        let quote = self.quote_currency.to_string().to_uppercase();
        let id_upper = fx_id.to_uppercase();
        let correct = format!("{base}{quote}");
        let reversed = format!("{quote}{base}");
        if id_upper.contains(&reversed) && !id_upper.contains(&correct) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption {field} '{fx_id}' embeds the pair {reversed}, but the quanto \
                 pricer requires quote-per-base market data ({correct}: {quote} per unit \
                 {base}). Re-quote the rate/vol in the {correct} direction or rename the id.",
            )));
        }
        Ok(())
    }
}

// Option risk metric providers (metrics adapters)

impl finstack_quant_valuations_core::instruments::OptionGreeksProvider for QuantoOption {
    fn option_greeks(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        request: &finstack_quant_valuations_core::instruments::OptionGreeksRequest,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::OptionGreeks>
    {
        let mut greeks = finstack_quant_valuations_core::instruments::OptionGreeks::default();
        match request.greek {
            finstack_quant_valuations_core::instruments::OptionGreekKind::Delta => {
                greeks.delta = crate::market_inputs::option_spot_delta(
                    self,
                    self.spot_greek_spec(request.bumps.spot_bump_decimal),
                    as_of,
                    || self.spot_price(market),
                    |bump_fraction| {
                        finstack_quant_valuations_core::metrics::bump_scalar_price(
                            market,
                            &self.spot_id,
                            bump_fraction,
                        )
                    },
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Gamma => {
                greeks.gamma = crate::market_inputs::option_spot_gamma(
                    self,
                    self.spot_greek_spec(request.bumps.spot_bump_decimal),
                    market,
                    as_of,
                    || self.spot_price(market),
                    |bump_fraction| {
                        finstack_quant_valuations_core::metrics::bump_scalar_price(
                            market,
                            &self.spot_id,
                            bump_fraction,
                        )
                    },
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vega => {
                greeks.vega = crate::market_inputs::option_vega(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.bumps,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Theta => {
                return Err(crate::market_inputs::theta_not_an_option_greek(
                    "QuantoOption",
                    self.id.as_str(),
                ));
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Rho => {
                greeks.rho_bp = crate::market_inputs::discount_rho_greek(
                    self,
                    self.day_count,
                    self.expiry,
                    market,
                    as_of,
                    &self.domestic_discount_curve_id,
                    request.bumps.rate_bump_bp,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::ForeignRho => {
                greeks.foreign_rho_bp = crate::market_inputs::discount_rho_greek(
                    self,
                    self.day_count,
                    self.expiry,
                    market,
                    as_of,
                    &self.foreign_discount_curve_id,
                    request.bumps.rate_bump_bp,
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vanna => {
                greeks.vanna = crate::market_inputs::option_vanna(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.bumps,
                    || self.spot_price(market),
                    |inst, mkt, spot| {
                        crate::market_inputs::spot_delta(
                            inst,
                            as_of,
                            spot,
                            request.bumps.spot_bump_decimal,
                            |bump_fraction| {
                                finstack_quant_valuations_core::metrics::bump_scalar_price(
                                    mkt,
                                    &inst.spot_id,
                                    bump_fraction,
                                )
                            },
                        )
                    },
                )?
            }
            finstack_quant_valuations_core::instruments::OptionGreekKind::Volga => {
                greeks.volga = crate::market_inputs::option_volga(
                    self,
                    self.vol_greek_spec(),
                    market,
                    as_of,
                    request.require_base_pv()?,
                    request.bumps,
                )?
            }
        }
        Ok(greeks)
    }
}
impl QuantoOption {
    fn spot_greek_spec(&self, bump_fraction: f64) -> crate::market_inputs::FxSpotGreekSpec {
        crate::market_inputs::FxSpotGreekSpec {
            day_count: self.day_count,
            expiry: self.expiry,
            bump_fraction,
        }
    }

    fn vol_greek_spec(&self) -> crate::market_inputs::FxVolGreekSpec<'_> {
        crate::market_inputs::FxVolGreekSpec {
            day_count: self.day_count,
            expiry: self.expiry,
            overrides: &self.instrument_pricing_overrides,
            surface_id: self.vol_surface_id.as_str(),
        }
    }

    fn spot_price(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            market.get_price(&self.spot_id)?,
            self.base_currency,
        )
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for QuantoOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::QuantoOption,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::QuantoBS
    }

    /// Hold the admitted equity and ATM-forward FX quotes over the theta horizon.
    ///
    /// # Arguments
    ///
    /// * `market` - Opening market used to sample both volatility surfaces.
    /// * `as_of` - Valuation date of the source quotes and FX forward.
    /// * `rolled_date` - Closing valuation date. Expiry requires only spot.
    /// * `model` - Pricing model selected for the closing valuation.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if rolled_date >= self.expiry || model != self.default_model() {
            return Ok(None);
        }
        let (params, _, _) = super::pricer::collect_quanto_inputs(self, market, as_of)?;
        let mut held = self.clone();
        held.theta_volatilities = Some((params.volatility, params.fx_volatility));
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

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        deps.add_discount_curve(self.foreign_discount_curve_id.clone());
        deps.add_market_scalar_id(self.spot_id.as_str());
        deps.add_volatility_dependency(
            finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                self.vol_surface_id.clone(),
                Some(self.spot_id.clone()),
                Some(self.strike),
            ),
        );
        if let Some(dividend_yield) = &self.div_yield_id {
            deps.add_market_scalar_id(dividend_yield.as_str());
        }
        let fx_underlying_id = self.fx_spot_id.as_deref().map(|id| {
            deps.add_market_scalar_id(id);
            finstack_quant_core::types::PriceId::new(id)
        });
        if let Some(fx_volatility) = &self.fx_vol_surface_id {
            deps.add_volatility_dependency(
                finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                    fx_volatility.clone(),
                    fx_underlying_id,
                    None,
                ),
            );
        }
        // The spot scalar replaces the FX matrix when it is named.
        if self.fx_spot_id.is_none() {
            deps.add_fx_pair(self.base_currency, self.quote_currency);
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::quanto_option::pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            crate::quanto_option::pricer::compute_pv_raw(self, market, as_of)?,
            self.quote_currency,
        ))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.expiry)
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        // `fx_spot_id` short-circuits the matrix, so triangulation does not apply.
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.quote_currency,
            as_of,
            self.fx_spot_id.is_some(),
        ))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for QuantoOption {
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
                "QuantoOption complete contractual cashflow schedule is unavailable before expiry fixing"
                    .into(),
            ));
        }
        let spot = self.spot_price(market)?;
        let cash = super::pricer::quanto_intrinsic(self, spot)?;
        if cash.amount() == 0.0 {
            return crate::market_inputs::settled_schedule();
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            vec![
                finstack_quant_core::cashflow::CashFlowParams::new(
                    self.expiry,
                    None,
                    cash,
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
    use finstack_quant_valuations_core::instruments::Instrument;

    #[test]
    fn test_quanto_option_example_creation() {
        let option = QuantoOption::example().expect("example");
        assert_eq!(option.id.as_str(), "QUANTO-NKY-USD-CALL");
        assert_eq!(option.quote_currency, Currency::USD);
        assert_eq!(option.base_currency, Currency::JPY);
        assert_eq!(option.quantity, Some(4_000.0));
        assert!(option.payoff_fx_rate.is_some());
        assert!(option.correlation < 0.0); // Negative correlation in example
    }

    #[test]
    fn test_quanto_option_market_dependencies() {
        let option = QuantoOption::example().expect("example");
        let deps = option
            .market_dependencies()
            .expect("market_dependencies")
            .curves;

        // Should include both domestic and foreign discount curves
        assert_eq!(deps.discount_curves.len(), 2);
        assert!(deps.discount_curves.iter().any(|c| c.as_str() == "USD-OIS"));
        assert!(deps.discount_curves.iter().any(|c| c.as_str() == "JPY-OIS"));
    }

    #[test]
    fn canonical_dependencies_keep_equity_and_fx_volatility_contexts() {
        let option = QuantoOption::example().expect("example");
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
        let mut expected_spots = vec![option.spot_id.as_str().to_string()];
        expected_spots.extend(option.div_yield_id.iter().map(|id| id.as_str().to_string()));
        expected_spots.push(option.fx_spot_id.clone().expect("FX spot id").to_string());
        assert_eq!(deps.market_scalar_ids, expected_spots);
        assert!(deps.series_ids.is_empty());
        assert_eq!(deps.volatility_dependencies.len(), 2);
        assert_eq!(
            deps.volatility_dependencies[0].spot_id.as_ref(),
            Some(&option.spot_id)
        );
        assert_eq!(
            deps.volatility_dependencies[0].reference_strike,
            Some(option.strike)
        );
        assert_eq!(
            deps.volatility_dependencies[1]
                .spot_id
                .as_ref()
                .map(|id| id.as_str()),
            option.fx_spot_id.as_deref()
        );
        assert!(
            deps.fx_pairs.is_empty(),
            "the named FX spot scalar replaces the FX matrix"
        );
        let mut on_matrix = option.clone();
        on_matrix.fx_spot_id = None;
        let deps = on_matrix.market_dependencies().expect("dependencies");
        assert_eq!(deps.fx_pairs[0].base, option.base_currency);
        assert_eq!(deps.fx_pairs[0].quote, option.quote_currency);
    }

    #[test]
    fn test_quanto_option_serde_rejects_inconsistent_notional() {
        let option = QuantoOption::example().expect("example");
        let mut json = serde_json::to_value(&option).expect("serialize");
        json["notional"]["amount"] = serde_json::json!("2000000");

        let err = serde_json::from_value::<QuantoOption>(json)
            .expect_err("inconsistent notional should fail during deserialization");
        assert!(
            err.to_string().contains("notional"),
            "error should mention notional consistency: {}",
            err
        );
    }

    #[test]
    fn quanto_rejects_missing_quantity_or_payoff_fx_rate() {
        let mut option = QuantoOption::example().expect("example");
        option.quantity = None;
        option.payoff_fx_rate = None;
        let err = option
            .validate()
            .expect_err("missing quantity and payoff_fx_rate must not fall back");
        assert!(
            err.to_string().contains("explicit positive quantity"),
            "unexpected error: {err}"
        );
        let err = crate::quanto_option::pricer::payoff_scale(&option)
            .expect_err("payoff_scale must reject missing quantity/payoff_fx_rate");
        assert!(
            err.to_string().contains("explicit positive quantity"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn quanto_cashflow_schedule_covers_lifecycle() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_cashflows::builder::CashflowRepresentation;
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let option = QuantoOption::example().expect("example");
        let market = MarketContext::new().insert_price(
            option.spot_id.as_str(),
            MarketScalar::price(Money::from((36_000_i64, Currency::JPY))),
        );
        let pre = option
            .raw_cashflow_schedule(&market, option.expiry - time::Duration::days(1))
            .expect_err("pre-expiry contingent");
        assert!(pre.to_string().contains("unavailable before expiry"));

        let at_expiry = option
            .raw_cashflow_schedule(&market, option.expiry)
            .expect("expiry schedule");
        assert_eq!(
            at_expiry.get_meta().representation,
            CashflowRepresentation::Contractual
        );
        let flows = at_expiry.get_flows();
        assert_eq!(flows.len(), 1);
        assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(flows[0].get_amount().currency(), Currency::USD);
        assert!((flows[0].get_amount().amount() - 28_571.428_571_428_572).abs() < 1e-9);

        let otm_market = MarketContext::new().insert_price(
            option.spot_id.as_str(),
            MarketScalar::price(Money::from((34_000_i64, Currency::JPY))),
        );
        let otm = option
            .raw_cashflow_schedule(&otm_market, option.expiry)
            .expect("otm expiry schedule");
        assert_eq!(
            otm.get_meta().representation,
            CashflowRepresentation::NoResidual
        );
        assert!(otm.get_flows().is_empty());

        let post = option
            .raw_cashflow_schedule(
                &MarketContext::new(),
                option.expiry + time::Duration::days(1),
            )
            .expect("post-expiry schedule");
        assert_eq!(
            post.get_meta().representation,
            CashflowRepresentation::NoResidual
        );
        assert!(post.get_flows().is_empty());
    }

    #[test]
    fn zero_vol_override_fd_greeks_are_finite() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = time::macros::date!(2024 - 01 - 01);
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.941_764_533_584_248_7)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let jpy = DiscountCurve::builder("JPY-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.990_049_833_749_168_1)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("jpy curve");
        let eq_vol = VolSurface::builder("NKY-VOL")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[34000.0, 36000.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.20])
            .row(&[0.20, 0.20])
            .build()
            .expect("equity vol");
        let fx_vol = VolSurface::builder("JPYUSD-VOL")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[0.006, 0.008])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.10, 0.10])
            .row(&[0.10, 0.10])
            .build()
            .expect("fx vol");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(jpy)
            .expect("jpy")
            .insert_surface(eq_vol)
            .insert_surface(fx_vol)
            .insert_price(
                "NKY-SPOT",
                MarketScalar::price(Money::from((35_000_i64, Currency::JPY))),
            )
            .insert_price(
                "JPYUSD-SPOT",
                MarketScalar::unitless(0.0068).expect("valid scalar"),
            )
            .insert_price(
                "NKY-DIV",
                MarketScalar::unitless(0.015).expect("valid scalar"),
            );

        let mut option = QuantoOption::example().expect("example");
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        option
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

        let res = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Vega, MetricId::Vanna, MetricId::Volga],
                PricingOptions::default(),
            )
            .expect("zero-vol FD Greeks should not fail");
        for metric in [MetricId::Vega, MetricId::Vanna, MetricId::Volga] {
            let v = res.get_measures().get(&metric).copied();
            assert!(
                v.is_some_and(f64::is_finite),
                "expected finite {metric}, got {v:?}"
            );
        }
    }

    #[test]
    fn spot_price_rejects_wrong_currency_price_scalar() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let mut option = QuantoOption::example().expect("example");
        option.base_currency = Currency::JPY;
        option.quote_currency = Currency::USD;
        let spot_id = option.spot_id.as_str().to_string();

        let wrong_currency = MarketContext::new().insert_price(
            spot_id.clone(),
            MarketScalar::price(Money::from((35_000_i64, Currency::USD))),
        );
        let err = option
            .spot_price(&wrong_currency)
            .expect_err("USD spot price must be rejected for JPY base currency");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::JPY,
                    actual: Currency::USD,
                }
            ),
            "unexpected error: {err:?}"
        );

        let matching = MarketContext::new().insert_price(
            spot_id.clone(),
            MarketScalar::price(Money::from((35_000_i64, Currency::JPY))),
        );
        assert_eq!(
            option.spot_price(&matching).expect("matching currency"),
            35_000.0
        );

        let unitless = MarketContext::new().insert_price(
            spot_id,
            MarketScalar::unitless(35_000.0).expect("valid scalar"),
        );
        assert_eq!(
            option.spot_price(&unitless).expect("unitless scalar"),
            35_000.0
        );
    }
}
