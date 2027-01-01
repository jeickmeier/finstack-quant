//! Cliquet option instrument definition.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
pub(crate) use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetPayoffType;
use finstack_quant_valuations_core::impl_instrument_base;
use time::macros::date;

/// Cliquet option instrument.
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
pub struct CliquetOption {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying asset ticker symbol
    pub underlying_ticker: String,
    /// Reset dates for periodic return locking
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub reset_dates: Vec<Date>,
    /// Explicit terminal expiry date for the structure.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Evidence for the option payment. Required on and after its due date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    /// Local cap on individual period returns
    pub local_cap: f64,
    /// Local floor on individual period returns (default 0.0)
    pub local_floor: f64,
    /// Global cap on sum of all period returns
    pub global_cap: f64,
    /// Global floor on sum of all period returns (default 0.0)
    pub global_floor: f64,
    /// Notional amount
    pub notional: Money,
    /// Day count convention
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Spot price identifier
    pub spot_id: PriceId,
    /// Volatility surface ID
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID.
    ///
    /// `Some(id)`: lookup MUST succeed (a missing or non-unitless scalar
    /// returns an error). `None`: no implicit default; treated as zero
    /// continuous dividend yield. Set explicitly for index underlyings.
    pub div_yield_id: Option<PriceId>,
    /// Strike-set underlying level anchoring the first period's return.
    ///
    /// Required after inception, including before the first period end.
    /// Only an explicit strike-setting event today can establish this level
    /// from the live spot.
    #[serde(default)]
    pub initial_level: Option<f64>,
    /// Inception fixing date. This event precedes every period end and
    /// contributes no return. Required when the initial level is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub strike_setting_date: Option<Date>,
    /// Observed underlying fixings for seasoned trades (date, level pairs).
    ///
    /// Every period end on or before the valuation date must have a
    /// matching fixing here; pricing errors otherwise. Locked-in period
    /// returns are computed deterministically from these fixings (with local
    /// cap/floor applied) and only the remaining future periods are simulated.
    #[builder(default)]
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub past_fixings: Vec<(Date, f64)>,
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
    /// Contractual aggregation of locked period returns.
    pub payoff_type: CliquetPayoffType,
}

finstack_quant_valuations_core::validate_on_deserialize!(CliquetOption);

