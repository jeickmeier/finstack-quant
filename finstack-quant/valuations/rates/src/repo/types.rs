//! Core types for Repurchase Agreement (Repo) instruments.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, adjust};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId, PriceId};
use finstack_quant_core::{Error, Result};
use finstack_quant_margin::types::RepoMarginSpec;
use finstack_quant_valuations_core::instruments::Instrument;
use rust_decimal::Decimal;

use finstack_quant_valuations_core::impl_instrument_base;

type ActiveDiscountInputs = (
    std::sync::Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>,
    Vec<(Date, Money)>,
);

#[derive(Debug, Clone, Copy)]
struct RepoDefaultSpecs {
    haircut: f64,
    calendar_id: &'static str,
    day_count: DayCount,
    business_day_convention: BusinessDayConvention,
    triparty: bool,
}

fn repo_defaults_for_currency(
    currency: finstack_quant_core::currency::Currency,
) -> Result<RepoDefaultSpecs> {
    match currency {
        finstack_quant_core::currency::Currency::USD => Ok(RepoDefaultSpecs {
            haircut: 0.02,
            calendar_id: "usny",
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            triparty: false,
        }),
        _ => Err(Error::Validation(format!(
            "No repo defaults for {currency}; use Repo::builder with explicit contract conventions"
        ))),
    }
}

/// Type of repurchase agreement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum RepoType {
    /// Term repo with fixed maturity date
    #[default]
    Term,
    /// Open repo that can be terminated with notice
    Open,
    /// Overnight repo maturing next business day
    Overnight,
}

impl std::fmt::Display for RepoType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RepoType::Term => write!(f, "term"),
            RepoType::Open => write!(f, "open"),
            RepoType::Overnight => write!(f, "overnight"),
        }
    }
}

impl std::str::FromStr for RepoType {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "term" => Ok(RepoType::Term),
            "open" => Ok(RepoType::Open),
            "overnight" => Ok(RepoType::Overnight),
            _ => Err(format!("Unknown repo type: {s}")),
        }
    }
}

/// Classification of collateral for repos.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CollateralType {
    /// General collateral (standard market rates)
    #[default]
    General,
    /// Special collateral (specific securities in high demand, may trade at lower rates)
    ///
    /// The special security is identified by [`CollateralSpec::instrument_id`].
    Special {
        /// Optional special rate adjustment in basis points (negative = lower rate)
        rate_adjustment_bp: Option<f64>,
    },
}

/// Specification of collateral backing a repo.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CollateralSpec {
    /// Type of collateral (general vs special)
    pub collateral_type: CollateralType,
    /// Identifier of the collateral security (for special collateral, the
    /// special security itself).
    pub instrument_id: InstrumentId,
    /// Quantity/face value of collateral
    pub quantity: f64,
    /// Market value identifier in MarketContext (e.g., "BOND_ABC_PRICE")
    pub market_value_id: PriceId,
}

impl CollateralSpec {
    /// Create a new collateral specification.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Identifier of the collateral security.
    /// * `quantity` - Face value or unit quantity of collateral held.
    /// * `market_value_id` - `MarketContext` price id used to value one unit.
    pub fn new(
        instrument_id: impl Into<InstrumentId>,
        quantity: f64,
        market_value_id: impl Into<PriceId>,
    ) -> Self {
        Self {
            collateral_type: CollateralType::default(),
            instrument_id: instrument_id.into(),
            quantity,
            market_value_id: market_value_id.into(),
        }
    }

    /// Create special collateral specification.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Identifier of the special security.
    /// * `quantity` - Face value or unit quantity of collateral held.
    /// * `market_value_id` - `MarketContext` price id used to value one unit.
    /// * `rate_adjustment_bp` - Optional special-rate adjustment in basis
    ///   points added to the repo rate (negative lowers the rate).
    pub fn special(
        instrument_id: impl Into<InstrumentId>,
        quantity: f64,
        market_value_id: impl Into<PriceId>,
        rate_adjustment_bp: Option<f64>,
    ) -> Self {
        Self {
            collateral_type: CollateralType::Special { rate_adjustment_bp },
            instrument_id: instrument_id.into(),
            quantity,
            market_value_id: market_value_id.into(),
        }
    }

    /// Calculate the market value of this collateral.
    pub fn market_value(&self, market: &MarketContext) -> Result<Money> {
        let price_scalar = market.get_price(&self.market_value_id)?;
        let money = price_scalar.get_price().ok_or_else(|| {
            Error::Validation(
                "repo collateral price must carry a currency; unitless prices are rejected"
                    .to_string(),
            )
        })?;

        Money::from_model_value(money.amount() * self.quantity, money.currency())
    }
}

/// Repurchase Agreement instrument.
#[derive(
    Debug,
    Clone,
    PartialEq,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
