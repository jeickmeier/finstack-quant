//! Autocallable structured product instrument definition.
//!
//! # Barrier Monitoring Convention
//!
//! Autocallable barriers are monitored **discretely** at the specified observation dates.
//! This implementation does NOT apply continuous monitoring or the Broadie-Glasserman-Kou
//! adjustment for discrete monitoring of continuous barriers.
//!
//! ## Why No Adjustment
//!
//! The Broadie-Glasserman-Kou adjustment (see reference below) is designed to correct for
//! discretely sampling a barrier that is contractually monitored continuously:
//! ```text
//! H_adj = H × exp(±0.5826 × σ × √Δt)
//! ```
//!
//! However, for autocallables, barriers are typically **contractually discrete** - they
//! are only checked on specific observation dates as defined in the term sheet. Therefore:
//! - The `observations` field specifies the exact barrier monitoring dates
//! - Monte Carlo paths are evaluated exactly at these dates (time grid includes them)
//! - No adjustment is needed because there is no approximation of continuous monitoring
//!
//! ## For Continuously Monitored Barriers
//!
//! If you need to price a product with continuous barrier monitoring (e.g., daily close
//! knock-in/knock-out), you should either:
//! 1. Apply the BGK adjustment externally to the barrier levels
//! 2. Use a finer time grid with many intraday steps
//!
//! # References
//!
//! - Broadie, M., Glasserman, P., & Kou, S. (1997). "A Continuity Correction for
//!   Discrete Barrier Options." *Mathematical Finance*, 7(4), 325-349. `docs/REFERENCES.md#glasserman-2004-monte-carlo` `docs/REFERENCES.md#broadie-glasserman-kou-1997`
//! - Haug, E. G. (2007). *The Complete Guide to Option Pricing Formulas*, Section 4.17. `docs/REFERENCES.md#haug-2007-option-formulas`

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::payoff::autocallable::TriggerConvention::ContractDecimal;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use time::macros::date;

pub(crate) use finstack_quant_models::monte_carlo::payoff::autocallable::FinalPayoffType;

/// One contractual fixing, with a common payment date for earned coupon
/// and called principal. Observation-only rows omit the date.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct AutocallRow {
    /// Discrete fixing date. Also used for downside monitoring.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Contractual payment date, from fixing through maturity, inclusive.
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Inclusive decimal call threshold as a ratio of the strike-set level.
    /// Use 0.7 for 70%. None disables calling.
    pub call: Option<f64>,
    /// Inclusive decimal coupon threshold ratio and signed fraction of principal.
    /// None leaves the memory balance untouched until call or maturity.
    pub coupon: Option<(f64, f64)>,
    /// Evidence for the earned coupon when payment is due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coupon_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
}

impl AutocallRow {
    pub(super) fn terms(
        self,
    ) -> finstack_quant_models::monte_carlo::payoff::autocallable::AutocallObservation {
        finstack_quant_models::monte_carlo::payoff::autocallable::AutocallObservation {
            call: self.call,
            coupon: self.coupon,
        }
    }
}

/// Autocallable structured product instrument.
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
pub struct Autocallable {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Underlying asset ticker symbol
    pub underlying_ticker: String,
    /// Strictly increasing discrete observation rows, including the final fixing.
    pub observations: Vec<AutocallRow>,
    /// Disposition of the called or maturity principal once payment is due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_status: Option<finstack_quant_valuations_core::instruments::PaymentDisposition>,
    /// Explicit terminal expiry date for the structure.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub expiry: Date,
    /// Memory ("Phoenix") coupon feature.
    ///
    /// When enabled, a coupon whose coupon barrier is missed accrues until a
    /// later observation meets its coupon barrier. The current and all accrued
    /// coupons are then paid on that observation's payment date. Coupon
    /// eligibility remains independent of autocall eligibility.
    pub memory_coupons: bool,
    /// Redemption rule if the note is never called. Trigger ratios use
    /// the exact shortest decimal spelling of the supplied numeric term.
    pub final_payoff_type: FinalPayoffType,
    /// Notional amount
    pub notional: Money,
    /// Day count convention for interest calculations
    pub day_count: finstack_quant_core::dates::DayCount,
    /// Discount curve ID for present value calculations
    pub discount_curve_id: CurveId,
    /// Spot price identifier for underlying asset
    pub spot_id: PriceId,
    /// Volatility surface ID for option pricing
    pub vol_surface_id: CurveId,
    /// Optional dividend-yield scalar ID.
    ///
    /// `Some(id)`: lookup MUST succeed (a missing or non-unitless scalar
    /// returns an error). `None`: no implicit default; treated as zero
    /// continuous dividend yield. Set explicitly for index underlyings.
    pub div_yield_id: Option<PriceId>,
    /// Initial (strike-set) underlying level S_0 used as the reference for
    /// barrier and payoff ratios.
    ///
    /// Required after inception, including before the first observation.
    #[serde(default)]
    pub initial_level: Option<f64>,
    /// Inception date, strictly before every observation. On this date
    /// only, an omitted initial level selects the current spot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub strike_setting_date: Option<Date>,
    /// Observed underlying fixings for seasoned trades (date, level pairs).
    ///
    /// For a mid-life autocallable, every observation date on or before the
    /// valuation date must have a matching fixing here; pricing errors
    /// otherwise. Past fixings are evaluated deterministically (autocall,
    /// missed memory coupons, discrete knock-in monitoring) and only the
    /// remaining future observation dates are simulated.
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
}

