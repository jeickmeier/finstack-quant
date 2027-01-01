//! Fixed-income index total-return swap contract.

use crate::IndexUnderlyingParams;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::{
    Result,
    currency::Currency,
    dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor},
    market_data::context::MarketContext,
    money::Money,
    types::InstrumentId,
};
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use finstack_quant_valuations_core::instruments::{FinancingLegSpec, PayReceive, TrsScheduleSpec};
use finstack_quant_valuations_core::metrics::{MetricId, MetricRegistry, ShockBasis};
use rust_decimal::Decimal;

/// Fixed-income index total-return swap priced with a carry analytic.
///
/// For each wholly future scheduled period, the total-return leg uses
/// `exp(y × accrual_fraction) - 1`, where `y` is an annual continuously
/// compounded decimal yield and the accrual fraction uses the schedule day
/// count. Both legs are discounted with `financing.discount_curve_id`; the
/// financing leg projects `financing.forward_curve_id` plus `spread_bp`.
/// Receive-total-return value is `PV(total return) - PV(financing)`;
/// pay-total-return value reverses that sign.
///
/// Index duration DV01 and CS01 measure the economic exposure of the
/// reference position using independent rate and credit spread durations.
/// CS01 requires `underlying.spread_duration_id`. A receiver loses
/// `notional × spread duration × 0.0001` for a one basis point widening
/// when spread duration is positive. Both are first-order index risks,
/// separate from the carry model and the financing leg's curve sensitivity.
///
/// # Model limitations
///
/// This deterministic carry analytic omits roll-down, underlying rate/spread
/// mark-to-market, stochastic credit, constituent decomposition, early
/// termination, and bespoke fees. The period in progress on the valuation
/// date is valued from the live index level (`underlying.index_id`) against
/// its historical reset level, then carried at the index yield to period end; a period
/// that has ended but is not yet paid uses the exact historical start and end
/// levels from `fixing_series_id`. Missing historical endpoints are errors.
/// Cashflow-schedule APIs
/// return projected or fixed net payments using the same calculations as
/// [`Self::pv_total_return_leg`] and [`Self::pv_financing_leg`] for projected
/// leg values.
///
/// # Construction
///
/// ```
/// use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
/// use finstack_quant_core::{
///     currency::Currency, dates::DayCount, money::Money, types::InstrumentId,
/// };
/// use finstack_quant_cashflows::builder::{ScheduleParams};
/// use finstack_quant_valuations_core::instruments::{FinancingLegSpec, PayReceive};
/// use finstack_quant_valuations_fixed_income::IndexUnderlyingParams;
/// use finstack_quant_core::types::Attributes;
/// use finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap;
/// use finstack_quant_valuations_core::instruments::TrsScheduleSpec;
/// use rust_decimal::Decimal;
/// use time::macros::date;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let trs = FiIndexTotalReturnSwap::builder()
///     .id(InstrumentId::new("CORP-TRS"))
///     .notional(Money::from((10_000_000_i64, Currency::USD)))
///     .underlying(
///         IndexUnderlyingParams::new("US-CORP", Currency::USD)
///             .with_yield_id("US-CORP-YIELD")
///             .with_duration_id("US-CORP-DURATION")
///             .with_spread_duration_id("US-CORP-SPREAD-DURATION"),
///     )
///     .financing_leg(FinancingLegSpec::new(
///         "USD-OIS",
///         "USD-SOFR-3M",
///         "USD-SOFR-3M",
///         2,
///         Decimal::from(35),
///         DayCount::Act360,
///         finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
///     ))
///     .schedule(TrsScheduleSpec::from_params(
///         date!(2026 - 01 - 02),
///         date!(2027 - 01 - 02),
///         ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
///             frequency: Tenor::quarterly(),
///             day_count: DayCount::Act360,
///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
///             calendar_id: Some("weekends_only".into()),
///             stub: StubKind::ShortFront,
///             grid: finstack_quant_core::dates::GridMode::Natural,
///             payment_lag_days: 0,
///             adjust_accrual_dates: false,
///         }).expect("valid schedule conventions"),
///     ))
///     .side(PayReceive::Receive)
///     .initial_level_opt(None)
///     .attributes(Attributes::new())
///     .build()?;
/// assert_eq!(trs.notional.currency(), Currency::USD);
/// # Ok(())
/// # }
/// ```
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct FiIndexTotalReturnSwap {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Notional amount for the swap.
    pub notional: Money,
    /// Reference index, currency, carry yield, rate duration and optional credit spread duration.
    pub underlying: IndexUnderlyingParams,
    /// Financing leg specification (curves, spread, day count).
    pub financing_leg: FinancingLegSpec,
    /// Schedule specification (reset and payment dates, and frequency).
    ///
    /// A reset on a weekend or holiday of the schedule's calendar moves to the
    /// next business day, even when the financing accruals are unadjusted
    /// (`adjust_accrual_dates` false), so index levels are read on dates the
    /// index publishes.
    pub schedule: TrsScheduleSpec,
    /// Trade side: `receive` receives the total-return leg and pays financing;
    /// `pay` pays the total return and receives financing.
    pub side: PayReceive,
    /// Index level at the first contractual reset, in the
    /// index's own units.
    ///
    /// Used only at inception when no fixing series is supplied; the
    /// realized return to date is `index_level / initial_level`. Subsequent resets require `fixing_series_id`. Must be positive and finite when set.
    pub initial_level: Option<f64>,
    /// Market time-series identifier containing positive total-return index levels
    /// on contractual reset dates, including the final one. A reset on a non-business
    /// day of the schedule's calendar is read on the next business day. Historical
    /// endpoints require exact observations; no yield-based history is inferred.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixing_series_id: Option<String>,
    /// Optional OTC margin specification for VM/IM.
    ///
    /// Fixed income index TRS use duration-based margin calculations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_spec: Option<OtcMarginSpec>,
    /// Optional market scalar identifier for an authorized variation-margin (VM) mark.
    ///
    /// Carry-only PV omits underlying index mark-to-market and cannot be selected
    /// automatically for VM (Rec 16 §5). Supply an authorized VM mark in the
    /// market context (in the swap's currency or unitless currency amount) via
    /// this identifier to enable [`finstack_quant_margin::Marginable::mtm_for_vm`] on live trades.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vm_mark_id: Option<String>,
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
    /// Opening index levels carried across reset boundaries for a held-market horizon roll.
    #[serde(skip)]
    #[builder(skip)]
    pub(crate) theta_fixings: Vec<(Date, f64)>,
}

