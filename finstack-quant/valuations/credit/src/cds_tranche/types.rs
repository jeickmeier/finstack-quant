//! CDS Tranche types, builder entrypoint, and pricing impl.

use super::{TrancheSchedule, TrancheSettlement, TrancheTerms};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, TrancheInterval};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;

use super::parameters::CdsTrancheParams;
use super::pricing;
use finstack_quant_valuations_core::impl_instrument_base;

fn default_index_version() -> u16 {
    1
}

/// Synthetic credit-index tranche with explicit coverage, coupon and settlement terms.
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
pub struct CdsTranche {
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Index name (e.g., "CDX.NA.IG", "CDX.NA.HY", "iTraxx EUR")
    pub index_name: String,
    /// Series number (e.g., 37)
    pub series: u16,
    /// Published version of this index series, starting at one.
    #[builder(default = 1)]
    #[serde(default = "default_index_version")]
    pub index_version: u16,
    /// Attachment point in percent (e.g., 0.0 for equity)
    pub attach_pct: f64,
    /// Detachment point in percent (e.g., 3.0 for 0-3% tranche)
    pub detach_pct: f64,
    /// Notional amount of the tranche
    pub notional: Money,
    /// Maturity date of the tranche
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Running coupon in basis points (e.g., 100 = 1.00%)
    pub coupon_bp: f64,
    /// Explicit premium schedule, including the original accrual anchor.
    pub schedule: TrancheSchedule,
    /// First civil day on which the contract covers loss.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub first_covered_day: Date,
    /// Protection payment, quote, entitlement and numerical terms.
    pub settlement: TrancheSettlement,
    /// Discount curve identifier (by quote currency)
    pub discount_curve_id: CurveId,
    /// Credit index identifier for pool composition, marginal defaults and base correlation.
    pub credit_index_id: CurveId,
    /// Tranche side, as on CDS and CdsIndex: `pay` buys protection (pays the
    /// running premium), `receive` sells protection (receives the premium).
    pub side: PayReceive,
    /// Original-pool loss and recovery increments by recognition date. An empty history is pristine.
    pub credit_events: Vec<super::TrancheCreditEvent>,
    /// Contract's selected dependence law, used across valuation and risk.
    pub copula: super::TrancheCopula,
    /// Optional upfront payment (date, amount). Positive means paid by protection buyer.
    #[serde(default)]
    #[schemars(with = "Option<(finstack_quant_core::wire::DateWire, Money)>")]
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
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CdsTranche);

impl CdsTranche {
    pub(super) fn recognized_amounts(&self) -> finstack_quant_core::Result<(f64, f64)> {
        use finstack_quant_core::math::summation::neumaier_sum;
        Ok((
            neumaier_sum(self.credit_events.iter().map(|e| e.loss))?,
            neumaier_sum(self.credit_events.iter().map(|e| e.recovered))?,
        ))
    }

    pub(super) fn exited_issuers(&self) -> std::collections::BTreeSet<&str> {
        self.credit_events
            .iter()
            .flat_map(|event| event.exited_issuers.iter().map(String::as_str))
            .collect()
    }

    fn interval(&self) -> finstack_quant_core::Result<TrancheInterval> {
        TrancheInterval::from_percent(self.attach_pct, self.detach_pct)
    }

    pub(super) fn erosion(&self) -> finstack_quant_core::Result<super::basis::Erosion> {
        let (loss, recovered) = self.recognized_amounts()?;
        super::basis::Erosion::new(self.interval()?, loss, recovered)
    }

    pub(super) fn historical_accrual(
        &self,
        period: &finstack_quant_cashflows::builder::SchedulePeriod,
        end: Date,
    ) -> finstack_quant_core::Result<f64> {
        super::basis::accrued_outstanding(&self.credit_events, self.interval()?, period, end)
    }

