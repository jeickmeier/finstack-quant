//! Forward Rate Agreement (FRA) instrument types and trait implementations.
//!
//! Defines the `ForwardRateAgreement` instrument in the modern instrument style
//! used across valuations. Core PV logic is delegated to the pricing engine in
//! `pricing::engine`, and metrics are provided in the `metrics` submodule.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, adjust, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_core::validation;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use rust_decimal::Decimal;
use time::macros::date;

/// Minimum denominator for settlement adjustment to avoid division issues.
/// When 1 + F × τ is below this threshold, the forward rate is considered invalid.
const MIN_SETTLEMENT_DENOM: f64 = 1e-12;

/// Minimum period length (in year fractions) for a valid FRA.
const MIN_PERIOD_LENGTH: f64 = 1e-12;

/// Minimum reasonable forward rate for validation warnings (-10%).
const MIN_REASONABLE_RATE: f64 = -0.10;

/// Maximum reasonable forward rate for validation warnings (50%).
const MAX_REASONABLE_RATE: f64 = 0.50;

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
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct ForwardRateAgreement {
    /// Unique identifier
    pub id: InstrumentId,
    /// Notional amount
    pub notional: Money,
    /// Rate fixing date. If `None`, inferred from `start_date - reset_lag_days` business days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub fixing_date: Option<Date>,
    /// Interest period start date
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub start_date: Date,
    /// Interest period end date
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Fixed rate (decimal, e.g., 0.05 for 5%)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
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
    /// Optional observed fixing (locked rate) when known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_fixing: Option<f64>,
    /// Discount curve identifier
    pub discount_curve_id: CurveId,
    /// Forward curve identifier
    pub forward_curve_id: CurveId,
    /// Direction of the FRA: Pay means paying the fixed rate (receiving floating),
    /// Receive means receiving the fixed rate (paying floating).
    #[serde(default = "default_fra_side")]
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
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(ForwardRateAgreement);

fn default_fra_side() -> PayReceive {
    PayReceive::Pay
}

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

        // Guard against negative lags and unit mistakes (e.g., passing years as days).
        validation::require_with(self.reset_lag_days >= 0, || {
            format!(
                "FRA '{}' reset_lag_days must be non-negative, got {}",
                self.id, self.reset_lag_days
            )
        })?;
        validation::require_with(self.reset_lag_days <= 31, || {
            "FRA reset_lag_days has an unexpectedly large magnitude (expected business days)"
                .to_string()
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

    fn resolved_fixing_calendar_id(&self) -> Option<CalendarId> {
        if let Some(id) = &self.fixing_calendar_id {
            return Some(id.clone());
        }
        let Ok(registry) = ConventionRegistry::try_global() else {
            return None;
        };
        let index_id = IndexId::new(self.forward_curve_id.as_str());
        registry
            .require_rate_index(&index_id)
            .ok()
            .map(|conv| conv.market_calendar_id.clone().into())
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

    /// Settlement amount at period start (undiscounted).
    ///
    /// Returns the cashflow paid at `start_date` using standard FRA settlement
    /// convention: N × τ × (F - K) / (1 + F × τ), signed by direction.
    ///
    /// # Errors
    ///
    /// - Returns error if fixing date has passed but no `observed_fixing` is provided
    /// - Returns error if settlement denominator is pathological (forward rate ≈ -1/τ)
    pub(crate) fn resolved_fixing_date(&self) -> finstack_quant_core::Result<Date> {
        use finstack_quant_core::dates::DateExt;

        match self.fixing_date {
            Some(explicit_date) => Ok(explicit_date),
            None => {
                let business_day_convention = self
                    .fixing_business_day_convention
                    .unwrap_or(BusinessDayConvention::ModifiedFollowing);
                let resolved_cal_id = self.resolved_fixing_calendar_id();

                let cal_id = resolved_cal_id.as_deref().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "FRA '{}': fixing calendar is required to apply business-day reset lag",
                        self.id
                    ))
                })?;
                let cal = calendar_by_id_strict(cal_id).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "FRA '{}': fixing calendar '{}' could not be resolved",
                        self.id, cal_id
                    ))
                })?;
                let base_fixing_date = self
                    .start_date
                    .add_business_days(-(self.reset_lag_days), cal)?;
                adjust(base_fixing_date, business_day_convention, cal)
            }
        }
    }

    pub(crate) fn resolved_forward_rate(
        &self,
        context: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        let fixing_date = self.resolved_fixing_date()?;
        let tau = self
            .day_count
            .year_fraction(
                self.start_date,
                self.maturity,
                finstack_quant_core::dates::DayCountContext::default(),
            )?
            .max(0.0);
        if tau < MIN_PERIOD_LENGTH {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FRA '{}' accrual period must have positive year fraction, got {tau}",
                self.id
            )));
        }
        let forward_rate = if fixing_date < as_of {
            if let Some(obs) = self.observed_fixing {
                obs
            } else if let Some(series) =
                crate::swap_legs::optional_fixing_series(context, self.forward_curve_id.as_str())?
            {
                finstack_quant_core::market_data::fixings::require_fixing_value_exact(
                    Some(series),
                    self.forward_curve_id.as_str(),
                    fixing_date,
                )?
            } else {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FRA '{}': fixing date {} has passed (as_of={}) but no observed_fixing provided",
                    self.id, fixing_date, as_of
                )));
            }
        } else if let Ok(fwd) = context.get_forward(&self.forward_curve_id) {
            fwd.as_ref()
                .rate_between_dates(self.start_date, self.maturity, tau)?
        } else if let Some(obs) = self.observed_fixing {
            obs
        } else {
            let fwd = context.get_forward(&self.forward_curve_id)?;
            fwd.as_ref()
                .rate_between_dates(self.start_date, self.maturity, tau)?
        };
        Ok((forward_rate, tau))
    }

    fn settlement_amount_raw(
        &self,
        context: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;

        if as_of >= self.start_date {
            return Ok(0.0);
        }

        let (forward_rate, tau) = self.resolved_forward_rate(context, as_of)?;

        // Warn if forward rate is outside reasonable bounds (likely data error)
        if crate::rate_validation::rate_outside_range(
            forward_rate,
            MIN_REASONABLE_RATE,
            MAX_REASONABLE_RATE,
        ) {
            tracing::warn!(
                instrument_id = %self.id.as_str(),
                forward_rate,
                min_bound = MIN_REASONABLE_RATE,
                max_bound = MAX_REASONABLE_RATE,
                "FRA forward rate outside typical bounds; possible market data error"
            );
        }

        // Market-standard FRA settlement at period start includes the
        // settlement discounting adjustment 1 / (1 + F × τ).
        let fixed_rate = self.fixed_rate.as_f64();
        let rate_diff = forward_rate - fixed_rate;
        let denom = 1.0_f64 + forward_rate * tau;

        // Non-positive or near-zero denominator indicates pathological forward rate (F <= -1/τ)
        if denom <= MIN_SETTLEMENT_DENOM {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FRA '{}': settlement denominator near zero (forward_rate={}, tau={}); \
                 forward rate implies F ≈ {:.2}% which is pathological",
                self.id,
                forward_rate,
                tau,
                -100.0 / tau
            )));
        }

        let settlement = self.notional.amount() * rate_diff * tau / denom;

        // Apply direction: Receive means we receive K and pay F
        // When F > K: rate_diff > 0, settlement > 0 (we owe money)
        // So negate when Receive
        Ok(match self.side {
            PayReceive::Receive => -settlement,
            PayReceive::Pay => settlement,
        })
    }

    /// Calculate the raw net present value of this FRA (unrounded f64)
    ///
    /// # Reset Lag Handling
    ///
    /// The fixing date is inferred from `start_date - reset_lag_days` using **business days**
    /// when a calendar is available, or weekday-only subtraction otherwise. This aligns
    /// with market conventions where reset lag is specified in business days (e.g., T-2).
    ///
    /// The inferred date is then adjusted according to `fixing_business_day_convention` (defaults to ModifiedFollowing).
    pub fn npv_raw(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        let disc = market.get_discount(&self.discount_curve_id)?;
        let flows = self.dated_cashflows(market, as_of)?;

        if flows.is_empty() {
            return Ok(0.0);
        }

        flows.into_iter().try_fold(0.0, |acc, (date, amount)| {
            let df = disc.df_between_dates(as_of, date)?;
            Ok(acc + amount.amount() * df)
        })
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

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        // A FRA with fixing_date >= as_of still reads the forward curve even if observed_fixing is populated.
        deps.add_forward_curve(self.forward_curve_id.clone());
        if self.observed_fixing.is_none() {
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                self.forward_curve_id.as_str(),
            ));
        }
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
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.validate()?;
        // Settlement at start of accrual period; if already settled, no flows
        if self.start_date <= as_of {
            return finstack_quant_cashflows::schedule_from_classified_flows(
                Vec::new(),
                self.day_count,
                finstack_quant_cashflows::ScheduleBuildOpts {
                    notional_hint: self.notional()?,
                    meta: finstack_quant_cashflows::builder::CashFlowMeta {
                        representation:
                            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual,
                        ..Default::default()
                    },
                },
            );
        }

        let flows = {
            let settlement = self.settlement_amount_raw(curves, as_of)?;
            vec![(
                self.start_date,
                Money::from_model_value(settlement, self.notional.currency())?,
            )]
        };

        let schedule = finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
            self.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: self.notional()?,
                ..Default::default()
            },
        )?;
        Ok(schedule.with_representation(
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::Month;

    #[test]
    fn fra_par_pv_near_zero_with_settlement_adjustment() {
        // Build simple flat curves: 5% forward, discount with reasonable decay
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let disc = DiscountCurve::builder("DISC")
            .base_date(base)
            .knots([(0.0, 1.0), (5.0, 0.78)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("FRA builder should succeed in test");

        let fwd = ForwardCurve::flat(
            "FWD-3M",
            base,
            0.05,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("FRA builder should succeed in test");

        // FRA 3M x 6M
        let start = base + time::Duration::days(90);
        let end = base + time::Duration::days(180);
        let fixing = start.add_weekdays(-2).expect("valid date shift"); // 2 business days before start for reset_lag_days
        let t_start = fwd
            .day_count()
            .year_fraction(base, start, DayCountContext::default())
            .expect("valid start time");
        let t_end = fwd
            .day_count()
            .year_fraction(base, end, DayCountContext::default())
            .expect("valid end time");
        let accrual = DayCount::Act360
            .year_fraction(start, end, DayCountContext::default())
            .expect("valid contractual accrual");
        // Projection DFs use the curve clock; the FRA rate is annualized on
        // its contractual ACT/360 accrual rather than the curve time span.
        let par_forward = (fwd.df(t_start).expect("start projection DF")
            / fwd.df(t_end).expect("end projection DF")
            - 1.0)
            / accrual;
        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve");
        let fra = ForwardRateAgreement::builder()
            .id("FRA-3x6".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .fixing_date(fixing)
            .start_date(start)
            .maturity(end)
            .fixed_rate(
                finstack_quant_core::decimal::f64_to_decimal(par_forward)
                    .expect("fixed rate should convert in test"),
            )
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .reset_lag_days(2)
            .discount_curve_id("DISC".into())
            .forward_curve_id("FWD-3M".into())
            .side(PayReceive::Pay) // Pay fixed, receive floating
            .build()
            .expect("FRA builder should succeed in test");

        let pv = fra
            .value(&ctx, base)
            .expect("FRA valuation should succeed in test");
        // With settlement adjustment PV should be very close to zero at par
        assert!(
            pv.amount().abs() < 0.01,
            "FRA PV not near zero: {}",
            pv.amount()
        );
    }

    #[test]
    fn fra_par_rate_metric() {
        // Build simple flat curves
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        let disc = DiscountCurve::builder("DISC")
            .base_date(base)
            .knots([(0.0, 1.0), (5.0, 0.78)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("FRA builder should succeed in test");

        let fwd_rate = 0.05;
        let fwd = ForwardCurve::flat(
            "FWD-3M",
            base,
            fwd_rate,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("FRA builder should succeed in test");

        let start = base + time::Duration::days(90);
        let end = base + time::Duration::days(180);
        let fixing = start.add_weekdays(-2).expect("valid date shift");
        let t_start = fwd
            .day_count()
            .year_fraction(base, start, DayCountContext::default())
            .expect("valid start time");
        let t_end = fwd
            .day_count()
            .year_fraction(base, end, DayCountContext::default())
            .expect("valid end time");
        let accrual = DayCount::Act360
            .year_fraction(start, end, DayCountContext::default())
            .expect("valid contractual accrual");
        let expected_par_rate = (fwd.df(t_start).expect("start projection DF")
            / fwd.df(t_end).expect("end projection DF")
            - 1.0)
            / accrual;
        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve");

        let fra = ForwardRateAgreement::builder()
            .id("FRA-TEST".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .fixing_date(fixing)
            .start_date(start)
            .maturity(end)
            .fixed_rate(
                finstack_quant_core::decimal::f64_to_decimal(0.04)
                    .expect("fixed rate should convert in test"),
            ) // Different from market rate
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .reset_lag_days(2)
            .discount_curve_id("DISC".into())
            .forward_curve_id("FWD-3M".into())
            .side(PayReceive::Receive)
            .build()
            .expect("Builder failed");

        use crate::fra::metrics::FraParRateCalculator;
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
        use std::sync::Arc;

        // Wrap in Arc for metric context
        let fra_arc = Arc::new(fra);
        let ctx_arc = Arc::new(ctx);

        // Calculate base PV
        let base_pv = fra_arc
            .value(&ctx_arc, base)
            .expect("PV calculation failed");

        let calc = FraParRateCalculator;
        let mut m_ctx = MetricContext::new(
            fra_arc as Arc<dyn Instrument>,
            ctx_arc,
            base,
            base_pv,
            MetricContext::default_config(),
        );

        let par_rate = calc
            .calculate(&mut m_ctx)
            .expect("Par rate calculation failed");

        assert!(
            (par_rate - expected_par_rate).abs() < 1e-10,
            "Par rate {} should equal forward rate {}",
            par_rate,
            expected_par_rate
        );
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
            .knots([(0.0, 1.0), (1.0, (-0.05_f64).exp())])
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
    fn fra_deserialize_defaults_side_to_pay_fixed() {
        let json = serde_json::json!({
            "id": "FRA-DEFAULT-SIDE",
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
        let fra: ForwardRateAgreement = serde_json::from_value(json).expect("deserialize FRA");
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
