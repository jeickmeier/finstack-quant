//! Fluent `CashFlowBuilder` methods: principal and amortization, principal
//! events, coupon, fee, and payment-split legs.
//!
//! This `impl CashFlowBuilder` block accumulates that state on the builder. The build orchestration that
//! consumes that state — validation, compilation, date collection, and
//! projection — lives in [`super::orchestrator`].

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use super::compiler::{CouponSpec, ProgramWindow, WindowBound};
use super::orchestrator::CashFlowBuilder;
use super::specs::{
    AmortizationSpec, CouponType, FeeSpec, FixedCouponSpec, FloatingCouponSpec,
    PrepaymentApplicationOrder, PrincipalEventSpec, PrincipalExchange, StepUpCouponSpec,
};

impl CashFlowBuilder {
    fn record_error(&mut self, error: finstack_quant_core::Error) {
        if self.pending_error.is_none() {
            self.pending_error = Some(error);
        }
    }

    fn push_coupon_program(&mut self, window: ProgramWindow, coupon: CouponSpec) -> &mut Self {
        self.coupon_program.push((window, coupon));
        self
    }

    // Check the entire program before adding any windows. The builder reports
    // the first configuration error when the caller builds the schedule.
    fn valid_step_dates(&mut self, method: &str, dates: impl Iterator<Item = Date>) -> bool {
        if self.pending_error.is_some() {
            return false;
        }
        let mut previous = None;
        for date in dates {
            if let Some(prev) = previous
                && prev >= date
            {
                self.record_error(finstack_quant_core::Error::Validation(format!(
                    "{method} dates must be strictly increasing; found {prev} followed by {date}"
                )));
                return false;
            }
            previous = Some(date);
        }
        true
    }

    fn push_payment_program(&mut self, window: ProgramWindow, split: CouponType) -> &mut Self {
        self.payment_program.push((window, split));
        self
    }

    /// Adds a fixed coupon over the half-open window `[start, end)`.
    ///
    /// `start` and `end` are horizon cut points that regenerate the coupon
    /// dates on each side; see [window boundaries](CashFlowBuilder#window-boundaries).
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn add_fixed_window(&mut self, start: Date, end: Date, spec: FixedCouponSpec) -> &mut Self {
        self.push_coupon_program(
            ProgramWindow::explicit(start, end),
            CouponSpec::Fixed(spec, Vec::new()),
        )
    }

    /// Adds a floating coupon over the half-open window `[start, end)`.
    ///
    /// `start` and `end` are horizon cut points that regenerate the coupon
    /// dates on each side; see [window boundaries](CashFlowBuilder#window-boundaries).
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn add_floating_window(
        &mut self,
        start: Date,
        end: Date,
        spec: FloatingCouponSpec,
    ) -> &mut Self {
        self.push_coupon_program(
            ProgramWindow::explicit(start, end),
            CouponSpec::Float(spec, Vec::new()),
        )
    }

    /// Adds a fixed coupon specification.
    ///
    /// The coupon leg spans the full principal horizon set by
    /// [`principal`](Self::principal). The builder emits fixed, stub, cash,
    /// split, or PIK coupon flows according to the supplied spec and the
    /// schedule conventions inside it.
    ///
    /// # Arguments
    ///
    /// * `spec` - Fixed-rate coupon quote, payment split, and schedule
    ///   conventions.
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    ///
    /// # Errors
    ///
    /// This method may be called before principal dates are set. Schedule
    /// generation, day-count, calendar, and coupon-split errors are returned by
    /// [`build`](Self::build).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, RollRule, ScheduleParams,
    /// };
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    /// let maturity = Date::from_calendar_date(2026, Month::January, 15).expect("valid date");
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
    ///     .fixed_cf(FixedCouponSpec {
    ///         coupon_type: CouponType::Cash,
    ///         rate: dec!(0.05),
    ///         schedule: ScheduleParams {
    ///             frequency: Tenor::semi_annual(),
    ///             day_count: DayCount::Thirty360,
    ///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///             calendar_id: "weekends_only".into(),
    ///             stub: StubKind::ShortFront,
    ///             end_of_month: false,
    ///             payment_lag_days: 0,
    ///             adjust_accrual_dates: false,
    ///             roll_rule: RollRule::None,
    ///         },
    ///     })
    ///     .build(None, None)
    ///     .expect("fixed schedule builds");
    ///
    /// assert!(!schedule.get_flows().is_empty());
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn fixed_cf(&mut self, spec: FixedCouponSpec) -> &mut Self {
        self.push_coupon_program(
            ProgramWindow::full_horizon(),
            CouponSpec::Fixed(spec, Vec::new()),
        )
    }

