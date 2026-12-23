//! Interest Rate Swap (IRS) types and instrument trait implementations.
//!
//! Defines the `InterestRateSwap` instrument following the modern instrument
//! standards used across valuations: types live here; pricing is delegated to
//! `pricing::engine`; and metrics are split under `metrics/`.
//!
//! Public fields use strong newtype identifiers for safety: `InstrumentId` and
//! `CurveId`. Calendar identifiers remain `Option<&'static str>` for stable
//! serde and lookups.
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use rust_decimal::Decimal;

use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::validation;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::overnight_conventions;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;

use finstack_quant_cashflows::builder::FloatingLegCompounding;

use crate::{FixedLegSpec, FloatLegSpec};
use finstack_quant_valuations_core::instruments::PayReceive;

/// Interest rate swap with fixed and floating legs.
///
/// Represents a standard interest rate swap where one party pays
/// a fixed rate and the other pays a floating rate plus spread.
///
/// # Market Standards & Citations
///
/// ## ISDA Definitions
///
/// Current RFR and term-rate contracts are represented under the **ISDA 2021
/// Interest Rate Derivatives Definitions**. Legacy transactions may retain
/// terms from the 2006 Definitions, including historical IBOR reset conventions.
/// Fixed/floating day counts, calendars, lags, compounding, and payment rules
/// are explicit leg terms or are resolved from the rate-index convention registry.
///
/// ## USD Market Convention
///
/// The canonical legacy USD term-index example uses:
/// - **Fixed Leg:** Semi-annual, 30/360, Modified Following
/// - **Floating Leg:** Quarterly, ACT/360, Modified Following
/// - **Reset Lag:** T-2 (2 business days before period start)
/// - **Discounting:** OIS curve under the collateral agreement
///
/// ## Day-Count Convention Notes
///
/// The USD standard uses different day-count conventions for different purposes:
/// - **Fixed leg accrual:** 30/360 (Bond Basis)
/// - **Floating leg accrual:** ACT/360 (Money Market)
/// - **Discount curve:** Typically ACT/365F or ACT/360 depending on construction
///
/// This day-count mismatch between accrual and discounting is market-standard
/// and reflects the different conventions used in bond vs money markets.
/// The impact on par rates is typically < 0.5bp for USD swaps.
///
/// ## Validation
///
/// Use [`InterestRateSwap::validate()`] to check swaps constructed via
/// the builder pattern.
///
/// ## References
///
/// - ISDA 2021 Interest Rate Derivatives Definitions (current contract framework) `docs/REFERENCES.md#isda-2021-definitions`
/// - ISDA 2006 Definitions (legacy transactions) `docs/REFERENCES.md#isda-2006-definitions`
/// - Sadr, A. *Interest Rate Swaps and Their Derivatives*.
///   `docs/REFERENCES.md#sadr-2009-irs`
/// - Bloomberg SWPM screen conventions.
///   `docs/REFERENCES.md#bloomberg-swpm`
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct InterestRateSwap {
    /// Unique identifier for the swap.
    pub id: InstrumentId,
    /// Notional amount for both legs.
    pub notional: Money,
    /// Direction of the swap (Pay or Receive).
    pub side: PayReceive,
    /// Fixed leg specification.
    pub fixed_leg: FixedLegSpec,
    /// Floating leg specification.
    pub float_leg: FloatLegSpec,
    /// Adjust fixed coupon accrual boundaries using the fixed leg's calendar and
    /// business-day convention. Defaults to false (contractual unadjusted accrual);
    /// payment-date adjustment and payment lag are independent.
    #[builder(default)]
    #[serde(default)]
    pub adjust_fixed_accrual_dates: bool,
    /// Adjust floating coupon accrual boundaries using the floating leg's calendar
    /// and business-day convention, for term and overnight coupons alike. Defaults
    /// to false; reset lag is applied to the resulting accrual start.
    #[builder(default)]
    #[serde(default)]
    pub adjust_float_accrual_dates: bool,
    /// Optional OTC margin specification for VM/IM.
    ///
    /// When present, enables margin calculation using SIMM or schedule-based
    /// methodologies. For cleared swaps, specify clearing house in
    /// `OtcMarginSpec::cleared()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_spec: Option<OtcMarginSpec>,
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

finstack_quant_valuations_core::validate_on_deserialize!(InterestRateSwap);

/// Parameters for constructing a vanilla IRS from market conventions.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConventionSwapParams {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Notional principal amount; its currency is the payment currency.
    pub notional: Money,
    /// `pay` or `receive` the fixed leg.
    pub side: PayReceive,
    /// Fixed coupon rate (as a decimal, e.g. 0.03 = 3%).
    pub fixed_rate: f64,
    /// Effective (start) date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Maturity (end) date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Rate index identifier used to resolve conventions (e.g. `"USD-SOFR"`).
    pub index_id: IndexId,
    /// Discount curve identifier.
    pub discount_curve_id: CurveId,
    /// Forward projection curve identifier.
    pub forward_curve_id: CurveId,
}

