//! Zero-coupon Inflation Swap instrument and pricing implementation.

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CashFlowAccrual;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_core::math::{growth, proportional_change};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_core::validation;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::PayReceive;
use rust_decimal::Decimal;

/// Fixed-leg compounding exponent basis for zero-coupon inflation swaps (Rec 13 Cl. 5).
///
/// Keeps generic [`DayCount::OneOne`] as a single contractual unit (`1.0`) and
/// exposes the product-owned annual backward-rolled grid with short-front stub
/// prorating as an explicit election.
#[derive(
    PartialEq,
    Eq,
    Clone,
    Copy,
    Debug,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FixedCompoundingBasis {
    /// Evaluate `day_count.year_fraction(start_date, maturity)` directly.
    #[default]
    DayCount,
    /// Product-owned annual grid stepped backward from `maturity` with
    /// actual/actual short-front stub prorating (`full_years + stub_days / ref_year_days`).
    AnnualGridShortFront,
}

fn is_default_compounding_basis(basis: &FixedCompoundingBasis) -> bool {
    *basis == FixedCompoundingBasis::DayCount
}

/// Zero-coupon Inflation Swap instrument.
///
/// Represents a zero-coupon inflation swap where one party pays a fixed real rate
/// and the other receives the cumulative inflation over the swap's life. At maturity:
///
/// ```text
/// Inflation leg = Notional × [CPI(T_mat - Lag) / CPI(T_start - Lag) - 1]
/// Fixed leg     = Notional × [(1 + fixed_rate)^τ - 1]
/// ```
///
/// # Market Conventions
///
/// - **Lag**: Standard 3-month lag for US CPI/EUR HICP; 2-month for UK RPI
/// - **Day Count**: Standard fixed legs compound annually with 1/1 accrual per period
/// - **Business Day**: Payment dates adjusted per calendar; index observation typically unadjusted
///
/// # Validation
///
/// Call [`validate()`](Self::validate) to check structural invariants before pricing.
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
pub struct InflationSwap {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Notional in quote currency
    pub notional: Money,
    /// Start date of indexation
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Maturity date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Fixed real rate (as decimal)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub fixed_rate: Decimal,
    /// Inflation index identifier (e.g., US-CPI-U)
    pub inflation_index_id: CurveId,
    /// Contractual monthly publication, index base, seasonal basis, currency and release version.
    pub inflation_series: finstack_quant_core::market_data::scalars::InflationSeries,
    /// Discount curve identifier (quote currency)
    pub discount_curve_id: CurveId,
    /// Day count for accrual calculation (fixed leg compounding)
    pub day_count: DayCount,
    /// Fixed-leg compounding exponent basis (`DayCount` direct span vs product-owned
    /// `AnnualGridShortFront` stub prorating).
    #[builder(default)]
    #[serde(default, skip_serializing_if = "is_default_compounding_basis")]
    pub fixed_compounding_basis: FixedCompoundingBasis,
    /// Trade side
    pub side: PayReceive,
    /// Explicit contractual CPI observation lag; missing terms fail reference resolution.
    pub lag: Option<InflationLag>,
    /// Explicit contractual monthly reference-index interpolation; no source default is used.
    pub interpolation: Option<SeriesInterpolation>,
    /// Explicit Base CPI (reference index level at start with lag applied).
    /// If not provided, it will be looked up/calculated from start date.
    pub base_cpi: Option<f64>,
    /// Business day convention for payment date adjustment.
    pub business_day_convention: BusinessDayConvention,
    /// Holiday calendar identifier for payment date adjustment.
    /// If not specified, payment dates are used unadjusted.
    pub calendar_id: Option<CalendarId>,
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

finstack_quant_valuations_core::validate_on_deserialize!(InflationSwap);

impl InflationSwap {
    /// Create a canonical example zero-coupon inflation swap (US CPI, 5Y).
    ///
    /// Returns a 5-year USD inflation swap with standard 3-month CPI lag.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        InflationSwap::builder()
            .id(InstrumentId::new("INFLSWAP-USD-5Y"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(time::macros::date!(2024 - 01 - 15))
            .maturity(time::macros::date!(2029 - 01 - 15))
            .fixed_rate(Decimal::try_from(0.02).map_err(|e: rust_decimal::Error| {
                finstack_quant_core::Error::Validation(e.to_string())
            })?)
            .inflation_index_id(CurveId::new("US-CPI"))
            .inflation_series(
                finstack_quant_core::market_data::scalars::InflationSeries::new(
                    "US-CPI-U",
                    "fixture=100",
                    false,
                    finstack_quant_core::currency::Currency::USD,
                    "first",
                ),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .side(PayReceive::Pay)
            .lag(InflationLag::months(3))
            .interpolation(SeriesInterpolation::Linear)
            .business_day_convention(BusinessDayConvention::Unadjusted)
            .attributes(Attributes::new())
            .build()
    }

    /// Validate structural invariants of the inflation swap.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `start >= maturity` (invalid date ordering)
    /// - `notional` is non-positive
    /// - `base_cpi` is provided but non-positive
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.inflation_series.validate()?;
        if self.inflation_series.currency != self.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(
                "inflation series currency differs from the contract notional".into(),
            ));
        }
        validation::require_or(
            self.start_date < self.maturity,
            finstack_quant_core::InputError::InvalidDateRange,
        )?;
        validation::require_or(
            self.notional.amount() > 0.0,
            finstack_quant_core::InputError::NonPositiveValue,
        )?;
        if let Some(base) = self.base_cpi {
            validation::require_or(
                base.is_finite() && base > 0.0,
                finstack_quant_core::InputError::NonPositiveValue,
            )?;
        }
        let fixed_rate = self.fixed_rate.as_f64();
        validation::require_with(fixed_rate > -1.0, || {
            format!(
                "InflationSwap fixed_rate ({fixed_rate}) must be greater than -1.0 for geometric compounding"
            )
        })?;
        Ok(())
    }

