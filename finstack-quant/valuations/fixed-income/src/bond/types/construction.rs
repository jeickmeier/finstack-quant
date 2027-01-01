//! Bond constructors, factory methods, and schedule building.

use finstack_quant_cashflows::builder::{CashFlowSchedule, CompiledCashFlowPlan};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, StubKind};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
use rust_decimal::Decimal;
use time::macros::date;

use super::CashflowSpec;
use super::definitions::{Bond, BondSettlementConvention, CallPut, CallPutSchedule};
use super::return_floor::ReturnFloorSpec;

#[cfg(test)]
thread_local! {
    pub(crate) static SCHEDULE_COMPILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static SCHEDULE_PROJECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Terms of a floating-rate note built by [`Bond::floating_with_convention`].
///
/// The coupon pays the projected index rate plus `spread_bp`, accrued with
/// `day_count` over periods of `frequency`; settlement, calendar and
/// business-day convention come from the explicitly supplied regional bond
/// convention.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FloatingBondParams {
    /// Unique identifier for the bond.
    pub id: InstrumentId,
    /// Principal amount; its currency is the coupon and redemption currency.
    pub notional: Money,
    /// Forward (projection) curve and rate index of the coupon: a term index
    /// such as `USD-SOFR-3M`, or an overnight index such as `USD-SOFR`. A
    /// registered overnight index accrues daily with the registry's method, day
    /// count and fixing calendar (compounded in arrears, no lookback).
    pub forward_curve_id: CurveId,
    /// Exact spread over the index in basis points (200 = 2%).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub spread_bp: Decimal,
    /// Issue date: start of the first coupon period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Maturity date: end of the last coupon period and redemption date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Coupon payment and reset frequency, e.g. `3M`.
    pub frequency: finstack_quant_core::dates::Tenor,
    /// Accrual day count of the floating coupons, e.g. `act_360`.
    pub day_count: DayCount,
    /// Quote compounding of the z-spread, stated independently of
    /// `frequency` (O6); the regional convention does not supply it.
    pub quote_compounding: Compounding,
    /// Discount curve identifier for pricing.
    pub discount_curve_id: CurveId,
}