fn last_scheduled_payment(
    params: finstack_quant_cashflows::builder::BuildPeriodsParams<'_>,
) -> finstack_quant_core::Result<Option<Date>> {
    Ok(finstack_quant_cashflows::builder::build_periods(params)?
        .iter()
        .map(|period| period.payment_date)
        .max())
}

impl InterestRateSwap {
    pub(super) fn last_float_payment_date(&self) -> finstack_quant_core::Result<Option<Date>> {
        let float = self.resolved_float_leg()?;
        last_scheduled_payment(float.schedule_params(
            float.calendar_or_weekends(),
            None,
            self.adjust_float_accrual_dates,
        ))
    }

    pub(super) fn last_contractual_payment_date(
        &self,
    ) -> finstack_quant_core::Result<Option<Date>> {
        let fixed = self.resolved_fixed_leg()?;
        let last_fixed =
            last_scheduled_payment(fixed.schedule_params(self.adjust_fixed_accrual_dates))?;
        Ok(last_fixed.max(self.last_float_payment_date()?))
    }
    /// Create an IRS from market conventions resolved via `ConventionRegistry`.
    ///
    /// The registered index supplies each leg's day count, frequency, calendars,
    /// lags, business-day convention and stub. The convention adjusts both legs'
    /// accrual dates after the contractual coupon grid is generated. Coupons
    /// roll at month end when the index's swap market does so, the start is the
    /// last business day of its month and the maturity is a calendar month end.
    ///
    /// # Arguments
    ///
    /// - `params` - Swap notional and currency, pay/receive direction, decimal
    ///   fixed rate, contractual dates, rate index, and discount and projection curve IDs.
    pub fn from_conventions(params: ConventionSwapParams) -> finstack_quant_core::Result<Self> {
        let ConventionSwapParams {
            id,
            notional,
            side,
            fixed_rate,
            start_date: start,
            maturity: end,
            index_id,
            discount_curve_id,
            forward_curve_id,
        } = params;
        let registry = ConventionRegistry::try_global().map_err(|_| {
            finstack_quant_core::Error::Validation("ConventionRegistry not initialized.".into())
        })?;
        let conv = registry.require_rate_index(&index_id)?;
        let compounding = overnight_conventions::compounding_from_conventions(conv)?;
        let calendar_id: Option<CalendarId> = Some(conv.market_calendar_id.clone().into());
        // The unadjusted maturity anchors the coupon grid, so it must be a
        // calendar month end. The start may already be adjusted.
        let end_of_month = end == end.end_of_month() && conv.rolls_at_month_end(start)?;

        let swap = Self::builder()
            .id(id)
            .notional(notional)
            .side(side)
            .adjust_fixed_accrual_dates(true)
            .adjust_float_accrual_dates(true)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: discount_curve_id.clone(),
                rate: finstack_quant_core::decimal::f64_to_decimal(fixed_rate)?,
                frequency: conv.default_fixed_leg_frequency,
                day_count: conv.default_fixed_leg_day_count,
                business_day_convention: conv.market_business_day_convention,
                calendar_id: calendar_id.clone(),
                stub: conv.swap_stub,
                start,
                end,
                payment_lag_days: conv.default_payment_lag_days,
                end_of_month,
            })
            .float_leg(FloatLegSpec {
                discount_curve_id,
                index_id,
                forward_curve_id,
                spread_bp: Decimal::ZERO,
                frequency: conv.default_payment_frequency,
                day_count: conv.day_count,
                business_day_convention: conv.market_business_day_convention,
                calendar_id,
                stub: conv.swap_stub,
                reset_lag_days: conv.default_reset_lag_days,
                fixing_calendar_id: Some(conv.fixing_calendar_id.clone().into()),
                start,
                end,
                compounding,
                payment_lag_days: conv.default_payment_lag_days,
                end_of_month,
            })
            .build()?;

        swap.validate()?;
        Ok(swap)
    }
}