    /// Adds a floating coupon specification.
    ///
    /// The coupon leg spans the full principal horizon set by
    /// [`principal`](Self::principal). Floating-rate projection is deferred
    /// until [`build`](Self::build), which resolves published observations and
    /// projects pending releases on the configured index curve.
    ///
    /// # Arguments
    ///
    /// * `spec` - Floating-rate index, spread, caps/floors, payment split, and
    ///   schedule conventions.
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    ///
    /// # Errors
    ///
    /// This method may be called before principal dates are set. Floating spec
    /// validation, missing fixings or projection sources, and calendar errors
    /// are reported by the terminal build or project step.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingRateSpec,
    ///     OvernightIndexConstraintApplication, RollRule, ScheduleParams,
    /// };
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::CurveId;
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    /// let maturity = Date::from_calendar_date(2026, Month::January, 15).expect("valid date");
    /// let mut builder = CashFlowSchedule::builder();
    ///
    /// let _ = builder
    ///     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
    ///     .floating_cf(FloatingCouponSpec {
    ///         coupon_type: CouponType::Cash,
    ///         rate_spec: FloatingRateSpec {
    ///             index_id: "USD-SOFR-3M".into(),
    ///             forward_curve_id: CurveId::new("USD-SOFR-3M"),
    ///             spread_bp: dec!(200),
    ///             gearing: dec!(1),
    ///             gearing_includes_spread: true,
    ///             index_floor_bp: Some(dec!(0)),
    ///             all_in_floor_bp: None,
    ///             all_in_cap_bp: None,
    ///             index_cap_bp: None,
    ///             overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
    ///             reset_frequency: Tenor::quarterly(),
    ///             index_tenor: None,
    ///             reset_lag_days: 2,
    ///             fixing_calendar_id: None,
    ///             compounding: None,
    ///             overnight_basis: None,
    ///             index_day_count: None,
    ///         },
    ///         schedule: ScheduleParams {
    ///             frequency: Tenor::quarterly(),
    ///             day_count: DayCount::Act360,
    ///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///             calendar_id: "weekends_only".into(),
    ///             stub: StubKind::ShortFront,
    ///             end_of_month: false,
    ///             payment_lag_days: 0,
    ///             adjust_accrual_dates: false,
    ///             roll_rule: RollRule::None,
    ///         },
    ///     });
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn floating_cf(&mut self, spec: FloatingCouponSpec) -> &mut Self {
        self.push_coupon_program(
            ProgramWindow::full_horizon(),
            CouponSpec::Float(spec, Vec::new()),
        )
    }

