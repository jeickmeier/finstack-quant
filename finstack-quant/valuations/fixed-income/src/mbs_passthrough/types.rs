//! Agency MBS passthrough types and implementations.
//!
//! Defines the `AgencyMbsPassthrough` instrument for agency mortgage-backed
//! securities (FNMA, FHLMC, GNMA) with prepayment modeling, servicing fees,
//! and payment delay conventions.

use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PoolId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use time::Month;

/// Agency program enumeration.
///
/// Identifies the government-sponsored enterprise (GSE) or government agency
/// that guarantees the mortgage-backed security.
///
/// # GNMA Programs
///
/// Ginnie Mae has two distinct programs with different payment delay conventions:
/// - **GNMA I**: Single-issuer pools with a 45-day stated delay. Payments on the 15th.
/// - **GNMA II**: Multi-issuer pools with a 50-day stated delay. Payments on the 20th.
///
/// Use `GnmaI` or `GnmaII` to select the appropriate convention. Their
/// persisted values are exactly `gnma_i` and `gnma_ii`, respectively.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgencyProgram {
    /// Fannie Mae (Federal National Mortgage Association)
    Fnma,
    /// Freddie Mac (Federal Home Loan Mortgage Corporation)
    Fhlmc,
    /// Ginnie Mae I - single-issuer pools with 45-day stated delay.
    ///
    /// GNMA I securities pay on the 15th of the month following the accrual
    /// period, resulting in a 45-day stated delay from accrual start.
    GnmaI,
    /// Ginnie Mae II - multi-issuer pools with 50-day stated delay.
    ///
    /// GNMA II securities pay on the 20th of the month following the accrual
    /// period, resulting in a ~50-day stated delay from accrual start. This is
    /// the larger and more actively traded GNMA program.
    #[serde(rename = "gnma_ii")]
    GnmaII,
}

impl AgencyProgram {
    /// Returns the approximate stated delay in days for this agency program.
    ///
    /// The stated delay is measured from the **first day of the accrual period**
    /// to the payment date. It is approximate because actual payment dates
    /// follow fixed calendar-day rules (e.g. 25th of M+1 for FNMA/UMBS),
    /// so the true day count varies by month length. Use
    /// [`payment_date_for_period`](Self::payment_date_for_period) for exact
    /// payment dates.
    ///
    /// Post-Single Security Initiative (June 2019), both FNMA and FHLMC issue
    /// UMBS with a 55-day delay. Legacy FHLMC Gold PCs (45-day) and ARM PCs
    /// (75-day) should use the `stated_delay_days` override on
    /// [`AgencyMbsPassthrough`].
    ///
    /// | Program | Stated Delay | Payment Day | Payment Month |
    /// |---------|-------------|-------------|---------------|
    /// | FNMA/FHLMC (UMBS) | ~55 days | 25th | M+1 |
    /// | GNMA I | ~45 days | 15th | M+1 |
    /// | GNMA II | ~50 days | 20th | M+1 |
    pub fn stated_delay_days(&self) -> u32 {
        match self {
            AgencyProgram::Fnma | AgencyProgram::Fhlmc => 55,
            AgencyProgram::GnmaI => 45,
            AgencyProgram::GnmaII => 50,
        }
    }

    /// Compute the exact payment date for a given accrual period.
    ///
    /// Uses the agency's calendar-based rule rather than adding a fixed
    /// number of days, avoiding month-length distortions:
    ///
    /// | Program | Rule |
    /// |---------|------|
    /// | FNMA / FHLMC (UMBS) | 25th of the month following accrual |
    /// | GNMA I | 15th of the month following accrual |
    /// | GNMA II | 20th of the month following accrual |
    ///
    /// Payments roll to the next business day on the `usny` Federal Reserve
    /// calendar, including bank holidays.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `accrual_year` is
    /// outside the range supported by the calendar (the payment day-of-month
    /// — 15/20/25 — is always valid, so only an out-of-range year can fail).
    ///
    /// # Arguments
    ///
    /// * `accrual_year` - Calendar year of the MBS accrual month (must be a valid `time` calendar year).
    /// * `accrual_month` - Accrual month whose following-month payment date is
    ///   computed and adjusted on the Federal Reserve banking calendar.
    pub fn payment_date_for_period(&self, accrual_year: i32, accrual_month: Month) -> Result<Date> {
        payment_date_after(
            accrual_year,
            accrual_month,
            1,
            self.payment_day(),
            finstack_quant_core::dates::calendar_by_id_strict("usny")?,
        )
    }

