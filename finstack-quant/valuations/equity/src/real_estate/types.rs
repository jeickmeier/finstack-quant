//! Real estate asset valuation types.

use super::pricer;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Broad property classification for reporting / tagging.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RealEstatePropertyType {
    /// Office (CBD/suburban, single-tenant or multi-tenant).
    Office,
    /// Multifamily / residential rental.
    Multifamily,
    /// Retail (strip, mall, big box, high street).
    Retail,
    /// Industrial (warehouse, logistics, manufacturing).
    Industrial,
    /// Hospitality (hotel, resort).
    Hospitality,
    /// Mixed-use (multiple property types).
    MixedUse,
    /// Other / uncategorized.
    Other,
}

/// Valuation method for a real estate asset.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RealEstateValuationMethod {
    /// Discounted cashflow using an explicit NOI schedule and discount rate.
    Dcf,
    /// Direct capitalization using a stabilized NOI and cap rate.
    DirectCap,
}

/// Real estate asset valuation instrument.
///
/// Supports DCF (explicit NOI schedule) and direct capitalization valuation.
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
pub struct RealEstateAsset {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Currency for valuation.
    pub currency: Currency,
    /// Valuation method (DCF or DirectCap).
    pub valuation_method: RealEstateValuationMethod,
    /// Optional property type classification (for reporting).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property_type: Option<RealEstatePropertyType>,
    /// Net operating income schedule (date, amount).
    ///
    /// Entries must be **annual** NOI amounts: cap-rate formulas (direct cap,
    /// exit-cap terminal value, going-in cap rate) apply a quoted annual cap
    /// rate to a single schedule entry, so a monthly or quarterly schedule
    /// would understate those values by 12x/4x. Flows dated exactly on the
    /// valuation `as_of` are included in PV undiscounted (t = 0).
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, f64)>")]
    pub noi_schedule: Vec<(Date, f64)>,
    /// Capital expenditure schedule (date, amount). Values are treated as **positive outflows**.
    ///
    /// When present, cashflows are valued as `NOI - CapEx` (unlevered net cash flow).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<(finstack_quant_core::wire::DateWire, f64)>>")]
    pub capex_schedule: Option<Vec<(Date, f64)>>,
    /// Discount rate for DCF (annualized).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_rate: Option<f64>,
    /// Capitalization rate for direct cap (annualized).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap_rate: Option<f64>,
    /// Optional stabilized NOI override for direct cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stabilized_noi: Option<f64>,
    /// Optional terminal cap rate for DCF (uses last NOI).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_cap_rate: Option<f64>,
    /// Optional explicit post-exit annual NOI used for exit-cap terminal value (`terminal_noi / terminal_cap_rate`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_noi: Option<Money>,
    /// Optional terminal growth rate used to project `NOI_{N+1}` for exit valuation.
    ///
    /// Market convention for exit-cap terminal value is \(TV = NOI_{N+1} / cap\_rate\_exit\).
    /// When not provided, defaults to 0 (uses last NOI as-is, i.e. a trailing-NOI
    /// terminal value). Exactly **one** period of growth is applied to the last
    /// NOI on/before the exit date — it is not compounded over any gap between
    /// the last scheduled NOI and a later `sale_date`.
    /// Validation range is \([-100\%, 20\%]\) to guard against configuration errors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_growth_rate: Option<f64>,
    /// Optional sale/exit date that truncates the DCF horizon.
    ///
    /// When set, DCF only values unlevered flows up to and including `sale_date`.
    /// Terminal proceeds (if configured) are realized on `sale_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub sale_date: Option<Date>,
    /// Optional explicit gross sale price (terminal proceeds), before disposition costs.
    ///
    /// When set, this takes precedence over `terminal_cap_rate` for terminal proceeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale_price: Option<Money>,
    /// Optional purchase price (useful for IRR / cap rate metrics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_price: Option<Money>,
    /// Acquisition (closing) cost line items in instrument currency, as
    /// positive outflow magnitudes deducted at `as_of` in DCF valuation.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acquisition_costs: Vec<Money>,
    /// Optional disposition cost percentage applied to terminal value.
    ///
    /// A value of `0.02` represents 2% selling costs. Must be in \([0, 1)\).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disposition_cost_decimal: Option<f64>,
    /// Optional detailed disposition cost line items (positive outflows) deducted from terminal proceeds.
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disposition_costs: Vec<Money>,
    /// Optional appraisal override value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appraisal_value: Option<Money>,
    /// Day count convention for year fractions.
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
    /// Attributes for scenario selection and tagging
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(RealEstateAsset);

