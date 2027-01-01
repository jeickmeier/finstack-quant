//! Forward Rate Agreement (FRA) instrument types and trait implementations.

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CashflowRepresentation, rate_publication_date, term_reset_date,
};
use finstack_quant_cashflows::fixings::ProjectedFixing;

use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::{fixing_series_id, require_fixing_value_exact};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_core::validation;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::PayReceive;
use rust_decimal::Decimal;
use time::macros::date;

/// One outstanding payment, before conversion to Money or discounting.
struct Settlement {
    amount: f64,
    fixing_date: Date,
    rate: f64,
    accrual: f64,
    projected: bool,
}

/// Forward Rate Agreement instrument.
///
/// A FRA is a forward contract on an interest rate. The holder receives
/// the difference between the realized rate and the fixed rate, paid at
/// the start of the interest period (FRA convention).
///
/// # Direction Convention
///
/// - `side = PayReceive::Receive`: Receive fixed rate, pay floating rate.
///   When forward rate > fixed rate, PV is negative (you're paying more than receiving).
/// - `side = PayReceive::Pay`: Pay fixed rate, receive floating rate.
///   When forward rate > fixed rate, PV is positive (you're receiving more than paying).
///
/// # Side field
///
/// Use `side` to indicate the fixed leg direction. If omitted in JSON,
/// deserialization defaults to `Pay`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct ForwardRateAgreement {
    /// Unique identifier
    pub id: InstrumentId,
    /// Notional amount
    pub notional: Money,
    /// Rate fixing date. If `None`, inferred from `start_date - reset_lag_days` business days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub fixing_date: Option<Date>,
    /// Business-day adjusted accrual start and upfront payment date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Business-day adjusted accrual end, exclusive.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Fixed rate (decimal, e.g., 0.05 for 5%)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub fixed_rate: Decimal,
    /// Day count convention for interest accrual
    pub day_count: DayCount,
    /// Reset lag in business days (fixing to value date)
    pub reset_lag_days: i32,
    /// Optional fixing calendar identifier for business day adjustment
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_calendar_id: Option<CalendarId>,
    /// Optional business day convention for fixing date adjustment (default: ModifiedFollowing)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_business_day_convention: Option<BusinessDayConvention>,
    /// Annual decimal fixing, eligible only once the benchmark has been published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_fixing: Option<f64>,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Forward curve identifier
    pub forward_curve_id: CurveId,
    /// Optional explicit benchmark index identifier (defaults to `forward_curve_id`).
    ///
    /// Separates the fixing-series / convention lookup key from the projection curve ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_id: Option<IndexId>,
    /// Explicitly opt into short-rate quote replay for `dv01`, `pv01`, and `gamma`.
    ///
    /// When `false` (default), rate risk always uses direct curve bumps even if
    /// the forward curve carries `short_rate_quotes`.
    #[builder(default)]
    #[serde(default)]
    pub use_quote_replay: bool,
    /// Direction of the FRA: Pay means paying the fixed rate (receiving floating),
    /// Receive means receiving the fixed rate (paying floating).
    pub side: PayReceive,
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
    /// Attributes for scenario selection and tagging
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(ForwardRateAgreement);

impl ForwardRateAgreement {
    /// Validate structural invariants of the FRA.
    ///
    /// This does not encode market conventions; it enforces finiteness and
    /// basic ordering constraints to prevent ambiguous pricing.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        validation::validate_date_range_strict(self.start_date, self.maturity, "FRA")?;

        validation::require_with(self.notional.amount() > 0.0, || {
            format!(
                "FRA notional must be positive, got {}",
                self.notional.amount()
            )
        })?;

        if let Some(observed) = self.observed_fixing {
            validation::validate_f64_finite(observed, "FRA observed_fixing")?;
        }

        validation::require_with(self.reset_lag_days >= 0, || {
            format!(
                "FRA '{}' reset_lag_days must be non-negative, got {}",
                self.id, self.reset_lag_days
            )
        })?;

        if let Some(fixing_date) = self.fixing_date {
            validation::require_with(fixing_date <= self.start_date, || {
                format!(
                    "FRA fixing_date ({}) must be on or before start_date ({})",
                    fixing_date, self.start_date
                )
            })?;
        }