    /// Day of the month after accrual on which the agency pays P&I.
    fn payment_day(&self) -> u8 {
        match self {
            AgencyProgram::Fnma | AgencyProgram::Fhlmc => 25,
            AgencyProgram::GnmaI => 15,
            AgencyProgram::GnmaII => 20,
        }
    }

    /// Returns the canonical string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            AgencyProgram::Fnma => "fnma",
            AgencyProgram::Fhlmc => "fhlmc",
            AgencyProgram::GnmaII => "gnma_ii",
            AgencyProgram::GnmaI => "gnma_i",
        }
    }

    /// Returns `true` if this is a Ginnie Mae program (any variant).
    pub fn is_gnma(&self) -> bool {
        matches!(self, AgencyProgram::GnmaI | AgencyProgram::GnmaII)
    }
}

/// Advance a month by one, wrapping December -> January of the next year.
///
/// Uses [`time::Month::next`], which is total (no fallible conversion), so
/// this helper cannot panic.
/// Payment on day `pay_day` (clamped to the month length) of the month
/// `months_ahead` months after the accrual month, rolled Following on the
/// `usny` Federal Reserve calendar.
fn payment_date_after(
    accrual_year: i32,
    accrual_month: Month,
    months_ahead: u32,
    pay_day: u8,
    calendar: &dyn finstack_quant_core::dates::HolidayCalendar,
) -> Result<Date> {
    let index = accrual_year * 12 + i32::from(u8::from(accrual_month)) - 1 + months_ahead as i32;
    let pay_year = index.div_euclid(12);
    let pay_month = Month::try_from((index.rem_euclid(12) + 1) as u8)
        .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
    let day = pay_day.min(pay_month.length(pay_year));
    let payment = Date::from_calendar_date(pay_year, pay_month, day).map_err(|e| {
        finstack_quant_core::Error::Validation(format!(
            "invalid agency payment date {pay_year}-{:02}-{day}: {e}",
            pay_month as u8
        ))
    })?;
    finstack_quant_core::dates::adjust(
        payment,
        finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar,
    )
}

impl std::fmt::Display for AgencyProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for AgencyMbsPassthrough {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.current_face))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let _ = curves;
        let mut schedule = crate::mbs_passthrough::pricer::build_projected_schedule(
            self,
            as_of,
            Some(self.wam_months + 12),
        )?;
        schedule.retain_flows(|flow| flow.get_date() > as_of)?;
        Ok(schedule.with_representation(
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
        ))
    }
}

/// Pool type classification.
///
/// Distinguishes between generic (TBA-eligible) pools and specified pools
/// with known characteristics.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PoolType {
    /// Generic pool (TBA-eligible, standard assumptions)
    #[default]
    Generic,
    /// Specified pool with known loan-level characteristics
    Specified,
}

