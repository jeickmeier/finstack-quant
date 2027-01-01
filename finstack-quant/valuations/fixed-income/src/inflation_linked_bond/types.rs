//! Inflation-Linked Bond (ILB) types and implementation.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CalendarId;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::instruments::MarketDependencies;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use finstack_quant_valuations_core::impl_instrument_base;

/// Explicit solver bracket, tolerance, and iteration controls for non-Street
/// real-yield inversion (Rec 05 §3).
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct RealYieldSolverControls {
    /// Lower real-yield bound in decimal (finite, strictly less than `upper_bound`).
    pub lower_bound: f64,
    /// Upper real-yield bound in decimal (finite, strictly greater than `lower_bound`).
    pub upper_bound: f64,
    /// Positive finite yield coordinate tolerance for Brent root finding.
    pub yield_tolerance: f64,
    /// Positive finite absolute native real dirty-price residual tolerance before display rounding.
    pub price_residual_tolerance: f64,
    /// Maximum Brent iterations (strictly positive).
    pub max_iterations: usize,
}

impl RealYieldSolverControls {
    /// Validate explicit solver bounds, tolerances, and iteration budget.
    pub fn validate(&self) -> Result<()> {
        if !self.lower_bound.is_finite()
            || !self.upper_bound.is_finite()
            || self.lower_bound >= self.upper_bound
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield solver requires finite lower_bound < upper_bound, got [{}, {}]",
                self.lower_bound, self.upper_bound
            )));
        }
        if !self.yield_tolerance.is_finite() || self.yield_tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield solver yield_tolerance must be positive and finite, got {}",
                self.yield_tolerance
            )));
        }
        if !self.price_residual_tolerance.is_finite() || self.price_residual_tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield solver price_residual_tolerance must be positive and finite, got {}",
                self.price_residual_tolerance
            )));
        }
        if self.max_iterations == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "real yield solver max_iterations must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Real-yield quote convention (Rec 05 §2).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RealYieldConvention {
    /// Standard Street periodic real yield matching the bond's coupon frequency.
    #[default]
    Street,
    /// U.S. Treasury TIPS auction formula (31 CFR Part 356 Appendix B):
    /// `D_k = 1 / (1 + y * f / 2) * (1 + y / 2)^(-k)`.
    TipsAuction,
    /// UK DMO three-month index-linked gilt real formula:
    /// `D_k = (1 + y / 2)^(-(f + k))`.
    UkDmo3Month,
    /// French CNO annual-effective real yield:
    /// `D_t = (1 + y)^(-t)`.
    FrenchCnoAnnual,
}

/// Indexation method for inflation adjustment
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IndexationMethod {
    /// Canadian model (real yield, indexed principal and coupons)
    Canadian,
    /// US TIPS model (real yield, indexed principal and coupons)
    Tips,
    /// UK model (nominal yield; indexed principal and coupons, no deflation floor)
    Uk,
    /// French OATi/OAT€i model
    French,
    /// Japanese JGBi model (10th-day linear interpolation with 3-month lag)
    Japanese,
}

impl std::fmt::Display for IndexationMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IndexationMethod::Canadian => write!(f, "canadian"),
            IndexationMethod::Tips => write!(f, "tips"),
            IndexationMethod::Uk => write!(f, "uk"),
            IndexationMethod::French => write!(f, "french"),
            IndexationMethod::Japanese => write!(f, "japanese"),
        }
    }
}

impl std::str::FromStr for IndexationMethod {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "canadian" => Ok(IndexationMethod::Canadian),
            "tips" => Ok(IndexationMethod::Tips),
            "uk" => Ok(IndexationMethod::Uk),
            "french" => Ok(IndexationMethod::French),
            "japanese" => Ok(IndexationMethod::Japanese),
            _ => Err(format!("Unknown indexation method: {s}")),
        }
    }
}

impl IndexationMethod {
    /// Get the standard lag for this indexation method.
    ///
    /// # UK Gilt Convention Notes
    ///
    /// For `IndexationMethod::Uk`, this returns the **legacy 8-month lag** which applies to
    /// UK Index-Linked Gilts issued **before September 2005**. Modern Gilts issued
    /// **on or after September 2005** use a 3-month lag with daily interpolation,
    /// consistent with international standards; set `lag` explicitly for those.
    ///
    /// | Issue Date | Indexation Lag | Interpolation |
    /// |------------|----------------|---------------|
    /// | Before Sep 2005 | 8 months | Step (monthly) |
    /// | Sep 2005 onwards | 3 months | Linear (daily) |
    ///
    /// # Production Recommendation
    ///
    /// When pricing UK Index-Linked Gilts, verify the bond's issue date:
    /// - Build legacy gilts with `lag = InflationLag::months(8)` and modern
    ///   gilts with `lag = InflationLag::months(3)` via
    ///   [`InflationLinkedBond::builder`]
    pub fn standard_lag(&self) -> InflationLag {
        match self {
            IndexationMethod::Uk => InflationLag::months(8), // Legacy UK Gilts (pre-Sep 2005)
            IndexationMethod::Canadian
            | IndexationMethod::Tips
            | IndexationMethod::French
            | IndexationMethod::Japanese => InflationLag::months(3),
        }
    }
}

/// Deflation protection type
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DeflationProtection {
    /// No deflation protection
    None,
    /// Protection at maturity only (principal floor at par)
    MaturityOnly,
    /// Protection on all payments (floor at par)
    AllPayments,
}

impl std::fmt::Display for DeflationProtection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeflationProtection::None => write!(f, "none"),
            DeflationProtection::MaturityOnly => write!(f, "maturity_only"),
            DeflationProtection::AllPayments => write!(f, "all_payments"),
        }
    }
}

impl std::str::FromStr for DeflationProtection {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "none" => Ok(DeflationProtection::None),
            "maturity_only" => Ok(DeflationProtection::MaturityOnly),
            "all_payments" => Ok(DeflationProtection::AllPayments),
            _ => Err(format!("Unknown deflation protection: {s}")),
        }
    }
}

