//! Asian option instrument definition.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;

/// Asian option instrument.
///
/// Asian options depend on the average price over a period rather than
/// just the terminal price. Supports both call and put options with
/// arithmetic or geometric averaging.
///
/// # Averaging Methods
///
/// - **Arithmetic**: `A = (1/n) × Σ S(t_i)` - Market standard, approximated via Turnbull-Wakeman
/// - **Geometric**: `G = [Π S(t_i)]^(1/n)` - Closed-form solution available (Kemna-Vorst)
///
/// # Fixing Dates and Business Day Conventions
///
/// **Important**: The `fixing_dates` field expects dates that have already been adjusted
/// for business day conventions. In production use, callers should:
///
/// 1. Generate the schedule of observation dates (e.g., monthly end-of-month)
/// 2. Apply the appropriate business day convention (typically Modified Following)
/// 3. Adjust for the relevant holiday calendar (based on underlying asset's market)
///
/// Common conventions by market:
/// - **US Equity (SPX)**: NYSE calendar, Modified Following
/// - **FX Options**: Joint calendar of currency pair, Modified Following
/// - **Commodities**: Exchange-specific calendar
///
/// The number of fixing dates directly affects the averaging calculation and pricing.
/// Typical configurations:
/// - Daily averaging: ~252 dates per year (trading days)
/// - Weekly averaging: ~52 dates per year
/// - Monthly averaging: 12 dates per year (typically month-end)
///
/// # Pricing Models
///
/// | Averaging | Model | Accuracy |
/// |-----------|-------|----------|
/// | Geometric | Kemna-Vorst (1990) | Exact closed-form |
/// | Arithmetic | Turnbull-Wakeman two-moment lognormal fit | Approximate for distinct stochastic times |
/// | Either | Monte Carlo | Configurable accuracy |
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
pub struct AsianOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying asset ticker symbol
    pub underlying_ticker: String,
    /// Strike price
    pub strike: f64,
    /// Option type (call or put)
    pub option_type: OptionType,
    /// Averaging method (arithmetic or geometric)
    pub averaging_method: AveragingMethod,
    /// Option expiry date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Dates on which underlying is observed for averaging.
    ///
    /// **Note**: These dates should be pre-adjusted for business day conventions.
    /// The pricer uses these dates directly without further adjustment.
    /// See struct-level documentation for business day convention guidance.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub fixing_dates: Vec<Date>,
    /// Number of underlying units the option is written on; PV and Greeks scale linearly with it.
    pub quantity: f64,
    /// Currency of the strike, premium and present value.
    pub currency: Currency,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Spot price identifier
    pub spot_id: PriceId,
    /// Volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID
    pub div_yield_id: Option<PriceId>,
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
    /// Past fixings for seasoned options (date, observed price pairs).
    ///
    /// For seasoned options where some averaging observations have already occurred,
    /// provide the historical fixings here. Only fixings that match dates in
    /// `fixing_dates` and are on or before the valuation date are considered.
    #[builder(default)]
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub past_fixings: Vec<(Date, f64)>,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    AsianOption,
    AsianOption::validate_structure
);