    fn cpi_value(
        &self,
        curves: &MarketContext,
        _as_of: Date,
        date: Date,
    ) -> finstack_quant_core::Result<f64> {
        let lag = self.lag.ok_or_else(|| {
            finstack_quant_core::Error::Validation("InflationSwap requires an explicit lag".into())
        })?;
        let interpolation = self.interpolation.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InflationSwap requires explicit reference interpolation".into(),
            )
        })?;
        // Rec 17 Cl. 3: honor explicit caller/request knowledge cutoff when
        // supplied; otherwise stay on the immutable snapshot cutoff without
        // conflating valuation date with publication knowledge date.
        let index = curves.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = curves
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        Ok(
            finstack_quant_valuations_core::instruments::pricing::inflation::resolve_reference_inflation(
                curves,
                self.inflation_index_id.as_str(),
                &self.inflation_series,
                date,
                knowledge_date,
                lag,
                interpolation,
            )?
            .value,
        )
    }

    /// Resolve both CPI levels before computing proportional or annualized growth.
    ///
    /// The shared resolver applies contractual lag once and uses the explicitly
    /// selected observation snapshot, independently of the valuation date.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Inflation curve is not found
    /// - Base CPI (start index) is non-positive
    fn projected_index_levels(
        &self,
        curves: &MarketContext,
        discount_base: Date,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        let i_start = if let Some(base) = self.base_cpi {
            base
        } else {
            self.cpi_value(curves, discount_base, self.start_date)?
        };

        if !i_start.is_finite() || i_start <= 0.0 {
            return Err(finstack_quant_core::InputError::NonPositiveValue.into());
        }

        let i_maturity_projected = self.cpi_value(curves, discount_base, self.maturity)?;
        if !i_maturity_projected.is_finite() || i_maturity_projected <= 0.0 {
            return Err(finstack_quant_core::InputError::NonPositiveValue.into());
        }

        Ok((i_start, i_maturity_projected))
    }

    /// Get the adjusted payment date based on business day convention and calendar.
    ///
    /// Rejects non-`Unadjusted` conventions when no calendar is supplied (Rec 13 Cl. 4).
    fn adjusted_payment_date(&self, date: Date) -> finstack_quant_core::Result<Date> {
        let business_day_convention = self.business_day_convention;
        if let Some(ref cal_id) = self.calendar_id {
            use finstack_quant_core::dates::calendar_by_id_strict;
            let cal = calendar_by_id_strict(cal_id)?;
            return finstack_quant_core::dates::adjust(date, business_day_convention, cal);
        }
        if business_day_convention != BusinessDayConvention::Unadjusted {
            return Err(finstack_quant_core::Error::Validation(format!(
                "InflationSwap '{}' requires calendar_id when business_day_convention is {:?} (cannot fall back to unadjusted)",
                self.id, business_day_convention
            )));
        }
        Ok(date)
    }

    /// Calculate PV of the fixed leg (real rate leg).
    ///
    /// The fixed leg pays `Notional × [(1 + fixed_rate)^τ - 1]` at maturity,
    /// where τ counts the annual contractual periods under 1/1: one for each
    /// full year, plus a short initial stub as the fraction of the year it
    /// covers. Other explicitly selected day counts use their full-term year
    /// fraction.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Discount curve is not found
    /// - Year fraction calculation fails
    pub fn pv_fixed_leg(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let payment_date = self.adjusted_payment_date(self.maturity)?;
        if as_of >= payment_date {
            return Ok(Money::from((0_i64, self.notional.currency())));
        }
        let disc = market.get_discounting(self.discount_curve_id.as_str())?;

        let fixed_payment = self.fixed_leg_amount()?;

        // Date-based DF from as_of to payment: correct when the curve base
        // date differs from as_of.
        let df = disc.as_ref().df_between_dates(as_of, payment_date)?;

        fixed_payment.checked_mul_f64(df)
    }

    /// Compounding term τ of the fixed leg in years.
    ///
    /// Under [`FixedCompoundingBasis::DayCount`], delegates directly to
    /// `self.day_count.year_fraction(start_date, maturity)` (so generic
    /// `DayCount::OneOne` returns a single unit `1.0`). Under
    /// [`FixedCompoundingBasis::AnnualGridShortFront`], steps nominal annual
    /// boundaries backward from `maturity` and prorates any short front stub by
    /// `actual_stub_days / actual_reference_year_days` (Rec 13 Cl. 5).
    fn fixed_accrual(&self) -> finstack_quant_core::Result<f64> {
        match self.fixed_compounding_basis {
            FixedCompoundingBasis::DayCount => self.day_count.year_fraction(
                self.start_date,
                self.maturity,
                DayCountContext::default(),
            ),
            FixedCompoundingBasis::AnnualGridShortFront => {
                if self.maturity <= self.start_date {
                    return Ok(0.0);
                }
                let mut full_years = 0_i32;
                let mut current_end = self.maturity;
                loop {
                    let next_years = full_years.checked_add(1).ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "inflation swap annual grid year count overflow".into(),
                        )
                    })?;
                    let months_back = next_years.checked_mul(-12).ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "inflation swap annual grid month offset overflow".into(),
                        )
                    })?;
                    let prev = self.maturity.add_months(months_back)?;
                    if prev <= self.start_date {
                        if prev == self.start_date {
                            return Ok(f64::from(next_years));
                        }
                        let stub_days = (current_end - self.start_date).whole_days() as f64;
                        let ref_days = (current_end - prev).whole_days() as f64;
                        return Ok(f64::from(full_years) + stub_days / ref_days);
                    }
                    full_years = next_years;
                    current_end = prev;
                }
            }
        }
    }

    fn fixed_growth(&self) -> finstack_quant_core::Result<f64> {
        let accrual = self.fixed_accrual()?;
        // A convention can assign zero accrual to a short date interval.
        if accrual == 0.0 {
            return Ok(0.0);
        }
        growth::compound_rate(self.fixed_rate.as_f64(), accrual)
    }

    fn fixed_leg_amount(&self) -> finstack_quant_core::Result<Money> {
        self.notional.checked_mul_f64(self.fixed_growth()?)
    }

    /// Calculate PV of the inflation leg.
    ///
    /// The inflation leg pays `Notional × [I(T_mat - Lag) / I(T_start - Lag) - 1]`
    /// at maturity, where I(t) is the inflation index value.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Discount curve is not found
    /// - Inflation curve is not found
    /// - Index ratio calculation fails
    /// - Year fraction calculation fails
    pub fn pv_inflation_leg(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let payment_date = self.adjusted_payment_date(self.maturity)?;
        if as_of >= payment_date {
            return Ok(Money::from((0_i64, self.notional.currency())));
        }
        let disc = market.get_discounting(self.discount_curve_id.as_str())?;
        let inflation_payment = self.inflation_leg_amount(market, as_of)?;

        // Date-based DF from as_of to payment: correct when the curve base
        // date differs from as_of.
        let df = disc.as_ref().df_between_dates(as_of, payment_date)?;

        inflation_payment.checked_mul_f64(df)
    }

    fn inflation_leg_amount(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let (start, end) = self.projected_index_levels(curves, as_of)?;
        self.notional
            .checked_mul_f64(proportional_change(start, end)?)
    }

    /// Fixed rate that sets the swap's present value to zero (par real rate / breakeven).
    ///
    /// For a zero-coupon inflation swap, the par rate K satisfies:
    /// ```text
    /// (1 + K)^τ = I(T_mat - Lag) / I(T_start - Lag)
    /// K = [I(T_mat - Lag) / I(T_start - Lag)]^(1/τ) - 1
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Index ratio is non-positive
    /// - Year fraction calculation fails
    pub fn par_rate(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let (start, end) = self.projected_index_levels(market, as_of)?;
        if end <= 0.0 {
            return Err(finstack_quant_core::InputError::NonPositiveValue.into());
        }

        let tau = self.fixed_accrual()?;
        if !tau.is_finite() || tau <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "InflationSwap '{}' par_rate requires positive accrual factor, got {tau}",
                self.id
            )));
        }

        let par = growth::annualize_positive_ratio(start, end, tau, "InflationSwap par_rate")?;
        // Verify repricing residual at the solved par rate in f64 (avoids Decimal overflow on extreme/tiny ratios).
        let fixed_growth = growth::compound_rate(par, tau)?;
        let infl_growth = proportional_change(start, end)?;
        let residual = self.notional.amount() * (fixed_growth - infl_growth);
        let scale = self.notional.amount().max(1.0);
        if !residual.is_finite() || residual.abs() > 1e-8 * scale {
            return Err(finstack_quant_core::Error::Validation(format!(
                "InflationSwap '{}' par_rate {par} failed repricing residual check: {residual}",
                self.id
            )));
        }
        Ok(par)
    }

    /// Raw (unrounded `f64`) present value of the swap from the holder's
    /// perspective, used by finite-difference metrics (convexity, gamma)
    /// where Money quantization noise would be amplified by tiny bump sizes.
    pub fn npv_raw(&self, market: &MarketContext, as_of: Date) -> finstack_quant_core::Result<f64> {
        let payment_date = self.adjusted_payment_date(self.maturity)?;
        if as_of >= payment_date {
            return Ok(0.0);
        }

        let disc = market.get_discounting(self.discount_curve_id.as_str())?;
        let df = disc.as_ref().df_between_dates(as_of, payment_date)?;

        let fixed_pv = self.notional.amount() * self.fixed_growth()? * df;
        let (start, end) = self.projected_index_levels(market, as_of)?;
        let inflation_pv = self.notional.amount() * proportional_change(start, end)? * df;

        Ok(match self.side {
            PayReceive::Receive => fixed_pv - inflation_pv,
            PayReceive::Pay => inflation_pv - fixed_pv,
        })
    }
}