impl RealEstateAsset {
    /// Validate structural invariants required by both DCF and DirectCap pricers.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - `noi_schedule` is empty (both methods need at least one NOI point)
    /// - `noi_schedule` is not strictly date-increasing, or contains
    ///   non-finite NOI amounts
    /// - `capex_schedule` (when set) is unsorted, contains non-finite values,
    ///   or contains negative amounts (values are magnitude-positive outflows;
    ///   the pricer applies the outflow sign)
    /// - `discount_rate`, `cap_rate`, `terminal_cap_rate`, `stabilized_noi`
    ///   are set but non-finite
    /// - `cap_rate` or `terminal_cap_rate` are ≤ 0 (would divide-by-zero or
    ///   produce negative valuations)
    /// - `terminal_growth_rate` is set but outside `[-1.0, 0.20]` (sanity band:
    ///   prevents `1 + g <= 0` and unreasonably high terminal growth)
    /// - `disposition_cost_decimal` is set but outside `[0.0, 1.0)`
    /// - any `acquisition_costs` / `disposition_costs` line item is non-finite or
    ///   negative (all cost inputs are magnitude-positive outflows; the pricer
    ///   applies the outflow sign)
    /// - `valuation_method == DirectCap` without `cap_rate` (unless an
    ///   `appraisal_value` short-circuits pricing)
    /// - `valuation_method == Dcf` without `discount_rate` (unless an
    ///   `appraisal_value` short-circuits pricing) — DCF always discounts at
    ///   the property rate
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.noi_schedule.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' noi_schedule must contain at least one entry",
                self.id.as_str()
            )));
        }
        for (i, (date, amount)) in self.noi_schedule.iter().enumerate() {
            if !amount.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RealEstateAsset '{}' noi_schedule[{}] amount on {} must be finite, got {}",
                    self.id.as_str(),
                    i,
                    date,
                    amount
                )));
            }
        }
        for window in self.noi_schedule.windows(2) {
            if window[0].0 >= window[1].0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RealEstateAsset '{}' noi_schedule dates must be strictly increasing; got {} >= {}",
                    self.id.as_str(),
                    window[0].0,
                    window[1].0
                )));
            }
        }
        if let Some(capex) = &self.capex_schedule {
            for (i, (date, amount)) in capex.iter().enumerate() {
                if !amount.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' capex_schedule[{}] amount on {} must be finite, got {}",
                        self.id.as_str(),
                        i,
                        date,
                        amount
                    )));
                }
                // Sign-perspective gate (INVARIANTS.md §3.2): capex_schedule
                // holds StatementMagnitude values (positive outflows); the
                // pricer owns the single negation into economic cash flow.
                // A negative entry is almost always CFS-signed CapEx piped in
                // without conversion, which would double-negate the outflow
                // and turn CapEx into an inflow in the DCF.
                if *amount < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' capex_schedule[{}] amount on {} must be a \
                         non-negative outflow magnitude, got {}; capex_schedule uses the \
                         magnitude-positive convention and the pricer applies the outflow \
                         sign — pass CFS-signed (negative) CapEx through a sign conversion \
                         first",
                        self.id.as_str(),
                        i,
                        date,
                        amount
                    )));
                }
            }
            for window in capex.windows(2) {
                if window[0].0 >= window[1].0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' capex_schedule dates must be strictly increasing; got {} >= {}",
                        self.id.as_str(),
                        window[0].0,
                        window[1].0
                    )));
                }
            }
        }
        if let Some(dr) = self.discount_rate
            && (!dr.is_finite() || dr <= -1.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' discount_rate must be finite and greater than -1.0, got {}",
                self.id.as_str(),
                dr
            )));
        }
        if let Some(cr) = self.cap_rate
            && (!cr.is_finite() || cr <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' cap_rate must be finite and positive, got {}",
                self.id.as_str(),
                cr
            )));
        }
        if let Some(tcr) = self.terminal_cap_rate
            && (!tcr.is_finite() || tcr <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' terminal_cap_rate must be finite and positive, got {}",
                self.id.as_str(),
                tcr
            )));
        }
        if let Some(tnoi) = self.terminal_noi {
            if tnoi.currency() != self.currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.currency,
                    actual: tnoi.currency(),
                });
            }
            if !tnoi.amount().is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RealEstateAsset '{}' terminal_noi must be finite, got {}",
                    self.id.as_str(),
                    tnoi.amount()
                )));
            }
        }
        if let Some(g) = self.terminal_growth_rate
            && (!g.is_finite() || !(-1.0..=0.20).contains(&g))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' terminal_growth_rate must be in [-1.0, 0.20], got {}",
                self.id.as_str(),
                g
            )));
        }
        if let Some(pct) = self.disposition_cost_decimal
            && (!pct.is_finite() || !(0.0..1.0).contains(&pct))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' disposition_cost_decimal must be in [0.0, 1.0), got {}",
                self.id.as_str(),
                pct
            )));
        }
        if let Some(noi) = self.stabilized_noi
            && !noi.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' stabilized_noi must be finite, got {}",
                self.id.as_str(),
                noi
            )));
        }
        for (label, opt_money) in [
            ("sale_price", self.sale_price),
            ("purchase_price", self.purchase_price),
            ("appraisal_value", self.appraisal_value),
        ] {
            if let Some(money) = opt_money {
                if money.currency() != self.currency {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' {} currency {} does not match instrument currency {}",
                        self.id.as_str(),
                        label,
                        money.currency(),
                        self.currency
                    )));
                }
                if !money.amount().is_finite() || money.amount() < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' {} must be finite and non-negative, got {}",
                        self.id.as_str(),
                        label,
                        money.amount()
                    )));
                }
            }
        }
        for (label, items) in [
            ("acquisition_costs", &self.acquisition_costs),
            ("disposition_costs", &self.disposition_costs),
        ] {
            for (i, money) in items.iter().enumerate() {
                if money.currency() != self.currency {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' {}[{}] currency {} does not match instrument currency {}",
                        self.id.as_str(),
                        label,
                        i,
                        money.currency(),
                        self.currency
                    )));
                }
                if !money.amount().is_finite() || money.amount() < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RealEstateAsset '{}' {}[{}] must be a finite, non-negative outflow \
                         magnitude, got {}",
                        self.id.as_str(),
                        label,
                        i,
                        money.amount()
                    )));
                }
            }
        }
        if matches!(self.valuation_method, RealEstateValuationMethod::DirectCap)
            && self.appraisal_value.is_none()
            && self.cap_rate.is_none()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' uses DirectCap method but cap_rate is not set",
                self.id.as_str()
            )));
        }
        // DCF always discounts at the property rate , so
        // the rate is required unless an appraisal value short-circuits
        // pricing entirely.
        if matches!(self.valuation_method, RealEstateValuationMethod::Dcf)
            && self.appraisal_value.is_none()
            && self.discount_rate.is_none()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' uses Dcf method but discount_rate is not set",
                self.id.as_str()
            )));
        }
        Ok(())
    }

    /// Create a representative office building DCF valuation example.
    ///
    /// 5-year NOI schedule at $100K/year, 8% discount rate, 5.5% terminal
    /// cap rate, Act/365F day count convention.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::DayCount;

        let noi_schedule: Vec<(Date, f64)> = (1..=5)
            .map(|y| {
                Date::from_calendar_date(2025 + y, time::Month::January, 1)
                    .map(|date| (date, 100_000.0))
                    .map_err(|error| finstack_quant_core::Error::Validation(error.to_string()))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        Self::builder()
            .id(InstrumentId::new("RE-OFFICE-DCF"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .property_type_opt(Some(RealEstatePropertyType::Office))
            .noi_schedule(noi_schedule)
            .discount_rate_opt(Some(0.08))
            .terminal_cap_rate_opt(Some(0.055))
            .terminal_noi_opt(Some(Money::from((100_000_i64, Currency::USD))))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::default())
            .build()
    }
}

impl Instrument for RealEstateAsset {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(InstrumentType::RealEstateAsset, crate::EQUITY);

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
        let deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        Ok(deps)
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.validate()?;
        pricer::compute_pv(self, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        _market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.validate()?;
        Ok((pricer::pv_with_rf_bump(self, as_of, 0.0)?, self.currency))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}
impl finstack_quant_cashflows::CashflowScheduleSource for RealEstateAsset {
    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        if self.appraisal_value.is_some()
            || self.valuation_method == RealEstateValuationMethod::DirectCap
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RealEstateAsset '{}' cashflow schedule is not reconciled to {:?} / appraisal valuation; use Dcf for projected cashflow export",
                self.id.as_str(),
                self.valuation_method
            )));
        }
        let mut flows: Vec<(Date, Money)> = pricer::unlevered_flows(self, as_of)?
            .into_iter()
            .map(|(date, amount)| {
                Money::from_model_value(amount, self.currency).map(|money| (date, money))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        if let Some((date, amount)) = pricer::terminal_sale_proceeds(self, as_of)? {
            flows.push((date, Money::from_model_value(amount, self.currency)?));
        }
        finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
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
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::dates::DayCount;

    #[test]
    fn real_estate_cashflow_schedule_emits_projected_unlevered_flows() {
        let valuation_date =
            Date::from_calendar_date(2025, time::Month::January, 1).expect("valid valuation date");
        let noi1 = Date::from_calendar_date(2026, time::Month::January, 1).expect("valid noi date");
        let noi2 = Date::from_calendar_date(2027, time::Month::January, 1).expect("valid noi date");

        let asset = RealEstateAsset::builder()
            .id(InstrumentId::new("RE-SCHEDULE"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .noi_schedule(vec![(noi1, 100.0), (noi2, 100.0)])
            .discount_rate_opt(Some(0.10))
            .terminal_cap_rate_opt(Some(0.08))
            .terminal_noi_opt(Some(Money::from((100_i64, Currency::USD))))
            .day_count(DayCount::Act365F)
            .attributes(Default::default())
            .build()
            .expect("asset should build");

        let schedule = asset
            .cashflow_schedule(&MarketContext::new(), valuation_date)
            .expect("real estate schedule");

        assert_eq!(
            schedule.get_meta().representation,
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected
        );
        assert_eq!(schedule.get_flows().len(), 3);
        assert_eq!(schedule.get_flows()[0].get_date(), noi1);
        assert_eq!(schedule.get_flows()[0].get_amount().amount(), 100.0);
        assert_eq!(schedule.get_flows()[1].get_date(), noi2);
        assert!(schedule.get_flows()[2].get_amount().amount() > 100.0);
    }

    fn build_dcf_asset() -> RealEstateAsset {
        let n1 = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();
        let n2 = Date::from_calendar_date(2027, time::Month::January, 1).unwrap();
        RealEstateAsset::builder()
            .id(InstrumentId::new("RE-VALID"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .noi_schedule(vec![(n1, 100.0), (n2, 100.0)])
            .discount_rate_opt(Some(0.08))
            .terminal_cap_rate_opt(Some(0.055))
            .terminal_noi_opt(Some(Money::from((100_000_i64, Currency::USD))))
            .day_count(DayCount::Act365F)
            .attributes(Default::default())
            .build()
            .expect("base asset builds")
    }

    #[test]
    fn validate_rejects_empty_noi_schedule() {
        let mut asset = build_dcf_asset();
        asset.noi_schedule.clear();
        assert!(asset.validate().is_err());
    }

    /// Failure mode locked in (INVARIANTS.md §3.2): a negative capex_schedule
    /// amount is CFS-signed CapEx piped in without magnitude conversion; the
    /// pricer would double-negate it into an inflow. Must `Err`, not price.
    #[test]
    fn validate_rejects_negative_capex_schedule_amount() {
        let mut asset = build_dcf_asset();
        let c1 = Date::from_calendar_date(2026, time::Month::June, 1).unwrap();
        asset.capex_schedule = Some(vec![(c1, -25.0)]);
        let err = asset
            .validate()
            .expect_err("negative CapEx magnitude must error");
        assert!(
            err.to_string().contains("non-negative outflow magnitude"),
            "error must explain the magnitude-positive convention: {err}"
        );
    }

    /// Positive magnitudes (including zero) remain valid.
    #[test]
    fn validate_accepts_non_negative_capex_schedule() {
        let mut asset = build_dcf_asset();
        let c1 = Date::from_calendar_date(2026, time::Month::June, 1).unwrap();
        let c2 = Date::from_calendar_date(2027, time::Month::June, 1).unwrap();
        asset.capex_schedule = Some(vec![(c1, 0.0), (c2, 25.0)]);
        assert!(asset.validate().is_ok());
    }

    #[test]
    fn validate_rejects_unsorted_noi_schedule() {
        let mut asset = build_dcf_asset();
        let n1 = Date::from_calendar_date(2027, time::Month::January, 1).unwrap();
        let n2 = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();
        asset.noi_schedule = vec![(n1, 100.0), (n2, 100.0)];
        let err = asset.validate().expect_err("unsorted NOI must error");
        assert!(err.to_string().contains("strictly increasing"));
    }

    #[test]
    fn validate_rejects_zero_terminal_cap_rate() {
        let mut asset = build_dcf_asset();
        asset.terminal_cap_rate = Some(0.0);
        let err = asset
            .validate()
            .expect_err("zero terminal_cap_rate must error");
        assert!(err.to_string().contains("terminal_cap_rate"));
    }

    #[test]
    fn validate_rejects_negative_terminal_cap_rate() {
        let mut asset = build_dcf_asset();
        asset.terminal_cap_rate = Some(-0.05);
        assert!(asset.validate().is_err());
    }

    #[test]
    fn validate_rejects_directcap_without_cap_rate() {
        let mut asset = build_dcf_asset();
        asset.valuation_method = RealEstateValuationMethod::DirectCap;
        asset.cap_rate = None;
        let err = asset.validate().expect_err("DirectCap needs cap_rate");
        assert!(err.to_string().contains("DirectCap"));
    }

    #[test]
    fn validate_rejects_terminal_growth_above_band() {
        let mut asset = build_dcf_asset();
        asset.terminal_growth_rate = Some(1.5);
        assert!(asset.validate().is_err());
    }

    #[test]
    fn validate_rejects_disposition_cost_pct_at_one() {
        let mut asset = build_dcf_asset();
        asset.disposition_cost_decimal = Some(1.0);
        assert!(asset.validate().is_err());
    }
}