/// Minimum notional threshold for numerical stability.
///
/// Notionals below this threshold may cause numerical issues in pricing
/// due to floating-point precision limits.
const NOTIONAL_EPSILON: f64 = 1e-6;

/// Maximum allowed rate magnitude for validation.
///
/// Rates with absolute value exceeding this threshold are considered
/// non-physical and rejected. This corresponds to ±10000% rates which
/// are far beyond any reasonable market scenario.
const MAX_RATE_MAGNITUDE: f64 = 100.0;

/// Resolve a swap fixed leg, applying convention defaults for sentinel values.
///
/// A negative lag (e.g. `payment_lag_days < 0`) is a sentinel meaning "use the
/// default of the float leg's rate index". Returns `Err` if a sentinel is present
/// and the registry cannot provide a default, rather than leaving the sentinel to
/// produce incorrect payment dates. The contractual roll flag is preserved.
///
/// # Arguments
///
/// * `fixed` - Fixed leg as specified on the instrument.
/// * `index_id` - Contractual rate index whose conventions supply the fixed-leg defaults.
/// * `owner` - Instrument label prefixing error messages (e.g. `IRS 'X'`).
pub(crate) fn resolve_fixed_leg(
    fixed: &FixedLegSpec,
    index_id: &IndexId,
    owner: &dyn std::fmt::Display,
) -> finstack_quant_core::Result<FixedLegSpec> {
    let mut fixed = fixed.clone();
    // Hit the convention registry only when a sentinel (`< 0`) actually needs
    // resolution. Calibration calls this repeatedly on the hot path, and the common
    // case (lags resolved at construction time) should not pay for a registry lookup
    // and `RateIndexConventions` clone.
    if fixed.payment_lag_days < 0 {
        let conv =
            overnight_conventions::rate_index_conventions(index_id.as_str())?.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "{owner}: fixed-leg payment_lag_days sentinel {} requires resolution \
                 but rate index '{index_id}' is not registered in the convention registry",
                    fixed.payment_lag_days
                ))
            })?;
        fixed.payment_lag_days = conv.default_payment_lag_days;
    }
    Ok(fixed)
}

/// Resolve a swap float leg, applying convention defaults for sentinel values.
///
/// Negative `reset_lag_days` / `payment_lag_days` are sentinels resolved from the
/// leg's own rate index; see [`resolve_fixed_leg`] for the error rules.
///
/// # Arguments
///
/// * `float` - Float leg as specified on the instrument.
/// * `owner` - Instrument label prefixing error messages (e.g. `IRS 'X'`).
pub(crate) fn resolve_float_leg(
    float: &FloatLegSpec,
    owner: &dyn std::fmt::Display,
) -> finstack_quant_core::Result<FloatLegSpec> {
    let mut float = float.clone();
    if float.reset_lag_days < 0 || float.payment_lag_days < 0 {
        let conv = overnight_conventions::rate_index_conventions(float.index_id.as_str())?
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "{owner}: float-leg sentinel(s) (reset_lag={}, payment_lag={}) require \
                 resolution but rate index '{}' is not registered in the convention registry",
                    float.reset_lag_days, float.payment_lag_days, float.index_id
                ))
            })?;
        if float.reset_lag_days < 0 {
            float.reset_lag_days = conv.default_reset_lag_days;
        }
        if float.payment_lag_days < 0 {
            float.payment_lag_days = conv.default_payment_lag_days;
        }
    }
    Ok(float)
}