impl InflationSwapBuilder {}

impl finstack_quant_valuations_core::instruments::Instrument for InflationSwap {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::InflationSwap,
        crate::RATES
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        InflationSwap::validate(self)
    }

    fn validate_for_pricing(&self) -> finstack_quant_core::Result<()> {
        self.validate()?;
        validation::require_with(self.lag.is_some(), || {
            "InflationSwap requires an explicit lag".to_string()
        })?;
        validation::require_with(self.interpolation.is_some(), || {
            "InflationSwap requires explicit reference interpolation".to_string()
        })?;
        self.instrument_pricing_overrides.validate()?;
        self.metric_pricing_overrides.validate()?;
        self.scenario_pricing_overrides.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_inflation_curve(self.inflation_index_id.clone());
        Ok(deps)
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let payment_date = self.adjusted_payment_date(self.maturity)?;
        if as_of >= payment_date {
            return Ok(finstack_quant_core::money::Money::from((
                0_i64,
                self.notional.currency(),
            )));
        }

        let pv_fixed = self.pv_fixed_leg(curves, as_of)?;
        let pv_inflation = self.pv_inflation_leg(curves, as_of)?;
        match self.side {
            PayReceive::Receive => pv_fixed.checked_sub(pv_inflation),
            PayReceive::Pay => pv_inflation.checked_sub(pv_fixed),
        }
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

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn last_payment_date(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<Date>> {
        Ok(Some(self.adjusted_payment_date(self.maturity)?))
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.maturity)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for InflationSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let payment_date = self.adjusted_payment_date(self.maturity)?;
        let fixed_amount = self.fixed_leg_amount()?;
        let inflation_amount = self.inflation_leg_amount(curves, as_of)?;
        let (fixed_signed, inflation_signed) = match self.side {
            PayReceive::Pay => (-fixed_amount.amount(), inflation_amount.amount()),
            PayReceive::Receive => (fixed_amount.amount(), -inflation_amount.amount()),
        };
        let ccy = self.notional.currency();
        let accrual_factor = self.fixed_accrual()?;
        let fixed_rate = self.fixed_rate.as_f64();
        let inflation_rate = (accrual_factor > 0.0)
            .then_some(inflation_amount.amount() / self.notional.amount() / accrual_factor);
        let fixed_flow = CashFlowParams::new(
            payment_date,
            None,
            Money::from_model_value(fixed_signed, ccy)?,
            CFKind::Fixed,
            accrual_factor,
            Some(fixed_rate),
        )
        .with_accrual(CashFlowAccrual::new(
            self.start_date,
            self.maturity,
            self.day_count,
            None,
            finstack_quant_core::dates::DayCountContextState::new(
                None,
                None,
                None,
                None,
                Some(false),
            )?,
        )?)
        .build()?;
        let inflation_flow = CashFlowParams::new(
            payment_date,
            Some(self.start_date),
            Money::from_model_value(inflation_signed, ccy)?,
            CFKind::InflationCoupon,
            accrual_factor,
            inflation_rate,
        )
        .with_accrual(CashFlowAccrual::new(
            self.start_date,
            self.maturity,
            self.day_count,
            inflation_rate,
            finstack_quant_core::dates::DayCountContextState::new(
                None,
                None,
                None,
                None,
                Some(false),
            )?,
        )?)
        .build()?;
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            vec![fixed_flow, inflation_flow],
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn annual_grid_short_front_leap_day_span_is_exact_integer_years() {
        let mut swap = InflationSwap::example().expect("example");
        swap.start_date = date!(2024 - 02 - 29);
        swap.maturity = date!(2028 - 02 - 29);
        swap.fixed_compounding_basis = FixedCompoundingBasis::AnnualGridShortFront;
        let accrual = swap.fixed_accrual().expect("leap-day annual grid accrual");
        assert_eq!(
            accrual, 4.0,
            "2024-02-29 -> 2028-02-29 anchored to maturity must equal exact 4.0 years, got {accrual}"
        );
    }
}
