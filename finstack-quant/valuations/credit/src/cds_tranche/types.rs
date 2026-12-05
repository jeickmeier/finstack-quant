//! CDS Tranche types, builder entrypoint, and pricing impl.

use crate::CdsDateRegime;
use finstack_quant_cashflows::builder::RollRule;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, is_cds_date,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;

use super::parameters::CdsTrancheParams;
use super::pricing;
use finstack_quant_valuations_core::impl_instrument_base;

/// CDS Tranche instrument definition (boilerplate)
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
pub struct CdsTranche {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Index name (e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx EUR")
    pub index_name: String,
    /// Series number (e.g., 37)
    pub series: u16,
    /// Published version of this index series, starting at one.
    #[builder(default = 1)]
    pub index_version: u16,
    /// Attachment point in percent (e.g., 0.0 for equity)
    pub attach_pct: f64,
    /// Detachment point in percent (e.g., 3.0 for 0-3% tranche)
    pub detach_pct: f64,
    /// Notional amount of the tranche
    pub notional: Money,
    /// Maturity date of the tranche
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Running coupon in basis points (e.g., 100 = 1.00%)
    pub coupon_bp: f64,
    /// Payment frequency (typically quarterly)
    pub frequency: Tenor,
    /// Day count (typically Act/360)
    pub day_count: DayCount,
    /// Business day convention
    #[builder(default = BusinessDayConvention::ModifiedFollowing)]
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::bdc_modified_following")]
    pub business_day_convention: BusinessDayConvention,
    /// Optional holiday calendar id
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Discount curve identifier (by quote currency)
    pub discount_curve_id: CurveId,
    /// Credit index identifier for survival/loss modeling (placeholder)
    pub credit_index_id: CurveId,
    /// Tranche side, as on CDS and CdsIndex: `pay` buys protection (pays the
    /// running premium), `receive` sells protection (receives the premium).
    pub side: PayReceive,
    /// Optional effective date for schedule anchoring (if None, uses as_of date)
    #[serde(default)]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<finstack_quant_core::wire::DateWire>")
    )]
    pub start_date: Option<Date>,
    /// Original-pool loss and recovery increments by recognition date. An empty history is pristine.
    pub credit_events: Vec<super::TrancheCreditEvent>,
    /// Contract's selected dependence law, used across valuation and risk.
    pub copula: super::TrancheCopula,
    /// Contractual date regime of the coupon schedule (record
    /// CALIBRATION-FRAMEWORK-007, O7): `standard` CDS roll dates (20th of Mar,
    /// Jun, Sep, Dec) from an on-roll accrual start, or a `bespoke` schedule
    /// from `frequency` and `stub`. Required; there is no default regime.
    pub date_regime: CdsDateRegime,
    /// Stub convention of a bespoke coupon schedule; the standard regime owns
    /// its own stub. Defaults to `short_front`.
    #[builder(default = StubKind::ShortFront)]
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Optional upfront payment (date, amount). Positive means paid by protection buyer.
    #[serde(default)]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "Option<(finstack_quant_core::wire::DateWire, Money)>")
    )]
    pub upfront: Option<(Date, Money)>,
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

finstack_quant_valuations_core::validate_on_deserialize!(CdsTranche);

impl CdsTranche {
    pub(crate) fn recognized_loss(&self) -> f64 {
        self.credit_events.iter().map(|e| e.loss).sum()
    }

    pub(super) fn exited_issuers(&self) -> std::collections::BTreeSet<&str> {
        self.credit_events
            .iter()
            .flat_map(|event| event.exited_issuers.iter().map(String::as_str))
            .collect()
    }

    pub(super) fn fully_eroded(&self) -> bool {
        let loss = self.recognized_loss();
        let recovered: f64 = self.credit_events.iter().map(|event| event.recovered).sum();
        (self.detach_pct / 100.0).min(1.0 - recovered) <= (self.attach_pct / 100.0).max(loss)
    }

    pub(super) fn historical_accrual(
        &self,
        start: Date,
        end: Date,
    ) -> finstack_quant_core::Result<f64> {
        super::basis::accrued_outstanding(
            &self.credit_events,
            self.attach_pct / 100.0,
            self.detach_pct / 100.0,
            self.day_count,
            start,
            end,
        )
    }

    /// Elapsed premium accrual through the valuation close per unit of original tranche notional.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Quote valuation close, included in the elapsed ACT/360 days.
    pub fn clean_quote_accrual(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        if self.credit_events.iter().any(|event| event.date > as_of) {
            return Err(finstack_quant_core::Error::Validation(
                "recognized tranche event is after the valuation close".into(),
            ));
        }
        let periods = pricing::CdsTranchePricer::new().generate_coupon_periods(self, as_of)?;
        let Some(period) = periods
            .iter()
            .find(|p| p.accrual_start <= as_of && as_of < p.accrual_end)
        else {
            return Ok(0.0);
        };
        let close = as_of.next_day().ok_or_else(|| {
            finstack_quant_core::Error::Validation("invalid tranche valuation close".into())
        })?;
        self.historical_accrual(period.accrual_start, close)
    }

