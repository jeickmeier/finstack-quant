//! Equity total-return swap contract.

use crate::EquityUnderlyingParams;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::{
    Result,
    currency::Currency,
    dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor},
    market_data::context::MarketContext,
    money::Money,
    types::{InstrumentId, PriceId},
};
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing::observations::hold_observations;
use finstack_quant_valuations_core::instruments::{FinancingLegSpec, PayReceive, TrsScheduleSpec};
use rust_decimal::Decimal;
use time::macros::date;

/// Settlement timing for manufactured discrete dividends on an equity TRS.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TrsDividendSettlement {
    /// Settle on the supplied dividend date, matching standard manufactured
    /// dividend pass-through economics.
    OnDividendDate,
    /// Defer the dividend to the reset period's contractual payment date.
    AtPeriodEnd,
}

/// Equity total-return swap exchanging price and net dividend return against
/// floating-rate financing plus a contractual spread.
///
/// Seasoned trades require the observed level at the current period start in
/// `past_fixings`, except that `initial_level` may anchor the first period.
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
/// use finstack_quant_valuations_equity::EquityUnderlyingParams;
/// use finstack_quant_core::types::Attributes;
/// use finstack_quant_valuations_equity::equity_trs::{EquityTotalReturnSwap, TrsDividendSettlement};
/// use finstack_quant_valuations_core::instruments::TrsScheduleSpec;
/// use rust_decimal::Decimal;
/// use time::macros::date;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let trs = EquityTotalReturnSwap::builder()
///     .id(InstrumentId::new("SPX-TRS"))
///     .notional(Money::from((10_000_000_i64, Currency::USD)))
///     .underlying(
///         EquityUnderlyingParams::new("SPX", "SPX-SPOT", Currency::USD)
///             .with_div_yield_id("SPX-DIV"),
///     )
///     .financing_leg(FinancingLegSpec::new(
///         "USD-OIS",
///         "USD-SOFR-3M",
///         "USD-SOFR-3M",
///         2,
///         Decimal::from(50),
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
///     .dividend_settlement(TrsDividendSettlement::OnDividendDate)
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
pub struct EquityTotalReturnSwap {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Notional amount for the swap.
    pub notional: Money,
    /// Underlying equity parameters (spot ID, dividend yield, contract size).
    pub underlying: EquityUnderlyingParams,
    /// Financing leg specification (curves, spread, day count).
    pub financing_leg: FinancingLegSpec,
    /// Schedule specification (reset and payment dates, and frequency).
    ///
    /// A reset on a weekend or holiday of the schedule's calendar moves to the
    /// next trading day, even when the financing accruals are unadjusted
    /// (`adjust_accrual_dates` false). Name the underlying's exchange calendar,
    /// for example `nyse` or `nyse+usny`.
    pub schedule: TrsScheduleSpec,
    /// Trade side: `receive` receives the total-return leg and pays financing;
    /// `pay` pays the total return and receives financing.
    pub side: PayReceive,
    /// Optional struck first-period start level, agreed at trade.
    ///
    /// Pricing uses this for the first period when no matching entry exists
    /// in `past_fixings`, whether that period is in progress or still forward
    /// starting: a struck first period returns the forward level at its end
    /// over this level, so PV and `delta` move with spot before the start.
    /// Later periods start at their own reset levels. When omitted, a first
    /// period that has not started (or starts on the valuation date) prices
    /// as fully future (spot cancels from its return), so PV and `delta` do
    /// not move with spot until the start level is recorded; it is never
    /// defaulted to the live spot.
    pub initial_level: Option<f64>,
    /// Observed underlying levels at contractual reset dates.
    ///
    /// Each entry carries the date after the move to the next trading day
    /// (Tuesday 18 February 2025 for a boundary on Saturday the 15th before
    /// Presidents' Day), and dates must lie between the first and last reset.
    /// Provide `(reset_date, level)` for each reset on or before the
    /// valuation date that is needed by an unpaid return period. This includes
    /// the final reset when payment lag leaves its cashflow outstanding.
    /// The first reset may use `initial_level`; a reset equal to `as_of`
    /// may use live spot. Pricing errors when any other required fixing is
    /// unavailable.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub past_fixings: Vec<(Date, f64)>,
    /// Optional OTC margin specification for VM/IM.
    ///
    /// Equity TRS use SIMM equity bucket for margin calculation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_spec: Option<OtcMarginSpec>,
    /// Dividend withholding tax rate for net return calculation.
    ///
    /// Specifies the fraction of dividends withheld for tax (e.g., 0.15 for 15% withholding).
    /// When set to 0.0 (default), the TRS passes through 100% of dividends (gross return).
    /// When set to a positive value, the dividend return component is reduced:
    /// ```text
    /// net_dividend_return = gross_dividend_return × (1 - dividend_tax_rate)
    /// ```
    ///
    /// # Market Context
    ///
    /// Withholding tax varies by jurisdiction and investor domicile:
    /// - US qualified dividends: typically 0% for domestic investors
    /// - US non-qualified: up to 30% for foreign investors (varies by treaty)
    /// - European: varies by country (15-30% typical)
    #[serde(default)]
    #[builder(default)]
    pub dividend_tax_rate: f64,
    /// Settlement timing for explicit manufactured dividends.
    ///
    /// This field is mandatory because dividend-date and period-end settlement
    /// differ by the funding carry between the two dates.
    pub dividend_settlement: TrsDividendSettlement,
    /// Optional explicit discrete cash dividend events for the underlying.
    ///
    /// Mutually exclusive with `underlying.div_yield_id`: validation rejects
    /// setting both simultaneously.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[builder(default)]
    pub discrete_dividends: Vec<finstack_quant_core::market_data::dividends::DividendEvent>,
    /// Optional separate equity carry curve ID (defaults to `financing_leg.discount_curve_id` when unset).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry_curve_id: Option<finstack_quant_core::types::CurveId>,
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

finstack_quant_valuations_core::validate_on_deserialize!(EquityTotalReturnSwap);

impl EquityTotalReturnSwap {
    /// Create a canonical example equity TRS for testing and documentation.
    ///
    /// Returns a 1-year SPX total return swap with quarterly resets.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("TRS-SPX-1Y"))
            .notional(Money::from((5_000_000_i64, Currency::USD)))
            .underlying(EquityUnderlyingParams {
                ticker: "SPX".to_string(),
                spot_id: "SPX-SPOT".into(),
                div_yield_id: Some(PriceId::new("SPX-DIV")),
                currency: Currency::USD,
            })
            .financing_leg(FinancingLegSpec::new(
                "USD-OIS",
                "USD-SOFR-3M",
                "USD-SOFR-3M",
                2,
                Decimal::from(75),
                DayCount::Act360,
                finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            ))
            .schedule(TrsScheduleSpec::from_params(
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
            ))
            .side(PayReceive::Receive)
            .dividend_settlement(TrsDividendSettlement::OnDividendDate)
            .initial_level_opt(None)
            .attributes(Attributes::new())
            .build()
    }

