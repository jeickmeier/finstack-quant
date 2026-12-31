//! JSON bridge for constructing and validating cashflow schedules.
//!
//! This module is intentionally small and serde-first. It gives bindings a
//! stable string-based surface while preserving the Rust builder and schedule
//! types as the canonical schema.

use crate::builder::{
    CashFlowSchedule, CouponType, FeeSpec, FixedCouponSpec, FloatingCouponSpec, Notional,
    PrepaymentApplicationOrder, PrincipalEventSpec, PrincipalExchange, StepUpCouponSpec,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// A coupon, payment and principal program admitted for schedule construction.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(transparent)]
pub struct CashflowScheduleBuildSpec(CashflowScheduleBuildInput);

/// Instructions checked together by [`CashflowScheduleBuildSpec::new`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(remote = "Self", deny_unknown_fields)]
#[schemars(inline)]
pub struct CashflowScheduleBuildInput {
    /// Principal amount and amortization behavior.
    pub notional: Notional,
    /// Contract issue date.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Contract maturity date.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Coupon instructions, applied in order through the canonical builder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coupon_program: Vec<CouponLegSpec>,
    /// Payment-split instructions, applied after coupon instructions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub payment_program: Vec<PaymentProgramSpec>,
    /// Fee legs to add to the schedule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fees: Vec<FeeSpec>,
    /// Explicit principal events to add after the base principal setup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub principal_events: Vec<PrincipalEventSpec>,
    /// Whether to emit issue funding and maturity redemption notionals.
    pub principal_exchange: PrincipalExchange,
    /// Policy controlling how unscheduled prepayments reduce future scheduled
    /// amortization installments. Defaults to [`PrepaymentApplicationOrder::InverseOrder`].
    #[serde(
        default,
        skip_serializing_if = "PrepaymentApplicationOrder::is_inverse_order"
    )]
    pub prepayment_application_order: PrepaymentApplicationOrder,
    /// Valuation date separating realized fixings from forward projections; a floating
    /// coupon needs it here or as the `build` argument.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_optional")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub as_of: Option<Date>,
}

/// One canonical coupon-program instruction.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CouponLegSpec {
    /// Full-horizon fixed coupon leg.
    Fixed {
        /// Canonical fixed coupon specification.
        spec: FixedCouponSpec,
    },
    /// Full-horizon floating coupon leg.
    Floating {
        /// Canonical floating coupon specification.
        spec: FloatingCouponSpec,
    },
    /// Full-horizon fixed step-up coupon leg.
    StepUp {
        /// Canonical step-up coupon specification.
        spec: StepUpCouponSpec,
    },
    /// Fixed coupon over an explicit half-open date window.
    FixedWindow {
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Inclusive window start.
        start: Date,
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Exclusive window end.
        end: Date,
        /// Fixed coupon specification for the window.
        spec: FixedCouponSpec,
    },
    /// Floating coupon over an explicit half-open date window.
    FloatingWindow {
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Inclusive window start.
        start: Date,
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Exclusive window end.
        end: Date,
        /// Floating coupon specification for the window.
        spec: FloatingCouponSpec,
    },
    /// Fixed coupons followed by floating coupons at `switch`.
    FixedToFloat {
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Date on which the floating leg begins.
        switch: Date,
        /// Fixed coupon rate, settlement type, and schedule before the switch.
        fixed: FixedCouponSpec,
        /// Floating coupon specification after the switch.
        floating: FloatingCouponSpec,
    },
    /// Floating coupons whose margin changes on dated, effective-from steps.
    FloatingMarginProgram {
        /// Margin steps in strictly increasing date order; each spread applies
        /// from its date until the next step (the last one to maturity).
        steps: Vec<MarginStepSpec>,
        /// Base floating specification; its `spread_bp` applies from issue
        /// until the first step.
        base: FloatingCouponSpec,
    },
}

/// A dated floating-margin step, effective from its date.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarginStepSpec {
    /// Effective-from date: the new spread applies to coupon periods from
    /// this date until the next step.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub from_date: Date,
    /// Floating margin over the index from `from_date`, in basis points
    /// (`250` = 2.50%); replaces the base `spread_bp`.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub spread_bp: Decimal,
}

/// One canonical payment-split instruction.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaymentProgramSpec {
    /// Apply a split over one explicit half-open date window.
    Window {
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Inclusive window start.
        start: Date,
        #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        /// Exclusive window end.
        end: Date,
        /// Settlement behavior active in the window.
        split: CouponType,
    },
    /// Apply consecutive payment splits up to exclusive end dates. The remaining
    /// periods inherit the base coupon split.
    Program {
        /// Dated settlement steps in strictly increasing order.
        steps: Vec<PaymentStepSpec>,
    },
}

/// A dated payment-split step.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaymentStepSpec {
    /// Exclusive end of the interval receiving this split.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub until: Date,
    /// Settlement behavior active up to this exclusive date.
    pub split: CouponType,
}

/// JSON-friendly dated flow item.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatedFlowJson {
    /// Flow date.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Dated amount.
    pub amount: Money,
}

impl From<(Date, Money)> for DatedFlowJson {
    fn from((date, amount): (Date, Money)) -> Self {
        Self { date, amount }
    }
}

impl From<DatedFlowJson> for (Date, Money) {
    fn from(flow: DatedFlowJson) -> Self {
        (flow.date, flow.amount)
    }
}

impl CashflowScheduleBuildSpec {
    /// Validate the complete program without querying market observations.
    ///
    /// # Arguments
    ///
    /// * `input` - Dated principal, coupon, payment and fee instructions with a
    ///   contractual issue-to-maturity horizon. Floating programs may supply
    ///   the observation cutoff here or when building the projected schedule.
    pub fn new(input: CashflowScheduleBuildInput) -> Result<Self> {
        input.builder()?.compile_plan()?;
        Ok(Self(input))
    }