/// Inflation-Linked Bond instrument
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct InflationLinkedBond {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Notional amount (in real terms)
    pub notional: Money,
    /// Real coupon rate (as decimal)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub real_coupon: Decimal,
    /// Coupon frequency
    pub frequency: Tenor,
    /// Day count convention
    pub day_count: DayCount,
    /// Issue date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Maturity date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Base CPI/index value at issue
    pub base_cpi: f64,
    /// Base date for index (may differ from issue date)
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub base_date: Date,
    /// Indexation method
    pub indexation_method: IndexationMethod,
    /// Inflation lag
    pub lag: InflationLag,
    /// Deflation protection
    pub deflation_protection: DeflationProtection,
    /// Black lognormal volatility of the contractual reference-CPI/base-CPI ratio.
    /// The surface uses expiry in Act/365F years to the last required publication
    /// and a Strike axis in ratio units (the par floor strikes at 1.0). The
    /// supplied forward ratio and volatility are under the payment-date measure.
    /// Required for a protected payment whose reference CPI is not yet known;
    /// an explicitly supplied zero-volatility surface selects deterministic pricing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor_vol_surface_id: Option<CurveId>,
    /// Business day convention
    pub business_day_convention: BusinessDayConvention,
    /// Stub convention
    #[builder(default = StubKind::ShortFront)]
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Holiday calendar identifier
    pub calendar_id: Option<CalendarId>,
    /// Discount curve identifier. This **must** be a NOMINAL curve (e.g.
    /// "USD-OIS"): the cashflow schedule contains inflation-projected nominal
    /// amounts (real amount × projected index ratio), so discounting on a real
    /// curve would double-count inflation. The real curve is never used for PV;
    /// it enters only through real-yield style metrics computed from real flows.
    pub discount_curve_id: CurveId,
    /// Inflation index identifier
    pub inflation_index_id: CurveId,
    /// Contractual monthly publication, index base, seasonal basis, currency and release version.
    pub inflation_series: finstack_quant_core::market_data::scalars::InflationSeries,
    /// Elected real-yield quote convention honored by registered `RealYield` and
    /// `RealDuration` metrics (Rec 05 §2).
    #[builder(default)]
    #[serde(default)]
    pub real_yield_convention: RealYieldConvention,
    /// Explicit solver bounds and tolerances for non-Street real-yield conventions
    /// (`TipsAuction`, `UkDmo3Month`, `FrenchCnoAnnual`) per Rec 05 §3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub real_yield_solver_controls: Option<RealYieldSolverControls>,
    /// Comparable nominal coupon bond used by registered `BreakevenInflation`
    /// metric per Rec 05 §4 (must carry its own quoted clean price and matching currency).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal_benchmark_bond: Option<Box<crate::bond::Bond>>,
    /// Explicit contractual or settlement reference date for the registered
    /// `IndexRatio` metric (Rec 05 §5), decoupled from the valuation/information cutoff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub index_ratio_reference_date: Option<Date>,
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

finstack_quant_valuations_core::validate_on_deserialize!(InflationLinkedBond);

impl InflationLinkedBond {
    /// Quoted clean price per 100 of real face from
    /// `instrument_pricing_overrides.market_quotes.quoted_clean_price_pct`.
    ///
    /// # Arguments
    ///
    /// * `purpose` - Name of the calculation needing the quote, used in the error.
    pub(crate) fn quoted_clean_price_pct(&self, purpose: &str) -> Result<f64> {
        self.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "{purpose} requires the clean price per 100 of real face in \
                     instrument_pricing_overrides.market_quotes.quoted_clean_price_pct"
                ))
            })
    }

    /// Validate the linker contract, schedule, and market-data identifiers.
    pub fn validate(&self) -> Result<()> {
        self.inflation_series.validate()?;
        if self.inflation_series.currency != self.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(
                "inflation series currency differs from the contract notional".into(),
            ));
        }
        let context = format!("Inflation-linked bond '{}'", self.id.as_str());
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} notional must be positive and finite"
            )));
        }
        self.real_coupon
            .to_f64()
            .filter(|coupon| coupon.is_finite())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "{context} real_coupon must be finite"
                ))
            })?;
        if self.issue_date >= self.maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} issue_date must precede maturity"
            )));
        }
        if self.base_date > self.maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} base_date cannot follow maturity"
            )));
        }
        if !self.base_cpi.is_finite() || self.base_cpi <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} base_cpi must be positive and finite"
            )));
        }
        if self
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
            .is_some_and(|price| !price.is_finite() || price <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} instrument_pricing_overrides.market_quotes.quoted_clean_price_pct \
                 must be positive and finite"
            )));
        }
        if self.discount_curve_id.as_str().trim().is_empty()
            || self.inflation_index_id.as_str().trim().is_empty()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} curve and inflation-index identifiers cannot be empty"
            )));
        }
        if matches!(self.indexation_method, IndexationMethod::Uk)
            && !matches!(self.lag, InflationLag::Months(months) if matches!(months.get(), 3 | 8))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} UK linkers require a 3-month modern or 8-month legacy lag"
            )));
        }
        // Rec 04 §2 & §5: enforce deflation-protection agreement with named issue profiles.
        match self.indexation_method {
            IndexationMethod::Canadian | IndexationMethod::Uk
                if self.deflation_protection != DeflationProtection::None =>
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} {:?} issue profile does not admit deflation protection ({})",
                    self.indexation_method, self.deflation_protection
                )));
            }
            IndexationMethod::Japanese
                if self.deflation_protection != DeflationProtection::None
                    && self.issue_date
                        < Date::from_calendar_date(2013, time::Month::October, 1).map_err(
                            |e| finstack_quant_core::Error::Validation(e.to_string()),
                        )? =>
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} Japanese JGBi issued before 2013-10-01 has no maturity deflation guarantee"
                )));
            }
            _ => {}
        }
        if let Some(controls) = &self.real_yield_solver_controls {
            controls.validate()?;
        }
        if let Some(benchmark) = &self.nominal_benchmark_bond {
            benchmark.validate()?;
            if benchmark.notional.currency() != self.notional.currency() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} nominal_benchmark_bond currency ({}) must match ILB currency ({})",
                    benchmark.notional.currency(),
                    self.notional.currency()
                )));
            }
        }
        finstack_quant_core::dates::calendar_by_id_strict(self.schedule_calendar_id())?;
        let periods = self.periods()?;
        if periods.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} must generate at least one coupon period"
            )));
        }
        Ok(())
    }

    /// Create a canonical example US TIPS inflation-linked bond.
    ///
    /// Returns a 10-year TIPS with semi-annual coupons and standard 3-month lag.
    ///
    /// # Market Conventions (US TIPS)
    ///
    /// - **Day Count**: ACT/ACT ICMA (per Treasury market standards)
    /// - **Frequency**: Semi-annual
    /// - **Indexation Lag**: 3 months
    /// - **Interpolation**: Linear (daily)
    /// - **Deflation Protection**: Maturity only (principal floor at par)
    /// - **Discounting**: Nominal curve ("USD-OIS"); cashflows are
    ///   inflation-projected nominal amounts
    pub fn example() -> finstack_quant_core::Result<Self> {
        use time::macros::date;
        Ok(Self {
            id: InstrumentId::new("TIPS-10Y"),
            notional: Money::from((1_000_000_i64, Currency::USD)),
            real_coupon: Decimal::new(25, 3),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::ActActIsma, // US Treasury convention
            issue_date: date!(2024 - 01 - 15),
            maturity: date!(2034 - 01 - 15),
            base_cpi: 100.0,
            base_date: date!(2024 - 01 - 15),
            indexation_method: IndexationMethod::Tips,
            lag: IndexationMethod::Tips.standard_lag(),
            deflation_protection: DeflationProtection::MaturityOnly,
            floor_vol_surface_id: None,
            business_day_convention: BusinessDayConvention::Unadjusted,
            stub: StubKind::None,
            calendar_id: None,
            discount_curve_id: CurveId::new("USD-OIS"),
            inflation_index_id: CurveId::new("US-CPI"),
            inflation_series: finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
            real_yield_convention: RealYieldConvention::Street,
            real_yield_solver_controls: None,
            nominal_benchmark_bond: None,
            index_ratio_reference_date: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }

    /// Holiday calendar for schedule adjustment; weekends-only when unset.
    fn schedule_calendar_id(&self) -> &str {
        self.calendar_id
            .as_deref()
            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
    }

    /// Coupon periods from issue to maturity under the bond's schedule
    /// conventions (unadjusted accrual dates, business-day adjusted payment
    /// dates, no payment lag).
    ///
    /// Shared by validation, the real schedule and the projected schedule so
    /// every view sees the same periods.
    fn periods(&self) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
        finstack_quant_cashflows::builder::build_periods(self.period_params())
    }

    fn period_params(&self) -> finstack_quant_cashflows::builder::BuildPeriodsParams<'_> {
        finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: self.issue_date,
            end: self.maturity,
            frequency: self.frequency,
            stub: self.stub,
            business_day_convention: self.business_day_convention,
            calendar_id: Some(self.schedule_calendar_id()),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: self.day_count,
            payment_lag_days: 0,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: false,
        }
    }

    /// Years from `as_of` to the contractual maturity on the bond's day count.
    /// ACT/ACT (ICMA) counts the bond's own coupons.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Start date, on or after issue for ACT/ACT (ICMA).
    fn years_to_maturity(&self, as_of: Date) -> Result<f64> {
        use crate::bond::pricing::quote_conversions::IcmaClock;
        if self.day_count == DayCount::ActActIsma {
            return IcmaClock::new(self.period_params())?.years(as_of, self.maturity);
        }
        self.day_count.year_fraction(
            as_of,
            self.maturity,
            finstack_quant_core::dates::DayCountContext {
                frequency: Some(self.frequency),
                ..Default::default()
            },
        )
    }

    /// Real coupon rate as a decimal (0.02 = 2%).
    fn real_coupon_rate(&self) -> Result<f64> {
        Ok(self
            .real_coupon
            .to_f64()
            .ok_or(finstack_quant_core::InputError::ConversionOverflow)?)
    }

    /// Business-day-adjusted maturity on which principal is paid.
    ///
    /// Shared by the projected (PV) schedule and the real-yield schedule so
    /// both pay principal on the same date as the final coupon.
    fn principal_payment_date(&self) -> Result<Date> {
        let cal = finstack_quant_core::dates::calendar_by_id_strict(self.schedule_calendar_id())?;
        finstack_quant_core::dates::adjust(self.maturity, self.business_day_convention, cal)
    }

    /// Real (unindexed) cashflow schedule: one coupon per period carrying its
    /// contractual accrual boundaries, plus principal at the adjusted maturity.
    ///
    /// ICMA coupons retain the contractual grid, including each denominator of a long stub.
    pub(super) fn real_cashflow_schedule(
        &self,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        let coupon_rate = self.real_coupon_rate()?;
        let currency = self.notional.currency();
        let periods = if self.issue_date < self.maturity {
            self.periods()?
        } else {
            Vec::new()
        };
        let mut flows = Vec::with_capacity(periods.len() + 1);
        for period in &periods {
            let accrual_factor = period.get_accrual_year_fraction();
            flows.push(
                CashFlowParams::new(
                    period.get_payment_date(),
                    None,
                    Money::from_model_value(
                        self.notional.amount() * coupon_rate * accrual_factor,
                        currency,
                    )?,
                    CFKind::Fixed,
                    accrual_factor,
                    Some(coupon_rate),
                )
                .with_accrual(period.accrual(
                    period.get_accrual_start(),
                    period.get_accrual_end(),
                    None,
                )?)
                .build()?,
            );
        }
        if !periods.is_empty() {
            flows.push({
                // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                let cash = self.notional;
                CashFlowParams::new(
                    self.principal_payment_date()?,
                    None,
                    cash,
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(cash.checked_neg(), self.principal_payment_date()?)
                .build()?
            });
        }
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: self.issue_date,
                balance: self.notional,
                through_date: self.principal_payment_date()?.max(self.maturity),
            }),
            finstack_quant_cashflows::builder::CashFlowMeta {
                issue_date: Some(self.issue_date),
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )
    }

    /// Real accrued interest at `as_of` on the real schedule, from the shared
    /// schedule accrual engine. ACT/ACT ICMA uses the coupon's own frequency.
    pub(super) fn real_accrued_from(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: Date,
    ) -> Result<f64> {
        Ok(crate::bond::pricing::settlement::settlement_accrual(
            schedule,
            as_of,
            schedule
                .get_opening()
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation("missing real principal".into())
                })?
                .balance
                .currency(),
            &[],
        )?
        .amount())
    }

    /// Real flows paid on or after `as_of` (earlier flows are settled).
    fn real_flows_from(
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: Date,
    ) -> Vec<(Date, Money)> {
        schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() >= as_of)
            .map(|cf| (cf.get_date(), cf.get_amount()))
            .collect()
    }

    /// Contractual yield times retaining the real schedule's coupon metadata.
    pub(super) fn real_flow_times(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: Date,
    ) -> Result<Vec<(Date, f64, Money)>> {
        use crate::bond::pricing::quote_conversions::{IcmaClock, act365l_flow_times, flow_times};
        let flows = Self::real_flows_from(schedule, as_of);
        match self.day_count {
            DayCount::Act365L => {}
            DayCount::ActActIsma => {
                return IcmaClock::new(self.period_params())?.flow_times(&flows, as_of);
            }
            day_count => return flow_times(day_count, &flows, as_of),
        }
        let coupons = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind().is_coupon())
            .map(|flow| {
                let (start, end) = flow
                    .get_accrual()
                    .as_ref()
                    .and_then(|accrual| accrual.get_context().get_coupon_period())
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "ACT/365L real yield requires full contractual coupon metadata".into(),
                        )
                    })?;
                Ok((flow.get_date(), start, end))
            })
            .collect::<Result<Vec<_>>>()?;
        act365l_flow_times(&coupons, &flows, as_of)
    }

    /// Calculate real yield (yield in real terms, before inflation)
    ///
    /// Computes the internal rate of return of the **unadjusted (real) cashflows**
    /// against the **real price** (clean price + real accrued interest).
    ///
    /// This is the standard "Real Yield" quoted for TIPS and other linkers.
    /// ACT/365L timing retains the real schedule's full coupon denominators;
    /// payment adjustment does not extend the contractual quoted-yield clock.
    ///
    /// # Arguments
    ///
    /// * `clean_price` - Unindexed real clean price as a percentage of par (100 = par),
    ///   finite and strictly positive; real accrued interest is added for the yield solve.
    /// * `as_of` - Settlement date for real accrued interest and remaining contractual yield times.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The clean price is non-positive or non-finite
    /// - No remaining real cashflow has positive yield time
    /// - The YTM solver fails to converge
    /// - ACT/365L settlement is after the contractual end of an unpaid coupon
    pub fn real_yield(&self, clean_price: f64, as_of: Date) -> Result<f64> {
        use crate::bond::pricing::quote_conversions::YieldCompounding;
        use crate::bond::pricing::ytm_solver::{YtmPricingSpec, solve_ytm_timed};

        if !clean_price.is_finite() || clean_price <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "clean price must be finite and positive, got {clean_price}"
            )));
        }

        // 1. Build real cashflows (unadjusted for inflation)
        let schedule = self.real_cashflow_schedule()?;
        let flows = self.real_flow_times(&schedule, as_of)?;
        // A settlement-date payment alone has no yield sensitivity.
        // Reject it before trying to bracket a root on a constant PV.
        if !flows.iter().any(|(_, time, _)| *time > 0.0) {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }

        // 2. Calculate Real Accrued Interest
        // Needed to convert Clean Real Price -> Dirty Real Price
        let real_accrued = self.real_accrued_from(&schedule, as_of)?;

        // 3. Calculate Target Dirty Real Price
        // Price is per 100 notional.
        let target_dirty_price_val = (clean_price / 100.0 * self.notional.amount()) + real_accrued;
        let target_price =
            Money::from_model_value(target_dirty_price_val, self.notional.currency())?;

        let spec = YtmPricingSpec {
            day_count: self.day_count,
            notional: self.notional,
            coupon_rate: self.real_coupon_rate()?,
            compounding: YieldCompounding::Street,
            frequency: self.frequency,
        };

        // 4. Solve yield that matches the target real price to PV of real flows
        // The solver handles convergence internally; we propagate any solver errors
        // rather than clamping, so callers can detect and handle extreme cases.
        solve_ytm_timed(&flows, target_price, spec)
    }

    /// Calculate real yield under an explicit dated quote convention and explicit
    /// solver controls (Rec 05 §2, §3).
    ///
    /// Includes same-day entitled cash `C0` (`t == 0`) in `P(y) = C0 + Σ_{t>0} C_i D_i(y)`,
    /// uses the exact checked one-factor inverse when all positive-time flows share one
    /// factor coordinate, and otherwise solves via Brent strictly inside
    /// `[controls.lower_bound, controls.upper_bound]` with an explicit native dirty-price
    /// residual check.
    ///
    /// # Arguments
    ///
    /// * `clean_price` - Unindexed real clean price as percentage of par (positive, finite).
    /// * `as_of` - Settlement date for real accrued interest and yield timing.
    /// * `convention` - Elected real-yield formula (`Street`, `TipsAuction`,
    ///   `UkDmo3Month`, or `FrenchCnoAnnual`).
    /// * `controls` - Explicit yield bracket, yield tolerance, native dirty-price
    ///   residual tolerance, and iteration budget.
    pub fn real_yield_with_convention(
        &self,
        clean_price: f64,
        as_of: Date,
        convention: RealYieldConvention,
        controls: RealYieldSolverControls,
    ) -> Result<f64> {
        use finstack_quant_core::math::solver::BrentSolver;

        controls.validate()?;
        if !clean_price.is_finite() || clean_price <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "clean price must be finite and positive, got {clean_price}"
            )));
        }
        let schedule = self.real_cashflow_schedule()?;
        let flows = self.real_flow_times(&schedule, as_of)?;
        if flows.iter().any(|(_, t, _)| !t.is_finite() || *t < 0.0) {
            return Err(finstack_quant_core::Error::Validation(
                "real yield cashflow times must be finite and non-negative".into(),
            ));
        }
        if !flows.iter().any(|(_, time, _)| *time > 0.0) {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        if flows
            .iter()
            .any(|(_, t, amt)| *t > 0.0 && (!amt.amount().is_finite() || amt.amount() < 0.0))
        {
            return Err(finstack_quant_core::Error::Validation(
                "positive-time real cashflows must be finite and non-negative".into(),
            ));
        }
        let c0: f64 = flows
            .iter()
            .filter(|(_, t, _)| *t == 0.0)
            .map(|(_, _, amt)| amt.amount())
            .sum();
        let target_dirty = (clean_price / 100.0 * self.notional.amount())
            + self.real_accrued_from(&schedule, as_of)?;
        let target_future = target_dirty - c0;
        if !target_dirty.is_finite()
            || target_dirty <= 0.0
            || !target_future.is_finite()
            || target_future <= 0.0
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield requires finite positive target dirty ({target_dirty}) strictly above \
                 same-day cash C0 ({c0})"
            )));
        }
        if convention == RealYieldConvention::Street && c0 == 0.0 {
            return self.real_yield(clean_price, as_of);
        }

        let (f_first, full_offsets) =
            self.validate_and_quote_geometry(convention, &schedule, as_of, &flows)?;

        // Check if all positive-time flows share a single yield coordinate -> exact 1-factor inverse (Rec 05 §3).
        let positive_flows: Vec<(f64, f64, f64)> = flows
            .iter()
            .zip(&full_offsets)
            .filter(|((_, t, _), _)| *t > 0.0)
            .map(|((_, t, amt), k)| (*t, *k, amt.amount()))
            .collect();
        if let Some(&(t0, k0, _)) = positive_flows.first()
            && positive_flows
                .iter()
                .all(|&(t, k, _)| (t - t0).abs() <= 1e-12 && (k - k0).abs() <= 1e-12)
        {
            let c1: f64 = positive_flows.iter().map(|(_, _, a)| *a).sum();
            if c1 <= 0.0 {
                return Err(finstack_quant_core::InputError::TooFewPoints.into());
            }
            let ratio = c1 / target_future;
            let exact_y = match convention {
                RealYieldConvention::TipsAuction if k0 == 0.0 => {
                    if f_first <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(
                            "TIPS auction one-factor inverse requires positive f_first".into(),
                        ));
                    }
                    (2.0 / f_first) * (ratio - 1.0)
                }
                RealYieldConvention::UkDmo3Month => {
                    let exp = f_first + k0;
                    if exp <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(
                            "UK DMO 3-month one-factor inverse requires positive exponent".into(),
                        ));
                    }
                    2.0 * (ratio.powf(1.0 / exp) - 1.0)
                }
                RealYieldConvention::FrenchCnoAnnual => ratio.powf(1.0 / t0) - 1.0,
                RealYieldConvention::Street => {
                    let m = self.frequency.payments_per_year()?;
                    m * (ratio.powf(1.0 / (m * t0)) - 1.0)
                }
                RealYieldConvention::TipsAuction => f64::NAN,
            };
            if exact_y.is_finite() {
                let repriced = self.real_dirty_price_at_yield(
                    exact_y,
                    convention,
                    &flows,
                    f_first,
                    &full_offsets,
                )?;
                if (repriced - target_dirty).abs() <= controls.price_residual_tolerance {
                    return Ok(exact_y);
                }
            }
        }

        let price_fn = |y: f64| -> Result<f64> {
            self.real_dirty_price_at_yield(y, convention, &flows, f_first, &full_offsets)
        };

        let solver = BrentSolver::new(controls.yield_tolerance, controls.max_iterations)?;
        let lo = controls.lower_bound;
        let hi = controls.upper_bound;
        let f_lo = price_fn(lo)? - target_dirty;
        let f_hi = price_fn(hi)? - target_dirty;
        if f_lo.abs() <= controls.price_residual_tolerance {
            return Ok(lo);
        }
        if f_hi.abs() <= controls.price_residual_tolerance {
            return Ok(hi);
        }
        if f_lo.signum() == f_hi.signum() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield ({convention:?}) quote is not bracketed in [{lo}, {hi}]; dirty residuals are {f_lo} and {f_hi}"
            )));
        }
        let y = solver.solve_in_bracket(|r| Ok(price_fn(r)? - target_dirty), lo, hi)?;
        let residual = (price_fn(y)? - target_dirty).abs();
        if !residual.is_finite() || residual > controls.price_residual_tolerance {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield ({convention:?}) residual check failed: |P(y) - P_target| = {residual} > {}",
                controls.price_residual_tolerance
            )));
        }
        Ok(y)
    }

    /// Market-aware real-yield calculation under an explicit convention and controls.
    ///
    /// In addition to [`Self::real_yield_with_convention`], rejects the UK DMO
    /// 3-month real branch once the redemption-determining RPI has published
    /// (Rec 05 §2: post-fixing DMO gilts quote nominal yield on fixed indexed cash).
    ///
    /// # Arguments
    ///
    /// * `clean_price` - Unindexed real clean price as percentage of par (positive, finite).
    /// * `as_of` - Settlement date for real accrued interest and yield timing.
    /// * `convention` - Elected real-yield formula.
    /// * `controls` - Explicit solver bounds, tolerances, and iteration budget.
    /// * `market` - Market context used to verify UK DMO pre-fixing eligibility.
    pub fn real_yield_with_convention_in_market(
        &self,
        clean_price: f64,
        as_of: Date,
        convention: RealYieldConvention,
        controls: RealYieldSolverControls,
        market: &MarketContext,
    ) -> Result<f64> {
        if convention == RealYieldConvention::UkDmo3Month
            && self.is_redemption_index_known(market)?
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "InflationLinkedBond '{}': UK DMO 3-month gilt is past its redemption-determining \
                 RPI fixing; post-fixing DMO quotes are nominal and do not supply a market real yield",
                self.id
            )));
        }
        self.real_yield_with_convention(clean_price, as_of, convention, controls)
    }

    fn real_dirty_price_at_yield(
        &self,
        y: f64,
        convention: RealYieldConvention,
        flows: &[(Date, f64, Money)],
        f_first: f64,
        full_offsets: &[f64],
    ) -> Result<f64> {
        let mut sum = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for ((_, t, amt), k) in flows.iter().zip(full_offsets) {
            if *t == 0.0 {
                sum.add(amt.amount())?;
                continue;
            }
            let df = match convention {
                RealYieldConvention::TipsAuction => {
                    let base1 = 1.0 + y * f_first / 2.0;
                    let base2 = 1.0 + y / 2.0;
                    if !base1.is_finite() || base1 <= 0.0 || !base2.is_finite() || base2 <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "TIPS auction yield {y} leaves compounding domain (1+yf/2={base1}, 1+y/2={base2})"
                        )));
                    }
                    1.0 / (base1 * base2.powf(*k))
                }
                RealYieldConvention::UkDmo3Month => {
                    let base = 1.0 + y / 2.0;
                    if !base.is_finite() || base <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "UK DMO 3-month yield {y} leaves compounding domain (1+y/2={base})"
                        )));
                    }
                    base.powf(-(f_first + *k))
                }
                RealYieldConvention::FrenchCnoAnnual => {
                    let base = 1.0 + y;
                    if !base.is_finite() || base <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "French CNO annual yield {y} leaves compounding domain (1+y={base})"
                        )));
                    }
                    base.powf(-*t)
                }
                RealYieldConvention::Street => {
                    let m = self.frequency.payments_per_year()?;
                    let base = 1.0 + y / m;
                    if !base.is_finite() || base <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Street yield {y} leaves compounding domain (1+y/m={base})"
                        )));
                    }
                    base.powf(-m * *t)
                }
            };
            sum.add(amt.amount() * df)?;
        }
        let total = sum.get_total()?;
        if !total.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "non-finite real bond price at yield {y}"
            )));
        }
        Ok(total)
    }

    /// Analytic modified real duration under an explicit dated quote convention (Rec 05 §3).
    ///
    /// Returns `-P'(y) / P(y)` in years using the exact derivative of each
    /// convention's discount factor, keeping same-day entitled cash `C0` in the
    /// denominator with zero derivative.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Settlement date for real yield inversion and duration timing.
    /// * `convention` - Elected real-yield formula.
    /// * `controls` - Required explicit solver controls for non-Street conventions
    ///   (or when same-day cash `C0` is present); ignored for pure Street without `C0`.
    pub fn real_duration_with_convention(
        &self,
        as_of: Date,
        convention: RealYieldConvention,
        controls: Option<RealYieldSolverControls>,
    ) -> Result<f64> {
        let clean = self.quoted_clean_price_pct("Real duration")?;
        let y = match convention {
            RealYieldConvention::Street => {
                if let Some(ctrl) = controls {
                    self.real_yield_with_convention(clean, as_of, convention, ctrl)?
                } else {
                    self.real_yield(clean, as_of)?
                }
            }
            _ => {
                let ctrl = controls.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "InflationLinkedBond '{}': real_duration_with_convention ({convention:?}) \
                         requires explicit RealYieldSolverControls",
                        self.id
                    ))
                })?;
                self.real_yield_with_convention(clean, as_of, convention, ctrl)?
            }
        };
        let schedule = self.real_cashflow_schedule()?;
        let flows = self.real_flow_times(&schedule, as_of)?;
        let (f_first, full_offsets) =
            self.validate_and_quote_geometry(convention, &schedule, as_of, &flows)?;
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut weighted = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for ((_, t, amt), k) in flows.iter().zip(&full_offsets) {
            if *t == 0.0 {
                // Same-day entitled cash stays in the denominator with zero derivative (Rec 05 §3).
                pv.add(amt.amount())?;
                continue;
            }
            let (df, g) = match convention {
                RealYieldConvention::TipsAuction => {
                    let b1 = 1.0 + y * f_first / 2.0;
                    let b2 = 1.0 + y / 2.0;
                    (
                        1.0 / (b1 * b2.powf(*k)),
                        (f_first / 2.0) / b1 + (*k / 2.0) / b2,
                    )
                }
                RealYieldConvention::UkDmo3Month => {
                    let b = 1.0 + y / 2.0;
                    (b.powf(-(f_first + *k)), ((f_first + *k) / 2.0) / b)
                }
                RealYieldConvention::FrenchCnoAnnual => {
                    let b = 1.0 + y;
                    (b.powf(-*t), *t / b)
                }
                RealYieldConvention::Street => {
                    let m = self.frequency.payments_per_year()?;
                    let b = 1.0 + y / m;
                    if !b.is_finite() || b <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "real duration compounding factor (1 + y/m) must be positive and finite, got {b}"
                        )));
                    }
                    (b.powf(-m * *t), *t / b)
                }
            };
            let cf_pv = amt.amount() * df;
            pv.add(cf_pv)?;
            weighted.add(cf_pv * g)?;
        }
        let p0 = pv.get_total()?;
        if !p0.is_finite() || p0 <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real duration requires positive finite dirty real PV, got {p0}"
            )));
        }
        Ok(weighted.get_total()? / p0)
    }

    /// Validate convention/issue preconditions and extract exact ICMA `Act/Act`
    /// fractional first period `f = r / s` plus integer subsequent full-period
    /// offsets `k >= 0` (Rec 05 §2).
    fn validate_and_quote_geometry(
        &self,
        convention: RealYieldConvention,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: Date,
        flows: &[(Date, f64, Money)],
    ) -> Result<(f64, Vec<f64>)> {
        use crate::bond::pricing::quote_conversions::IcmaClock;

        match convention {
            RealYieldConvention::TipsAuction => {
                if self.indexation_method != IndexationMethod::Tips {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "TIPS auction real yield requires IndexationMethod::Tips, got {:?}",
                        self.indexation_method
                    )));
                }
                if self.frequency != Tenor::semi_annual() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "TIPS auction real yield requires semi-annual frequency, got {}",
                        self.frequency
                    )));
                }
            }
            RealYieldConvention::UkDmo3Month => {
                if self.indexation_method != IndexationMethod::Uk {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "UK DMO 3-month real yield requires IndexationMethod::Uk, got {:?}",
                        self.indexation_method
                    )));
                }
                if self.frequency != Tenor::semi_annual() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "UK DMO 3-month real yield requires semi-annual frequency, got {}",
                        self.frequency
                    )));
                }
                if self.lag != InflationLag::months(3) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "UK DMO 3-month real yield requires a 3-month lag, got {:?}",
                        self.lag
                    )));
                }
            }
            RealYieldConvention::FrenchCnoAnnual => {
                if self.indexation_method != IndexationMethod::French {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "French CNO annual real yield requires IndexationMethod::French, got {:?}",
                        self.indexation_method
                    )));
                }
                if self.frequency != Tenor::annual() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "French CNO annual real yield requires annual frequency, got {}",
                        self.frequency
                    )));
                }
                if self.day_count != DayCount::ActActIsma {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "French CNO annual real yield requires ActActIsma theoretical quote time, got {:?}",
                        self.day_count
                    )));
                }
                let raw_flows = Self::real_flows_from(schedule, as_of);
                let _ = IcmaClock::new(self.period_params())?.flow_times(&raw_flows, as_of)?;
                return Ok((0.0, vec![0.0; flows.len()]));
            }
            RealYieldConvention::Street => {
                return Ok((0.0, vec![0.0; flows.len()]));
            }
        }

        let raw_flows = Self::real_flows_from(schedule, as_of);
        let icma_times = IcmaClock::new(self.period_params())?.flow_times(&raw_flows, as_of)?;
        let first_icma_t = icma_times
            .iter()
            .filter(|(_, t, _)| *t > 0.0)
            .map(|(_, t, _)| *t)
            .min_by(|a, b| a.total_cmp(b))
            .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
        let f_first = first_icma_t * 2.0;
        let offsets = icma_times
            .iter()
            .map(|(_, t, _)| {
                if *t <= 0.0 {
                    0.0
                } else {
                    ((*t - first_icma_t) * 2.0).round().max(0.0)
                }
            })
            .collect();
        Ok((f_first, offsets))
    }

    /// Calculate breakeven inflation against an explicitly identified comparable
    /// nominal coupon bond (Rec 05 §4).
    ///
    /// Computes the nominal bond's YTM on its own quoted convention, solves this
    /// bond's real yield under its elected [`Self::real_yield_convention`], converts
    /// both yields to continuous log-growth, and returns `expm1(g_nominal - g_real)`
    /// as an effective annual decimal.
    ///
    /// # Arguments
    ///
    /// * `nominal_bond` - Comparable nominal coupon bond in the same currency.
    /// * `nominal_clean_price_pct` - Clean quote of the nominal bond (% of par).
    /// * `market` - Market context used to resolve the nominal bond's YTM and UK DMO pre-fixing state.
    /// * `as_of` - Common valuation/quote date.
    pub fn breakeven_inflation_vs_bond(
        &self,
        nominal_bond: &crate::bond::Bond,
        nominal_clean_price_pct: f64,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::math::Compounding;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        use std::num::NonZeroU32;

        if nominal_bond.notional.currency() != self.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "breakeven nominal bond currency ({}) must match ILB currency ({})",
                nominal_bond.notional.currency(),
                self.notional.currency()
            )));
        }
        let t = self.years_to_maturity(as_of)?;
        if t <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "breakeven inflation requires a positive remaining horizon".into(),
            ));
        }
        let mut quoted_nominal = nominal_bond.clone();
        quoted_nominal
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(nominal_clean_price_pct);
        let res = quoted_nominal
            .price_with_metrics(market, as_of, &[MetricId::Ytm], PricingOptions::default())
            .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
        let nom_ytm = *res
            .get_measures()
            .get(MetricId::Ytm.as_str())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("nominal bond did not return YTM".into())
            })?;
        let g_nom =
            nominal_bond
                .quote_compounding
                .convert_rate(nom_ytm, t, &Compounding::Continuous)?;
        let real_clean = self.quoted_clean_price_pct("Breakeven inflation")?;
        let (real_y, real_compounding) = match self.real_yield_convention {
            RealYieldConvention::Street => {
                let periods = self
                    .frequency
                    .months()
                    .filter(|&months| 12_u32.is_multiple_of(months))
                    .and_then(|months| NonZeroU32::new(12 / months))
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "breakeven inflation requires integral Street periods per year".into(),
                        )
                    })?;
                (
                    self.real_yield(real_clean, as_of)?,
                    Compounding::Periodic(periods),
                )
            }
            RealYieldConvention::TipsAuction | RealYieldConvention::UkDmo3Month => {
                let ctrl = self.real_yield_solver_controls.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "InflationLinkedBond '{}': breakeven_inflation_vs_bond ({:?}) requires \
                         explicit real_yield_solver_controls",
                        self.id, self.real_yield_convention
                    ))
                })?;
                (
                    self.real_yield_with_convention_in_market(
                        real_clean,
                        as_of,
                        self.real_yield_convention,
                        ctrl,
                        market,
                    )?,
                    Compounding::SEMI_ANNUAL,
                )
            }
            RealYieldConvention::FrenchCnoAnnual => {
                let ctrl = self.real_yield_solver_controls.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "InflationLinkedBond '{}': breakeven_inflation_vs_bond (FrenchCnoAnnual) \
                         requires explicit real_yield_solver_controls",
                        self.id
                    ))
                })?;
                (
                    self.real_yield_with_convention(
                        real_clean,
                        as_of,
                        RealYieldConvention::FrenchCnoAnnual,
                        ctrl,
                    )?,
                    Compounding::ANNUAL,
                )
            }
        };
        let g_real = real_compounding.convert_rate(real_y, t, &Compounding::Continuous)?;
        let breakeven = finstack_quant_core::math::elementary::expm1(g_nom - g_real);
        if !breakeven.is_finite() || breakeven <= -1.0 {
            return Err(finstack_quant_core::Error::Computation(
                "breakeven inflation outside representable range".into(),
            ));
        }
        Ok(breakeven)
    }

    /// Calculate breakeven inflation rate
    ///
    /// Uses the exact Fisher equation:
    /// `(1 + nominal) = (1 + real) × (1 + inflation)`
    ///
    /// Solving for inflation:
    /// `breakeven = (1 + nominal_eff) / (1 + real_eff) - 1`
    ///
    /// where both yields are expressed in **effective-annual compounding** before
    /// the Fisher identity is applied.  The Fisher identity is only exact when
    /// both legs share the same compounding basis; mixing conventions (e.g.
    /// a continuous nominal with a semi-annual real yield) introduces a
    /// systematic bias of several basis points.
    ///
    /// # Arguments
    ///
    /// * `nominal_bond_yield` — yield of the comparable nominal bond, quoted in
    ///   **effective-annual (annually-compounded)** convention.
    /// * `as_of` — Date of both quotes, strictly before economic maturity.
    ///
    /// # Errors
    ///
    /// Rejects invalid yields, missing quotes, nonpositive remaining horizons,
    /// fractional Street compounding frequencies and unrepresentable results.
    pub fn breakeven_inflation(
        &self,
        nominal_bond_yield: f64,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::math::Compounding;
        use std::num::NonZeroU32;

        let t = self.years_to_maturity(as_of)?;
        if t <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "breakeven inflation requires a positive remaining horizon".into(),
            ));
        }
        // Street yield is quoted per regular coupon period. It admits a
        // periodic annualization only for a whole number of periods per year.
        let periods = self
            .frequency
            .months()
            .filter(|&months| 12_u32.is_multiple_of(months))
            .and_then(|months| NonZeroU32::new(12 / months))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "breakeven inflation requires integral Street periods per year".into(),
                )
            })?;
        let nominal =
            Compounding::ANNUAL.convert_rate(nominal_bond_yield, t, &Compounding::Continuous)?;
        let clean_price = self.quoted_clean_price_pct("Breakeven inflation")?;
        let real_yield_street = self.real_yield(clean_price, as_of)?;
        let real = Compounding::Periodic(periods).convert_rate(
            real_yield_street,
            t,
            &Compounding::Continuous,
        )?;
        let breakeven = finstack_quant_core::math::elementary::expm1(nominal - real);
        if !breakeven.is_finite() || breakeven <= -1.0 {
            return Err(finstack_quant_core::Error::Computation(
                "breakeven inflation outside representable range".into(),
            ));
        }
        Ok(breakeven)
    }

    /// Calculate inflation-adjusted duration (Real Duration)
    ///
    /// Computes the exact analytic modified duration `-P'(y) / P(y)` of the bond
    /// based on its real (unadjusted) cashflows under [`Self::real_yield_convention`]
    /// (Rec 05 §3).
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation/settlement date; the real yield is solved from
    ///   `instrument_pricing_overrides.market_quotes.quoted_clean_price_pct` at
    ///   this date.
    pub fn real_duration(&self, as_of: Date) -> Result<f64> {
        self.real_duration_with_convention(
            as_of,
            self.real_yield_convention,
            self.real_yield_solver_controls,
        )
    }

    /// Build the nominal cashflow schedule and row-aligned prepared ratio
    /// decomposition in one pass (Rec 04 §5, §8).
    ///
    /// Applies issue-specific legal reference/ratio rounding and per-100 cash
    /// rounding (UK DMO 3m 6-dp half-up / 8m 4-dp truncation) to known payments,
    /// while projected payments retain unrounded forward ratios and Black floor
    /// time value.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context with inflation index, projection curve, and
    ///   optional floor volatility surface.
    /// * `as_of` - Valuation date for publication-expiry option timing.
    pub fn prepared_nominal_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(
        finstack_quant_cashflows::builder::CashFlowSchedule,
        Vec<super::indexation::PreparedPaymentRatio>,
    )> {
        if self.issue_date >= self.maturity {
            let empty = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                ),
            )?;
            return Ok((empty, Vec::new()));
        }
        let periods = self.periods()?;
        let coupon_rate = self.real_coupon_rate()?;
        let notional_amt = self.notional.amount();
        let scale_from_per_100 = notional_amt / 100.0;

        let mut detailed_flows = Vec::with_capacity(periods.len() + 1);
        let mut prepared_ratios = Vec::with_capacity(periods.len() + 1);
        for period in &periods {
            let accrual_factor = period.get_accrual_year_fraction().max(0.0);
            let detail = self.payment_index_ratio_detail(
                period.get_unadjusted_end(),
                curves,
                as_of,
                self.deflation_protection == DeflationProtection::AllPayments,
            )?;
            let nominal_amount = if detail.is_known {
                let cash_per_100 = 100.0 * coupon_rate * accrual_factor * detail.applied_multiplier;
                let rounded_per_100 = super::indexation::round_cash_per_100_for_issue(
                    self.indexation_method,
                    self.lag,
                    cash_per_100,
                )?;
                rounded_per_100 * scale_from_per_100
            } else {
                notional_amt * coupon_rate * accrual_factor * detail.applied_multiplier
            };
            detailed_flows.push(
                finstack_quant_core::cashflow::CashFlowParams::new(
                    period.get_payment_date(),
                    None,
                    Money::from_model_value(nominal_amount, self.notional.currency())?,
                    finstack_quant_core::cashflow::CFKind::InflationCoupon,
                    accrual_factor,
                    Some(coupon_rate),
                )
                .with_accrual(period.accrual(
                    period.get_accrual_start(),
                    period.get_accrual_end(),
                    None,
                )?)
                .build()?,
            );
            prepared_ratios.push(detail);
        }

        let principal_date = self.principal_payment_date()?;
        {
            let detail = self.payment_index_ratio_detail(
                self.maturity,
                curves,
                as_of,
                self.deflation_protection != DeflationProtection::None,
            )?;
            // Indexed cash settles the redemption of the bond's real face.
            let cash = if detail.is_known {
                let cash_per_100 = 100.0 * detail.applied_multiplier;
                let rounded_per_100 = super::indexation::round_cash_per_100_for_issue(
                    self.indexation_method,
                    self.lag,
                    cash_per_100,
                )?;
                Money::from_model_value(
                    rounded_per_100 * scale_from_per_100,
                    self.notional.currency(),
                )?
            } else {
                self.notional.checked_mul_f64(detail.applied_multiplier)?
            };
            detailed_flows.push(
                finstack_quant_core::cashflow::CashFlowParams::new(
                    principal_date,
                    None,
                    cash,
                    finstack_quant_core::cashflow::CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(self.notional.checked_neg(), principal_date)
                .build()?,
            );
            prepared_ratios.push(detail);
        }

        let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            detailed_flows,
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: self.issue_date,
                balance: self.notional,
                through_date: principal_date.max(self.maturity),
            }),
            finstack_quant_cashflows::builder::CashFlowMeta {
                issue_date: Some(self.issue_date),
                maturity: Some(self.maturity),
                representation:
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )?;
        Ok((schedule, prepared_ratios))
    }
}

