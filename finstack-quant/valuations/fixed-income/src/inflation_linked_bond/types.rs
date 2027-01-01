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
    PartialEq,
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

    /// Calculate real yield under an explicit dated quote convention (Rec 05 §2).
    ///
    /// # Arguments
    ///
    /// * `clean_price` - Unindexed real clean price as percentage of par (positive, finite).
    /// * `as_of` - Settlement date for real accrued interest and yield timing.
    /// * `convention` - Elected real-yield formula (`Street`, `TipsAuction`,
    ///   `UkDmo3Month`, or `FrenchCnoAnnual`).
    pub fn real_yield_with_convention(
        &self,
        clean_price: f64,
        as_of: Date,
        convention: RealYieldConvention,
    ) -> Result<f64> {
        use finstack_quant_core::math::solver::BrentSolver;

        if convention == RealYieldConvention::Street {
            return self.real_yield(clean_price, as_of);
        }
        if !clean_price.is_finite() || clean_price <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "clean price must be finite and positive, got {clean_price}"
            )));
        }
        let schedule = self.real_cashflow_schedule()?;
        let flows = self.real_flow_times(&schedule, as_of)?;
        if !flows.iter().any(|(_, time, _)| *time > 0.0) {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let target_dirty = (clean_price / 100.0 * self.notional.amount())
            + self.real_accrued_from(&schedule, as_of)?;

        let (f_first, full_offsets) =
            self.validate_and_semi_annual_offsets(convention, &schedule, as_of, &flows)?;
        let price_fn = |y: f64| -> Result<f64> {
            let mut sum = 0.0;
            for ((_, t, amt), k) in flows.iter().zip(&full_offsets) {
                if *t <= 0.0 {
                    continue;
                }
                let df = match convention {
                    RealYieldConvention::TipsAuction => {
                        let base1 = 1.0 + y * f_first / 2.0;
                        let base2 = 1.0 + y / 2.0;
                        if !base1.is_finite() || base1 <= 0.0 || !base2.is_finite() || base2 <= 0.0
                        {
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
                sum += amt.amount() * df;
            }
            if !sum.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "non-finite real bond price at yield {y}"
                )));
            }
            Ok(sum)
        };

        let solver = BrentSolver::new(1e-12, 200)?;
        let lo = -0.50;
        let hi = 1.00;
        let f_lo = price_fn(lo)? - target_dirty;
        let f_hi = price_fn(hi)? - target_dirty;
        if f_lo.abs() <= 1e-10 * self.notional.amount().max(1.0) {
            return Ok(lo);
        }
        if f_hi.abs() <= 1e-10 * self.notional.amount().max(1.0) {
            return Ok(hi);
        }
        if f_lo.signum() == f_hi.signum() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield ({convention:?}) quote is not bracketed in [{lo}, {hi}]; dirty residuals are {f_lo} and {f_hi}"
            )));
        }
        let y = solver.solve_in_bracket(|r| Ok(price_fn(r)? - target_dirty), lo, hi)?;
        let residual = (price_fn(y)? - target_dirty).abs();
        let tol = 1e-6 * self.notional.amount().max(1.0);
        if !residual.is_finite() || residual > tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real yield ({convention:?}) residual check failed: |P(y) - P_target| = {residual} > {tol}"
            )));
        }
        Ok(y)
    }

    /// Analytic modified real duration under an explicit dated quote convention (Rec 05 §3).
    ///
    /// Returns `-P'(y) / P(y)` in years using the exact derivative of each
    /// convention's discount factor.
    pub fn real_duration_with_convention(
        &self,
        as_of: Date,
        convention: RealYieldConvention,
    ) -> Result<f64> {
        if convention == RealYieldConvention::Street {
            return self.real_duration(as_of, 1.0);
        }
        let clean = self.quoted_clean_price_pct("Real duration")?;
        let y = self.real_yield_with_convention(clean, as_of, convention)?;
        let schedule = self.real_cashflow_schedule()?;
        let flows = self.real_flow_times(&schedule, as_of)?;
        let (f_first, full_offsets) =
            self.validate_and_semi_annual_offsets(convention, &schedule, as_of, &flows)?;
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut weighted = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for ((_, t, amt), k) in flows.iter().zip(&full_offsets) {
            if *t <= 0.0 {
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

    /// Validate convention preconditions and extract exact ICMA `Act/Act`
    /// fractional first period `f = r / s` plus integer subsequent full-period
    /// offsets `k >= 0` (Rec 05 §2).
    fn validate_and_semi_annual_offsets(
        &self,
        convention: RealYieldConvention,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: Date,
        flows: &[(Date, f64, Money)],
    ) -> Result<(f64, Vec<f64>)> {
        use crate::bond::pricing::quote_conversions::IcmaClock;

        match convention {
            RealYieldConvention::TipsAuction => {
                if self.frequency != Tenor::semi_annual() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "TIPS auction real yield requires semi-annual frequency, got {}",
                        self.frequency
                    )));
                }
            }
            RealYieldConvention::UkDmo3Month => {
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
            RealYieldConvention::FrenchCnoAnnual | RealYieldConvention::Street => {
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
    /// Computes the nominal bond's YTM on its own quoted convention, converts both
    /// nominal and real yields to continuous log-growth, and returns
    /// `expm1(g_nominal - g_real)` as an effective annual decimal.
    ///
    /// # Arguments
    ///
    /// * `nominal_bond` - Comparable nominal coupon bond in the same currency.
    /// * `nominal_clean_price_pct` - Clean quote of the nominal bond (% of par).
    /// * `market` - Market context used to resolve the nominal bond's YTM.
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
        let real_y = self.real_yield(real_clean, as_of)?;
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
        let g_real =
            Compounding::Periodic(periods).convert_rate(real_y, t, &Compounding::Continuous)?;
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
    /// Computes the exact analytic modified duration of the bond based on its
    /// real (unadjusted) cashflows under Street compounding:
    /// `D_mod = -P'(y) / P(y) = (Σ t_i CF_i DF_i) / ((1 + y/m) Σ CF_i DF_i)`.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; the real yield is solved from
    ///   `instrument_pricing_overrides.market_quotes.quoted_clean_price_pct` at
    ///   this date.
    /// * `ytm_bump_bp` - Positive finite basis-point scale retained on the
    ///   signature for API compatibility; analytic duration does not depend on
    ///   bump size.
    pub fn real_duration(&self, as_of: Date, ytm_bump_bp: f64) -> Result<f64> {
        let base_clean = self.quoted_clean_price_pct("Real duration")?;
        if !ytm_bump_bp.is_finite() || ytm_bump_bp <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real duration ytm_bump_bp must be finite and positive, got {ytm_bump_bp}"
            )));
        }
        let y0 = self.real_yield(base_clean, as_of)?;
        let m = self.frequency.payments_per_year()?;
        let denom = 1.0 + y0 / m;
        if !denom.is_finite() || denom <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real duration compounding factor (1 + y/m) must be positive and finite, got {denom}"
            )));
        }
        let flows = self.real_flow_times(&self.real_cashflow_schedule()?, as_of)?;
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut weighted = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for &(_, t, amount) in &flows {
            if t > 0.0 {
                let df = denom.powf(-m * t);
                let cf_pv = amount.amount() * df;
                pv.add(cf_pv)?;
                weighted.add(t * cf_pv)?;
            }
        }
        let p0 = pv.get_total()?;
        if !p0.is_finite() || p0 <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "real duration requires positive finite dirty real PV, got {p0}"
            )));
        }
        Ok(weighted.get_total()? / (p0 * denom))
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
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(self, market, as_of)?,
        );
        let mut contractual_by_payment: finstack_quant_core::FxHashMap<Date, Date> = self
            .periods()?
            .into_iter()
            .map(|period| (period.get_payment_date(), period.get_unadjusted_end()))
            .collect();
        contractual_by_payment.insert(self.principal_payment_date()?, self.maturity);

        // Propagate index ratio lookup failures instead of silently exporting empty cells.
        // Store row-aligned ratios so same-day raw coupon and floored principal rows stay distinct.
        let mut ratios = Vec::with_capacity(terms.schedule.get_flows().len());
        for flow in terms.schedule.get_flows() {
            let reference_date = contractual_by_payment
                .get(&flow.get_date())
                .copied()
                .unwrap_or_else(|| flow.get_date());
            let raw_ratio = self.index_ratio_at_as_of(reference_date, market, as_of)?;
            let is_floored = match self.deflation_protection {
                DeflationProtection::None => false,
                DeflationProtection::MaturityOnly => {
                    matches!(
                        flow.get_kind(),
                        finstack_quant_core::cashflow::CFKind::Notional
                    )
                }
                DeflationProtection::AllPayments => matches!(
                    flow.get_kind(),
                    finstack_quant_core::cashflow::CFKind::Notional
                        | finstack_quant_core::cashflow::CFKind::Fixed
                        | finstack_quant_core::cashflow::CFKind::Stub
                ),
            };
            let ratio = if is_floored {
                raw_ratio.max(1.0)
            } else {
                raw_ratio
            };
            ratios.push(Some(ratio));
        }
        terms.index_ratios = Some(ratios);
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
        if self.issue_date >= self.maturity {
            return finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                ),
            );
        }
        let periods = self.periods()?;
        let coupon_rate = self.real_coupon_rate()?;

        let mut detailed_flows = Vec::with_capacity(periods.len() + 1);
        for period in &periods {
            let accrual_factor = period.get_accrual_year_fraction().max(0.0);
            let base_amount = self.notional.amount() * coupon_rate * accrual_factor;
            let ratio = self.payment_index_ratio(
                period.get_unadjusted_end(),
                curves,
                as_of,
                self.deflation_protection == DeflationProtection::AllPayments,
            )?;
            detailed_flows.push(
                finstack_quant_core::cashflow::CashFlowParams::new(
                    period.get_payment_date(),
                    None,
                    Money::from_model_value(base_amount * ratio, self.notional.currency())?,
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
        }

        let principal_date = self.principal_payment_date()?;
        {
            let principal_ratio = self.payment_index_ratio(
                self.maturity,
                curves,
                as_of,
                self.deflation_protection != DeflationProtection::None,
            )?;
            detailed_flows.push({
                // Indexed cash settles the redemption of the bond's real face.
                let cash = self.notional.checked_mul_f64(principal_ratio)?;
                finstack_quant_core::cashflow::CashFlowParams::new(
                    principal_date,
                    None,
                    cash,
                    finstack_quant_core::cashflow::CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(self.notional.checked_neg(), principal_date)
                .build()?
            });
        }

        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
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
        )
    }
}