#[builder(validate = Repo::validate)]
pub struct Repo {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Cash amount being lent/borrowed
    pub cash_amount: Money,
    /// Collateral specification
    pub collateral: CollateralSpec,
    /// Repo rate (annual, as decimal)
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DecimalWire")
    )]
    pub repo_rate: Decimal,
    /// Start date of the repo
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub start_date: Date,
    /// Maturity date of the repo
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Haircut percentage (as decimal, e.g., 0.02 = 2%)
    pub haircut: f64,
    /// Type of repo
    pub repo_type: RepoType,
    /// Whether this is a tri-party repo
    pub triparty: bool,
    /// Day count convention for interest calculations
    pub day_count: DayCount,
    /// Business day convention
    #[builder(default = BusinessDayConvention::ModifiedFollowing)]
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::bdc_modified_following")]
    pub business_day_convention: BusinessDayConvention,
    /// Optional calendar for business day adjustments
    pub calendar_id: Option<CalendarId>,
    /// Discount curve identifier for valuation
    pub discount_curve_id: CurveId,
    /// Optional margin specification for mark-to-market margining.
    ///
    /// When present, enables margin call generation, collateral valuation,
    /// and margin interest calculations. See [`RepoMarginSpec`] for details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_spec: Option<RepoMarginSpec>,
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

finstack_quant_valuations_core::validate_on_deserialize!(Repo);

impl Repo {
    /// Validate structural and economic repo invariants at the canonical boundary.
    pub fn validate(&self) -> Result<()> {
        if !self.cash_amount.amount().is_finite() || self.cash_amount.amount() <= 0.0 {
            return Err(Error::Validation(format!(
                "Repo '{}' cash_amount must be finite and positive, got {}",
                self.id,
                self.cash_amount.amount()
            )));
        }
        if !self.haircut.is_finite() || !(0.0..1.0).contains(&self.haircut) {
            return Err(Error::Validation(format!(
                "Repo '{}' haircut must be finite and in [0, 1), got {}",
                self.id, self.haircut
            )));
        }
        if !self.collateral.quantity.is_finite() || self.collateral.quantity <= 0.0 {
            return Err(Error::Validation(format!(
                "Repo '{}' collateral quantity must be finite and positive, got {}",
                self.id, self.collateral.quantity
            )));
        }
        if let CollateralType::Special {
            rate_adjustment_bp: Some(adjustment),
            ..
        } = &self.collateral.collateral_type
            && !adjustment.is_finite()
        {
            return Err(Error::Validation(format!(
                "Repo '{}' special-collateral rate adjustment must be finite, got {}",
                self.id, adjustment
            )));
        }
        if self.start_date >= self.maturity {
            return Err(Error::Validation(format!(
                "Repo '{}' start_date ({}) must precede maturity ({})",
                self.id, self.start_date, self.maturity
            )));
        }
        let (adjusted_start, adjusted_maturity) = self.adjusted_dates()?;
        if adjusted_start >= adjusted_maturity {
            return Err(Error::Validation(format!(
                "Repo '{}' adjusted start date ({adjusted_start}) must precede adjusted maturity ({adjusted_maturity})",
                self.id
            )));
        }
        let effective_rate = self.effective_rate()?;
        if !effective_rate.is_finite() {
            return Err(Error::Validation(format!(
                "Repo '{}' effective rate must be finite",
                self.id
            )));
        }
        Ok(())
    }

    /// Create a canonical example term repo for testing and documentation.
    ///
    /// Returns a 7-day general collateral USD repo.
    pub fn example() -> finstack_quant_core::Result<Self> {
        let collateral = CollateralSpec::new("UST-10Y", 10_000.0, "UST_10Y_PRICE");
        let start = time::macros::date!(2024 - 01 - 02);
        let maturity = time::macros::date!(2024 - 01 - 09);
        Self::term(
            "REPO-GC-7D",
            Money::from((10_000_000_i64, finstack_quant_core::currency::Currency::USD)),
            collateral,
            0.0525,
            start,
            maturity,
            "USD-OIS",
        )
    }