    /// Adds a fee specification.
    ///
    /// Fixed fees emit a one-time `Fee` cashflow on their configured date.
    /// Periodic basis-point fees generate a schedule over the principal horizon
    /// and accrue against the configured [`crate::builder::FeeBase`].
    ///
    /// # Arguments
    ///
    /// * `spec` - Fixed or periodic fee specification to add to the schedule.
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    ///
    /// # Errors
    ///
    /// This method does not return errors directly. Missing principal dates,
    /// invalid fee schedules, calendar lookup failures, and currency mismatches
    /// are returned by [`build`](Self::build).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{CashFlowSchedule, FeeBase, FeeSpec};
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    /// let maturity = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    /// let mut builder = CashFlowSchedule::builder();
    ///
    /// let _ = builder
    ///     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
    ///     .fee(FeeSpec::PeriodicBp {
    ///         base: FeeBase::Drawn,
    ///         bp: dec!(25),
    ///         frequency: Tenor::quarterly(),
    ///         day_count: DayCount::Act360,
    ///         business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///         calendar_id: "weekends_only".into(),
    ///         stub: StubKind::None,
    ///         accrual_basis: Default::default(),
    ///     });
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn fee(&mut self, spec: FeeSpec) -> &mut Self {
        self.fees.push(spec);
        self
    }

    /// Adds a payment split over a single date window.
    ///
    /// The lower-level primitive behind [`payment_split_program`](Self::payment_split_program).
    /// Pushes a single payment-program piece covering `[start, end)` and uses
    /// `split` as the coupon settlement type within that window. Subsequent
    /// calls add additional pieces. Windows may be disjoint or nested: where
    /// they nest, the innermost (narrowest) window's split applies whatever the
    /// call order. Identical and partially overlapping windows are rejected by
    /// `build` with a validation error.
    ///
    /// `start` and `end` also cut the coupon horizon, so an off-cycle date
    /// moves the coupon dates around it; see
    /// [window boundaries](CashFlowBuilder#window-boundaries).
    ///
    /// Prefer [`payment_split_program`](Self::payment_split_program) for
    /// PIK-toggle scheduling, which sequences windows from a single
    /// boundary-step list. Use this method only when you need to wire up
    /// non-contiguous or hand-crafted payment windows.
    ///
    /// # Arguments
    ///
    /// * `start` - Inclusive start of the payment window.
    /// * `end` - Exclusive end of the payment window.
    /// * `split` - Coupon settlement type (Cash / PIK / Split) for the window.
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn add_payment_window(&mut self, start: Date, end: Date, split: CouponType) -> &mut Self {
        self.push_payment_program(ProgramWindow::explicit(start, end), split)
    }

    /// Convenience: payment split program with boundary dates (PIK toggle windows).
    ///
    /// Creates a payment profile where the coupon payment type (Cash, PIK, or Split)
    /// changes over time. Common for PIK toggle bonds and mezzanine loans where
    /// the borrower can elect to capitalize interest during specific periods.
    ///
    /// # Arguments
    ///
    /// * `steps` - Boundary dates and payment splits: `&[(end_date, split)]`
    ///
    /// # Example
    ///
    /// ```rust
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{Date, Tenor, DayCount, BusinessDayConvention, StubKind};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, RollRule, ScheduleParams,
    /// };
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let issue = Date::from_calendar_date(2025, Month::January, 1)?;
    /// let maturity = Date::from_calendar_date(2030, Month::January, 1)?;
    ///
    /// // PIK toggle: 100% PIK for first 2 years, 50/50 split for next 2 years, then all cash
    /// let payment_steps = [
    ///     (Date::from_calendar_date(2027, Month::January, 1)?, CouponType::Pik),
    ///     (Date::from_calendar_date(2029, Month::January, 1)?, CouponType::Split {
    ///         cash_fraction: dec!(0.5),
    ///         pik_fraction: dec!(0.5)
    ///     }),
    ///     (maturity, CouponType::Cash),
    /// ];
    ///
    /// let fixed_spec = FixedCouponSpec {
    ///     coupon_type: CouponType::Cash,  // Will be overridden by payment program
    ///     rate: dec!(0.10),  // 10% PIK toggle
    ///     schedule: ScheduleParams {
    ///         frequency: Tenor::semi_annual(),
    ///         day_count: DayCount::Thirty360,
    ///         business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///         calendar_id: "weekends_only".into(),
    ///         stub: StubKind::ShortFront,
    ///         end_of_month: false,
    ///         payment_lag_days: 0,
    ///         adjust_accrual_dates: false,
    ///         roll_rule: RollRule::None,
    ///     },
    /// };
    ///
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(Money::from((25_000_000_i64, Currency::USD)), issue, maturity)
    ///     .fixed_cf(fixed_spec)
    ///     .payment_split_program(&payment_steps)
    ///     .build(None, None)?;
    ///
    /// // Check that PIK flows increase outstanding balance
    /// let outstanding_path = schedule.outstanding_by_date()?;
    /// assert!(outstanding_path.len() > 0);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Notes
    ///
    /// - Each split applies up to (not including) its date; periods after the
    ///   last step inherit the base coupon's payment type
    /// - Steps must be ordered by end date
    /// - Works with both fixed and floating coupons
    /// - Step dates cut the coupon horizon, so an off-cycle date moves the
    ///   coupon dates around it; see
    ///   [window boundaries](CashFlowBuilder#window-boundaries)
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn payment_split_program(&mut self, steps: &[(Date, CouponType)]) -> &mut Self {
        if !self.valid_step_dates("payment_split_program", steps.iter().map(|step| step.0)) {
            return self;
        }
        // Each split ends at its date. The base coupon supplies the trailing split.
        let mut start = WindowBound::Issue;
        for &(date, split) in steps {
            let end = WindowBound::Date(date);
            self.push_payment_program(ProgramWindow { start, end }, split);
            start = end;
        }
        self
    }