finstack_quant_valuations_core::validate_on_deserialize!(FiIndexTotalReturnSwap);

impl FiIndexTotalReturnSwap {
    /// Resolve the supplied index duration used by both risk metrics and margin.
    ///
    /// # Arguments
    ///
    /// * `market` - Market containing `underlying.duration_id` as a finite
    ///   unitless duration in years. No default duration is inferred.
    pub(crate) fn index_duration(&self, market: &MarketContext) -> Result<f64> {
        let id = self.underlying.duration_id.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FI TRS duration risk requires duration_id and a supplied or calculated index duration".into(),
            )
        })?;
        let duration = finstack_quant_valuations_core::instruments::pricing::market_inputs::get_unitless_scalar_strict(
            market,
            id.as_str(),
            "FI TRS index duration",
        )?;
        if !duration.is_finite() || duration < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Index duration '{id}' must be finite and non-negative, got {duration}"
            )));
        }

        Ok(duration)
    }

    /// Validate the economic contract before pricing or host-language dispatch.
    pub fn validate(&self) -> Result<()> {
        let context = format!("FI index TRS '{}'", self.id.as_str());
        if !self.notional.amount().is_finite() || self.notional.amount() < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} notional must be non-negative and finite"
            )));
        }
        if self.notional.currency() != self.underlying.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} notional currency must match the underlying base currency"
            )));
        }
        self.underlying.validate(&context)?;
        self.financing_leg.validate(&context)?;
        self.schedule.validate(&context)?;
        if let Some(level) = self.initial_level
            && (!level.is_finite() || level <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} initial_level must be positive and finite"
            )));
        }
        Ok(())
    }

    /// Create a canonical example fixed income index TRS (USD Corporate Index, 1Y).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use time::macros::date;
        let underlying = IndexUnderlyingParams::new("US-CORP-INDEX", Currency::USD)
            .with_yield_id("US-CORP-YIELD")
            .with_duration_id("US-CORP-DURATION")
            .with_spread_duration_id("US-CORP-SPREAD-DURATION");
        let financing = FinancingLegSpec::new(
            "USD-OIS",
            "USD-SOFR-3M",
            "USD-SOFR-3M",
            2,
            Decimal::from(100),
            DayCount::Act360,
            finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        );
        let sched = TrsScheduleSpec::from_params(
            date!(2024 - 01 - 01),
            date!(2025 - 01 - 01),
            ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })?,
        );
        Self::builder()
            .id(InstrumentId::new("TRS-US-CORP-1Y"))
            .notional(Money::from((5_000_000_i64, Currency::USD)))
            .underlying(underlying)
            .financing_leg(financing)
            .schedule(sched)
            .side(PayReceive::Receive)
            .initial_level_opt(None)
            .attributes(Attributes::new())
            .build()
    }

    /// Calculates the present value of the total return leg.
    ///
    /// # Arguments
    /// * `market` — Market context containing curves and market data
    /// * `as_of` — Date that selects remaining return periods and anchors discounting
    ///
    /// # Returns
    /// Present value of the total return leg in the instrument's currency.
    pub fn pv_total_return_leg(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.validate()?;
        crate::fi_trs::pricer::pv_total_return_leg(self, market, as_of)
    }

    /// Calculates the present value of the financing leg.
    ///
    /// # Arguments
    /// * `market` — Market context containing curves and market data
    /// * `as_of` — Date that selects remaining financing periods and anchors discounting
    ///
    /// # Returns
    /// Present value of the financing leg in the instrument's currency.
    pub fn pv_financing_leg(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        self.validate()?;
        use finstack_quant_valuations_core::instruments::TrsEngine;
        TrsEngine::pv_financing_leg(
            &self.financing_leg,
            &self.schedule,
            self.notional,
            market,
            as_of,
            finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(self),
        )
    }

    /// Calculates the financing annuity for par spread calculation.
    ///
    /// # Arguments
    /// * `market` — Market context containing curves and market data
    /// * `as_of` — Date that selects remaining financing periods and anchors discounting
    ///
    /// # Returns
    /// Financing annuity (sum of discounted year fractions × notional).
    pub fn financing_annuity(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        self.validate()?;
        use finstack_quant_valuations_core::instruments::TrsEngine;
        TrsEngine::financing_annuity(
            &self.financing_leg,
            &self.schedule,
            self.notional,
            market,
            as_of,
            finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(self),
        )
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for FiIndexTotalReturnSwap {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.financing_leg.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::FiIndexTotalReturnSwap,
        crate::FIXED_INCOME
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn credit_spread_basis(&self, _id: &MetricId) -> ShockBasis {
        ShockBasis::IndexSpreadDuration
    }

    fn applicable_metrics(&self, menu: &[MetricId], registry: &MetricRegistry) -> Vec<MetricId> {
        let mut metrics = registry.applicable_subset(menu, self.key());
        if self.underlying.spread_duration_id.is_none() {
            metrics.retain(|metric| metric.base_str() != MetricId::Cs01.as_str());
        }
        metrics
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.financing_leg.discount_curve_id.clone());
        deps.add_forward_curve(self.financing_leg.forward_curve_id.clone());
        if let Some(yield_id) = &self.underlying.yield_id {
            deps.add_market_scalar_id(yield_id);
        }
        if let Some(duration_id) = &self.underlying.duration_id {
            deps.add_market_scalar_id(duration_id);
        }
        if let Some(spread_duration_id) = &self.underlying.spread_duration_id {
            deps.add_market_scalar_id(spread_duration_id);
        }
        if let Some(id) = &self.fixing_series_id {
            deps.add_series_id(id);
        }
        if let Some(id) = &self.vm_mark_id {
            deps.add_market_scalar_id(id);
        }
        if self.initial_level.is_some() || self.fixing_series_id.is_some() {
            // Seasoned trades read the live index level for the period in progress.
            deps.add_market_scalar_id(self.underlying.index_id.as_str());
        }
        Ok(deps)
    }

    fn base_value(&self, curves: &MarketContext, as_of: Date) -> Result<Money> {
        self.validate()?;
        let total_return_pv = self.pv_total_return_leg(curves, as_of)?;

        let financing_pv = self.pv_financing_leg(curves, as_of)?;

        // Net PV depends on side
        let net_pv = match self.side {
            PayReceive::Receive => total_return_pv.checked_sub(financing_pv)?,
            PayReceive::Pay => financing_pv.checked_sub(total_return_pv)?,
        };

        Ok(net_pv)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        let raw = crate::fi_trs::pricer::base_value_raw(self, curves, as_of)?;
        Ok((raw, self.notional.currency()))
    }

    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        Some(self)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        // Index exposure ends at the final reset, after its move to a business day.
        self.schedule.reset_date_for(self.schedule.end).ok()
    }

    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        let series = match self.fixing_series_id.as_deref() {
            Some(id) => match market.get_series(id) {
                Ok(series) => Some(series),
                Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NotFound { .. },
                )) => None,
                Err(err) => return Err(err),
            },
            None => None,
        };
        let resets = self.schedule.reset_dates()?;
        let first_reset = resets.first().copied();
        let crossed = resets.into_iter().filter(|&date| {
            date >= as_of
                && date <= rolled_date
                && !(Some(date) == first_reset && self.initial_level.is_some())
                && (date > as_of || series.is_none_or(|s| s.get_value_exact(date).is_err()))
        });
        let mut theta_fixings = self.theta_fixings.clone();
        let changed = hold_observations(&mut theta_fixings, crossed, as_of, |_| {
            crate::fi_trs::pricer::extract_index_level(self, market)
        })?;
        Ok(changed.then(|| {
            Box::new(Self {
                theta_fixings,
                ..self.clone()
            }) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for FiIndexTotalReturnSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        let (ret_flows, fin_flows, projected_fixings) =
            super::pricer::leg_cashflows(self, context, as_of)?;
        let mut flows = Vec::with_capacity(ret_flows.len() + fin_flows.len());
        // Emit index-return settlements outside coupon/principal kinds (Rec 16 §6)
        // and keep the financing leg separate with its own CFKind.
        for (date, amount) in ret_flows {
            flows.push(
                CashFlowParams::new(date, None, amount, CFKind::DerivativeSettlement, 0.0, None)
                    .build()?,
            );
        }
        for (date, amount) in fin_flows {
            flows.push(
                CashFlowParams::new(date, None, amount, CFKind::Floating, 0.0, None).build()?,
            );
        }
        flows.sort_by_key(|cf| cf.get_date());
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta {
                representation:
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                projected_fixings,
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )
    }
}