    /// Create a new repo builder (provided by derive).
    /// Create a standard overnight repo.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique instrument identifier
    /// * `cash_amount` - Cash amount being lent/borrowed
    /// * `collateral` - Collateral specification
    /// * `repo_rate` - Repo rate (annual, as decimal)
    /// * `start_date` - Start date of the repo (will be adjusted if not a business day)
    /// * `calendar_id` - Calendar identifier for business day adjustments (e.g., "target2", "nyse")
    /// * `discount_curve_id` - Discount curve identifier for valuation
    ///
    /// # Market Standard
    ///
    /// The start date is business-day adjusted using the specified calendar, and
    /// maturity is calculated as the next business day after the adjusted start.
    pub fn overnight(
        id: impl Into<InstrumentId>,
        cash_amount: Money,
        collateral: CollateralSpec,
        repo_rate: f64,
        start_date: Date,
        calendar_id: impl Into<CalendarId>,
        discount_curve_id: impl Into<CurveId>,
    ) -> Result<Self> {
        use finstack_quant_core::dates::calendar_by_id_strict;

        let defaults = repo_defaults_for_currency(cash_amount.currency())?;
        let cal_id = calendar_id.into();
        let calendar = calendar_by_id_strict(&cal_id)?;

        // Adjust start date to next business day if needed
        let adj_start = adjust(start_date, BusinessDayConvention::Following, calendar)?;
        // Maturity is next business day after adjusted start
        let maturity = adj_start.add_business_days(1, calendar)?;

        let repo_rate = finstack_quant_core::decimal::f64_to_decimal(repo_rate)?;

        Repo::builder()
            .id(id.into())
            .cash_amount(cash_amount)
            .collateral(collateral)
            .repo_rate(repo_rate)
            .start_date(adj_start)
            .maturity(maturity)
            .haircut(defaults.haircut)
            .repo_type(RepoType::Overnight)
            .triparty(defaults.triparty)
            .day_count(defaults.day_count)
            .business_day_convention(defaults.business_day_convention)
            .calendar_id_opt(Some(cal_id))
            .discount_curve_id(discount_curve_id.into())
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build()
    }

    /// Create a term repo with specified maturity.
    pub fn term(
        id: impl Into<InstrumentId>,
        cash_amount: Money,
        collateral: CollateralSpec,
        repo_rate: f64,
        start_date: Date,
        maturity: Date,
        discount_curve_id: impl Into<CurveId>,
    ) -> Result<Self> {
        let defaults = repo_defaults_for_currency(cash_amount.currency())?;
        let repo_rate = finstack_quant_core::decimal::f64_to_decimal(repo_rate)?;

        Repo::builder()
            .id(id.into())
            .cash_amount(cash_amount)
            .collateral(collateral)
            .repo_rate(repo_rate)
            .start_date(start_date)
            .maturity(maturity)
            .haircut(defaults.haircut)
            .repo_type(RepoType::Term)
            .triparty(defaults.triparty)
            .day_count(defaults.day_count)
            .business_day_convention(defaults.business_day_convention)
            .calendar_id_opt(Some(defaults.calendar_id.into()))
            .discount_curve_id(discount_curve_id.into())
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build()
    }

    /// Create an open repo with an initial maturity (can be rolled/terminated later).
    pub fn open(
        id: impl Into<InstrumentId>,
        cash_amount: Money,
        collateral: CollateralSpec,
        repo_rate: f64,
        start_date: Date,
        initial_maturity: Date,
        discount_curve_id: impl Into<CurveId>,
    ) -> Result<Self> {
        let defaults = repo_defaults_for_currency(cash_amount.currency())?;
        let repo_rate = finstack_quant_core::decimal::f64_to_decimal(repo_rate)?;

        Repo::builder()
            .id(id.into())
            .cash_amount(cash_amount)
            .collateral(collateral)
            .repo_rate(repo_rate)
            .start_date(start_date)
            .maturity(initial_maturity)
            .haircut(defaults.haircut)
            .repo_type(RepoType::Open)
            .triparty(defaults.triparty)
            .day_count(defaults.day_count)
            .business_day_convention(defaults.business_day_convention)
            .calendar_id_opt(Some(defaults.calendar_id.into()))
            .discount_curve_id(discount_curve_id.into())
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build()
    }

    /// Calculate the effective repo rate considering special collateral adjustments.
    ///
    /// # Errors
    ///
    /// Returns an error if `repo_rate` cannot be represented as `f64`.
    pub fn effective_rate(&self) -> Result<f64> {
        let base_rate = self.repo_rate.as_f64();
        Ok(match &self.collateral.collateral_type {
            CollateralType::General => base_rate,
            CollateralType::Special {
                rate_adjustment_bp, ..
            } => {
                if let Some(adjustment_bp) = rate_adjustment_bp {
                    base_rate + (adjustment_bp * finstack_quant_core::math::units::ONE_BASIS_POINT)
                // Convert bp to decimal
                } else {
                    base_rate
                }
            }
        })
    }

    /// Calculate required collateral value including haircut.
    ///
    /// Formula: `Cash_lent = Collateral_value * (1 - Haircut)`
    /// Therefore: `Collateral_value = Cash_lent / (1 - Haircut)`
    pub fn required_collateral_value(&self) -> Result<Money> {
        if self.haircut >= 1.0 {
            return Err(Error::Validation(
                "repo haircut must be below 100%".to_string(),
            ));
        }
        let factor = 1.0 - self.haircut;
        if factor <= 0.0 {
            return Err(Error::Validation(
                "repo haircut must be below 100%".to_string(),
            ));
        }
        self.cash_amount.checked_div_f64(factor)
    }