impl AsianOption {
    fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        if self.underlying_ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "AsianOption requires a non-empty underlying_ticker".to_string(),
            ));
        }
        crate::exotics::asian_option::pricer::schedule::validate_asian_fixing_schedule(
            &crate::exotics::asian_option::pricer::schedule::AsianScheduleSpec {
                label: "AsianOption",
                instrument_id: self.id.as_str(),
                strike: self.strike,
                quantity: self.quantity,
                expiry: self.expiry,
                fixing_dates: &self.fixing_dates,
                past_fixings: &self.past_fixings,
                averaging_method: self.averaging_method,
                require_positive_all: true,
            },
        )
    }

    /// Create a canonical example Asian option (arithmetic average).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use time::macros::date;
        let fixing_dates = vec![
            date!(2024 - 01 - 31),
            date!(2024 - 02 - 29),
            date!(2024 - 03 - 31),
            date!(2024 - 04 - 30),
            date!(2024 - 05 - 31),
            date!(2024 - 06 - 30),
        ];
        AsianOption::builder()
            .id(InstrumentId::new("ASIAN-SPX-ARITH-6M"))
            .underlying_ticker("SPX".to_string())
            .strike(4500.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .averaging_method(AveragingMethod::Arithmetic)
            .expiry(date!(2024 - 06 - 30))
            .fixing_dates(fixing_dates)
            .quantity(100_000.0)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
    }

    /// Validate that past fixing history exactly covers every scheduled
    /// observation on or before the valuation date.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; every scheduled fixing on or before it must
    ///   have a recorded value in `past_fixings`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the instrument structure is invalid
    /// (see `validate_invariants`) or a scheduled fixing on or before `as_of`
    /// has no recorded value.
    pub fn validate_past_fixings(&self, as_of: Date) -> finstack_quant_core::Result<()> {
        self.validate_structure()?;
        for date in &self.fixing_dates {
            if *date <= as_of && !self.past_fixings.iter().any(|(d, _)| d == date) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "AsianOption '{}' is missing a past fixing for {} as of {}",
                    self.id, date, as_of
                )));
            }
        }
        Ok(())
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for AsianOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::AsianOption,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate_structure()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        match self.averaging_method {
            AveragingMethod::Geometric => {
                finstack_quant_valuations_core::pricer::ModelKey::AsianGeometricBS
            }
            AveragingMethod::Arithmetic => {
                finstack_quant_valuations_core::pricer::ModelKey::AsianTurnbullWakeman
            }
        }
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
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
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        use crate::exotics::asian_option::pricer::{
            AsianOptionAnalyticalGeometricPricer, AsianOptionSemiAnalyticalTwPricer,
        };
        use finstack_quant_valuations_core::pricer::Pricer;

        match self.averaging_method {
            AveragingMethod::Geometric => {
                let pricer = AsianOptionAnalyticalGeometricPricer;
                let result = pricer.price_dyn(self, market, as_of)?;
                Ok(result.value)
            }
            AveragingMethod::Arithmetic => {
                let pricer = AsianOptionSemiAnalyticalTwPricer;
                let result = pricer.price_dyn(self, market, as_of)?;
                Ok(result.value)
            }
        }
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::exotics::asian_option::pricer::{
            AsianOptionAnalyticalGeometricPricer, AsianOptionSemiAnalyticalTwPricer,
        };
        use finstack_quant_valuations_core::pricer::Pricer;

        match self.averaging_method {
            AveragingMethod::Geometric => Ok(AsianOptionAnalyticalGeometricPricer
                .price_raw_with_currency_dyn(self, market, as_of)?),
            AveragingMethod::Arithmetic => Ok(AsianOptionSemiAnalyticalTwPricer
                .price_raw_with_currency_dyn(self, market, as_of)?),
        }
    }

    /// Record the held `as_of` spot for fixing dates the roll passes.
    ///
    /// Scheduled fixings in `(as_of, rolled_date]` with no recorded value are
    /// added at the `as_of` level of `spot_id`, since theta holds spot fixed.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the `spot_id` level held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let crossed = self
            .fixing_dates
            .iter()
            .copied()
            .filter(|date| *date > as_of && *date <= rolled_date);
        let mut past_fixings = self.past_fixings.clone();
        let changed = hold_observations(&mut past_fixings, crossed, as_of, |_| {
            crate::exotics::bs_gbm::resolve_positive_spot(
                market,
                &self.spot_id,
                self.currency,
                "AsianOption",
            )
        })?;
        Ok(changed.then(|| {
            Box::new(Self {
                past_fixings,
                ..self.clone()
            }) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    fn has_settlement_record(&self) -> bool {
        self.fixing_dates
            .iter()
            .all(|date| self.past_fixings.iter().any(|(fixed, _)| fixed == date))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for AsianOption {
    fn raw_cashflow_schedule(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        use finstack_quant_models::closed_form::{AsianPriceParams, asian_option_price};

        self.validate_structure()?;
        if as_of > self.expiry {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        self.validate_past_fixings(as_of)?;
        if self.fixing_dates.iter().any(|&date| date > as_of) {
            return Err(finstack_quant_core::Error::Validation(
                "AsianOption complete contractual cashflow schedule is unavailable while future fixings remain"
                    .into(),
            ));
        }
        let unit = asian_option_price(&AsianPriceParams {
            strike: self.strike,
            option_type: self.option_type,
            averaging: self.averaging_method,
            volatility: 0.0,
            payment_time: 0.0,
            payment_df: 1.0,
            observed_fixings: super::pricer::schedule::observed_fixings(&self.past_fixings, as_of),
            projected_fixings: Vec::new(),
        })?;
        let cash = finstack_quant_core::money::Money::from_model_value(
            unit * self.quantity,
            self.currency,
        )?;
        if cash.amount() == 0.0 {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        CashFlowSchedule::from_flows(
            vec![
                CashFlowParams::new(
                    self.expiry,
                    None,
                    cash,
                    CFKind::DerivativeSettlement,
                    0.0,
                    None,
                )
                .build()?,
            ],
            None,
            CashFlowMeta::new(CashflowRepresentation::Contractual),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn averaging_method_fromstr_display_roundtrip() {
        use std::str::FromStr;
        let variants = [AveragingMethod::Arithmetic, AveragingMethod::Geometric];
        for v in variants {
            let s = v.to_string();
            let parsed = AveragingMethod::from_str(&s).expect("roundtrip parse should succeed");
            assert_eq!(v, parsed, "roundtrip failed for {s}");
        }
        assert!(AveragingMethod::from_str("invalid").is_err());
    }

    #[test]
    fn validation_rejects_invalid_fixing_schedule_and_notional() {
        use finstack_quant_valuations_core::instruments::Instrument;

        let mut option = AsianOption::example().expect("example");
        option.quantity = 0.0;
        assert!(option.validate_for_pricing().is_err());

        option.quantity = 100_000.0;
        option.fixing_dates.swap(0, 1);
        assert!(option.validate_for_pricing().is_err());

        option.fixing_dates.sort();
        option.expiry = option.fixing_dates[option.fixing_dates.len() - 2];
        assert!(option.validate_for_pricing().is_err());
    }
}