impl InterestRateSwap {
    /// Fixed leg with convention defaults applied; see [`resolve_fixed_leg`].
    pub(crate) fn resolved_fixed_leg(&self) -> finstack_quant_core::Result<FixedLegSpec> {
        resolve_fixed_leg(
            &self.fixed_leg,
            &self.float_leg.index_id,
            &format_args!("IRS '{}'", self.id),
        )
    }

    /// Float leg with convention defaults applied; see [`resolve_float_leg`].
    pub(crate) fn resolved_float_leg(&self) -> finstack_quant_core::Result<FloatLegSpec> {
        resolve_float_leg(&self.float_leg, &format_args!("IRS '{}'", self.id))
    }

    /// Validate swap parameters for market-standard compliance.
    ///
    /// Checks:
    /// - Date ranges: `end > start` for both legs
    /// - Notional: must be positive (> NOTIONAL_EPSILON)
    /// - Fixed rate: must be within reasonable bounds
    /// - Leg consistency: start/end dates should match between legs
    ///
    /// # Errors
    ///
    /// Returns a validation error with a descriptive message if any
    /// parameter is invalid.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_valuations_rates::irs::InterestRateSwap;
    ///
    /// let swap = InterestRateSwap::example()?;
    /// swap.validate()?; // Passes for valid swap
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        // Validate finiteness early to avoid NaN poisoning and panics in downstream code.
        // Decimal values are always finite (no NaN/Infinity), so we just check they're valid
        // by verifying they can be converted to f64 for magnitude checks

        // Reset lag is a positive business-day offset subtracted from the accrual start to obtain
        // the reset/fixing date. Market convention "T-2" is represented as reset_lag_days = 2,
        // meaning fixing_date = accrual_start - 2 business days.
        // Small negative values (e.g., -1) are allowed as sentinels for "use convention default".
        // Guard only against absurd magnitudes that indicate unit mistakes.
        if self.float_leg.reset_lag_days.abs() > 31 {
            return Err(finstack_quant_core::Error::Validation(
                "Invalid floating reset lag: absolute value too large (expected a small number of business days)."
                    .into(),
            ));
        }
        // Payment delay validation: large negative values are rejected (likely unit mistakes).
        // Small negative values (e.g., -1) are allowed as sentinels for "use convention default".
        // Zero and positive values are explicit delays.
        if self.fixed_leg.payment_lag_days < -31 || self.float_leg.payment_lag_days < -31 {
            return Err(finstack_quant_core::Error::Validation(
                "Invalid payment delay: value too negative (use small negative like -1 for convention default)."
                    .into(),
            ));
        }
        overnight_conventions::reject_simple_overnight(
            self.float_leg.index_id.as_str(),
            &self.float_leg.compounding,
        )?;
        if let FloatingLegCompounding::CompoundedWithObservationShift { shift_days } =
            self.float_leg.compounding
            && shift_days > 31
        {
            return Err(finstack_quant_core::Error::Validation(
                "Invalid observation shift days: too large.".into(),
            ));
        }
        if let FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } =
            self.float_leg.compounding
            && cutoff_days > 31
        {
            return Err(finstack_quant_core::Error::Validation(
                "Invalid rate cut-off days: too large.".into(),
            ));
        }

        validation::require_with(self.fixed_leg.end > self.fixed_leg.start, || {
            format!(
                "Invalid fixed leg date range: end ({}) must be after start ({})",
                self.fixed_leg.end, self.fixed_leg.start
            )
        })?;

        validation::require_with(self.float_leg.end > self.float_leg.start, || {
            format!(
                "Invalid floating leg date range: end ({}) must be after start ({})",
                self.float_leg.end, self.float_leg.start
            )
        })?;

        // Only single-curve (CSA OIS) discounting is supported: both legs must
        // use the same discount curve. Dual-curve discounting is not implemented.
        if self.float_leg.discount_curve_id != self.fixed_leg.discount_curve_id {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Dual-curve discounting is not supported: fixed leg discount curve '{}' \
                 differs from floating leg discount curve '{}'. \
                 Use the same CSA OIS curve for both legs.",
                self.fixed_leg.discount_curve_id, self.float_leg.discount_curve_id
            )));
        }

        validation::require_with(self.notional.amount() > NOTIONAL_EPSILON, || {
            format!(
                "Invalid notional: {} must be positive (> {:.0e}). \
                 Negative notional is semantically ambiguous; use PayReceive to control direction.",
                self.notional.amount(),
                NOTIONAL_EPSILON
            )
        })?;

        // Validate fixed rate is within reasonable bounds
        let rate_f64 = self.fixed_leg.rate.as_f64();
        crate::rate_validation::validate_rate_magnitude(
            rate_f64,
            MAX_RATE_MAGNITUDE,
            "fixed rate",
            100.0,
            "%",
            "This may indicate a units error (rate should be decimal, e.g., 0.05 for 5%).",
        )?;

        // Warn-level check: legs should typically have matching date ranges
        if self.fixed_leg.start != self.float_leg.start || self.fixed_leg.end != self.float_leg.end
        {
            tracing::warn!(
                swap_id = %self.id,
                "IRS legs have mismatched date ranges: fixed ({} to {}), float ({} to {}). \
                 This may be intentional for complex structures.",
                self.fixed_leg.start, self.fixed_leg.end, self.float_leg.start, self.float_leg.end
            );
        }

        Ok(())
    }

    /// Create a canonical USD 5Y IRS for testing and documentation.
    ///
    /// Returns a 5-year pay-fixed USD swap with conventional historical
    /// term-index terms:
    /// - **Fixed leg:** Semi-annual, 30/360, Modified Following
    /// - **Float leg:** Quarterly, ACT/360, Modified Following
    /// - **Reset lag:** T-2
    /// - **Calendar:** USNY
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

        let start = Date::from_calendar_date(2024, time::Month::January, 2).map_err(|e| {
            finstack_quant_core::Error::Validation(format!("Invalid example start date: {}", e))
        })?;
        let end = Date::from_calendar_date(2029, time::Month::January, 2).map_err(|e| {
            finstack_quant_core::Error::Validation(format!("Invalid example end date: {}", e))
        })?;

        let swap = Self::builder()
            .id(InstrumentId::new("IRS-5Y-USD-STD"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                rate: Decimal::new(4, 2),
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: CurveId::new("USD-OIS"),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: CurveId::new("USD-SOFR-3M"),
                spread_bp: Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                reset_lag_days: 2,
                fixing_calendar_id: Some("usny".into()),
                start,
                end,
                compounding: Default::default(),
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()?;

        swap.validate()?;
        Ok(swap)
    }
}