    fn active_discount_inputs(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Option<ActiveDiscountInputs>> {
        let (_, adj_maturity) = self.adjusted_dates()?;
        if as_of >= adj_maturity {
            return Ok(None);
        }

        let disc_curve = market.get_discount(self.discount_curve_id.as_str())?;
        let flows = self.dated_cashflows(market, as_of)?;
        if flows.is_empty() {
            return Ok(None);
        }
        Ok(Some((disc_curve, flows)))
    }

    /// Compute present value of the repo using curves in the market context.
    ///
    /// Returns the PV of future cashflows.
    ///
    /// If `as_of <= start_date`:
    ///   PV = PV(repayment) - PV(initial_outflow)
    ///
    /// If `start_date < as_of < maturity`:
    ///   PV = PV(repayment)
    ///
    /// If `as_of >= maturity`:
    ///   PV = 0 (assumes settled)
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the repo's configured discount curve (`self.discount_curve_id`).
    /// * `as_of` - Valuation date used to filter future cashflows and compute discount factors.
    ///
    /// # Market Standard
    ///
    /// Uses business-day adjusted dates for all comparisons and discount factor
    /// calculations to ensure correct accrual fractions and haircut coverage.
    pub fn pv(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        let Some((disc_curve, flows)) = self.active_discount_inputs(market, as_of)? else {
            return Ok(Money::from((0_i64, self.cash_amount.currency())));
        };

        flows.into_iter().try_fold(
            Money::from((0_i64, self.cash_amount.currency())),
            |acc, (date, amount)| {
                let df = disc_curve.df_between_dates(as_of, date)?;
                acc.checked_add(amount.checked_mul_f64(df)?)
            },
        )
    }

    /// Compute unrounded present value of the repo using curves in the market context.
    fn pv_raw(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        let Some((disc_curve, flows)) = self.active_discount_inputs(market, as_of)? else {
            return Ok(0.0);
        };

        flows.into_iter().try_fold(0.0, |acc, (date, amount)| {
            let df = disc_curve.df_between_dates(as_of, date)?;
            Ok(acc + amount.amount() * df)
        })
    }

    /// Calculate repo interest amount.
    ///
    /// # Market Standard
    ///
    /// Uses business-day adjusted dates for the accrual period to ensure
    /// accurate interest calculations. Unadjusted weekends can misstate
    /// accrual fractions.
    pub fn interest_amount(&self) -> Result<Money> {
        // Apply business day adjustments to get correct accrual period
        let (adj_start, adj_maturity) = self.adjusted_dates()?;
        self.interest_between(adj_start, adj_maturity)
    }

    /// Interest accrued over the already business-day-adjusted period.
    fn interest_between(&self, adj_start: Date, adj_maturity: Date) -> Result<Money> {
        let year_fraction = self.day_count.year_fraction(
            adj_start,
            adj_maturity,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;

        let effective_rate = self.effective_rate()?;
        let interest = self.cash_amount.amount() * effective_rate * year_fraction;

        Money::from_model_value(interest, self.cash_amount.currency())
    }

    /// Calculate total repayment amount (principal + interest).
    pub fn total_repayment(&self) -> Result<Money> {
        let interest = self.interest_amount()?;
        self.cash_amount.checked_add(interest)
    }

    /// Returns business-day adjusted start and maturity dates.
    ///
    /// # Market Standard
    ///
    /// Repo start/end dates must be business-adjusted (typically T+1/T+2).
    /// Unadjusted weekends misstate accrual fractions and haircut coverage.
    /// A calendar is required for accurate schedule generation.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `calendar_id` is not specified (required for repos)
    /// - `calendar_id` references an unknown calendar
    pub fn adjusted_dates(&self) -> Result<(Date, Date)> {
        use finstack_quant_core::dates::calendar_by_id_strict;

        let cal_id = self.calendar_id.as_ref().ok_or_else(|| {
            Error::Validation(
                "Repo instruments require a calendar_id for accurate schedule generation. \
                 Specify a valid calendar ID (e.g., 'nyse', 'target2', 'usny') to ensure \
                 start and maturity dates are adjusted correctly for business days."
                    .to_string(),
            )
        })?;

        let calendar = calendar_by_id_strict(cal_id)?;

        let adj_start = adjust(self.start_date, self.business_day_convention, calendar)?;
        let adj_maturity = adjust(self.maturity, self.business_day_convention, calendar)?;
        Ok((adj_start, adj_maturity))
    }
}

impl Instrument for Repo {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn includes_cashflows_on(&self, as_of: Date) -> Result<bool> {
        // Funding is due on the adjusted start day. Principal and interest
        // have settled on the adjusted maturity day.
        Ok(as_of == self.adjusted_dates()?.0)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Repo,
        crate::RATES
    );

    fn validate_invariants(&self) -> Result<()> {
        Repo::validate(self)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_market_scalar_id(self.collateral.market_value_id.as_str());
        Ok(deps)
    }

    fn base_value(&self, context: &MarketContext, as_of: Date) -> Result<Money> {
        // Use the instrument's own pricing method
        self.pv(context, as_of)
    }

    fn base_value_raw(&self, context: &MarketContext, as_of: Date) -> Result<f64> {
        self.pv_raw(context, as_of)
    }

    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        Some(self)
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(
            self.adjusted_dates()
                .map(|(_, adj_maturity)| adj_maturity)
                .unwrap_or(self.maturity),
        )
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

// Do not add explicit Instrument impl; provided by blanket impl.

// Attributable is provided via blanket impl for all Instrument types

impl finstack_quant_cashflows::CashflowScheduleSource for Repo {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.cash_amount))
    }