    /// Validates the equity TRS configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `notional.amount()` is non-finite
    /// - `dividend_tax_rate` is non-finite or outside `[0.0, 1.0]`
    /// - `dividend_tax_rate > 0` but no dividend source is set
    ///   (neither `underlying.div_yield_id` nor `discrete_dividends`)
    /// - `discrete_dividends` contains a non-finite or negative amount, or
    ///   non-strictly-increasing ex-dates
    pub fn validate(&self) -> Result<()> {
        let context = format!("Equity TRS '{}'", self.id.as_str());
        if !self.notional.amount().is_finite() || self.notional.amount() < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "EquityTRS notional amount must be non-negative and finite".into(),
            ));
        }
        if self.notional.currency() != self.underlying.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} notional currency must match the underlying currency"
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
        if !self.dividend_tax_rate.is_finite() || !(0.0..=1.0).contains(&self.dividend_tax_rate) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTRS '{}' dividend_tax_rate must be in [0.0, 1.0], got {}",
                self.id.as_str(),
                self.dividend_tax_rate
            )));
        }
        if self.dividend_tax_rate > 0.0
            && self.underlying.div_yield_id.is_none()
            && self.discrete_dividends.is_empty()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTRS '{}' has dividend_tax_rate={:.2}% but no div_yield_id is set. \
                 Set underlying.div_yield_id to enable dividend return calculation, \
                 provide discrete_dividends, or set dividend_tax_rate to 0.0 if dividends are not applicable.",
                self.id.as_str(),
                self.dividend_tax_rate * 100.0
            )));
        }
        crate::underlying::validate_dividend_events(
            &self.discrete_dividends,
            self.underlying.currency,
            &format!("EquityTRS '{}'", self.id.as_str()),
        )?;
        if self.underlying.div_yield_id.is_some() && !self.discrete_dividends.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTRS '{}' cannot combine continuous underlying.div_yield_id with discrete_dividends; elect exactly one carry mode",
                self.id.as_str()
            )));
        }
        crate::past_fixings::validate_positive_fixings(
            &format_args!("EquityTRS '{}'", self.id.as_str()),
            &self.past_fixings,
        )?;
        let first_reset = self.schedule.reset_date_for(self.schedule.start)?;
        let last_reset = self.schedule.reset_date_for(self.schedule.end)?;
        for (d, _) in &self.past_fixings {
            if *d < first_reset || *d > last_reset {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityTRS '{}' past fixing date {} must lie between the first and last \
                     reset dates [{}, {}]",
                    self.id.as_str(),
                    d,
                    first_reset,
                    last_reset
                )));
            }
        }
        for window in self.past_fixings.windows(2) {
            if window[0].0 >= window[1].0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityTRS '{}' past fixing dates must be strictly increasing",
                    self.id.as_str()
                )));
            }
        }
        Ok(())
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
        crate::equity_trs::pricer::pv_total_return_leg(self, market, as_of)
    }

    /// Calculates the present value of the financing leg.
    ///
    /// Delegates to [`TrsEngine::pv_financing_leg`](finstack_quant_valuations_core::instruments::TrsEngine)
    /// — the same engine the par-spread and annuity metrics use — so
    /// `financing.compounding` (term-rate vs SOFR-style overnight-compounded)
    /// is honored and the reported par spread reprices `base_value` to ~0.
    /// (The former cashflow-builder path hard-coded a simple term-rate
    /// projection, silently ignoring `FinancingLegSpec.compounding` and drifting
    /// from the metrics engine.)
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