impl Bond {
    /// Create a canonical example bond for testing and documentation.
    ///
    /// Returns a 10-year USD Treasury-style bond with realistic parameters.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_cashflows::builder::{
            CouponType, FixedCouponSpec, ScheduleParams, ScheduleParamsInput,
        };
        use finstack_quant_core::dates::{BusinessDayConvention, GridMode, Tenor};

        let cashflow_spec = CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: finstack_quant_core::decimal::f64_to_decimal(0.0425)?,
            schedule: ScheduleParams::new(ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::ActActIsma,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })?,
        });

        Self::builder()
            .id(InstrumentId::new("US912828XG33"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2034 - 01 - 15))
            .cashflow_spec(cashflow_spec)
            .quote_compounding(Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-TREASURY"))
            .settlement_convention(convention_settlement(crate::BondConvention::UsTreasury))
            .build()
    }

    /// Set the coupon-schedule stub convention.
    ///
    /// # Arguments
    ///
    /// * `stub` - Placement and length policy for any irregular coupon period.
    ///
    /// # Returns
    ///
    /// The bond with the coupon schedule configured to use `stub`.
    #[must_use]
    pub fn with_stub(mut self, stub: StubKind) -> Self {
        self.cashflow_spec.schedule_mut().set_stub(stub);
        self
    }

    /// Create a floating-rate bond using a regional settlement and calendar template.
    ///
    /// Coupon frequency, day count, and index remain caller-supplied. The
    /// convention supplies settlement lag, business-day convention, and calendar.
    ///
    /// # Arguments
    ///
    /// * `params` - Identifier, notional, index curve, spread, dates, coupon
    ///   frequency, day count and discount curve of the note.
    /// * `convention` - Regional template for settlement, BDC, and calendar
    ///
    /// # Errors
    ///
    /// Returns an error if the builder fails validation.
    ///
    /// # Example
    /// ```
    /// use finstack_quant_valuations_fixed_income::bond::{Bond, FloatingBondParams};
    /// use finstack_quant_valuations_fixed_income::BondConvention;
    /// use finstack_quant_core::dates::{DayCount, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::types::{CurveId, InstrumentId};
    /// use time::macros::date;
    ///
    /// let frn = Bond::floating_with_convention(
    ///     FloatingBondParams {
    ///         id: InstrumentId::new("FRN-US"),
    ///         notional: Money::from((1_000_000_i64, Currency::USD)),
    ///         forward_curve_id: CurveId::new("USD-SOFR-3M"),
    ///         spread_bp: 125.into(),
    ///         issue_date: date!(2025-01-15),
    ///         maturity: date!(2030-01-15),
    ///         frequency: Tenor::quarterly(),
    ///         quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
    ///         day_count: DayCount::Act360,
    ///         discount_curve_id: CurveId::new("USD-OIS"),
    ///     },
    ///     BondConvention::UsCorporate,
    /// );
    /// # let _ = frn;
    /// ```
    pub fn floating_with_convention(
        params: FloatingBondParams,
        convention: crate::BondConvention,
    ) -> finstack_quant_core::Result<Self> {
        let FloatingBondParams {
            id,
            notional,
            forward_curve_id,
            spread_bp,
            issue_date,
            maturity,
            frequency,
            day_count,
            quote_compounding,
            discount_curve_id,
        } = params;
        let mut cashflow_spec =
            CashflowSpec::floating_spec(forward_curve_id, spread_bp, frequency, day_count, None)?;
        if let CashflowSpec::Floating(spec) = &mut cashflow_spec {
            spec.schedule.update(|input| {
                input.business_day_convention = convention.business_day_convention();
                input.calendar_id = Some(
                    convention
                        .calendar_id()
                        .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                        .into(),
                );
            })?;
        }
        Self::builder()
            .id(id)
            .notional(notional)
            .issue_date(issue_date)
            .maturity(maturity)
            .cashflow_spec(cashflow_spec)
            .quote_compounding(quote_compounding)
            .discount_curve_id(discount_curve_id)
            .settlement_convention(convention_settlement(convention))
            .build()
    }

    /// Create a zero-coupon bond.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique identifier for the bond
    /// * `notional` - Face value of the bond (paid at maturity)
    /// * `issue_date` - Issue date of the bond
    /// * `maturity` - Maturity date of the bond
    /// * `quote_compounding` - Compounding of the bond's z-spread quotes
    ///   (O6); required, never derived from the nominal annual coupon grid.
    /// * `discount_curve_id` - Discount curve identifier for pricing
    ///
    /// # Returns
    ///
    /// A zero-coupon `Bond` with no settlement convention. Use [`Self::builder`]
    /// directly for market-specific settlement rules.
    ///
    /// # Example
    /// ```
    /// use finstack_quant_valuations_fixed_income::bond::Bond;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    /// use time::macros::date;
    ///
    /// let zcb = Bond::zero_coupon(
    ///     "ZCB-001",
    ///     Money::from((1_000_000_i64, Currency::USD)),
    ///     date!(2025-01-15),
    ///     date!(2027-01-15),
    ///     finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
    ///     "USD-OIS",
    /// ).unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if the builder fails validation (e.g., maturity <= issue_date).
    pub fn zero_coupon(
        id: impl Into<InstrumentId>,
        notional: Money,
        issue_date: Date,
        maturity: Date,
        quote_compounding: Compounding,
        discount_curve_id: impl Into<CurveId>,
    ) -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(id.into())
            .notional(notional)
            .issue_date(issue_date)
            .maturity(maturity)
            .cashflow_spec(CashflowSpec::fixed(
                0.0,
                finstack_quant_core::dates::Tenor::annual(),
                DayCount::Act365F,
            )?)
            .quote_compounding(quote_compounding)
            .discount_curve_id(discount_curve_id.into())
            .build()
    }

    /// Crate-internal helper to attach an already-compiled cashflow schedule
    /// onto a cloned bond during repricing/caching without exposing unchecked
    /// public attachment.
    pub(crate) fn with_cached_schedule(mut self, schedule: CashFlowSchedule) -> Self {
        self.custom_cashflows = Some(schedule);
        self
    }

    /// Number of settlement days (e.g., 2 for T+2), or `None` if no convention is set.
    pub fn settlement_days(&self) -> Option<u32> {
        self.settlement_convention
            .as_ref()
            .map(|c| c.settlement_days)
    }

    /// Number of ex-coupon days before coupon date, or `None` if zero/unset.
    pub fn ex_coupon_days(&self) -> Option<u32> {
        self.settlement_convention
            .as_ref()
            .and_then(|c| (c.ex_coupon_days > 0).then_some(c.ex_coupon_days))
    }

    /// Calendar identifier for ex-coupon day counting, or `None` if unset.
    pub fn ex_coupon_calendar_id(&self) -> Option<&str> {
        self.settlement_convention
            .as_ref()
            .and_then(|c| c.ex_coupon_calendar_id.as_deref())
    }

    /// Resolve each original bond coupon's first settlement without entitlement.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Complete payment schedule of this bond. Results follow
    ///   its cash coupons in payment order, or are empty for an all-cum bond.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an unknown calendar or out-of-range offset.
    pub fn first_ex_dates(&self, schedule: &CashFlowSchedule) -> Result<Vec<Option<Date>>> {
        let Some(rule) = self.ex_terms() else {
            return Ok(Vec::new());
        };
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind().is_coupon())
            .map(|flow| rule.first_ex_date(flow.get_date()).map(Some))
            .collect()
    }

    pub(crate) fn ex_terms(&self) -> Option<&BondSettlementConvention> {
        self.settlement_convention
            .as_ref()
            .filter(|terms| terms.ex_coupon_days > 0)
    }

    /// Build the bond's full internal cashflow schedule with kinds.
    ///
    /// This returns the complete `CashFlowSchedule` including all cashflow types
    /// (Fixed, Float, PIK, Amortization, Notional, etc.) and metadata in the
    /// builder's native convention (typically issuer view).
    ///
    /// For floating rate bonds, requires market curves to properly compute floating
    /// coupon amounts (forward rate + discount margin).
    ///
    /// Note: Amortization amounts are stored as POSITIVE values in the schedule.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market snapshot holding any required exact benchmark observations and
    ///   projection curves for coupons with unpublished fixings.
    /// * `as_of` - Valuation date for applying the snapshot's benchmark publication cutoff.
    ///
    /// # Returns
    ///
    /// The complete `CashFlowSchedule` with all cashflow types and metadata.
    ///
    /// # Errors
    ///
    /// Returns `Err` when:
    /// - Market curves are missing (for floating rate bonds)
    /// - Cashflow schedule building fails
    pub(crate) fn full_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        if let Some(custom) = &self.custom_cashflows {
            return Ok(custom.clone());
        }
        Self::project_cashflow_plan(&self.compile_cashflow_plan()?, curves, as_of)
    }

    /// Compile the contractual terms of a bond without a schedule override.
    pub(crate) fn compile_cashflow_plan(&self) -> Result<CompiledCashFlowPlan> {
        let plan =
            self.cashflow_spec
                .compile_plan(self.notional, self.issue_date, self.maturity)?;
        #[cfg(test)]
        SCHEDULE_COMPILES.with(|n| n.set(n.get() + 1));
        Ok(plan)
    }

    /// Project amounts for one scenario using the bond's contractual dates.
    ///
    /// # Arguments
    ///
    /// * `plan` - Contractual dates and amounts compiled from the original bond.
    /// * `curves` - Projection curves and published benchmark fixings for this scenario.
    /// * `as_of` - Observation cutoff for the fixing history.
    pub(crate) fn project_cashflow_plan(
        plan: &CompiledCashFlowPlan,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        #[cfg(test)]
        SCHEDULE_PROJECTIONS.with(|n| n.set(n.get() + 1));
        plan.project_as_of(curves, as_of)
    }

    /// Create an example floating-rate note (FRN) for testing and documentation.
    ///
    /// Returns a 5-year USD SOFR-linked FRN with:
    /// - $1M notional
    /// - SOFR + 150bps spread
    /// - Quarterly payments, Act/360
    /// - 0% index floor
    /// - T-2 reset lag
    pub fn example_floating() -> finstack_quant_core::Result<Self> {
        use finstack_quant_cashflows::builder::{CouponType, FloatingCouponSpec, FloatingRateSpec};
        use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
        use rust_decimal::Decimal;

        let cashflow_spec = CashflowSpec::Floating(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: "USD-SOFR-3M".into(),
                forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
                spread_bp: Decimal::new(150, 0),
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: Some(Decimal::ZERO),
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 2,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: None,
            },
            coupon_type: CouponType::Cash,
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::ShortFront,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?,
        });

        Self::builder()
            .id(InstrumentId::new("FRN-USD-SOFR-5Y"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2029 - 01 - 15))
            .cashflow_spec(cashflow_spec)
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(BondSettlementConvention {
                settlement_days: 2,
                ..Default::default()
            })
            .build()
    }

    /// Create an example callable fixed-rate bond for testing and documentation.
    ///
    /// Returns a 10-year USD corporate bond with:
    /// - $1M notional, 5% semi-annual coupon, 30/360
    /// - Call schedule at years 3, 5, and 7 with declining premiums (103, 101, 100)
    pub fn example_callable() -> finstack_quant_core::Result<Self> {
        let cashflow_spec = CashflowSpec::fixed(
            0.05,
            finstack_quant_core::dates::Tenor::semi_annual(),
            DayCount::Thirty360,
        )?;

        let call_put = CallPutSchedule {
            calls: vec![
                CallPut {
                    start: date!(2027 - 01 - 15),
                    end: date!(2027 - 01 - 15),
                    price_pct_of_par: 103.0,
                    make_whole: None,
                },
                CallPut {
                    start: date!(2029 - 01 - 15),
                    end: date!(2029 - 01 - 15),
                    price_pct_of_par: 101.0,
                    make_whole: None,
                },
                CallPut {
                    start: date!(2031 - 01 - 15),
                    end: date!(2031 - 01 - 15),
                    price_pct_of_par: 100.0,
                    make_whole: None,
                },
            ],
            puts: vec![],
        };

        Self::builder()
            .id(InstrumentId::new("CALLABLE-USD-10Y"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2034 - 01 - 15))
            .cashflow_spec(cashflow_spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .call_put_opt(Some(call_put))
            .settlement_convention(BondSettlementConvention {
                settlement_days: 2,
                ..Default::default()
            })
            .build()
    }

    /// Create an example amortizing fixed-rate bond for testing and documentation.
    ///
    /// Returns a 5-year USD amortizing bond with:
    /// - $1M notional, 4% semi-annual coupon, 30/360
    /// - Linear amortization to a fixed USD 200,000 final balance
    ///   (`AmortizationSpec::LinearTo`), repaid at maturity
    ///
    /// The final balance is an absolute amount, not a fraction of notional:
    /// rebuilding the example with another notional keeps the USD 200,000
    /// balloon (a USD 850,000 notional amortizes USD 650,000). Set a new
    /// `LinearTo` target, or use `PercentOfOriginalPerPeriod`, for a balloon
    /// that scales with notional.
    pub fn example_amortizing() -> finstack_quant_core::Result<Self> {
        use finstack_quant_cashflows::builder::AmortizationSpec;
        use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
        use finstack_quant_core::dates::{BusinessDayConvention, StubKind, Tenor};
        use rust_decimal::Decimal;

        let base = CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::new(4, 2),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::Thirty360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::ShortFront,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?,
        });

        let cashflow_spec = CashflowSpec::Amortizing {
            base: Box::new(base),
            schedule: AmortizationSpec::LinearTo {
                final_notional: Money::from((200_000_i64, Currency::USD)),
            },
        };

        Self::builder()
            .id(InstrumentId::new("AMORT-USD-5Y"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2029 - 01 - 15))
            .cashflow_spec(cashflow_spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(BondSettlementConvention {
                settlement_days: 2,
                ..Default::default()
            })
            .build()
    }
}