    fn raw_cashflow_schedule(
        &self,
        _context: &MarketContext,
        _as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let (adj_start, adj_maturity) = self.adjusted_dates()?;

        let cash_outflow = Money::new(-self.cash_amount.amount(), self.cash_amount.currency())?;
        let total_repayment = self
            .cash_amount
            .checked_add(self.interest_between(adj_start, adj_maturity)?)?;
        let interest = total_repayment.checked_sub(self.cash_amount)?;
        let flows = vec![
            {
                // The opening notional already holds this principal (record
                // CORE-CONVENTIONS-015 #5), so its delta is an explicit zero.
                let cash = cash_outflow;
                finstack_quant_core::cashflow::CashFlowParams::new(
                    adj_start,
                    None,
                    cash,
                    finstack_quant_core::cashflow::CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal_delta(finstack_quant_core::money::Money::zero(cash.currency()))
                .with_principal_date(adj_start)
                .build()?
            },
            {
                // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                let cash = self.cash_amount;
                finstack_quant_core::cashflow::CashFlowParams::new(
                    adj_maturity,
                    None,
                    cash,
                    finstack_quant_core::cashflow::CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal_delta(cash.checked_neg())
                .with_principal_date(adj_maturity)
                .build()?
            },
            finstack_quant_core::cashflow::CashFlowParams::new(
                adj_maturity,
                None,
                interest,
                finstack_quant_core::cashflow::CFKind::Fixed,
                0.0,
                None,
            )
            .build()?,
        ];

        let schedule = finstack_quant_cashflows::schedule_from_classified_flows(
            flows,
            self.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: self.notional()?,
                meta: finstack_quant_cashflows::builder::CashFlowMeta {
                    issue_date: Some(adj_start),
                    ..Default::default()
                },
            },
        )?;
        Ok(schedule.with_representation(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use time::Month;

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("Valid month (1-12)"), d)
            .expect("Valid test date")
    }

    #[test]
    fn required_collateral_includes_haircut() {
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");
        let repo = Repo::term(
            "R",
            Money::from((1_000_000_i64, Currency::USD)),
            collateral,
            0.05,
            date(2025, 1, 1),
            date(2025, 2, 1),
            "USD-OIS",
        )
        .expect("test repo construction");
        let req = repo
            .required_collateral_value()
            .expect("Required collateral value calculation should succeed in test");
        // 1_000_000 / (1 - 0.02) = 1_020_408.16
        assert!((req.amount() - 1_020_408.16).abs() < 1e-2);
    }

    #[test]
    fn interest_amount_respects_daycount_and_rate() {
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");
        // Use business days that don't need adjustment
        // Jan 6, 2025 = Monday (business day)
        // Apr 7, 2025 = Monday (business day)
        // This gives ~91 days = 91/360 ≈ 0.2528 years
        let repo = Repo::term(
            "R",
            Money::from((1_000_000_i64, Currency::USD)),
            collateral,
            0.12, // 12%
            date(2025, 1, 6),
            date(2025, 4, 7),
            "USD-OIS",
        )
        .expect("test repo construction");
        let interest = repo
            .interest_amount()
            .expect("Interest amount calculation should succeed in test");
        // 1_000_000 * 0.12 * (91/360) ≈ 30_333.33
        assert!(
            (interest.amount() - 30_333.33).abs() < 100.0,
            "Interest was {}, expected ~30,333",
            interest.amount()
        );
    }

    #[test]
    fn collateral_value_requires_currency_price() {
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");
        let repo = Repo::term(
            "R",
            Money::from((1_000_000_i64, Currency::USD)),
            collateral,
            0.05,
            date(2025, 1, 1),
            date(2025, 2, 1),
            "USD-OIS",
        )
        .expect("test repo construction");
        let ctx = MarketContext::new().insert_price(
            "BOND_PX",
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(1.0)
                .expect("valid scalar"),
        );
        // Should error due to currency safety enforcement
        assert!(repo.collateral.market_value(&ctx).is_err());
    }

    /// Test that term repo over a weekend with TARGET calendar adjusts dates correctly.
    ///
    /// Market standard: repo start/end dates must be business-adjusted.
    /// This test verifies:
    /// - Weekend dates are shifted to the following business day
    /// - Adjusted dates match the calendar
    /// - PV is deterministic and stable
    #[test]
    fn term_repo_weekend_business_day_convention_adjustment_target2() {
        use finstack_quant_cashflows::CashflowProvider;
        let target2 =
            finstack_quant_core::dates::calendar_by_id_strict("target2").expect("target2 calendar");

        // Saturday Jan 4, 2025 -> should adjust to Monday Jan 6
        let start_saturday = date(2025, 1, 4);
        // Saturday Jan 11, 2025 -> should adjust to Monday Jan 13
        let maturity_saturday = date(2025, 1, 11);

        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");

        // Build repo with TARGET2 calendar and Following BDC
        let repo = Repo::builder()
            .id(InstrumentId::from("REPO-WEEKEND-TEST"))
            .cash_amount(Money::from((1_000_000_i64, Currency::USD)))
            .collateral(collateral)
            .repo_rate(rust_decimal::Decimal::try_from(0.05).expect("valid decimal"))
            .start_date(start_saturday)
            .maturity(maturity_saturday)
            .haircut(0.02)
            .repo_type(RepoType::Term)
            .triparty(false)
            .day_count(DayCount::Act360)
            .business_day_convention(BusinessDayConvention::Following)
            .calendar_id_opt(Some("target2".into()))
            .discount_curve_id(CurveId::from("USD-OIS"))
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build()
            .expect("Builder should succeed");

        // Verify adjusted dates
        let (adj_start, adj_maturity) = repo.adjusted_dates().expect("Adjustment should succeed");

        // Saturday Jan 4 -> Monday Jan 6 (Following)
        assert!(
            target2.is_business_day(adj_start).expect("calendar lookup"),
            "Adjusted start should be a business day"
        );
        assert_eq!(
            adj_start,
            date(2025, 1, 6),
            "Saturday should roll to Monday"
        );

        // Saturday Jan 11 -> Monday Jan 13 (Following)
        assert!(
            target2
                .is_business_day(adj_maturity)
                .expect("calendar lookup"),
            "Adjusted maturity should be a business day"
        );
        assert_eq!(
            adj_maturity,
            date(2025, 1, 13),
            "Saturday should roll to Monday"
        );

        // Verify cashflows use adjusted dates
        let ctx = MarketContext::new();
        let flows = repo
            .dated_cashflows(&ctx, date(2025, 1, 1))
            .expect("Schedule should build");

        assert_eq!(flows.len(), 3, "Repo separates principal and interest");
        assert_eq!(
            flows[0].0, adj_start,
            "First flow should be on adjusted start"
        );
        assert_eq!(
            flows[1].0, adj_maturity,
            "Second flow should be on adjusted maturity"
        );
        assert_eq!(flows[2].0, adj_maturity, "Interest uses adjusted maturity");

        // Verify determinism: run multiple times and check consistency
        for _ in 0..3 {
            let (s, m) = repo.adjusted_dates().expect("Should succeed");
            assert_eq!(s, adj_start, "Adjusted start should be deterministic");
            assert_eq!(m, adj_maturity, "Adjusted maturity should be deterministic");
        }
    }

    /// Test that repo without calendar_id errors on adjusted_dates().
    ///
    /// Market standard: repos require a calendar for accurate business day adjustments.
    /// Missing calendar should fail fast with a clear error rather than silently
    /// returning raw dates that may fall on weekends/holidays.
    #[test]
    fn repo_no_calendar_errors() {
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");

        // Build repo without calendar
        let result = Repo::builder()
            .id(InstrumentId::from("REPO-NO-CAL"))
            .cash_amount(Money::from((1_000_000_i64, Currency::USD)))
            .collateral(collateral)
            .repo_rate(rust_decimal::Decimal::try_from(0.05).expect("valid decimal"))
            .start_date(date(2025, 1, 4)) // Saturday
            .maturity(date(2025, 1, 11)) // Saturday
            .haircut(0.02)
            .repo_type(RepoType::Term)
            .triparty(false)
            .day_count(DayCount::Act360)
            .business_day_convention(BusinessDayConvention::Following)
            .calendar_id_opt(None) // No calendar - should cause error
            .discount_curve_id(CurveId::from("USD-OIS"))
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build();

        assert!(result.is_err(), "Missing calendar_id should error");

        let err = result
            .expect_err("Missing calendar_id should error")
            .to_string();
        assert!(
            err.contains("calendar_id") || err.contains("calendar"),
            "Error should mention calendar requirement: {}",
            err
        );
    }

    /// Test that unknown calendar_id returns an error.
    #[test]
    fn repo_unknown_calendar_errors() {
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");

        let result = Repo::builder()
            .id(InstrumentId::from("REPO-BAD-CAL"))
            .cash_amount(Money::from((1_000_000_i64, Currency::USD)))
            .collateral(collateral)
            .repo_rate(rust_decimal::Decimal::try_from(0.05).expect("valid decimal"))
            .start_date(date(2025, 1, 4))
            .maturity(date(2025, 1, 11))
            .haircut(0.02)
            .repo_type(RepoType::Term)
            .triparty(false)
            .day_count(DayCount::Act360)
            .business_day_convention(BusinessDayConvention::Following)
            .calendar_id_opt(Some("NONEXISTENT_CALENDAR".into()))
            .discount_curve_id(CurveId::from("USD-OIS"))
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build();
        assert!(result.is_err(), "Unknown calendar should error");
    }

    /// Test PV stability: weekend-dated repo vs pre-adjusted repo should produce identical PVs.
    ///
    /// Market standard: repo start/end dates must be business-adjusted (often T+1/T+2).
    /// This test verifies:
    /// - Weekend dates are shifted to the following business day
    /// - PV difference vs manual (pre-adjusted) calculation is 0 within tolerance 1e-6
    /// - Interest calculations are deterministic and correct
    #[test]
    fn term_repo_weekend_pv_stability_target2() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        // Saturday Jan 4, 2025 -> Monday Jan 6
        let start_saturday = date(2025, 1, 4);
        // Saturday Jan 11, 2025 -> Monday Jan 13
        let maturity_saturday = date(2025, 1, 11);

        // Pre-adjusted (Monday) dates
        let start_monday = date(2025, 1, 6);
        let maturity_monday = date(2025, 1, 13);

        let cash_amount = Money::from((1_000_000_i64, Currency::USD));
        let repo_rate = rust_decimal::Decimal::try_from(0.05).expect("valid decimal");

        let collateral1 = CollateralSpec::new("BOND", 100.0, "BOND_PX");
        let collateral2 = CollateralSpec::new("BOND", 100.0, "BOND_PX");

        // Repo with weekend dates (will be adjusted internally)
        let repo_weekend = Repo::builder()
            .id(InstrumentId::from("REPO-WEEKEND"))
            .cash_amount(cash_amount)
            .collateral(collateral1)
            .repo_rate(repo_rate)
            .start_date(start_saturday)
            .maturity(maturity_saturday)
            .haircut(0.02)
            .repo_type(RepoType::Term)
            .triparty(false)
            .day_count(DayCount::Act360)
            .business_day_convention(BusinessDayConvention::Following)
            .calendar_id_opt(Some("target2".into()))
            .discount_curve_id(CurveId::from("USD-OIS"))
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build()
            .expect("Weekend repo should build");

        // Repo with pre-adjusted dates (no adjustment needed)
        let repo_adjusted = Repo::builder()
            .id(InstrumentId::from("REPO-ADJUSTED"))
            .cash_amount(cash_amount)
            .collateral(collateral2)
            .repo_rate(repo_rate)
            .start_date(start_monday)
            .maturity(maturity_monday)
            .haircut(0.02)
            .repo_type(RepoType::Term)
            .triparty(false)
            .day_count(DayCount::Act360)
            .business_day_convention(BusinessDayConvention::Following)
            .calendar_id_opt(Some("target2".into()))
            .discount_curve_id(CurveId::from("USD-OIS"))
            .margin_spec_opt(None)
            .attributes(Attributes::default())
            .build()
            .expect("Adjusted repo should build");

        // Verify adjusted dates match
        let (adj_start_w, adj_mat_w) = repo_weekend
            .adjusted_dates()
            .expect("Adjustment should succeed");
        let (adj_start_a, adj_mat_a) = repo_adjusted
            .adjusted_dates()
            .expect("Adjustment should succeed");

        assert_eq!(
            adj_start_w, adj_start_a,
            "Adjusted start dates should match"
        );
        assert_eq!(adj_mat_w, adj_mat_a, "Adjusted maturity dates should match");
        assert_eq!(
            adj_start_w, start_monday,
            "Weekend start should adjust to Monday"
        );
        assert_eq!(
            adj_mat_w, maturity_monday,
            "Weekend maturity should adjust to Monday"
        );

        // Verify interest amounts match (uses adjusted dates)
        let interest_weekend = repo_weekend
            .interest_amount()
            .expect("Interest should compute");
        let interest_adjusted = repo_adjusted
            .interest_amount()
            .expect("Interest should compute");

        let interest_diff = (interest_weekend.amount() - interest_adjusted.amount()).abs();
        assert!(
            interest_diff < 1e-6,
            "Interest amounts should match within 1e-6, got diff: {}",
            interest_diff
        );

        // Create market context with a flat discount curve
        let as_of = date(2025, 1, 2); // Thursday before the repo starts
        let flat_rate: f64 = 0.04;
        let disc_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, (-flat_rate).exp()),
                (5.0, (-flat_rate * 5.0).exp()),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("DiscountCurve builder should succeed");
        let ctx = MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve");

        // Verify PV stability within 1e-6 tolerance
        let pv_weekend = repo_weekend.pv(&ctx, as_of).expect("PV should compute");
        let pv_adjusted = repo_adjusted.pv(&ctx, as_of).expect("PV should compute");

        let pv_diff = (pv_weekend.amount() - pv_adjusted.amount()).abs();
        assert!(
            pv_diff < 1e-6,
            "PV should match within 1e-6, got diff: {}",
            pv_diff
        );

        // Verify determinism: multiple runs produce identical results
        for _ in 0..3 {
            let pv1 = repo_weekend.pv(&ctx, as_of).expect("PV should compute");
            let pv2 = repo_adjusted.pv(&ctx, as_of).expect("PV should compute");
            assert_eq!(
                pv1.amount(),
                pv_weekend.amount(),
                "PV should be deterministic"
            );
            assert_eq!(
                pv2.amount(),
                pv_adjusted.amount(),
                "PV should be deterministic"
            );
        }
    }