impl finstack_quant_valuations_core::instruments::Instrument for EquityTotalReturnSwap {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.financing_leg.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::EquityTotalReturnSwap,
        crate::EQUITY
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
        deps.add_discount_curve(self.financing_leg.discount_curve_id.clone());
        if let Some(carry_curve_id) = &self.carry_curve_id {
            deps.add_discount_curve(carry_curve_id.clone());
        }
        deps.add_forward_curve(self.financing_leg.forward_curve_id.clone());
        deps.add_market_scalar_id(self.underlying.spot_id.as_str());
        if let Some(dividend_yield) = &self.underlying.div_yield_id {
            deps.add_market_scalar_id(dividend_yield.as_str());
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
        self.validate()?;
        let total_return_pv =
            crate::equity_trs::pricer::pv_total_return_leg_raw(self, curves, as_of)?;
        let financing_pv = finstack_quant_valuations_core::instruments::TrsEngine::pv_financing_leg_raw(
            &self.financing_leg,
            &self.schedule,
            self.notional,
            curves,
            as_of,
            finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(self),
        )?;
        let raw = match self.side {
            PayReceive::Receive => total_return_pv - financing_pv,
            PayReceive::Pay => financing_pv - total_return_pv,
        };
        Ok((raw, self.notional.currency()))
    }

    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        Some(self)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        // Equity exposure ends at the final reset, after its move to a trading day.
        self.schedule.reset_date_for(self.schedule.end).ok()
    }

    /// A reset the roll passes is observed at the spot theta holds fixed, so
    /// the rolled trade has the period-start level a seasoned trade needs.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        let resets = self.schedule.reset_dates()?;
        let first_reset = resets.first().copied();
        let crossed = resets.into_iter().filter(|date| {
            *date >= as_of
                && *date < rolled_date
                && !(Some(*date) == first_reset && self.initial_level.is_some())
        });
        let mut past_fixings = self.past_fixings.clone();
        let changed = hold_observations(&mut past_fixings, crossed, as_of, |_| {
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(&self.underlying.spot_id)?,
                self.underlying.currency,
            )
        })?;
        Ok(changed.then(|| {
            Box::new(Self {
                past_fixings,
                ..self.clone()
            }) as Box<dyn finstack_quant_valuations_core::instruments::Instrument>
        }))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for EquityTotalReturnSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    /// Net dated flows of both legs, from the same engine as pricing: the
    /// total-return leg, the financing leg under its `compounding`, signed by
    /// `side`. The financing-index fixings they project ride in the schedule
    /// metadata, so a horizon roll (theta) can hold crossed resets.
    fn raw_cashflow_schedule(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let (flows, projected_fixings) =
            crate::equity_trs::pricer::net_cashflows(self, context, as_of)?;
        finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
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

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod validation_tests {
    use super::*;

    fn base() -> EquityTotalReturnSwap {
        EquityTotalReturnSwap::example().expect("example builds")
    }

    #[test]
    fn final_reset_fixing_is_part_of_the_contract() {
        let mut trs = base();
        trs.past_fixings = vec![(trs.schedule.end, 110.0)];
        trs.validate().expect("final fixing is valid until payment");
        assert_eq!(
            crate::past_fixings::fixing_on(&trs.past_fixings, trs.schedule.end).expect("unique"),
            Some(110.0)
        );
        trs.past_fixings[0].0 = trs.schedule.end.next_day().expect("next day");
        assert!(trs.validate().is_err());
    }

    #[test]
    fn validate_accepts_default_example() {
        let trs = base();
        assert!(trs.validate().is_ok());
    }

    #[test]
    fn canonical_dependencies_preserve_financing_roles_and_underlying() {
        let trs = base();
        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&trs)
                .expect("dependencies");

        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            std::slice::from_ref(&trs.financing_leg.discount_curve_id)
        );
        assert_eq!(
            deps.curves.forward_curves.as_slice(),
            std::slice::from_ref(&trs.financing_leg.forward_curve_id)
        );
        let mut expected_spots = vec![trs.underlying.spot_id.as_str().to_string()];
        expected_spots.extend(
            trs.underlying
                .div_yield_id
                .iter()
                .map(|id| id.as_str().to_string()),
        );
        assert_eq!(deps.market_scalar_ids, expected_spots);
        assert!(deps.series_ids.is_empty());
    }

    #[test]
    fn validate_rejects_negative_dividend_tax_rate() {
        let mut trs = base();
        trs.dividend_tax_rate = -0.01;
        let err = trs.validate().expect_err("negative tax rate");
        assert!(err.to_string().contains("dividend_tax_rate"));
    }

    #[test]
    fn validate_rejects_dividend_tax_rate_above_one() {
        let mut trs = base();
        trs.dividend_tax_rate = 1.5;
        let err = trs.validate().expect_err("> 1.0 tax rate");
        assert!(err.to_string().contains("dividend_tax_rate"));
    }

    #[test]
    fn validate_rejects_non_finite_dividend_tax_rate() {
        let mut trs = base();
        trs.dividend_tax_rate = f64::NAN;
        let err = trs.validate().expect_err("NaN tax rate");
        assert!(err.to_string().contains("dividend_tax_rate"));
    }

    #[test]
    fn validate_rejects_unsorted_discrete_dividends() {
        let mut trs = base();
        trs.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date!(2024 - 06 - 15),
                date!(2024 - 06 - 15),
                finstack_quant_core::money::Money::new(
                    1.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-1",
                date!(2024 - 03 - 15),
                date!(2024 - 03 - 15),
                finstack_quant_core::money::Money::new(
                    1.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        let err = trs.validate().expect_err("unsorted dividends");
        assert!(err.to_string().contains("ascending (ex_date, event_id)"));
    }

    #[test]
    fn validate_rejects_negative_dividend_amount() {
        let err = finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date!(2024 - 06 - 15),
            date!(2024 - 06 - 15),
            finstack_quant_core::money::Money::new(
                -0.5,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect_err("negative dividend");
        assert!(err.to_string().contains("nonnegative"));
    }

    #[test]
    fn builder_rejects_invalid_dividend_tax_rate() {
        // The builder uses `validate` post-build via the macro attribute.
        let bad = EquityTotalReturnSwap::example().map(|mut t| {
            t.dividend_tax_rate = 2.0;
            t
        });
        // The example builds fine; bypassing builder via mutation requires
        // a follow-up validate call to re-check.
        let trs = bad.expect("base example builds");
        assert!(trs.validate().is_err());
    }
}