// ── Return-floor builder ergonomics ──────────────────────────────────────────

impl Bond {
    /// Attach a guaranteed minimum-return floor (full spec).
    ///
    /// Replaces any previously set `return_floor` on this bond.
    ///
    /// # Arguments
    ///
    /// * `spec` - The [`ReturnFloorSpec`] describing the floor kind, issue_date price,
    ///   and protection window.
    ///
    /// # Returns
    ///
    /// `self` with `return_floor` set to `Some(spec)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_valuations_fixed_income::bond::{Bond, ReturnFloorSpec};
    ///
    /// let bond = Bond::example().unwrap().with_return_floor(ReturnFloorSpec::moic(1.5));
    /// assert!(bond.return_floor.is_some());
    /// ```
    #[must_use]
    pub fn with_return_floor(mut self, spec: ReturnFloorSpec) -> Self {
        self.return_floor = Some(spec);
        self
    }

    /// Attach a Merton Monte Carlo structural credit configuration for `"merton_mc"` pricing.
    ///
    /// # Arguments
    ///
    /// * `config` - [`MertonMcConfig`](crate::MertonMcConfig) specifying the
    ///   structural Merton asset model, recovery rate, PIK schedule, and simulation grid.
    ///
    /// # Returns
    ///
    /// `self` with `merton_mc_config` set.
    #[must_use]
    pub fn with_merton_mc_config(mut self, config: crate::MertonMcConfig) -> Self {
        self.merton_mc_config = Some(Box::new(config));
        self
    }