    /// Test overnight repo with calendar properly adjusts start date.
    #[test]
    fn overnight_repo_adjusts_start_date() {
        let target2 =
            finstack_quant_core::dates::calendar_by_id_strict("target2").expect("target2 calendar");

        // Saturday Jan 4, 2025 -> should adjust to Monday Jan 6
        let start_saturday = date(2025, 1, 4);
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");

        let repo = Repo::overnight(
            "OVERNIGHT-TEST",
            Money::from((1_000_000_i64, Currency::USD)),
            collateral,
            0.05,
            start_saturday,
            "target2",
            "USD-OIS",
        )
        .expect("Overnight repo should build");

        // Verify the stored start_date is already adjusted (Monday Jan 6)
        assert_eq!(
            repo.start_date,
            date(2025, 1, 6),
            "Start date should be pre-adjusted to Monday"
        );
        assert!(
            target2
                .is_business_day(repo.start_date)
                .expect("calendar lookup"),
            "Start date should be a business day"
        );

        // Maturity should be Tuesday Jan 7 (next business day after Monday)
        assert_eq!(
            repo.maturity,
            date(2025, 1, 7),
            "Maturity should be next business day (Tuesday)"
        );
        assert!(
            target2
                .is_business_day(repo.maturity)
                .expect("calendar lookup"),
            "Maturity should be a business day"
        );

        // Adjusted dates should match stored dates (since they're already adjusted)
        let (adj_start, adj_maturity) = repo.adjusted_dates().expect("Adjustment should succeed");
        assert_eq!(
            adj_start, repo.start_date,
            "Adjusted start should match stored"
        );
        assert_eq!(
            adj_maturity, repo.maturity,
            "Adjusted maturity should match stored"
        );
    }

    /// Test overnight repo with unknown calendar returns error.
    #[test]
    fn overnight_repo_unknown_calendar_errors() {
        let collateral = CollateralSpec::new("BOND", 100.0, "BOND_PX");

        let result = Repo::overnight(
            "OVERNIGHT-BAD-CAL",
            Money::from((1_000_000_i64, Currency::USD)),
            collateral,
            0.05,
            date(2025, 1, 6),
            "NONEXISTENT_CALENDAR",
            "USD-OIS",
        );

        assert!(result.is_err(), "Unknown calendar should error");
    }

    #[test]
    fn repo_defaults_for_currency_usd_and_unsupported_currency() {
        let usd = repo_defaults_for_currency(Currency::USD).expect("USD defaults");
        assert_eq!(usd.haircut, 0.02);
        assert_eq!(usd.calendar_id, "usny");
        assert_eq!(usd.day_count, DayCount::Act360);
        assert_eq!(
            usd.business_day_convention,
            BusinessDayConvention::Following
        );
        assert!(!usd.triparty);

        let eur = repo_defaults_for_currency(Currency::EUR);
        assert!(
            eur.is_err(),
            "Non-USD defaults should require explicit builder"
        );
    }
}