// Explicit Instrument trait implementation (replaces macro for better IDE visibility)
impl finstack_quant_valuations_core::instruments::Instrument for InflationLinkedBond {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn cashflow_export_terms(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        // Single-pass prepared decomposition (Rec 04 §8): no second index lookup
        // by payment date; exports the exact applied multiplier used by PV.
        let (schedule, prepared_ratios) = self.prepared_nominal_schedule(market, as_of)?;
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(schedule);
        terms.index_ratios = Some(
            prepared_ratios
                .into_iter()
                .map(|r| Some(r.applied_multiplier))
                .collect(),
        );
        Ok(terms)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::InflationLinkedBond,
        crate::FIXED_INCOME
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut deps = MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_inflation_curve(self.inflation_index_id.clone());
        if let Some(id) = &self.floor_vol_surface_id {
            deps.add_volatility_dependency(
                finstack_quant_valuations_core::instruments::VolatilityDependency::new(
                    id.clone(),
                    None,
                    Some(1.0),
                ),
            );
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        if as_of > self.principal_payment_date()? {
            return Ok(finstack_quant_core::money::Money::from((
                0_i64,
                self.notional.currency(),
            )));
        }
        // Holder view: a coupon settling on `as_of` is no longer owed.
        finstack_quant_valuations_core::instruments::pricing::discounting::schedule_pv(
            self,
            curves,
            as_of,
            &self.discount_curve_id,
            false,
        )
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        if as_of > self.principal_payment_date()? {
            return Ok((0.0, self.notional.currency()));
        }
        let schedule =
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(self, curves, as_of)?;
        use finstack_quant_core::market_data::traits::Discounting;
        let disc = curves.get_discount(self.discount_curve_id.as_str())?;
        let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for cf in schedule.get_flows() {
            if cf.get_kind().is_cash_settlement() && cf.get_date() > as_of {
                let df = disc.df_between_dates(as_of, cf.get_date())?;
                total.add(cf.get_amount().amount() * df)?;
            }
        }
        Ok((total.get_total()?, self.notional.currency()))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.maturity)
    }

    fn last_payment_date(&self, _curves: &MarketContext, _as_of: Date) -> Result<Option<Date>> {
        self.principal_payment_date().map(Some)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for InflationLinkedBond {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.prepared_nominal_schedule(curves, as_of)
            .map(|(schedule, _)| schedule)
    }
}