    /// Adds a step-up coupon specification.
    ///
    /// A step-up coupon starts at an initial rate and steps to different rates
    /// on specified dates. The compiler translates this into per-period fixed
    /// coupon schedules with the appropriate rate for each period.
    ///
    /// # Arguments
    ///
    /// * `spec` - Step-up coupon definition containing the initial rate, step
    ///   schedule, payment split, and schedule conventions.
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    ///
    /// # Errors
    ///
    /// This method may be called before principal dates are set. Date
    /// generation, calendar lookup, coupon split validation, and day-count
    /// failures are returned by [`build`](Self::build).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, RollRule, ScheduleParams, StepUpCouponSpec,
    /// };
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    /// let step = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
    /// let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("valid date");
    /// let mut builder = CashFlowSchedule::builder();
    ///
    /// let _ = builder
    ///     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
    ///     .step_up_cf(StepUpCouponSpec {
    ///         coupon_type: CouponType::Cash,
    ///         initial_rate: dec!(0.04),
    ///         step_schedule: vec![(step, dec!(0.05))],
    ///         schedule: ScheduleParams {
    ///             frequency: Tenor::semi_annual(),
    ///             day_count: DayCount::Thirty360,
    ///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///             calendar_id: "weekends_only".into(),
    ///             stub: StubKind::ShortFront,
    ///             end_of_month: false,
    ///             payment_lag_days: 0,
    ///             adjust_accrual_dates: false,
    ///             roll_rule: RollRule::None,
    ///         },
    ///     });
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn step_up_cf(&mut self, spec: StepUpCouponSpec) -> &mut Self {
        let base = FixedCouponSpec {
            coupon_type: spec.coupon_type,
            rate: spec.initial_rate,
            schedule: spec.schedule,
        };
        self.push_coupon_program(
            ProgramWindow::full_horizon(),
            CouponSpec::Fixed(base, spec.step_schedule),
        )
    }