    /// Shortcut: guarantee a minimum money multiple (MOIC) on early redemption.
    ///
    /// Equivalent to `.with_return_floor(ReturnFloorSpec::moic(multiple))`.
    ///
    /// # Arguments
    ///
    /// * `multiple` - Money-on-money multiple, e.g. `1.25` for 1.25× invested capital.
    ///
    /// # Returns
    ///
    /// `self` with a MOIC return floor set.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_valuations_fixed_income::bond::Bond;
    ///
    /// let bond = Bond::example().unwrap().min_moic(1.25);
    /// assert!(bond.return_floor.is_some());
    /// ```
    #[must_use]
    pub fn min_moic(self, multiple: f64) -> Self {
        self.with_return_floor(ReturnFloorSpec::moic(multiple))
    }

    /// Shortcut: guarantee a minimum XIRR on early redemption.
    ///
    /// Equivalent to `.with_return_floor(ReturnFloorSpec::xirr(rate))`.
    ///
    /// # Arguments
    ///
    /// * `rate` - Target annualized IRR; accepts anything that converts `Into<Rate>`
    ///   (e.g. `Rate::from_percent(12.0).expect("valid rate fixture")`).
    ///
    /// # Returns
    ///
    /// `self` with an XIRR return floor set.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_valuations_fixed_income::bond::Bond;
    /// use finstack_quant_core::types::Rate;
    ///
    /// let bond = Bond::example().unwrap().min_xirr(Rate::from_percent(12.0).expect("valid rate fixture"));
    /// assert!(bond.return_floor.is_some());
    /// ```
    #[must_use]
    pub fn min_xirr(self, rate: impl Into<Rate>) -> Self {
        self.with_return_floor(ReturnFloorSpec::xirr(rate))
    }
}