// Explicit trait implementations for modern instrument style
// Attributable implementation is provided by the impl_instrument! macro

impl finstack_quant_valuations_core::instruments::Instrument for InterestRateSwap {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.fixed_leg.discount_curve_id)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Irs,
        crate::RATES
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::irs::pricer::compute_pv(self, curves, as_of)
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        crate::irs::pricer::compute_pv_raw(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            crate::irs::pricer::compute_pv_raw(self, curves, as_of)?,
            self.notional.currency(),
        ))
    }

    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        Some(self)
    }

    fn last_payment_date(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Option<finstack_quant_core::dates::Date>> {
        self.last_contractual_payment_date()
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.fixed_leg.end)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.fixed_leg.discount_curve_id.clone());
        deps.add_discount_curve(self.float_leg.discount_curve_id.clone());
        if !self.is_single_curve_ois() {
            deps.add_forward_curve(self.float_leg.forward_curve_id.clone());
        }
        deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
            self.float_leg.index_id.as_str(),
        ));
        Ok(deps)
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for InterestRateSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let schedule = crate::irs::cashflow::full_signed_schedule_with_curves_as_of(
            self,
            Some(curves),
            Some(as_of),
        )?;
        Ok(schedule.with_representation(
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_names_missing_required_field_and_builder() {
        // Failure mode: a bare "Invalid input data" told the caller neither
        // which builder nor which field was missing.
        let example = InterestRateSwap::example().expect("example swap");
        let err = InterestRateSwap::builder()
            .id(InstrumentId::new("IRS-MISSING-FLOAT"))
            .notional(example.notional)
            .side(PayReceive::Pay)
            .fixed_leg(example.fixed_leg.clone())
            .build()
            .expect_err("missing float leg must fail");
        let message = err.to_string();
        assert!(
            message.contains("InterestRateSwapBuilder") && message.contains("'float_leg'"),
            "error must name builder and field: {message}"
        );

        let err = InterestRateSwap::builder()
            .notional(example.notional)
            .build()
            .expect_err("missing id must fail");
        assert!(
            err.to_string().contains("'id'"),
            "first missing field is named: {err}"
        );
    }

    #[test]
    fn validate_fixed_rate_magnitude_has_inclusive_limits() {
        let mut swap = InterestRateSwap::example().expect("example swap");
        // The decimal rate limit is ±100 (±10,000%). Step one basis point outside it.
        let limit = Decimal::from(100);
        let beyond = limit + Decimal::new(1, 4);
        for (boundary, outside) in [(limit, beyond), (-limit, -beyond)] {
            swap.fixed_leg.rate = boundary;
            assert!(swap.validate().is_ok(), "rejected endpoint {boundary}");

            swap.fixed_leg.rate = outside;
            let err = swap.validate().expect_err("rate exceeds the limit by 1bp");
            assert!(err.to_string().contains("fixed rate"), "{outside}: {err}");
        }
    }

    #[test]
    fn canonical_dependencies_preserve_curve_roles_and_fixings() {
        let swap = InterestRateSwap::example().expect("example swap");
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&swap)
                .expect("dependencies");

        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            &[
                swap.fixed_leg.discount_curve_id.clone(),
                swap.float_leg.discount_curve_id.clone(),
            ][..deps.curves.discount_curves.len()]
        );
        assert_eq!(
            deps.curves.forward_curves.as_slice(),
            std::slice::from_ref(&swap.float_leg.forward_curve_id)
        );
        assert_eq!(
            deps.series_ids,
            vec![finstack_quant_core::market_data::fixings::fixing_series_id(
                swap.float_leg.index_id.as_str()
            )]
        );
    }

    #[test]
    fn validate_rejects_extreme_fixed_rate_without_silent_default() {
        let mut swap = InterestRateSwap::example().expect("example swap");
        swap.fixed_leg.rate = Decimal::MAX;

        let err = swap
            .validate()
            .expect_err("extreme fixed rate should be rejected");
        let message = err.to_string();
        assert!(
            message.contains("fixed rate") && message.contains("exceeds maximum allowed magnitude"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn builder_rejects_invalid_swap_economics() {
        let mut swap = InterestRateSwap::example().expect("example swap");
        swap.fixed_leg.rate = Decimal::MAX;

        let error = InterestRateSwap::builder()
            .id(swap.id)
            .notional(swap.notional)
            .side(swap.side)
            .fixed_leg(swap.fixed_leg)
            .float_leg(swap.float_leg)
            .attributes(swap.attributes)
            .build()
            .expect_err("an extreme fixed rate must fail at the builder boundary");

        assert!(error.to_string().contains("fixed rate"));
    }

    #[test]
    fn validate_allows_small_negative_as_convention_sentinel() {
        // Small negative values (like -1) are allowed as sentinels for "use convention default"
        let mut swap = InterestRateSwap::example().expect("example swap");
        swap.fixed_leg.payment_lag_days = -1;
        assert!(
            swap.validate().is_ok(),
            "small negative payment delay (-1) should be allowed as convention sentinel"
        );
    }

    #[test]
    fn validate_rejects_large_negative_payment_delay() {
        // Large negative values are rejected as likely unit mistakes
        let mut swap = InterestRateSwap::example().expect("example swap");
        swap.fixed_leg.payment_lag_days = -100;
        assert!(
            swap.validate().is_err(),
            "large negative payment delay must be rejected"
        );
    }

    #[test]
    fn from_conventions_uses_overnight_rfr_compounding() {
        let swap = InterestRateSwap::from_conventions(ConventionSwapParams {
            id: InstrumentId::new("USD-SOFR-OIS-SWAP-5Y"),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            fixed_rate: 0.04,
            start_date: Date::from_calendar_date(2025, time::Month::January, 13).expect("start"),
            maturity: Date::from_calendar_date(2030, time::Month::January, 13).expect("end"),
            index_id: IndexId::new("USD-SOFR-OIS"),
            discount_curve_id: CurveId::new("USD-OIS"),
            forward_curve_id: CurveId::new("USD-SOFR-OIS"),
        })
        .expect("OIS swap from conventions");

        assert!(
            !matches!(swap.float_leg.compounding, FloatingLegCompounding::Simple),
            "overnight RFR swaps must not silently default to simple compounding"
        );
        // Payments follow the New York calendar. SOFR is not published on every
        // New York business day: Good Friday 2026 is one exception.
        assert_eq!(swap.fixed_leg.calendar_id.as_deref(), Some("usny"));
        assert_eq!(swap.float_leg.calendar_id.as_deref(), Some("usny"));
        assert_eq!(swap.float_leg.fixing_calendar_id.as_deref(), Some("sofr"));
    }

    /// February 28, 2025 is the last New York business day of its month, so the
    /// SOFR swap market keeps the coupons of this swap at month end.
    #[test]
    fn from_conventions_rolls_a_month_end_swap_at_month_end() {
        let params = ConventionSwapParams {
            id: "USD-SOFR-MONTH-END".into(),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            fixed_rate: 0.04,
            start_date: time::macros::date!(2025 - 02 - 28),
            maturity: time::macros::date!(2030 - 02 - 28),
            index_id: "USD-SOFR-OIS".into(),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
        };
        let accrual_ends = |params| {
            let swap = InterestRateSwap::from_conventions(params).expect("swap");
            finstack_quant_cashflows::builder::build_periods(
                swap.fixed_leg
                    .schedule_params(swap.adjust_fixed_accrual_dates),
            )
            .expect("periods")
            .iter()
            .map(|period| period.accrual_end)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            accrual_ends(params.clone()),
            [
                time::macros::date!(2026 - 02 - 27),
                time::macros::date!(2027 - 02 - 26),
                time::macros::date!(2028 - 02 - 29),
                time::macros::date!(2029 - 02 - 28),
                time::macros::date!(2030 - 02 - 28),
            ]
        );
        // Any other maturity anchors the grid on its own day, including a last
        // business day that is not the last calendar day.
        assert_eq!(
            accrual_ends(ConventionSwapParams {
                maturity: time::macros::date!(2027 - 02 - 16),
                ..params.clone()
            }),
            [
                time::macros::date!(2026 - 02 - 17),
                time::macros::date!(2027 - 02 - 16),
            ]
        );
        assert_eq!(
            accrual_ends(ConventionSwapParams {
                start_date: time::macros::date!(2026 - 01 - 30),
                maturity: time::macros::date!(2027 - 01 - 29),
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: "USD-SOFR-3M".into(),
                ..params
            }),
            [
                time::macros::date!(2026 - 07 - 29),
                time::macros::date!(2027 - 01 - 29),
            ]
        );
    }

    #[test]
    fn single_curve_ois_does_not_require_a_forward_curve_dependency() {
        let swap = InterestRateSwap::from_conventions(ConventionSwapParams {
            id: InstrumentId::new("USD-SOFR-OIS-SINGLE-CURVE"),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            side: PayReceive::Pay,
            fixed_rate: 0.04,
            start_date: Date::from_calendar_date(2025, time::Month::January, 13).expect("start"),
            maturity: Date::from_calendar_date(2030, time::Month::January, 13).expect("end"),
            index_id: "USD-SOFR-OIS".into(),
            discount_curve_id: "USD-SOFR-OIS".into(),
            forward_curve_id: "USD-SOFR-OIS".into(),
        })
        .expect("single-curve OIS");
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&swap)
                .expect("dependencies");
        assert!(deps.curves.forward_curves.is_empty());
        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            &[CurveId::new("USD-SOFR-OIS")]
        );
    }

    #[test]
    fn validate_rejects_simple_compounding_on_overnight_index() {
        let mut swap = InterestRateSwap::example().expect("example swap");
        swap.float_leg.index_id = "USD-SOFR-OIS".into();
        swap.float_leg.forward_curve_id = CurveId::new("USD-SOFR-OIS");
        swap.float_leg.compounding = FloatingLegCompounding::Simple;
        let err = swap
            .validate()
            .expect_err("hand-built OIS with Simple must fail");
        assert!(
            format!("{err}").contains("Overnight RFR"),
            "expected overnight/Simple rejection, got {err}"
        );
    }
}