    pub(crate) fn contractual_start_date(&self, as_of: Date) -> Option<Date> {
        if let Some(start_date) = self.start_date {
            return Some(start_date);
        }

        if self.date_regime != CdsDateRegime::Standard {
            return None;
        }

        let mut current = as_of.min(self.maturity - time::Duration::days(1));
        while !is_cds_date(current) {
            current -= time::Duration::days(1);
        }
        Some(current)
    }

    /// Validate structural invariants of the tranche.
    ///
    /// Checks that attachment/detachment points are ordered and in range,
    /// and that notional is positive. Can be called after builder construction
    /// to catch configuration errors early.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.index_version == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Index version must be positive".into(),
            ));
        }
        for (name, value) in [
            ("attach_pct", self.attach_pct),
            ("detach_pct", self.detach_pct),
            ("coupon_bp", self.coupon_bp),
        ] {
            if !value.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CDS tranche {name} must be finite, got {value}"
                )));
            }
        }
        if self.attach_pct >= self.detach_pct {
            return Err(finstack_quant_core::Error::Validation(format!(
                "attach_pct ({}) must be less than detach_pct ({})",
                self.attach_pct, self.detach_pct
            )));
        }
        if self.attach_pct < 0.0 || self.detach_pct > 100.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "attach_pct ({}) and detach_pct ({}) must be in [0, 100]",
                self.attach_pct, self.detach_pct
            )));
        }
        if self.detach_pct <= 1.0 && self.detach_pct > 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "detach_pct={} looks like a fraction; attach/detach are quoted in percent \
                 (e.g., 3.0 for 3%). Multiply fractional inputs by 100.",
                self.detach_pct
            )));
        }
        if self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Tranche notional must be positive, got {}",
                self.notional.amount()
            )));
        }
        if !self.notional.amount().is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "CDS tranche notional must be finite".to_string(),
            ));
        }
        super::basis::validate_events(&self.credit_events)?;
        self.copula.validate()?;
        let currency = self.notional.currency();
        if let Some((_, upfront)) = self.upfront
            && upfront.currency() != currency
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS tranche upfront currency {} must match notional currency {}",
                upfront.currency(),
                currency
            )));
        }
        if self.date_regime == CdsDateRegime::Standard && self.frequency != Tenor::quarterly() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS tranche {}: the standard date regime pays quarterly, got {}",
                self.id, self.frequency
            )));
        }
        Ok(())
    }

    /// Create a canonical example CDS tranche (CDX.NA.IG 0-3% equity tranche).
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use time::macros::date;
        let params = super::parameters::CdsTrancheParams::gaussian_equity_tranche(
            "CDX.NA.IG",
            42,
            Money::from((10_000_000_i64, Currency::USD)),
            date!(2029 - 12 - 20),
            100.0,
        )?;
        CdsTranche::standard(
            InstrumentId::new("CDXIG-42-0X3"),
            &params,
            CurveId::new("USD-OIS"),
            CurveId::new("CDX.NA.IG.HAZARD"),
            PayReceive::Pay,
        )
    }
    /// Create a new CDS tranche using parameter structs.
    ///
    /// Honors `schedule_params` for coupon frequency, day count, business-day
    /// convention, calendar, stub and roll rule. Use [`Self::standard`] for
    /// the IMM (20th of Mar/Jun/Sep/Dec) constructor.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique instrument identifier.
    /// * `tranche_params` - Attachment/detachment points (percent), notional,
    ///   maturity, running coupon in basis points, and index identity.
    /// * `schedule_params` - Coupon frequency, day count, business-day
    ///   convention, calendar and `stub`; its `roll_rule` must be `none`
    ///   (the date regime selects the CDS grid).
    /// * `date_regime` - `Standard` CDS roll dates or a `Bespoke` schedule
    ///   from `schedule_params` (record CALIBRATION-FRAMEWORK-007, O7).
    /// * `discount_curve_id` - Discount curve identifier in the tranche quote
    ///   currency.
    /// * `credit_index_id` - Credit-index / hazard identifier used for
    ///   survival and expected-loss.
    /// * `side` - `Pay` buys protection, `Receive` sells protection.
    ///
    /// # Errors
    ///
    /// Returns an error if tranche parameters are invalid:
    /// - `attach_pct` must be less than `detach_pct`
    /// - Both must be in [0, 100] (percent, not fraction)
    /// - Notional must be positive
    /// - `schedule_params.roll_rule` must be `none`
    /// - the standard regime needs a quarterly frequency
    pub fn new(
        id: impl Into<InstrumentId>,
        tranche_params: &CdsTrancheParams,
        schedule_params: &ScheduleParams,
        date_regime: CdsDateRegime,
        discount_curve_id: impl Into<CurveId>,
        credit_index_id: impl Into<CurveId>,
        side: PayReceive,
    ) -> finstack_quant_core::Result<Self> {
        if schedule_params.roll_rule != RollRule::None {
            return Err(finstack_quant_core::Error::Validation(format!(
                "a CDS tranche takes its grid from its date regime, not a {:?} roll rule",
                schedule_params.roll_rule
            )));
        }
        let tranche = Self {
            id: id.into(),
            index_name: tranche_params.index_name.to_owned(),
            series: tranche_params.series,
            index_version: tranche_params.index_version,
            attach_pct: tranche_params.attach_pct,
            detach_pct: tranche_params.detach_pct,
            notional: tranche_params.notional,
            maturity: tranche_params.maturity,
            coupon_bp: tranche_params.coupon_bp,
            frequency: schedule_params.frequency,
            day_count: schedule_params.day_count,
            business_day_convention: schedule_params.business_day_convention,
            calendar_id: Some(schedule_params.calendar_id.clone()),
            discount_curve_id: discount_curve_id.into(),
            credit_index_id: credit_index_id.into(),
            side,
            start_date: None,
            credit_events: tranche_params.credit_events.clone(),
            copula: tranche_params.copula.clone(),
            date_regime,
            stub: schedule_params.stub,
            upfront: None,
            instrument_pricing_overrides:
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        };
        tranche.validate()?;
        Ok(tranche)
    }

    /// Create a standard CDS tranche with IMM coupon dates and market conventions.
    ///
    /// Builds with the standard date regime (CDS roll dates, 20th of
    /// Mar/Jun/Sep/Dec) and no `calendar_id`.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique instrument identifier.
    /// * `tranche_params` - Attachment/detachment points (percent), notional,
    ///   maturity, running coupon in basis points, and index identity.
    /// * `discount_curve_id` - Discount curve identifier in the tranche quote
    ///   currency.
    /// * `credit_index_id` - Credit-index / hazard identifier used for
    ///   survival and expected-loss.
    /// * `side` - `Pay` buys protection, `Receive` sells protection.
    ///
    /// # Errors
    ///
    /// Returns the same validation errors as [`Self::new`].
    pub fn standard(
        id: impl Into<InstrumentId>,
        tranche_params: &CdsTrancheParams,
        discount_curve_id: impl Into<CurveId>,
        credit_index_id: impl Into<CurveId>,
        side: PayReceive,
    ) -> finstack_quant_core::Result<Self> {
        let sched = ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortFront,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };

        let mut tranche = Self::new(
            id,
            tranche_params,
            &sched,
            CdsDateRegime::Standard,
            discount_curve_id,
            credit_index_id,
            side,
        )?;
        tranche.calendar_id = None;
        Ok(tranche)
    }
}