        Ok(())
    }

    /// Benchmark index identifier used for fixing series and index conventions.
    pub(super) fn benchmark_index_id(&self) -> &str {
        self.index_id
            .as_ref()
            .map_or(self.forward_curve_id.as_str(), IndexId::as_str)
    }

    fn resolved_fixing_calendar_id(&self) -> finstack_quant_core::Result<CalendarId> {
        let id = finstack_quant_cashflows::builder::index_fixing_calendar_id(
            self.benchmark_index_id(),
            self.fixing_calendar_id.as_deref(),
        )?;
        Ok(id.into())
    }

    /// Create a canonical example FRA for testing and documentation.
    ///
    /// Returns a 3x6 FRA (3 months forward, 3 month tenor).
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("FRA-3X6-USD"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .fixing_date(date!(2024 - 04 - 01))
            .start_date(date!(2024 - 04 - 03))
            .maturity(date!(2024 - 07 - 03))
            .fixed_rate(finstack_quant_core::decimal::f64_to_decimal(0.045)?)
            .day_count(DayCount::Act360)
            .reset_lag_days(2)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR-3M"))
            .side(PayReceive::Receive)
            .attributes(Attributes::new())
            .build()
    }

    /// Return the contractual index fixing date, using an explicit fixing date
    /// when present or applying the configured reset lag and fixing calendar.
    pub fn resolved_fixing_date(&self) -> finstack_quant_core::Result<Date> {
        if let Some(date) = self.fixing_date {
            return Ok(date);
        }
        let fixing_bdc = self.fixing_business_day_convention.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "FRA '{}' requires an explicit fixing_business_day_convention when fixing_date is omitted",
                self.id
            ))
        })?;
        let calendar = self.resolved_fixing_calendar_id()?;
        let fixing = term_reset_date(
            self.benchmark_index_id(),
            self.start_date,
            self.reset_lag_days,
            Some(fixing_bdc),
            Some(calendar.as_str()),
        )?;
        validation::require_with(fixing <= self.start_date, || {
            format!("FRA reset {fixing} falls after payment {}", self.start_date)
        })?;
        Ok(fixing)
    }

    pub(super) fn is_projected(
        &self,
        market: &MarketContext,
        as_of: Date,
        fixing_date: Date,
    ) -> finstack_quant_core::Result<bool> {
        let index = self.benchmark_index_id();
        let publication = rate_publication_date(index, fixing_date)?;
        Ok(publication > as_of
            || (publication == as_of && !market.get_fixing_published(index, as_of)))
    }

    fn published_rate(
        &self,
        market: &MarketContext,
        fixing_date: Date,
    ) -> finstack_quant_core::Result<f64> {
        let index = self.benchmark_index_id();
        let series = crate::swap_legs::optional_fixing_series(market, index)?;
        let Some(observed) = self.observed_fixing else {
            return require_fixing_value_exact(series, index, fixing_date);
        };
        // A neighboring series value cannot confirm or contradict this reset.
        if let Some(history) = series {
            match history.get_value_exact(fixing_date) {
                Ok(value) => validation::require_with(value.total_cmp(&observed).is_eq(), || {
                    format!(
                        "Conflicting FRA fixings for {index} on {fixing_date}: {observed} and {value}"
                    )
                })?,
                Err(err) if err.kind() == finstack_quant_core::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
        }
        Ok(observed)
    }

    fn settlement(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Settlement>> {
        self.validate()?;
        if as_of >= self.start_date {
            return Ok(None);
        }

        let fixing_date = self.resolved_fixing_date()?;
        let accrual =
            self.day_count
                .year_fraction(self.start_date, self.maturity, Default::default())?;
        validation::validate_f64_positive(accrual, "FRA accrual year fraction")?;

        let projected = self.is_projected(market, as_of, fixing_date)?;
        let rate = if projected {
            market.validate_term_projection(&self.forward_curve_id)?;
            market
                .get_forward(self.forward_curve_id.as_str())?
                .rate_between_dates(self.start_date, self.maturity, accrual)?
        } else {
            self.published_rate(market, fixing_date)?
        };

        // Receive-fixed earns K - F. The floating reset discounts that interest
        // from accrual end to start, independently of the PV discount curve.
        let growth = 1.0 + rate * accrual;
        validation::validate_f64_positive(growth, "FRA settlement denominator")?;
        let net_rate = self.side.sign() * (self.fixed_rate.as_f64() - rate);
        let amount = self.notional.amount() * (net_rate / growth * accrual);
        validation::validate_f64_finite(amount, "FRA settlement amount")?;
        Ok(Some(Settlement {
            amount,
            fixing_date,
            rate,
            accrual,
            projected,
        }))
    }

    pub(super) fn par_rate(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.settlement(market, as_of)?
            .map(|cash| cash.rate)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "FRA '{}' has settled and no longer has a unique par rate",
                    self.id
                ))
            })
    }

    /// Discount the unrounded upfront settlement to the valuation date.
    ///
    /// # Arguments
    ///
    /// * `market` - Projection factors or a published fixing for the index and
    ///   discount factors for the settlement currency. Settled trades need neither.
    /// * `as_of` - Valuation and fixing availability date. A payment on this
    ///   date is already settled and contributes zero.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        let Some(cash) = self.settlement(market, as_of)? else {
            return Ok(0.0);
        };
        let disc = market.get_discounting(&self.discount_curve_id)?;
        let df = disc.df_between_dates(as_of, self.start_date)?;
        validation::require_finite_f64(cash.amount * df, "FRA present value")
    }
}