    /// Floating coupons on one full-horizon grid whose margin steps by period.
    ///
    /// The floating counterpart of [`step_up_cf`](Self::step_up_cf): each spread
    /// applies from the first coupon period starting on or after its date, and no
    /// coupon date moves. Use [`float_margin_steps`](Self::float_margin_steps)
    /// when a step date must itself start a coupon.
    ///
    /// # Arguments
    ///
    /// * `base_spec` - Floating coupon specification for the whole horizon. Its
    ///   `spread_bp` applies before the first step.
    /// * `spread_steps` - `(effective-from date, spread_bp)` pairs in strictly
    ///   increasing date order. `spread_bp` is the full margin over the index in
    ///   basis points, not an increment.
    ///
    /// # Errors
    ///
    /// Records a validation error, returned by `build`, when step dates are not
    /// strictly increasing.
    pub fn floating_step_cf(
        &mut self,
        base_spec: FloatingCouponSpec,
        spread_steps: Vec<(Date, Decimal)>,
    ) -> &mut Self {
        if !self.valid_step_dates("floating_step_cf", spread_steps.iter().map(|step| step.0)) {
            return self;
        }
        self.push_coupon_program(
            ProgramWindow::full_horizon(),
            CouponSpec::Float(base_spec, spread_steps),
        )
    }

    /// Change how coupons settle, by period, without moving a coupon date.
    ///
    /// Each settlement applies to every coupon leg from the first period starting
    /// on or after its date, and replaces the leg's own `coupon_type` and any
    /// payment window. Use
    /// [`payment_split_program`](Self::payment_split_program) when a date must
    /// itself start a coupon.
    ///
    /// # Arguments
    ///
    /// * `steps` - `(effective-from date, settlement)` pairs in strictly
    ///   increasing date order.
    ///
    /// # Errors
    ///
    /// Records a validation error, returned by `build`, when step dates are not
    /// strictly increasing.
    pub fn coupon_type_steps(&mut self, steps: Vec<(Date, CouponType)>) -> &mut Self {
        if self.valid_step_dates("coupon_type_steps", steps.iter().map(|step| step.0)) {
            self.coupon_type_steps = steps;
        }
        self
    }

    /// Floating coupons whose margin changes on dated, effective-from steps.
    ///
    /// `base_spec.rate_spec.spread_bp` applies from issue until the first
    /// step; each step's spread applies from its date until the next step, and
    /// the last one runs to maturity. Each date starts a coupon window, so an
    /// off-cycle step date regenerates the coupon dates on both sides of it
    /// rather than splitting only the enclosing accrual period; see
    /// [window boundaries](CashFlowBuilder#window-boundaries). A step dated
    /// on the issue date replaces the base spread from issue; one dated on
    /// maturity never applies.
    ///
    /// # Arguments
    ///
    /// * `steps` - `(effective-from date, spread_bp)` pairs in strictly
    ///   increasing date order. `spread_bp` is the margin over the index in
    ///   basis points (`250` = 2.50%) and replaces the base spread; it is not
    ///   an increment.
    /// * `base_spec` - Floating coupon specification (index, gearing,
    ///   floors/caps, schedule and settlement split) shared by every window;
    ///   its `spread_bp` is the margin before the first step.
    ///
    /// # Errors
    ///
    /// Records a validation error, returned by `build`, when step dates are
    /// not strictly increasing. Dates outside `[issue, maturity]` fail at
    /// `build` as out-of-horizon coupon windows.
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding,
    ///     FloatingRateSpec, RollRule, ScheduleParams,
    /// };
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::CurveId;
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    /// let step = Date::from_calendar_date(2026, Month::January, 15).expect("valid date");
    /// let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid date");
    /// let base = FloatingCouponSpec {
    ///     coupon_type: CouponType::Cash,
    ///     rate_spec: FloatingRateSpec {
    ///         index_id: "USD-SOFR".into(),
    ///         forward_curve_id: CurveId::new("USD-SOFR"),
    ///         spread_bp: dec!(100),
    ///         gearing: dec!(1),
    ///         gearing_includes_spread: true,
    ///         index_floor_bp: None,
    ///         all_in_cap_bp: None,
    ///         all_in_floor_bp: None,
    ///         index_cap_bp: None,
    ///         overnight_index_constraints: Default::default(),
    ///         reset_frequency: Tenor::quarterly(),
    ///         index_tenor: None,
    ///         reset_lag_days: 0,
    ///         fixing_calendar_id: None,
    ///         compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
    ///         overnight_basis: None,
    ///         index_day_count: None,
    ///     },
    ///     schedule: ScheduleParams {
    ///         frequency: Tenor::quarterly(),
    ///         day_count: DayCount::Act360,
    ///         business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///         calendar_id: "weekends_only".into(),
    ///         stub: StubKind::ShortFront,
    ///         end_of_month: false,
    ///         payment_lag_days: 0,
    ///         adjust_accrual_dates: false,
    ///         roll_rule: RollRule::None,
    ///     },
    /// };
    /// let mut builder = CashFlowSchedule::builder();
    /// // SOFR + 100 bp in year one, SOFR + 250 bp from 2026-01-15.
    /// let _ = builder
    ///     .principal(Money::new(1_000_000.0, Currency::USD).expect("valid money"), issue, maturity)
    ///     .float_margin_steps(&[(step, dec!(250))], base);
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn float_margin_steps(
        &mut self,
        steps: &[(Date, Decimal)],
        mut base_spec: FloatingCouponSpec,
    ) -> &mut Self {
        if !self.valid_step_dates("float_margin_steps", steps.iter().map(|step| step.0)) {
            return self;
        }
        // Each new spread starts at its date. Move the last spec into the final window.
        let mut start = WindowBound::Issue;
        for &(date, spread_bp) in steps {
            let end = WindowBound::Date(date);
            self.push_coupon_program(
                ProgramWindow { start, end },
                CouponSpec::Float(base_spec.clone(), Vec::new()),
            );
            start = end;
            base_spec.rate_spec.spread_bp = spread_bp;
        }
        self.push_coupon_program(
            ProgramWindow {
                start,
                end: WindowBound::Maturity,
            },
            CouponSpec::Float(base_spec, Vec::new()),
        )
    }

