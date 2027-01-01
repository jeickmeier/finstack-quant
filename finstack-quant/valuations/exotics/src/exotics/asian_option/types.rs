//! Asian option instrument definition.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::scalars::SeriesAuthority;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

/// Explicit Monte Carlo estimator election for GBM Asian option pricing.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AsianMcEstimator {
    /// Uncontrolled plain GBM Monte Carlo (valid for arithmetic or geometric averaging).
    PlainGbm,
    /// Arithmetic GBM Monte Carlo with an independently fitted geometric control variate
    /// (requires arithmetic averaging and explicit `model_config.asian_control_pilot_groups`).
    GeometricControlVariate,
}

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
    /// Holder position direction (`long` receives the payoff; `short` pays it).
    pub position: Position,
    /// Averaging method (arithmetic or geometric)
    pub averaging_method: AveragingMethod,
    /// Option expiry (determination) date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Optional contractual cash payment date (must be on or after `expiry`; defaults to `expiry`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Settlement disposition for the terminal cash claim. Required on and after the payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<PaymentDisposition>,
    /// Publication authority and adjustment basis for recorded `past_fixings`.
    /// Required whenever past fixings are supplied or an observation date has elapsed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_authority: Option<SeriesAuthority>,
    /// Explicit estimator election required by `ModelKey::MonteCarloGBM` (plain GBM vs geometric control variate).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mc_estimator: Option<AsianMcEstimator>,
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
    /// Effective contractual cash payment date (`payment_date` if set, else `expiry`).
    #[must_use]
    pub fn effective_payment_date(&self) -> Date {
        self.payment_date.unwrap_or(self.expiry)
    }

    fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        if self.underlying_ticker.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "AsianOption requires a non-empty underlying_ticker".to_string(),
            ));
        }
        if let Some(payment_date) = self.payment_date
            && payment_date < self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "AsianOption '{}' payment_date ({payment_date}) must be on or after expiry ({})",
                self.id, self.expiry
            )));
        }
        if let Some(authority) = &self.fixing_authority {
            authority.validate()?;
        } else if !self.past_fixings.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "AsianOption '{}' supplies past_fixings without fixing_authority provenance",
                self.id
            )));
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
            .position(Position::Long)
            .averaging_method(AveragingMethod::Arithmetic)
            .expiry(date!(2024 - 06 - 30))
            .fixing_authority_opt(Some(SeriesAuthority {
                source: "official".into(),
                version: "final".into(),
                basis: "close".into(),
            }))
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
    /// observation on or before the effective publication cutoff, carries
    /// valid authority provenance, and contains no future-dated observations.
    ///
    /// # Arguments
    ///
    /// * `known` - Effective information cutoff date (typically from
    ///   `market.get_information_date(as_of)`); every scheduled fixing on or
    ///   before `known` must have a recorded value in `past_fixings`, and no
    ///   fixing after `known` may be supplied.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the instrument structure is invalid,
    /// `fixing_authority` is missing for elapsed observations, a scheduled
    /// fixing on or before `known` is missing, or a fixing after `known` is
    /// present.
    pub fn validate_past_fixings_at(&self, known: Date) -> finstack_quant_core::Result<()> {
        self.validate_structure()?;
        for (date, _) in &self.past_fixings {
            if *date > known {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "AsianOption '{}' supplies future-dated past fixing for {date} beyond information cutoff {known}",
                    self.id
                )));
            }
        }
        let mut has_elapsed = false;
        for date in &self.fixing_dates {
            if *date <= known {
                has_elapsed = true;
                if !self.past_fixings.iter().any(|(d, _)| d == date) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "AsianOption '{}' is missing a past fixing for {} as of information cutoff {}",
                        self.id, date, known
                    )));
                }
            }
        }
        if has_elapsed && self.fixing_authority.is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "AsianOption '{}' requires fixing_authority provenance for elapsed fixings through {known}",
                self.id
            )));
        }
        Ok(())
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
        self.validate_past_fixings_at(as_of)
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for AsianOption {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status == Some(PaymentDisposition::Pending)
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

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(Some(self.effective_payment_date()))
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

    fn paired_mc_spot_greek(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        bump_fraction: f64,
        unit: finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate>,
    > {
        if model != finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM {
            return Ok(None);
        }
        crate::exotics::asian_option::pricer::AsianOptionMcPricer::new().paired_spot_greek(
            self,
            market,
            as_of,
            bump_fraction,
            unit,
        )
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
        let due = self.effective_payment_date();
        let next_payment_status =
            if rolled_date > due || (rolled_date == due && self.payment_status.is_none()) {
                Some(PaymentDisposition::Discharged)
            } else {
                self.payment_status
            };
        let status_changed = next_payment_status != self.payment_status;
        if !changed && !status_changed {
            return Ok(None);
        }
        let fixing_authority = if changed && self.fixing_authority.is_none() {
            Some(SeriesAuthority {
                source: "theta_held_spot".into(),
                version: "hypothetical".into(),
                basis: "spot".into(),
            })
        } else {
            self.fixing_authority.clone()
        };
        Ok(Some(Box::new(Self {
            past_fixings,
            payment_status: next_payment_status,
            fixing_authority,
            ..self.clone()
        })
            as Box<
                dyn finstack_quant_valuations_core::instruments::Instrument,
            >))
    }

    fn recorded_at(
        &self,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>> {
        let filtered: Vec<_> = self
            .past_fixings
            .iter()
            .copied()
            .filter(|(date, _)| *date <= as_of)
            .collect();
        let next_payment_status = if as_of < self.effective_payment_date() {
            None
        } else {
            self.payment_status
        };
        if filtered.len() == self.past_fixings.len() && next_payment_status == self.payment_status {
            return None;
        }
        Some(Box::new(Self {
            past_fixings: filtered,
            payment_status: next_payment_status,
            ..self.clone()
        })
            as Box<
                dyn finstack_quant_valuations_core::instruments::Instrument,
            >)
    }

    fn has_settlement_record(&self) -> bool {
        self.fixing_dates
            .iter()
            .all(|date| self.past_fixings.iter().any(|(fixed, _)| fixed == date))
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

        let due = self.effective_payment_date();
        let include_start = self.includes_cashflows_on(start)?;
        let include_end = !self.includes_cashflows_on(end)?;
        let in_window = (due > start || (include_start && due == start))
            && (due < end || (include_end && due == end));
        if !in_window {
            return Ok(Some(PeriodCash::zero(currency)));
        }
        let known = curves
            .get_fixings_known_through()
            .is_some_and(|known| known >= due);
        let mut settled = if due == start {
            self.clone()
        } else if !known {
            match self.theta_observed_state(curves, start, due, self.default_model())? {
                Some(boxed) => boxed
                    .as_any()
                    .downcast_ref::<Self>()
                    .cloned()
                    .unwrap_or_else(|| self.clone()),
                None => self.clone(),
            }
        } else if self.has_settlement_record() {
            self.clone()
        } else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "'{}' settled on {due}, inside the period-cash window {start} to {end}, but it \
                 records no settlement observation; supply the observed settlement, or end one \
                 window and start the next on {due}",
                self.id()
            )));
        };
        if self.payment_status == Some(PaymentDisposition::Discharged) {
            return Ok(Some(PeriodCash::zero(currency)));
        }
        settled.payment_status = Some(PaymentDisposition::Pending);
        let due_market = curves.condition_from(start, due)?;
        let paid = settled.value(&due_market, due)?;
        PeriodCash::paid_on(paid, false, curves, due, currency).map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for AsianOption {
    fn raw_cashflow_schedule(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams, SettlementSource};
        use finstack_quant_models::closed_form::{AsianPriceParams, asian_option_price};

        self.validate_structure()?;
        let due = self.effective_payment_date();
        if !PaymentDisposition::payable(self.payment_status, due, as_of)? {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let known = market.get_information_date(as_of);
        self.validate_past_fixings_at(known)?;
        if self.fixing_dates.iter().any(|&date| date > known) {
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
            observed_fixings: super::pricer::schedule::observed_fixings(&self.past_fixings, known),
            projected_fixings: Vec::new(),
        })?;
        let cash = finstack_quant_core::money::Money::from_model_value(
            unit * self.quantity * self.position.sign(),
            self.currency,
        )?;
        if cash.amount() == 0.0 {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        let authority = self.fixing_authority.clone().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "AsianOption '{}' requires fixing_authority provenance to export settlement",
                self.id
            ))
        })?;
        let mut row = CashFlowParams::new(due, None, cash, CFKind::DerivativeSettlement, 0.0, None);
        row.settlement_source = Some(Box::new(SettlementSource {
            id: self.id.as_str().to_owned(),
            authority,
            cutoff: known,
        }));
        CashFlowSchedule::from_flows(
            vec![row.build()?],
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