// Attributable is provided via blanket impl for all Instrument types

impl Instrument for CdsTranche {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CdsTranche,
        crate::CREDIT
    );

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_credit_index(self.credit_index_id.clone());
        Ok(deps)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        CdsTranche::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::HazardRate
    }

    fn base_value(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let pricer = pricing::CdsTranchePricer::for_tranche(self, curves)?;
        pricer.price_tranche(self, curves, as_of)
    }

    fn valuation_details(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        crate::family::credit_derivative_details(
            finstack_quant_valuations_core::pricer::ModelKey::HazardRate,
            Some("isda_standard_model"),
        )
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.maturity)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CdsTranche {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let pricer = pricing::CdsTranchePricer::for_tranche(self, curves)?;
        let schedule = pricer.build_projected_schedule(self, curves, as_of)?;
        Ok(schedule.with_representation(
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_dependencies_preserve_credit_index_identity() {
        let tranche = CdsTranche::example().expect("example");
        let dependencies = tranche.market_dependencies().expect("tranche dependencies");

        assert_eq!(dependencies.credit_index_ids, vec![tranche.credit_index_id]);
        assert!(dependencies.curves.credit_curves.is_empty());
    }

    #[test]
    fn serde_rejects_invalid_tranche_invariants() {
        let mut val =
            serde_json::to_value(CdsTranche::example().expect("example")).expect("serialize");
        val["attach_pct"] = serde_json::json!(10.0);
        assert!(serde_json::from_value::<CdsTranche>(val).is_err());
    }
}