    /// Convenience: fixed-to-float switch at `switch` date.
    ///
    /// Creates a hybrid instrument that pays fixed coupons until a switch date,
    /// then converts to floating coupons. Common for convertible/callable bonds
    /// and structured products with changing payment profiles. `switch` is a
    /// horizon cut point: each leg gets its own schedule, so the fixed leg does
    /// not continue into the floating roll; see
    /// [window boundaries](CashFlowBuilder#window-boundaries).
    ///
    /// # Arguments
    ///
    /// * `switch` - Date when coupon switches from fixed to floating
    /// * `fixed` - Annual decimal rate, settlement type, and schedule for the pre-switch period
    /// * `floating` - Canonical floating coupon spec for the post-switch period
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::market_data::context::MarketContext;
    /// use finstack_quant_core::market_data::term_structures::ForwardCurve;
    /// use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::CurveId;
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, FloatingCouponSpec,
    ///     FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication,
    ///     RollRule, ScheduleParams,
    /// };
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let issue = Date::from_calendar_date(2025, Month::January, 1)?;
    /// let switch = Date::from_calendar_date(2027, Month::January, 1)?;
    /// let maturity = Date::from_calendar_date(2030, Month::January, 1)?;
    ///
    /// // Pay 5% fixed for 2 years, then SOFR + 250bps floating
    /// let fixed = FixedCouponSpec {
    ///     coupon_type: CouponType::Cash,
    ///     rate: dec!(0.05),
    ///     schedule: ScheduleParams {
    ///         frequency: Tenor::semi_annual(),
    ///         day_count: DayCount::Thirty360,
    ///         business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///         calendar_id: "weekends_only".into(),
    ///         stub: StubKind::ShortFront,
    ///         end_of_month: false,
    ///         payment_lag_days: 0,
    ///         adjust_accrual_dates: false,
    ///         roll_rule: RollRule::None,
    ///     },
    /// };
    ///
    /// let floating = FloatingCouponSpec {
    ///     coupon_type: CouponType::Cash,
    ///     rate_spec: FloatingRateSpec {
    ///         index_id: "USD-SOFR".into(),
    ///         forward_curve_id: CurveId::new("USD-SOFR"),
    ///         spread_bp: dec!(250),
    ///         gearing: dec!(1),
    ///         gearing_includes_spread: true,
    ///         index_floor_bp: None,
    ///         all_in_cap_bp: None,
    ///         all_in_floor_bp: None,
    ///         index_cap_bp: None,
    ///         overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
    ///         reset_frequency: Tenor::quarterly(),
    ///         index_tenor: None,
    ///         reset_lag_days: 0,
    ///         fixing_calendar_id: None,
    ///         compounding: Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }),
    ///         overnight_basis: None,
    ///         index_day_count: None,
    ///     },
    ///     schedule: ScheduleParams {
    ///         frequency: Tenor::quarterly(),
    ///         day_count: DayCount::Act360,
    ///         business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///         calendar_id: "weekends_only".into(),
    ///         stub: StubKind::ShortFront,
    ///         end_of_month: false,
    ///         payment_lag_days: 0,
    ///         adjust_accrual_dates: false,
    ///         roll_rule: RollRule::None,
    ///     },
    /// };
    ///
    /// // Projecting the floating leg needs a forward curve for the index.
    /// let market = MarketContext::new().insert(
    ///     ForwardCurve::builder("USD-SOFR")
    ///         .base_date(issue)
    ///         .day_count(DayCount::Act360)
    ///         .knots([(0.0, 1.0), (10.0, 0.67)])
    ///         .interp(InterpStyle::LogLinear)
    ///         .extrapolation(ExtrapolationPolicy::Extend)
    ///         .build()?,
    /// )?;
    ///
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(Money::from((10_000_000_i64, Currency::USD)), issue, maturity)
    ///     .fixed_to_float(switch, fixed, floating)
    ///     .build(Some(&market), Some(issue))?;
    ///
    /// assert!(!schedule.get_flows().is_empty());
    /// # Ok(())
    /// # }
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn fixed_to_float(
        &mut self,
        switch: Date,
        fixed: FixedCouponSpec,
        floating: FloatingCouponSpec,
    ) -> &mut Self {
        let _ = self.push_coupon_program(
            ProgramWindow {
                start: WindowBound::Issue,
                end: WindowBound::Date(switch),
            },
            CouponSpec::Fixed(fixed, Vec::new()),
        );
        let _ = self.push_coupon_program(
            ProgramWindow {
                start: WindowBound::Date(switch),
                end: WindowBound::Maturity,
            },
            CouponSpec::Float(floating, Vec::new()),
        );
        self
    }