impl CliquetOption {
    /// Validate structural invariants required by the pricing engine.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `reset_dates` is empty (the schedule needs at least one observation)
    /// - `reset_dates` are not strictly increasing
    /// - any reset date is strictly after `expiry`
    /// - `local_floor > local_cap` or `global_floor > global_cap`
    /// - `notional.amount()` is not finite
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.reset_dates.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption requires at least one reset_dates entry".into(),
            ));
        }
        for window in self.reset_dates.windows(2) {
            if window[0] >= window[1] {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CliquetOption reset_dates must be strictly increasing; got {} >= {}",
                    window[0], window[1]
                )));
            }
        }
        // Safe: reset_dates is non-empty (checked above).
        if let Some(&last_reset) = self.reset_dates.last()
            && last_reset > self.expiry
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption last reset date {} is after expiry {}",
                last_reset, self.expiry
            )));
        }
        for (name, value) in [
            ("local_floor", self.local_floor),
            ("local_cap", self.local_cap),
            ("global_floor", self.global_floor),
            ("global_cap", self.global_cap),
        ] {
            if !value.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CliquetOption {name} must be finite, got {value}"
                )));
            }
        }
        if self.local_floor < -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption payoff requires local_floor >= -1.0, got {}",
                self.local_floor
            )));
        }
        if self.local_floor > self.local_cap {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption local_floor ({}) must be <= local_cap ({})",
                self.local_floor, self.local_cap
            )));
        }
        if self.global_floor > self.global_cap {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption global_floor ({}) must be <= global_cap ({})",
                self.global_floor, self.global_cap
            )));
        }
        // This instrument prices the LONG OPTION LEG: the payoff is
        // `max(0, clamp(Σ returns))·notional`, so a negative global floor can
        // never bind — accepting one would silently price full downside
        // protection while the user believes they modelled a capital-at-risk
        // note. Fail closed instead of carrying an inert knob.
        if self.global_floor < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption global_floor ({}) must be >= 0: the engine prices the long \
                 option leg (payoff floored at zero), so a negative global floor is \
                 economically inert. Model capital-at-risk notes as a separate short-put \
                 position instead",
                self.global_floor
            )));
        }
        if !self.notional.amount().is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption notional amount must be finite".into(),
            ));
        }
        if let Some(level) = self.initial_level
            && (!level.is_finite() || level <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption initial_level = {} must be finite and positive",
                level
            )));
        }
        if self.initial_level.is_none() && self.strike_setting_date.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption requires initial_level or an explicit strike_setting_date".into(),
            ));
        }
        if self
            .strike_setting_date
            .is_some_and(|d| d >= self.reset_dates[0])
        {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption strike_setting_date must precede all period ends".into(),
            ));
        }
        if self
            .past_fixings
            .iter()
            .any(|(d, _)| self.reset_dates.binary_search(d).is_err())
        {
            return Err(finstack_quant_core::Error::Validation(
                "CliquetOption past_fixings must identify contractual period ends".into(),
            ));
        }
        crate::past_fixings::validate_positive_fixings(&"CliquetOption", &self.past_fixings)
    }

    /// Create a canonical example cliquet option (quarterly resets with local/global caps).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        let reset_dates = vec![
            date!(2024 - 03 - 29),
            date!(2024 - 06 - 28),
            date!(2024 - 09 - 30),
            date!(2024 - 12 - 31),
        ];
        CliquetOption::builder()
            .id(InstrumentId::new("CLIQ-SPX-QTR"))
            .initial_level_opt(Some(4500.0))
            .payoff_type(CliquetPayoffType::Additive)
            .underlying_ticker("SPX".to_string())
            .reset_dates(reset_dates)
            .expiry(date!(2024 - 12 - 31))
            .local_cap(0.05) // 5% per period
            .local_floor(0.0) // 0% per period (min)
            .global_cap(0.20) // 20% max cumulative
            .global_floor(0.0) // 0% min cumulative
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CliquetOption {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.payment_status
            == Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending)
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CliquetOption,
        crate::EQUITY
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloGBM
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        Ok(crate::equity_vol_dependencies(
            &self.discount_curve_id,
            &self.spot_id,
            &self.vol_surface_id,
            None,
            self.div_yield_id.as_ref(),
        ))
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        use crate::cliquet_option::pricer;
        self.validate()?;
        pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::cliquet_option::pricer;
        self.validate()?;
        pricer::compute_pv_raw(self, market, as_of)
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
        crate::cliquet_option::pricer::CliquetOptionMcPricer::new().paired_spot_greek(
            self,
            market,
            as_of,
            bump_fraction,
            unit,
        )
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    fn has_settlement_record(&self) -> bool {
        self.reset_dates.iter().all(|&date| {
            matches!(
                crate::past_fixings::fixing_on(&self.past_fixings, date),
                Ok(Some(_))
            )
        })
    }

    /// Record the held `as_of` spot for observations the roll passes.
    ///
    /// Record period ends in `(as_of, rolled_date]` at the held opening
    /// spot. An inception fixing at the opening date sets the anchor once.
    /// Discharge a payment included in the period cash ledger.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the `spot_id` level held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
        _rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        // Do not synthesize unrecorded reset fixings or discharge status from held spot.
        Ok(None)
    }

    fn period_cash_override(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        use finstack_quant_valuations_core::metrics::PeriodCash;
        if self.expiry <= start_date || self.expiry > end_date {
            return Ok(Some(PeriodCash::zero(base_currency)));
        }
        if !curves
            .get_fixings_known_through()
            .is_some_and(|d| d >= self.expiry)
        {
            return Ok(None);
        }
        let mut at_payment = self.clone();
        at_payment.payment_status =
            Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);
        let amount = at_payment.base_value(curves, self.expiry)?;
        PeriodCash::paid_on(amount, false, curves, self.expiry, base_currency).map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CliquetOption {
    fn notional(&self) -> finstack_quant_core::Result<Option<finstack_quant_core::money::Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let mut flows = Vec::new();
        if as_of <= self.expiry {
            use finstack_quant_core::market_data::traits::Discounting;
            use finstack_quant_valuations_core::instruments::Instrument;
            let pv = self.base_value(curves, as_of)?;
            if pv.amount() != 0.0 {
                let disc = curves.get_discount(self.discount_curve_id.as_str())?;
                let df = disc.as_ref().df_between_dates(as_of, self.expiry)?;
                let expected = if df > 0.0 {
                    pv.amount() / df
                } else {
                    pv.amount()
                };
                flows.push((
                    self.expiry,
                    finstack_quant_core::money::Money::from_model_value(
                        expected,
                        self.notional.currency(),
                    )?,
                ));
            }
        }
        finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            ),
        )
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod validation_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::types::Attributes;

    #[test]
    fn builder_rejects_empty_reset_dates() {
        let result = CliquetOption::builder()
            .payoff_type(CliquetPayoffType::Additive)
            .initial_level_opt(Some(100.0))
            .id(InstrumentId::new("CLIQ-EMPTY"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![])
            .expiry(date!(2024 - 12 - 31))
            .local_cap(0.05)
            .local_floor(0.0)
            .global_cap(0.20)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .attributes(Attributes::new())
            .build();
        assert!(result.is_err(), "empty reset_dates must be rejected");
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("reset_dates"),
            "error message should mention reset_dates: {}",
            msg
        );
    }

    #[test]
    fn builder_rejects_reset_dates_after_expiry() {
        let result = CliquetOption::builder()
            .payoff_type(CliquetPayoffType::Additive)
            .initial_level_opt(Some(100.0))
            .id(InstrumentId::new("CLIQ-PAST-EXPIRY"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![date!(2025 - 01 - 01)])
            .expiry(date!(2024 - 12 - 31))
            .local_cap(0.05)
            .local_floor(0.0)
            .global_cap(0.20)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .attributes(Attributes::new())
            .build();
        assert!(result.is_err(), "reset_dates after expiry must be rejected");
    }

    #[test]
    fn builder_rejects_unsorted_reset_dates() {
        let result = CliquetOption::builder()
            .payoff_type(CliquetPayoffType::Additive)
            .initial_level_opt(Some(100.0))
            .id(InstrumentId::new("CLIQ-UNSORTED"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![date!(2024 - 06 - 30), date!(2024 - 03 - 30)])
            .expiry(date!(2024 - 12 - 31))
            .local_cap(0.05)
            .local_floor(0.0)
            .global_cap(0.20)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .attributes(Attributes::new())
            .build();
        assert!(result.is_err(), "unsorted reset_dates must be rejected");
    }

    #[test]
    fn instrument_expiry_returns_explicit_expiry_field() {
        // After construction the explicit expiry, not the last reset date,
        // is the contract maturity.
        let opt = CliquetOption::example().expect("example builds");
        assert_eq!(
            finstack_quant_valuations_core::instruments::Instrument::expiry(&opt),
            Some(opt.expiry)
        );
    }

    #[test]
    fn instrument_expiry_does_not_panic_on_empty_reset_dates() {
        // Construct via builder (validated) then mutate to simulate corrupted
        // state from an unsanitised JSON path. expiry() must not panic.
        let mut opt = CliquetOption::example().expect("example builds");
        opt.reset_dates.clear();
        assert_eq!(
            finstack_quant_valuations_core::instruments::Instrument::expiry(&opt),
            Some(opt.expiry)
        );
    }

    #[test]
    fn rejects_non_finite_bounds_and_invalid_multiplicative_floor() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut opt = CliquetOption::example().expect("example builds");
            opt.local_cap = bad;
            assert!(opt.validate().is_err());

            let mut opt = CliquetOption::example().expect("example builds");
            opt.global_cap = bad;
            assert!(opt.validate().is_err());
        }

        let mut opt = CliquetOption::example().expect("example builds");
        opt.payoff_type = CliquetPayoffType::Multiplicative;
        opt.local_floor = -1.1;
        assert!(opt.validate().is_err());
    }
}