/// Settlement and ex-coupon terms a bond market convention implies.
fn convention_settlement(convention: crate::BondConvention) -> BondSettlementConvention {
    BondSettlementConvention {
        settlement_days: convention.settlement_days(),
        settlement_calendar_id: match convention {
            crate::BondConvention::UsTreasury | crate::BondConvention::UsAgency => {
                Some("ficc_gsd".into())
            }
            _ => None,
        },
        ex_coupon_days: convention.ex_coupon_days().unwrap_or(0),
        ex_coupon_after_record: convention == crate::BondConvention::UkGilt,
        ex_coupon_calendar_id: convention.calendar_id().map(Into::into),
    }
}

impl BondSettlementConvention {
    pub(crate) fn first_ex_date(&self, payment: Date) -> Result<Date> {
        let out_of_range = || {
            finstack_quant_core::Error::Validation(
                "bond ex-coupon offset is outside the settlement calendar".into(),
            )
        };
        let days = i32::try_from(self.ex_coupon_days).map_err(|_| out_of_range())?;
        if let Some(id) = self.ex_coupon_calendar_id.as_deref() {
            let calendar = finstack_quant_core::dates::calendar_by_id_strict(id)?;
            let cutoff = payment.add_business_days(-days, calendar)?;
            if self.ex_coupon_after_record {
                return cutoff.add_business_days(1, calendar);
            }
            Ok(cutoff)
        } else {
            let cutoff = payment
                .checked_sub(time::Duration::days(i64::from(days)))
                .ok_or_else(out_of_range)?;
            if self.ex_coupon_after_record {
                return cutoff.next_day().ok_or_else(out_of_range);
            }
            Ok(cutoff)
        }
    }

    pub(crate) fn is_detached(&self, payment: Date, settlement: Date) -> Result<bool> {
        Ok(settlement >= self.first_ex_date(payment)? && settlement < payment)
    }
}

#[cfg(test)]
mod return_floor_builder_tests {
    use super::*;
    use crate::bond::types::return_floor::{ReturnFloorKind, ReturnFloorSpec};

    #[test]
    fn min_moic_sets_floor() {
        let bond = Bond::example().unwrap().min_moic(1.25);
        assert!(matches!(
            bond.return_floor.as_ref().map(|s| &s.kind),
            Some(ReturnFloorKind::Moic(m)) if (m - 1.25).abs() < 1e-12
        ));
    }

    #[test]
    fn with_return_floor_sets_full_spec() {
        let spec = ReturnFloorSpec::moic(1.5);
        let bond = Bond::example().unwrap().with_return_floor(spec.clone());
        assert_eq!(bond.return_floor, Some(spec));
    }
}