    /// Sets principal details and instrument horizon.
    ///
    /// Full-horizon coupons and amortization may be configured before or after
    /// this method. Their horizon is resolved when the schedule is built.
    /// Calling this method does not clear a previously recorded builder error.
    ///
    /// # Arguments
    ///
    /// * `initial` - Initial outstanding principal and currency.
    /// * `issue_date` - Start date for the instrument.
    /// * `maturity` - Final maturity date.
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn principal(&mut self, initial: Money, issue_date: Date, maturity: Date) -> &mut Self {
        self.initial_principal = Some(initial);
        self.issue = Some(issue_date);
        self.maturity = Some(maturity);
        self
    }

    /// Ends the instrument before its maturity and redeems what is outstanding.
    ///
    /// Coupon dates, rates, fees and instalments up to the end are those of the
    /// full term. The period that contains the end stops there. A date on or
    /// after the maturity has no effect.
    ///
    /// # Arguments
    ///
    /// * `end` - Last day of the instrument, after the issue date. Principal
    ///   events may not fall after it. Fixed fees keep their own dates.
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn early_end(&mut self, end: Date) -> &mut Self {
        self.early_end = Some(end);
        self
    }

    /// Selects whether issue funding and maturity redemption notionals are emitted.
    ///
    /// Outstanding still starts at the `principal` initial amount for coupon
    /// math. Scheduled amortization and explicit principal events still emit.
    /// The default is [`PrincipalExchange::InitialAndFinal`].
    ///
    /// # Arguments
    ///
    /// * `exchange` - `InitialAndFinal` emits the issue draw and the
    ///   redemption balloon on the lagged payment date. `None` tracks
    ///   outstanding only (vanilla IRS / basis-swap convention).
    ///
    /// # Returns
    ///
    /// Mutable builder reference for fluent chaining.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_cashflows::builder::{
    ///     CashFlowSchedule, CouponType, FixedCouponSpec, PrincipalExchange, RollRule,
    ///     ScheduleParams,
    /// };
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    /// use finstack_quant_core::money::Money;
    /// use rust_decimal_macros::dec;
    /// use time::Month;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let issue = Date::from_calendar_date(2025, Month::January, 15)?;
    /// let maturity = Date::from_calendar_date(2026, Month::January, 15)?;
    /// let schedule = CashFlowSchedule::builder()
    ///     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
    ///     .principal_exchange(PrincipalExchange::None)
    ///     .fixed_cf(FixedCouponSpec {
    ///         coupon_type: CouponType::Cash,
    ///         rate: dec!(0.05),
    ///         schedule: ScheduleParams {
    ///             frequency: Tenor::semi_annual(),
    ///             day_count: DayCount::Thirty360,
    ///             business_day_convention: BusinessDayConvention::ModifiedFollowing,
    ///             calendar_id: "weekends_only".into(),
    ///             stub: StubKind::ShortFront,
    ///             end_of_month: false,
    ///             payment_lag_days: 0,
    ///             adjust_accrual_dates: false,
    ///             roll_rule: RollRule::None,
    ///         },
    ///     })
    ///     .build(None, None)?;
    /// assert!(schedule.get_flows().iter().all(|cf| {
    ///     cf.get_kind() != finstack_quant_core::cashflow::CFKind::Notional
    /// }));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn principal_exchange(&mut self, exchange: PrincipalExchange) -> &mut Self {
        self.principal_exchange = exchange;
        self
    }

    /// Configures amortization for the instrument notional.
    ///
    /// This may be called before or after [`principal`](Self::principal).
    ///
    /// # Arguments
    ///
    /// * `spec` - Contractual repayment rule, with monetary targets in the principal currency.
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn amortization(&mut self, spec: AmortizationSpec) -> &mut Self {
        self.amortization = spec;
        self
    }

    /// Configures how unscheduled prepayments (`CFKind::PrePayment`) reduce
    /// future scheduled amortization installments.
    ///
    /// Defaults to [`PrepaymentApplicationOrder::InverseOrder`].
    ///
    /// # Arguments
    ///
    /// * `order` - Application order (`InverseOrder`, `ProRata`, or `ForwardOrder`).
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn prepayment_application_order(&mut self, order: PrepaymentApplicationOrder) -> &mut Self {
        self.prepayment_application_order = order;
        self
    }

    /// Add a draw, repayment, or other principal movement.
    ///
    /// # Arguments
    ///
    /// * `spec` - Economic and settlement dates, signed change in outstanding
    ///   principal, and principal kind. Signed settlement cash defaults to
    ///   `-delta` for draws and repayments and zero for noncash events.
    ///   Repayments can be capped at outstanding. Prepayments may override
    ///   the order used to reduce future installments.
    ///
    /// # Errors
    ///
    /// The builder defers invalid kinds, amounts, directions, dates and
    /// currency mismatches until [`Self::build`].
    #[must_use = "builder methods should be chained or terminated with .build(...)"]
    pub fn add_principal_event(&mut self, spec: PrincipalEventSpec) -> &mut Self {
        if self.pending_error.is_some() {
            return self;
        }
        if let Err(error) = spec.validate() {
            self.record_error(error);
            return self;
        }
        self.principal_events.push(spec);
        self
    }
}