/// Agency MBS passthrough instrument (pool or specified pool).
///
/// Represents an agency mortgage-backed security where principal and interest
/// payments from the underlying mortgage pool are passed through to investors,
/// net of servicing and guarantee fees.
///
/// # Cashflow Sign Convention
///
/// All cashflows are from the holder's (investor's) perspective:
/// - Principal and interest received are positive
/// - The initial purchase price is handled at trade level
///
/// # Payment Delay
///
/// Agency MBS have standardized payment delays measured from the **start**
/// of the accrual period (first day of the month) to the payment date:
/// - FNMA / FHLMC (UMBS): ~55 days → payment on the 25th of M+1
/// - GNMA I: ~45 days → payment on the 15th of M+1
/// - GNMA II: ~50 days → payment on the 20th of M+1
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fixed_income::mbs_passthrough::{
///     AgencyMbsPassthrough, AgencyProgram, PoolType,
/// };
/// use finstack_quant_cashflows::builder::PrepaymentModelSpec;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let mbs = AgencyMbsPassthrough::builder()
///     .id(InstrumentId::new("FN-MA1234"))
///     .pool_id("MA1234".into())
///     .agency(AgencyProgram::Fnma)
///     .pool_type(PoolType::Generic)
///     .original_face(Money::from((1_000_000_i64, Currency::USD)))
///     .current_face(Money::from((950_000_i64, Currency::USD)))
///     .wac(0.045)
///     .coupon(0.04)
///     .servicing_fee_bp(25.0)
///     .guarantee_fee_bp(25.0)
///     .wam_months(348)
///     .issue_date(Date::from_calendar_date(2022, Month::January, 1).unwrap())
///     .maturity(Date::from_calendar_date(2052, Month::January, 1).unwrap())
///     .prepayment_spec(PrepaymentModelSpec::psa(1.0))
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .day_count(finstack_quant_core::dates::DayCount::Thirty360)
///     .build()
///     .expect("Valid MBS");
/// ```
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct AgencyMbsPassthrough {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Pool identifier (CUSIP or internal pool ID).
    pub pool_id: PoolId,
    /// Agency program (FNMA, FHLMC, GNMA).
    pub agency: AgencyProgram,
    /// Pool type (generic or specified).
    #[builder(default)]
    #[serde(default)]
    pub pool_type: PoolType,
    /// Original face amount (initial principal balance).
    pub original_face: Money,
    /// Current face amount (remaining principal balance).
    pub current_face: Money,
    /// Weighted average coupon (gross rate on underlying mortgages).
    pub wac: f64,
    /// Net pass-through coupon paid to the investor, as an annual decimal
    /// (`0.04` = 4%): `wac` less the servicing and guarantee fees.
    pub coupon: f64,
    /// Annual servicing fee in basis points (`25.0` = 0.25%).
    ///
    /// Defaults to `0.0` when omitted.
    #[builder(default)]
    #[serde(default)]
    pub servicing_fee_bp: f64,
    /// Annual agency guarantee fee (g-fee) in basis points (`25.0` = 0.25%).
    ///
    /// Defaults to `0.0` when omitted.
    #[builder(default)]
    #[serde(default)]
    pub guarantee_fee_bp: f64,
    /// Remaining weighted average maturity in months as of the valuation
    /// date (current WAM, not the original term). Pool age (WALA) for
    /// seasoning ramps is derived separately from `issue_date`.
    pub wam_months: u32,
    /// Issue date of the pool.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub issue_date: Date,
    /// End date of the latest accrual period whose delayed P&I payment has
    /// settled and is already reflected in `current_face`.
    ///
    /// When omitted, pricing infers the latest paid period from the agency
    /// payment-delay rule and `as_of`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub last_paid_accrual_end: Option<Date>,
    /// Legal maturity date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Optional custom stated payment delay in days (overrides the agency
    /// rule). A delay `D` pays on day `D − 30k` of the month `k = (D − 1)/30`
    /// months after the accrual month, rolled Following on the `usny`
    /// calendar (55 → 25th of the next month, 75 → 15th two months later).
    /// Must be at least 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stated_delay_days: Option<u32>,
    /// Prepayment model specification.
    pub prepayment_spec: PrepaymentModelSpec,
    /// Discount curve identifier for pricing.
    pub discount_curve_id: CurveId,
    /// Day count convention for accrual.
    pub day_count: DayCount,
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
    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    /// Attributes for scenario selection and tagging
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(AgencyMbsPassthrough);

impl AgencyMbsPassthrough {
    /// Create a canonical example MBS for testing and documentation.
    ///
    /// Returns a FNMA 30-year pool with realistic parameters.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use time::macros::date;
        Self::builder()
            .id(InstrumentId::new("FN-MA1234"))
            .pool_id("MA1234".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((950_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(348)
            .issue_date(date!(2022 - 01 - 01))
            .last_paid_accrual_end_opt(None)
            .maturity(date!(2052 - 01 - 01))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(
                Attributes::new()
                    .with_tag("mbs")
                    .with_tag("agency")
                    .with_meta("program", "fnma"),
            )
            .build()
    }

    /// Get the approximate stated delay in days (from accrual start).
    ///
    /// Uses custom delay if set, otherwise uses agency-standard delay.
    /// For exact payment dates, prefer
    /// [`payment_date_for_accrual_period`](Self::payment_date_for_accrual_period).
    pub fn effective_stated_delay_days(&self) -> u32 {
        self.stated_delay_days
            .unwrap_or_else(|| self.agency.stated_delay_days())
    }

    /// Compute the exact payment date for an accrual period.
    ///
    /// Uses the agency's calendar-based rule via
    /// [`AgencyProgram::payment_date_for_period`]. A custom stated delay `D`
    /// (`stated_delay_days`) follows the same stated-delay convention: it pays
    /// on day `D − 30k` of the month `k = (D − 1) / 30` months after the
    /// accrual month, rolled Following on the `usny` calendar. So 45/50/55
    /// days give the 15th/20th/25th of the next month, and 75 days the 15th
    /// of the month after that.
    ///
    /// # Arguments
    ///
    /// * `period_start` - Accrual-period start date; only its year and month
    ///   feed the rule.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a zero custom delay or a payment date
    /// outside the supported calendar range.
    pub fn payment_date_for_accrual_period(&self, period_start: Date) -> Result<Date> {
        self.payment_date_on(
            period_start,
            finstack_quant_core::dates::calendar_by_id_strict("usny")?,
        )
    }

    /// [`Self::payment_date_for_accrual_period`] with the `usny` calendar
    /// already resolved, for projection loops.
    pub(crate) fn payment_date_on(
        &self,
        period_start: Date,
        calendar: &dyn finstack_quant_core::dates::HolidayCalendar,
    ) -> Result<Date> {
        let (months_ahead, pay_day) = match self.stated_delay_days {
            Some(0) => {
                return Err(finstack_quant_core::Error::Validation(
                    "MBS stated_delay_days must be at least 1".into(),
                ));
            }
            Some(delay) => {
                let months_ahead = (delay - 1) / 30;
                let pay_day = u8::try_from(delay - 30 * months_ahead)
                    .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
                (months_ahead, pay_day)
            }
            None => (1, self.agency.payment_day()),
        };
        payment_date_after(
            period_start.year(),
            period_start.month(),
            months_ahead,
            pay_day,
            calendar,
        )
    }

    /// Calculate seasoning in months from issue date to given date.
    pub fn seasoning_months(&self, as_of: Date) -> u32 {
        let days = (as_of - self.issue_date).whole_days();
        if days <= 0 {
            0
        } else {
            (days as f64 / 30.4375).floor() as u32
        }
    }

    /// SMM (single monthly mortality) at the pool age on `date`.
    ///
    /// # Arguments
    ///
    /// * `date` - Date whose pool age (months since issue, WALA) drives the
    ///   PSA/CDR seasoning ramp.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the prepayment model yields an SMM that
    /// is not finite or lies outside `[0, 1]`.
    pub fn smm(&self, date: Date) -> finstack_quant_core::Result<f64> {
        let seasoning = self.seasoning_months(date).max(1);
        let smm = self.prepayment_spec.smm(seasoning)?;
        if !smm.is_finite() || !(0.0..=1.0).contains(&smm) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS prepayment model returned invalid SMM={smm} at seasoning {seasoning} months; expected finite value in [0.0, 1.0]"
            )));
        }
        Ok(smm)
    }

    /// Pool factor: `current_face / original_face`.
    ///
    /// Derived from the two faces rather than stored, so it cannot disagree
    /// with them. Returns `0.0` for a zero original face instead of dividing
    /// by zero.
    pub fn factor(&self) -> f64 {
        let original = self.original_face.amount();
        if original == 0.0 {
            return 0.0;
        }
        self.current_face.amount() / original
    }

    /// Calculate the net pass-through coupon from WAC and fees.
    ///
    /// Should equal: `wac - (servicing_fee_bp + guarantee_fee_bp) / 10_000`
    /// (decimal).
    pub fn calculated_net_coupon(&self) -> f64 {
        self.wac - self.servicing_fee_bp / 10_000.0 - self.guarantee_fee_bp / 10_000.0
    }

    /// Validate structural invariants of this agency MBS passthrough.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(self)
    }

    /// Validate that pass-through rate is consistent with WAC and fees.
    pub fn validate_coupon_consistency(&self) -> Result<()> {
        for (label, value) in [
            ("wac", self.wac),
            ("coupon", self.coupon),
            ("servicing_fee_bp", self.servicing_fee_bp),
            ("guarantee_fee_bp", self.guarantee_fee_bp),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "MBS '{}' {label} must be finite and non-negative, got {value}",
                    self.id
                )));
            }
        }
        let calculated = self.calculated_net_coupon();
        let diff = (self.coupon - calculated).abs();
        if !diff.is_finite() || diff > 1e-6 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "coupon {} does not match wac {} - servicing_fee_bp {} - guarantee_fee_bp {} (bp) = {}",
                self.coupon, self.wac, self.servicing_fee_bp, self.guarantee_fee_bp, calculated
            )));
        }
        Ok(())
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for AgencyMbsPassthrough {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    fn cashflow_export_terms(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        // The exported flows are the prepayment projection, with the pool
        // balance and single monthly mortality behind every payment.
        let projection = super::pricer::project_cashflows(self, as_of, Some(self.wam_months + 12))?;
        let states = projection
            .diagnostics
            .into_iter()
            .map(|row| {
                (
                    row.payment_date,
                    finstack_quant_valuations_core::instruments::cashflow_export::CashflowPoolState {
                        smm: row.smm,
                        beginning_balance: row.beginning_balance,
                        ending_balance: row.ending_balance,
                    },
                )
            })
            .collect();
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            projection.schedule,
        );
        terms.pool_states = Some(states);
        Ok(terms)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::AgencyMbsPassthrough,
        crate::FIXED_INCOME
    );

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        Ok(deps)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate_coupon_consistency()?;
        if !self.original_face.amount().is_finite() || self.original_face.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS '{}' original_face must be finite and positive, got {}",
                self.id,
                self.original_face.amount()
            )));
        }
        if !self.current_face.amount().is_finite()
            || self.current_face.amount() < 0.0
            || self.current_face.amount() > self.original_face.amount()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS '{}' current_face ({}) must be finite in [0, original_face={}]",
                self.id,
                self.current_face.amount(),
                self.original_face.amount()
            )));
        }
        if self.current_face.currency() != self.original_face.currency() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS '{}' current_face currency {} must match original_face currency {}",
                self.id,
                self.current_face.currency(),
                self.original_face.currency()
            )));
        }
        if self.wam_months == 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS '{}' wam_months must be positive",
                self.id
            )));
        }
        if self.discount_curve_id.as_str().trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS '{}' discount_curve_id cannot be empty",
                self.id
            )));
        }
        self.prepayment_spec.validate()?;
        finstack_quant_core::validation::validate_date_range_strict(
            self.issue_date,
            self.maturity,
            "MBS issue-to-maturity",
        )?;
        if self.stated_delay_days == Some(0) {
            return Err(finstack_quant_core::Error::Validation(
                "MBS stated_delay_days must be at least 1".into(),
            ));
        }
        if let Some(last_paid) = self.last_paid_accrual_end
            && (last_paid < self.issue_date || last_paid > self.maturity)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MBS last_paid_accrual_end {last_paid} must fall between issue date {} and maturity {}",
                self.issue_date, self.maturity
            )));
        }
        Ok(())
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::mbs_passthrough::pricer::price_mbs(self, market, as_of)
    }

    fn rate_risk_rebuild(
        &self,
        base: &finstack_quant_core::market_data::context::MarketContext,
        bumped: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let pool = super::metrics::duration::rate_risk_pool(self, base, bumped, as_of)?;
        Ok(Some(Box::new(pool)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agency_convention_vector_is_stable() {
        let cases = [
            (
                AgencyProgram::Fnma,
                "fnma",
                55,
                false,
                Date::from_calendar_date(2024, Month::February, 26).expect("valid date"),
            ),
            (
                AgencyProgram::Fhlmc,
                "fhlmc",
                55,
                false,
                Date::from_calendar_date(2024, Month::February, 26).expect("valid date"),
            ),
            (
                AgencyProgram::GnmaI,
                "gnma_i",
                45,
                true,
                Date::from_calendar_date(2024, Month::February, 15).expect("valid date"),
            ),
            (
                AgencyProgram::GnmaII,
                "gnma_ii",
                50,
                true,
                Date::from_calendar_date(2024, Month::February, 20).expect("valid date"),
            ),
        ];

        for (agency, canonical_name, payment_lag, is_gnma, expected_payment_date) in cases {
            assert_eq!(agency.as_str(), canonical_name);
            assert_eq!(agency.to_string(), canonical_name);
            assert_eq!(agency.stated_delay_days(), payment_lag);
            assert_eq!(agency.is_gnma(), is_gnma);
            assert_eq!(
                agency
                    .payment_date_for_period(2024, Month::January)
                    .expect("valid payment date"),
                expected_payment_date
            );
        }
    }

    /// Item 15 regression: `payment_date_for_period` must return a `Result`
    /// rather than `unreachable!()`-panicking inside library code.
    ///
    /// The happy path (every agency, December wrap included) must yield `Ok`
    /// with the correct date; the function no longer contains a panicking
    /// `unreachable!` branch.
    #[test]
    fn payment_date_for_period_returns_result_not_panic() {
        // Every agency, every month — all must be Ok.
        for agency in [
            AgencyProgram::Fnma,
            AgencyProgram::Fhlmc,
            AgencyProgram::GnmaI,
            AgencyProgram::GnmaII,
        ] {
            for month_num in 1u8..=12 {
                let month = Month::try_from(month_num).expect("valid month");
                let res = agency.payment_date_for_period(2024, month);
                assert!(
                    res.is_ok(),
                    "{agency:?} {month:?} should yield Ok, got {res:?}"
                );
            }
        }

        // December wrap rolls into the next calendar year.
        let dec = AgencyProgram::Fnma
            .payment_date_for_period(2024, Month::December)
            .expect("December wrap should be Ok");
        assert_eq!(dec.year(), 2025);
        assert_eq!(dec.month(), Month::January);
    }

    /// A custom stated delay D maps to day `D − 30k` of the month `k`
    /// months after accrual, `k = (D − 1) / 30`, rolled Following on the
    /// Federal Reserve calendar — the same rule that turns the agency
    /// delays 45/50/55 into the 15th/20th/25th of the following month.
    /// 75 days on a January 2024 accrual pays Friday 15 March 2024 (adding 75
    /// calendar days gave Saturday 16 March). 55 days on a November 2025
    /// accrual pays 25 December → Friday 26 December 2025 (Christmas).
    #[test]
    fn custom_payment_delay_uses_day_of_month_rule_with_usny_roll() {
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.stated_delay_days = Some(75);
        assert_eq!(
            mbs.payment_date_for_accrual_period(
                Date::from_calendar_date(2024, Month::January, 1).expect("date")
            )
            .expect("payment"),
            Date::from_calendar_date(2024, Month::March, 15).expect("date")
        );
        mbs.stated_delay_days = Some(55);
        assert_eq!(
            mbs.payment_date_for_accrual_period(
                Date::from_calendar_date(2025, Month::November, 1).expect("date")
            )
            .expect("payment"),
            Date::from_calendar_date(2025, Month::December, 26).expect("date")
        );
        for (agency, delay) in [
            (AgencyProgram::Fnma, 55),
            (AgencyProgram::GnmaI, 45),
            (AgencyProgram::GnmaII, 50),
        ] {
            mbs.agency = agency;
            mbs.stated_delay_days = Some(delay);
            let custom = mbs
                .payment_date_for_accrual_period(
                    Date::from_calendar_date(2024, Month::May, 1).expect("date"),
                )
                .expect("custom");
            assert_eq!(
                custom,
                agency
                    .payment_date_for_period(2024, Month::May)
                    .expect("agency"),
                "stated {delay}-day delay must match the {agency:?} rule"
            );
        }
    }

    #[test]
    fn agency_program_accepts_only_canonical_gnma_ii() {
        let agency =
            serde_json::from_str::<AgencyProgram>("\"gnma_ii\"").expect("canonical GNMA spelling");
        assert_eq!(agency, AgencyProgram::GnmaII);
        for legacy in ["gnma", "gnma_i_i"] {
            serde_json::from_str::<AgencyProgram>(&format!("\"{legacy}\""))
                .expect_err("legacy GNMA spelling must be rejected");
        }
    }

    #[test]
    // schema-rejection-test: retired upper-case wire values "FNMA", "FHLMC", "GNMA_I", "GNMA_II".
    fn agency_program_rejects_retired_upper_case_values() {
        for retired in ["FNMA", "FHLMC", "GNMA_I", "GNMA_II"] {
            serde_json::from_str::<AgencyProgram>(&format!("\"{retired}\""))
                .expect_err("upper-case agency program must be rejected");
        }
    }

    #[test]
    fn test_mbs_example() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        assert_eq!(mbs.id.as_str(), "FN-MA1234");
        assert_eq!(mbs.agency, AgencyProgram::Fnma);
        assert_eq!(mbs.pool_type, PoolType::Generic);
        assert!((mbs.factor() - 0.95).abs() < 1e-10);
        assert!(mbs.attributes.has_tag("mbs"));
    }

    #[test]
    fn test_effective_payment_delay() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        assert_eq!(mbs.effective_stated_delay_days(), 55);

        let mut mbs_custom = mbs;
        mbs_custom.stated_delay_days = Some(45);
        assert_eq!(mbs_custom.effective_stated_delay_days(), 45);
    }

    #[test]
    fn test_payment_date_for_accrual_period_calendar() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid"); // FNMA
        let period_start = Date::from_calendar_date(2024, Month::February, 1).expect("valid date");
        let pay = mbs
            .payment_date_for_accrual_period(period_start)
            .expect("valid");
        assert_eq!(pay.month(), Month::March);
        assert_eq!(pay.day(), 25);
    }

    #[test]
    fn test_payment_date_for_accrual_period_custom_delay() {
        let mut mbs =
            AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        mbs.stated_delay_days = Some(45);
        let period_start = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
        let pay = mbs
            .payment_date_for_accrual_period(period_start)
            .expect("valid");
        assert_eq!(pay.month(), Month::February);
        assert_eq!(pay.day(), 15);
    }

    #[test]
    fn test_seasoning_months() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
        let seasoning = mbs.seasoning_months(as_of);
        assert!((23..=24).contains(&seasoning));
    }

    #[test]
    fn test_calculated_net_coupon() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        let calculated = mbs.calculated_net_coupon();
        assert!((calculated - 0.04).abs() < 1e-10);
    }

    #[test]
    fn test_coupon_consistency_validation() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        assert!(mbs.validate_coupon_consistency().is_ok());

        let mut bad_mbs = mbs;
        bad_mbs.coupon = 0.05;
        assert!(bad_mbs.validate_coupon_consistency().is_err());
    }

    #[test]
    fn test_smm_calculation() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
        let smm = mbs.smm(as_of).expect("smm should succeed");
        assert!(smm > 0.0 && smm < 0.02);
    }

    #[test]
    fn test_mbs_serde_roundtrip() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        let json = serde_json::to_string(&mbs).expect("serialize");
        let deserialized: AgencyMbsPassthrough = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(mbs.id.as_str(), deserialized.id.as_str());
        assert_eq!(mbs.agency, deserialized.agency);
    }

    #[test]
    // schema-rejection-test
    fn retired_servicing_fee_rate_key_is_rejected() {
        for retired in ["servicing_fee_rate", "guarantee_fee_rate"] {
            let mut value = serde_json::to_value(
                AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid"),
            )
            .expect("serialize");
            value
                .as_object_mut()
                .expect("object")
                .insert(retired.to_string(), serde_json::json!(0.0025));
            let err =
                serde_json::from_value::<AgencyMbsPassthrough>(value).expect_err("retired fee key");
            assert!(err.to_string().contains(retired), "{err}");
        }
    }

    /// Fees are annual bp; the coupon identity converts them once, so 25 bp
    /// fees reproduce the retired decimal `0.0025` bit-for-bit.
    #[test]
    fn fee_bp_coupon_identity_matches_retired_decimal() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        assert_eq!(mbs.servicing_fee_bp, 25.0);
        assert_eq!(
            mbs.calculated_net_coupon().to_bits(),
            (mbs.wac - 0.0025 - 0.0025).to_bits()
        );
    }

    #[test]
    fn test_serde_defaults_fee_rates_to_zero_when_omitted() {
        let mut value = serde_json::to_value(
            AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid"),
        )
        .expect("serialize");
        let obj = value
            .as_object_mut()
            .expect("AgencyMbsPassthrough should serialize to an object");
        obj.remove("servicing_fee_bp");
        obj.remove("guarantee_fee_bp");
        obj.insert("wac".into(), obj["coupon"].clone());

        let mbs: AgencyMbsPassthrough = serde_json::from_value(value).expect("deserialize");
        assert_eq!(mbs.servicing_fee_bp, 0.0);
        assert_eq!(mbs.guarantee_fee_bp, 0.0);
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use time::macros::date;

    #[test]
    fn agency_payments_follow_the_accrual_month_and_banking_calendar() {
        assert_eq!(AgencyProgram::GnmaI.stated_delay_days(), 45);
        assert_eq!(
            AgencyProgram::GnmaI
                .payment_date_for_period(2024, Month::January)
                .expect("payment"),
            date!(2024 - 02 - 15)
        );
        // February 15 is Sunday and February 16 is a Federal Reserve holiday.
        assert_eq!(
            AgencyProgram::GnmaI
                .payment_date_for_period(2026, Month::January)
                .expect("payment"),
            date!(2026 - 02 - 17)
        );
        assert_eq!(
            AgencyProgram::Fnma
                .payment_date_for_period(2026, Month::March)
                .expect("payment"),
            date!(2026 - 04 - 27)
        );
    }

    #[test]
    // schema-rejection-test: prepayment_model (now prepayment_spec)
    fn rejects_retired_prepayment_model_key() {
        let mbs = AgencyMbsPassthrough::example().expect("example");
        let mut value = serde_json::to_value(&mbs).expect("serialize");
        let map = value.as_object_mut().expect("object");
        let spec = map.remove("prepayment_spec").expect("prepayment_spec key");
        map.insert("prepayment_model".into(), spec);
        let err = serde_json::from_value::<AgencyMbsPassthrough>(value)
            .expect_err("retired prepayment_model key must be rejected");
        assert!(err.to_string().contains("prepayment_model"), "{err}");
    }

    #[test]
    fn factor_is_derived_from_the_faces() {
        let mbs = AgencyMbsPassthrough::example().expect("example");
        // Example faces are 950,000 / 1,000,000: one correctly rounded division.
        assert_eq!(
            mbs.factor().to_bits(),
            (950_000.0_f64 / 1_000_000.0).to_bits()
        );
        let mut empty = mbs;
        empty.original_face = Money::from((0_i64, Currency::USD));
        assert_eq!(empty.factor(), 0.0);
    }

    #[test]
    // schema-rejection-test: pass_through_rate (now coupon), current_factor (now factor()), wam (now wam_months)
    fn rejects_retired_pool_term_keys() {
        let mbs = AgencyMbsPassthrough::example().expect("example");
        let base = serde_json::to_value(&mbs).expect("serialize");
        for (retired, value) in [
            ("pass_through_rate", serde_json::json!(0.04)),
            ("current_factor", serde_json::json!(0.95)),
            ("wam", serde_json::json!(348)),
        ] {
            let mut value_map = base.clone();
            value_map
                .as_object_mut()
                .expect("object")
                .insert(retired.into(), value);
            let err = serde_json::from_value::<AgencyMbsPassthrough>(value_map)
                .expect_err("retired pool-term key must be rejected");
            assert!(
                err.to_string().contains("unknown field"),
                "{retired}: {err}"
            );
        }
    }

    #[test]
    fn validation_and_serde_reject_nan_negative_and_invalid_faces() {
        use finstack_quant_valuations_core::instruments::Instrument;

        let mut nan_mbs = AgencyMbsPassthrough::example().expect("example");
        nan_mbs.coupon = f64::NAN;
        assert!(nan_mbs.validate_invariants().is_err());

        let base = serde_json::to_value(AgencyMbsPassthrough::example().expect("example"))
            .expect("serialize");

        let mut neg_coupon = base.clone();
        neg_coupon["coupon"] = serde_json::json!(-0.01);
        assert!(serde_json::from_value::<AgencyMbsPassthrough>(neg_coupon).is_err());

        let mut bad_face = base;
        bad_face["current_face"]["amount"] = serde_json::json!(2_000_000.0);
        assert!(serde_json::from_value::<AgencyMbsPassthrough>(bad_face).is_err());
    }
}