// Explicit Instrument trait implementation (replaces macro for better IDE visibility)
impl finstack_quant_valuations_core::instruments::Instrument for ForwardRateAgreement {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Fra,
        crate::RATES
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        // Before publication even an explicitly supplied fixing cannot replace projection.
        deps.add_forward_curve(self.forward_curve_id.clone());
        deps.add_series_id(fixing_series_id(self.benchmark_index_id()));
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let pv = self.npv_raw(curves, as_of)?;
        finstack_quant_core::money::Money::from_model_value(pv, self.notional.currency())
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        self.npv_raw(curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((self.npv_raw(curves, as_of)?, self.notional.currency()))
    }

    fn last_payment_date(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        // The whole rate differential is paid in advance at the accrual start.
        Ok(Some(self.start_date))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.maturity)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for ForwardRateAgreement {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let mut meta = CashFlowMeta::new(CashflowRepresentation::NoResidual);
        let mut flows = Vec::new();
        if let Some(cash) = self.settlement(curves, as_of)? {
            meta.representation = if cash.projected {
                meta.projected_fixings.push(ProjectedFixing::new(
                    self.benchmark_index_id(),
                    cash.fixing_date,
                    cash.rate,
                    as_of,
                    self.forward_curve_id.as_str(),
                )?);
                CashflowRepresentation::Projected
            } else {
                CashflowRepresentation::Contractual
            };
            let accrual = CashFlowAccrual::new(
                self.start_date,
                self.maturity,
                self.day_count,
                cash.projected.then_some(cash.rate),
                Default::default(),
            )?;
            // The reset is an input to a net settlement, not an all-in coupon.
            flows.push(
                CashFlowParams::new(
                    self.start_date,
                    Some(cash.fixing_date),
                    Money::from_model_value(cash.amount, self.notional.currency())?,
                    CFKind::Floating,
                    cash.accrual,
                    None,
                )
                .with_accrual(accrual)
                .build()?,
            );
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(flows, None, meta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::Month;

    fn mixed_clocks() -> (ForwardRateAgreement, MarketContext, Date) {
        let base = date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("DISC", base, 0.05, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(ForwardCurve::flat("FWD-3M", base, 0.05, DayCount::Act365F).unwrap())
            .unwrap();
        let fra = ForwardRateAgreement::builder()
            .id("FRA-3x6".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .fixing_date(date!(2025 - 03 - 28))
            .start_date(date!(2025 - 04 - 01))
            .maturity(date!(2025 - 06 - 30))
            .fixed_rate(Decimal::new(4, 2))
            .day_count(DayCount::Act360)
            .reset_lag_days(2)
            .discount_curve_id("DISC".into())
            .forward_curve_id("FWD-3M".into())
            .side(PayReceive::Receive)
            .build()
            .unwrap();
        (fra, market, base)
    }

    #[test]
    fn fra_par_pv_near_zero_with_settlement_adjustment() {
        let (mut fra, market, base) = mixed_clocks();
        fra.side = PayReceive::Pay;
        fra.fixed_rate = Decimal::try_from(fra.par_rate(&market, base).unwrap()).unwrap();
        let pv = fra.value(&market, base).unwrap();
        assert!(pv.amount().abs() < 1e-8, "{pv:?}");
    }

    #[test]
    fn fra_par_rate_metric() {
        let (fra, market, base) = mixed_clocks();
        let result = fra
            .price_with_metrics(
                &market,
                base,
                &[MetricId::ParRate],
                PricingOptions::default(),
            )
            .unwrap();
        // QuantLib 1.43 dated ForwardRateAgreement.forwardRate() on ACT/360
        // with a continuously compounded 5% ACT/365F projection curve.
        let par = result.get_measures()["par_rate"];
        assert!((par - 0.049_620_318_653_546_214).abs() < 1e-14, "{par}");
    }

    #[test]
    fn fra_rejects_pre_curve_period_instead_of_clamping() {
        let as_of =
            Date::from_calendar_date(2024, Month::December, 1).expect("valid valuation date");
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid start");
        let end = Date::from_calendar_date(2025, Month::April, 1).expect("valid end");
        let fixing = Date::from_calendar_date(2024, Month::December, 30).expect("valid fixing");
        let disc = DiscountCurve::builder("DISC")
            .base_date(as_of)
            .knots([(0.0, 1.0), (2.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let fwd = ForwardCurve::builder("FWD-3M")
            .base_date(Date::from_calendar_date(2025, Month::February, 1).expect("curve base"))
            .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("forward curve");
        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve");
        let fra = ForwardRateAgreement::builder()
            .id("FRA-PRE-BASE".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .fixing_date(fixing)
            .start_date(start)
            .maturity(end)
            .fixed_rate(rust_decimal::Decimal::new(5, 2))
            .day_count(DayCount::Act360)
            .reset_lag_days(2)
            .discount_curve_id("DISC".into())
            .forward_curve_id("FWD-3M".into())
            .side(PayReceive::Pay)
            .build()
            .expect("FRA");

        let error = fra
            .base_value(&ctx, as_of)
            .expect_err("pre-base FRA period must reject under ExtrapolationPolicy::Error");
        assert!(!error.to_string().is_empty());
    }
}

#[cfg(test)]
mod serde_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;

    #[test]
    fn fra_deserialize_requires_explicit_side() {
        let json = serde_json::json!({
            "id": "FRA-MISSING-SIDE",
            "notional": {"amount": "1000000", "currency": "USD"},
            "start_date": "2025-04-03",
            "maturity": "2025-07-03",
            "fixed_rate": "0.045",
            "day_count": "act_360",
            "reset_lag_days": 2,
            "discount_curve_id": "USD-OIS",
            "forward_curve_id": "USD-SOFR-3M",
            "attributes": {"tags": [], "meta": {}}
        });
        let err = serde_json::from_value::<ForwardRateAgreement>(json.clone())
            .expect_err("missing side must be rejected");
        assert!(err.to_string().contains("missing field `side`"));

        let mut with_side = json;
        with_side["side"] = serde_json::json!("pay");
        let fra: ForwardRateAgreement =
            serde_json::from_value(with_side).expect("explicit side deserializes");
        assert_eq!(fra.side, PayReceive::Pay);
        assert_eq!(fra.notional.currency(), Currency::USD);
    }

    #[test]
    fn fra_h1_h3_validation_and_dependencies() {
        use finstack_quant_cashflows::CashflowScheduleSource;
        use finstack_quant_valuations_core::instruments::Instrument;

        let mut fra = ForwardRateAgreement::example().expect("example fra");
        fra.observed_fixing = Some(0.05);
        let deps = fra.market_dependencies().expect("deps");
        assert!(
            deps.curves
                .all_with_kind()
                .any(|(id, _)| id.as_str() == "USD-SOFR-3M")
        );

        // Negative reset lag rejected
        let mut bad_lag = ForwardRateAgreement::example().expect("example fra");
        bad_lag.reset_lag_days = -1;
        assert!(bad_lag.validate().is_err());

        // Serde rejects invalid FRA
        let mut invalid_json = serde_json::to_value(&bad_lag).expect("serialize");
        invalid_json["reset_lag_days"] = serde_json::json!(-2);
        assert!(serde_json::from_value::<ForwardRateAgreement>(invalid_json).is_err());

        // raw_cashflow_schedule validates even when as_of >= start_date
        assert!(
            bad_lag
                .raw_cashflow_schedule(&MarketContext::new(), date!(2026 - 01 - 01))
                .is_err()
        );

        // Negative settlement denominator rejected (F <= -1/tau)
        let as_of = date!(2024 - 01 - 02);
        let mut neg_denom_fra = ForwardRateAgreement::example().expect("example fra");
        neg_denom_fra.fixing_date = Some(date!(2024 - 01 - 01)); // < as_of
        neg_denom_fra.observed_fixing = Some(-5.0); // 1 + (-5) * 0.25 = -0.25 <= 0
        assert!(neg_denom_fra.npv_raw(&MarketContext::new(), as_of).is_err());
    }
}