finstack_quant_valuations_core::validate_on_deserialize!(Autocallable);

impl Autocallable {
    /// Validate the fixing schedule, selected payment rules and contractual reference.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;
        let Some(first) = self.observations.first() else {
            return Err(Error::Validation(
                "Autocallable requires at least one observation date".into(),
            ));
        };
        if self.initial_level.is_none() && self.strike_setting_date.is_none() {
            return Err(Error::Validation(
                "Autocallable requires initial_level or an explicit strike_setting_date".into(),
            ));
        }
        if self
            .strike_setting_date
            .is_some_and(|date| date >= first.date)
        {
            return Err(Error::Validation(
                "Autocallable strike setting must precede every observation".into(),
            ));
        }
        let mut previous = None;
        let mut prior_due = None;
        for row in &self.observations {
            row.terms().validate(ContractDecimal)?;
            if previous.is_some_and(|d| d >= row.date) || row.date > self.expiry {
                return Err(Error::Validation(
                    "Autocallable observations must increase strictly through expiry".into(),
                ));
            }
            previous = Some(row.date);
            if row.payment_date.is_some() != (row.coupon.is_some() || row.call.is_some())
                || (row.coupon_status.is_some() && row.coupon.is_none())
            {
                return Err(Error::Validation(
                    "Autocallable payment terms must match the selected coupon and call".into(),
                ));
            }
            if let Some(payment) = row.payment_date {
                if payment < row.date
                    || payment > self.expiry
                    || prior_due.is_some_and(|d| d > payment)
                {
                    return Err(Error::Validation(
                        "Autocallable payments must be nondecreasing, from fixing through expiry"
                            .into(),
                    ));
                }
                prior_due = Some(payment);
            }
        }
        self.final_payoff_type.validate(ContractDecimal)?;
        if self.past_fixings.iter().any(|(date, _)| {
            self.observations
                .binary_search_by_key(date, |row| row.date)
                .is_err()
        }) {
            return Err(Error::Validation(
                "Autocallable past_fixings must identify contractual observations".into(),
            ));
        }
        if !self.notional.amount().is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Autocallable notional amount must be finite".into(),
            ));
        }
        if let Some(level) = self.initial_level
            && (!level.is_finite() || level <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Autocallable initial_level = {} must be finite and positive",
                level
            )));
        }
        crate::past_fixings::validate_positive_fixings(&"Autocallable", &self.past_fixings)
    }

    /// Create a canonical example autocallable (quarterly observations, simple barriers/coupons).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        let observation_dates = vec![
            date!(2024 - 03 - 29),
            date!(2024 - 06 - 28),
            date!(2024 - 09 - 30),
            date!(2024 - 12 - 31),
        ];
        let observations = observation_dates
            .into_iter()
            .map(|date| AutocallRow {
                date,
                payment_date: Some(date),
                call: Some(1.),
                coupon: Some((0.7, 0.02)),
                coupon_status: None,
            })
            .collect();
        Autocallable::builder()
            .id(InstrumentId::new("AUTO-SPX-QTR"))
            .underlying_ticker("SPX".to_string())
            .observations(observations)
            .expiry(date!(2024 - 12 - 31))
            .initial_level_opt(Some(4500.))
            .memory_coupons(false)
            .final_payoff_type(FinalPayoffType::Participation {
                participation_rate: 1.,
                cap_level: 1.5,
            })
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
    }

    /// Copy that observes the opening spot on every date a roll passes.
    pub(crate) fn held_over(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
    ) -> finstack_quant_core::Result<Option<Self>> {
        let crossed = self
            .observations
            .iter()
            .map(|row| row.date)
            .filter(|date| *date > as_of && *date <= rolled_date);
        let spot = || {
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(&self.spot_id)?,
                self.notional.currency(),
            )
        };
        let mut observed = self.clone();
        let mut changed =
            hold_observations(&mut observed.past_fixings, crossed, as_of, |_| spot())?;
        if self.initial_level.is_none() && self.strike_setting_date == Some(as_of) {
            observed.initial_level = Some(spot()?);
            changed = true;
        }
        changed |= super::pricer::settle_roll(&mut observed, as_of, rolled_date)?;
        Ok(changed.then_some(observed))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Autocallable {
    fn includes_valuation_date_cashflows(&self) -> bool {
        use finstack_quant_valuations_core::instruments::PaymentDisposition::Pending;
        self.principal_status == Some(Pending)
            || self
                .observations
                .iter()
                .any(|row| row.coupon_status == Some(Pending))
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Autocallable,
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
        use crate::autocallable::pricer;
        self.validate()?;
        pricer::compute_pv(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use crate::autocallable::pricer;
        self.validate()?;
        pricer::compute_pv_raw(self, market, as_of)
    }

    fn expiry(&self) -> Option<Date> {
        Some(self.expiry)
    }

    /// Record the held `as_of` spot for observations the roll passes.
    ///
    /// Observation dates in `(as_of, rolled_date]` with no recorded fixing are
    /// added at the `as_of` level of `spot_id`, since theta holds spot fixed. A
    /// trade without `initial_level` (strike set at `as_of`) gets that level as
    /// its strike-set level once the roll passes an observation date.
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
        // Do not synthesize unrecorded fixing observations from held spot.
        Ok(None)
    }

    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        super::pricer::paid_cash(self, market, (start_date, end_date), base_currency).map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Autocallable {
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

    fn row(date: Date) -> AutocallRow {
        AutocallRow {
            date,
            payment_date: Some(date),
            call: Some(1.),
            coupon: Some((0.7, 0.02)),
            coupon_status: None,
        }
    }

    fn base_builder() -> crate::autocallable::types::AutocallableBuilder {
        Autocallable::builder()
            .id(InstrumentId::new("AUTO-TEST"))
            .underlying_ticker("SPX".to_string())
            .observations(vec![row(date!(2024 - 06 - 28)), row(date!(2024 - 12 - 31))])
            .expiry(date!(2024 - 12 - 31))
            .initial_level_opt(Some(100.))
            .memory_coupons(false)
            .final_payoff_type(FinalPayoffType::Participation {
                participation_rate: 1.,
                cap_level: 1.5,
            })
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .attributes(Attributes::new())
    }

    #[test]
    fn builder_rejects_empty_observation_dates() {
        let result = base_builder().observations(vec![]).build();
        assert!(result.is_err(), "empty observation_dates must be rejected");
    }

    #[test]
    fn builder_rejects_missing_or_inapplicable_payment_terms() {
        let mut fixing = row(date!(2024 - 06 - 28));
        fixing.payment_date = None;
        assert!(base_builder().observations(vec![fixing]).build().is_err());
        fixing.coupon = None;
        fixing.call = None;
        assert!(base_builder().observations(vec![fixing]).build().is_ok());
        fixing.payment_date = Some(fixing.date);
        assert!(base_builder().observations(vec![fixing]).build().is_err());
    }

    #[test]
    fn builder_rejects_payment_before_observation() {
        let mut fixing = row(date!(2024 - 06 - 28));
        fixing.payment_date = Some(date!(2024 - 06 - 27));
        assert!(base_builder().observations(vec![fixing]).build().is_err());
    }

    #[test]
    // schema-rejection-test
    fn retired_knock_in_put_strike_key_is_rejected() {
        let err = serde_json::from_value::<FinalPayoffType>(serde_json::json!({
            "knock_in_put": {"strike": 100.0, "strike_ratio": 1.0, "final_barrier":0.6}
        }))
        .expect_err("strike is retired");
        assert!(err.to_string().contains("strike"), "{err}");
    }

    #[test]
    fn builder_rejects_invalid_nested_final_payoff_parameters() {
        assert!(
            base_builder()
                .final_payoff_type(FinalPayoffType::CapitalProtection {
                    cap_level: 1.5,
                    floor: -0.1,
                    participation_rate: 1.0,
                })
                .build()
                .is_err()
        );
        assert!(
            base_builder()
                .final_payoff_type(FinalPayoffType::CapitalProtection {
                    cap_level: 1.5,
                    floor: 1.0,
                    participation_rate: f64::NAN,
                })
                .build()
                .is_err()
        );
        assert!(
            base_builder()
                .final_payoff_type(FinalPayoffType::Participation {
                    cap_level: 1.5,
                    participation_rate: -1.0,
                })
                .build()
                .is_err()
        );
        assert!(
            base_builder()
                .final_payoff_type(FinalPayoffType::KnockInPut {
                    strike_ratio: 0.0,
                    final_barrier: 0.6
                })
                .build()
                .is_err()
        );
    }

    #[test]
    fn builder_rejects_unsorted_observation_dates() {
        let result = base_builder()
            .observations(vec![row(date!(2024 - 12 - 31)), row(date!(2024 - 06 - 28))])
            .build();
        assert!(
            result.is_err(),
            "unsorted observation_dates must be rejected"
        );
    }

    #[test]
    fn builder_rejects_observation_after_expiry() {
        let result = base_builder()
            .observations(vec![row(date!(2024 - 12 - 31)), row(date!(2025 - 01 - 31))])
            .expiry(date!(2024 - 12 - 31))
            .build();
        assert!(result.is_err(), "observation after expiry must be rejected");
    }

    #[test]
    fn builder_rejects_negative_barrier() {
        let mut fixing = row(date!(2024 - 12 - 31));
        fixing.call = Some(-0.1);
        let result = base_builder()
            .observations(vec![row(date!(2024 - 06 - 28)), fixing])
            .build();
        assert!(result.is_err(), "negative barrier must be rejected");
    }

    #[test]
    fn builder_rejects_non_positive_cap_level() {
        let result = base_builder()
            .final_payoff_type(FinalPayoffType::Participation {
                participation_rate: 1.,
                cap_level: 0.,
            })
            .build();
        assert!(result.is_err(), "non-positive cap_level must be rejected");
    }

    #[test]
    fn recorded_decimal_barrier_is_inclusive_only_through_the_published_level() {
        use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};
        let due = date!(2024 - 12 - 31);
        let mut note = base_builder()
            .observations(vec![AutocallRow {
                date: due,
                payment_date: None,
                call: None,
                coupon: None,
                coupon_status: None,
            }])
            .notional(Money::from((1000_i64, Currency::USD)))
            .final_payoff_type(FinalPayoffType::KnockInPut {
                final_barrier: 0.7,
                strike_ratio: 1.,
            })
            .principal_status_opt(Some(PaymentDisposition::Pending))
            .build()
            .unwrap();
        let empty = finstack_quant_core::market_data::context::MarketContext::new();
        // Contractual USD 100 reference, exact 70% downside trigger, 100% strike.
        for (level, expected) in [
            (69.999_999_999_999_99, 699.999_999_999_999_9),
            (70., 700.),
            (70.000_000_000_000_01, 1000.),
        ] {
            note.past_fixings = vec![(due, level)];
            let observed = note.value(&empty, due).unwrap();
            assert!((observed.amount() - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn autocallable_prices_only_undischarged_legs_on_expiry() {
        use finstack_quant_valuations_core::instruments::{
            Instrument,
            PaymentDisposition::{Discharged, Pending},
        };

        let mut opt = base_builder().build().expect("valid autocallable");
        opt.notional = Money::from((1000_i64, Currency::USD));
        opt.initial_level = Some(100.);
        opt.past_fixings = vec![(date!(2024 - 06 - 28), 90.), (date!(2024 - 12 - 31), 100.)];
        let market = finstack_quant_core::market_data::context::MarketContext::new();
        assert!(opt.value(&market, opt.expiry).is_err());
        opt.principal_status = Some(Pending);
        opt.observations[0].coupon_status = Some(Discharged);
        opt.observations[1].coupon_status = Some(Pending);
        // The last fixing calls at par, plus the final 2% coupon.
        assert_eq!(opt.value(&market, opt.expiry).unwrap().amount(), 1020.);
        opt.principal_status = Some(Discharged);
        assert_eq!(opt.value(&market, opt.expiry).unwrap().amount(), 20.);
        opt.observations[1].coupon_status = Some(Discharged);
        assert_eq!(opt.value(&market, opt.expiry).unwrap().amount(), 0.);
    }
}