    /// Elapsed premium accrual through the valuation close per unit of original tranche notional.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Quote valuation close, included under the original coupon day-count convention.
    pub fn clean_quote_accrual(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if self.credit_events.iter().any(|event| event.date > as_of) {
            return Err(finstack_quant_core::Error::Validation(
                "recognized tranche event is after the valuation close".into(),
            ));
        }
        let periods = self.coupon_periods()?;
        let Some(period) = periods
            .iter()
            .find(|p| p.get_accrual_start() <= as_of && as_of < p.get_accrual_end())
        else {
            return Ok(0.0);
        };
        let close = as_of.next_day().ok_or_else(|| {
            finstack_quant_core::Error::Validation("invalid tranche valuation close".into())
        })?;
        self.historical_accrual(period, close)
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
        self.interval()?;
        if !self.coupon_bp.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS tranche coupon_bp must be finite, got {}",
                self.coupon_bp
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
        self.coupon_periods()?;
        self.settlement.validate(self)?;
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
        CdsTranche::new(
            InstrumentId::new("CDXIG-42-0X3"),
            &params,
            TrancheSchedule::Quarterly {
                first_accrual_day: date!(2024 - 03 - 20),
                calendar_id: "weekends_only".into(),
            },
            TrancheTerms {
                first_covered_day: date!(2024 - 03 - 20),
                settlement: TrancheSettlement::same_day(),
            },
            CurveId::new("USD-OIS"),
            CurveId::new("CDX.NA.IG.HAZARD"),
            PayReceive::Pay,
        )
    }
    /// Create a tranche with explicitly selected accrual, coverage and settlement.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique instrument identifier.
    /// * `params` - Index, percent strikes, positive original face, signed coupon in bp and unadjusted maturity.
    /// * `schedule` - Quarterly twentieth with explicit anchor and calendar, or authored slices.
    /// * `terms` - First covered civil day, protection and quote settlement, claims and numerical controls.
    /// * `discount_curve_id` - Discount curve in the tranche currency.
    /// * `credit_index_id` - Credit-index market data identifier.
    /// * `side` - Pay buys protection and Receive sells protection.
    pub fn new(
        id: impl Into<InstrumentId>,
        params: &CdsTrancheParams,
        schedule: TrancheSchedule,
        terms: TrancheTerms,
        discount_curve_id: impl Into<CurveId>,
        credit_index_id: impl Into<CurveId>,
        side: PayReceive,
    ) -> finstack_quant_core::Result<Self> {
        let tranche = Self {
            id: id.into(),
            index_name: params.index_name.to_owned(),
            series: params.series,
            index_version: params.index_version,
            attach_pct: params.attach_pct,
            detach_pct: params.detach_pct,
            notional: params.notional,
            maturity: params.maturity,
            coupon_bp: params.coupon_bp,
            schedule,
            first_covered_day:terms.first_covered_day,
            settlement:terms.settlement,
            discount_curve_id: discount_curve_id.into(),
            credit_index_id: credit_index_id.into(),
            side,
            credit_events: params.credit_events.clone(),
            copula: params.copula.clone(),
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
}

// Attributable is provided via blanket impl for all Instrument types

impl Instrument for CdsTranche {
    fn period_cash_override(
        &self,
        curves: &MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        self.settled_cash(curves, start_date, end_date, base_currency)
            .map(Some)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        self.settlement.include_today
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

    fn credit_index_tranche_contract(
        &self,
    ) -> Option<finstack_quant_valuations_core::instruments::CreditIndexTrancheContract> {
        matches!(self.copula, super::TrancheCopula::Explicit { .. }).then_some(
            finstack_quant_valuations_core::instruments::CreditIndexTrancheContract {
                series: self.series,
                index_version: self.index_version,
                maturity: self.maturity,
            },
        )
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::HazardRate
    }

    fn base_value_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        pricing::CdsTranchePricer::for_tranche(self, market)?.price_tranche_raw(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            self.base_value_raw(market, as_of)?,
            self.notional.currency(),
        ))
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
            Some("daily_finite_pool"),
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
        pricer.build_projected_schedule(self, curves, as_of)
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