    /// Borrow the admitted instructions, including the contractual dates.
    pub fn get_input(&self) -> &CashflowScheduleBuildInput {
        &self.0
    }

    /// Build a canonical cashflow schedule with an optional valuation cutoff date.
    ///
    /// This applies the same builder pipeline used by Rust callers: principal
    /// setup, amortization, fixed coupons, floating coupons, fees, principal
    /// events, validation, and deterministic sorting. Resolves
    /// the explicit `as_of` before the stored cutoff to separate realized historical fixings from
    /// forward projections.
    ///
    /// # Arguments
    ///
    /// * `market` - Optional market context providing forward curves and
    ///   `FIXING:{index_id}` series for floating coupons. Fixed-rate schedules
    ///   can pass `None`.
    /// * `as_of` - Valuation date overriding the stored cutoff; a floating coupon
    ///   needs one of the two. Resets before it require historical fixings; on
    ///   the date itself published fixings take precedence over projection.
    ///
    /// # Returns
    ///
    /// Fully materialized [`CashFlowSchedule`] with canonical metadata and
    /// sorted cashflows.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a floating coupon has no `market` or
    /// effective valuation date, when the specification is internally
    /// inconsistent, or when schedule compilation or projection fails.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::CashflowScheduleBuildSpec;
    /// use finstack_quant_core::dates::Date;
    /// use time::Month;
    ///
    /// let spec_json = r#"{
    ///   "notional": {
    ///     "initial": { "amount": "1000000", "currency": "USD" },
    ///     "opening_date": "2024-08-31",
    ///     "amort": "none"
    ///   },
    ///   "principal_exchange": "initial_and_final",
    ///   "issue_date": "2024-08-31",
    ///   "maturity": "2025-08-31",
    ///   "coupon_program": [{
    ///     "kind": "fixed",
    ///     "spec": {
    ///       "coupon_type": "cash",
    ///       "rate": "0.06",
    ///       "schedule": {
    ///         "frequency": { "count": 12, "unit": "months" },
    ///         "day_count": "30_360",
    ///         "business_day_convention": "following",
    ///         "calendar_id": "weekends_only",
    ///         "stub": "none",
    ///         "grid": "natural",
    ///         "adjust_accrual_dates": false,
    ///         "payment_lag_days": 0
    ///       }
    ///     }
    ///   }]
    /// }"#;
    ///
    /// let spec: CashflowScheduleBuildSpec = serde_json::from_str(spec_json).expect("valid spec");
    /// let schedule = spec.build(None, None)?;
    /// assert_eq!(
    ///     schedule.get_meta().issue_date,
    ///     Some(Date::from_calendar_date(2024, Month::August, 31).expect("valid date"))
    /// );
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn build(
        &self,
        market: Option<&MarketContext>,
        as_of: Option<Date>,
    ) -> Result<CashFlowSchedule> {
        self.0.builder()?.build(market, as_of.or(self.0.as_of))
    }
}

impl CashflowScheduleBuildInput {
    fn builder(&self) -> Result<crate::builder::CashFlowBuilder> {
        let mut builder = CashFlowSchedule::builder();
        builder
            .principal(
                self.notional.initial,
                self.notional.opening_date,
                self.issue_date,
                self.maturity,
            )?
            .principal_exchange(self.principal_exchange)?
            .amortization(self.notional.amort.clone())?
            .prepayment_application_order(self.prepayment_application_order)?;

        for instruction in &self.coupon_program {
            match instruction {
                CouponLegSpec::Fixed { spec } => {
                    builder.fixed_cf(spec.clone())?;
                }
                CouponLegSpec::Floating { spec } => {
                    builder.floating_cf(spec.clone())?;
                }
                CouponLegSpec::StepUp { spec } => {
                    builder.step_up_cf(spec.clone())?;
                }
                CouponLegSpec::FixedWindow { start, end, spec } => {
                    builder.add_fixed_window(*start, *end, spec.clone())?;
                }
                CouponLegSpec::FloatingWindow { start, end, spec } => {
                    builder.add_floating_window(*start, *end, spec.clone())?;
                }
                CouponLegSpec::FixedToFloat {
                    switch,
                    fixed,
                    floating,
                } => {
                    builder.fixed_to_float(*switch, fixed.clone(), floating.clone())?;
                }
                CouponLegSpec::FloatingMarginProgram { steps, base } => {
                    let mut pairs = Vec::new();
                    crate::builder::reserve(&mut pairs, steps.len())?;
                    pairs.extend(steps.iter().map(|s| (s.from_date, s.spread_bp)));
                    builder.float_margin_steps(&pairs, base.clone())?;
                }
            }
        }
        for instruction in &self.payment_program {
            match instruction {
                PaymentProgramSpec::Window { start, end, split } => {
                    builder.add_payment_window(*start, *end, *split)?;
                }
                PaymentProgramSpec::Program { steps } => {
                    let mut pairs = Vec::new();
                    crate::builder::reserve(&mut pairs, steps.len())?;
                    pairs.extend(steps.iter().map(|s| (s.until, s.split)));
                    builder.payment_splits_until(&pairs)?;
                }
            }
        }
        for spec in &self.fees {
            builder.fee(spec.clone())?;
        }
        for event in &self.principal_events {
            builder.add_principal_event(event.clone())?;
        }

        Ok(builder)
    }
}

impl serde::Serialize for CashflowScheduleBuildSpec {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        CashflowScheduleBuildInput::serialize(&self.0, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for CashflowScheduleBuildSpec {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        Self::new(CashflowScheduleBuildInput::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}
