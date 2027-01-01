//! Agency TBA (To-Be-Announced) forward types.
//!
//! TBA trades are forward contracts on agency MBS pools where the specific
//! pools to be delivered are not known at trade time. Instead, pools must
//! meet good delivery standards (coupon, term, agency).

use crate::mbs_passthrough::{AgencyMbsPassthrough, AgencyProgram};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, SifmaSettlementClass};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;

/// TBA term enumeration (original loan term).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TbaTerm {
    /// 15-year original term
    FifteenYear,
    /// 20-year original term
    TwentyYear,
    /// 30-year original term
    ThirtyYear,
}

impl TbaTerm {
    /// Get the term in years.
    pub fn years(&self) -> u32 {
        match self {
            TbaTerm::FifteenYear => 15,
            TbaTerm::TwentyYear => 20,
            TbaTerm::ThirtyYear => 30,
        }
    }

    /// Get the term in months.
    pub fn months(&self) -> u32 {
        self.years() * 12
    }
}

/// TBA (To-Be-Announced) forward trade.
///
/// Represents a forward contract to buy or sell agency MBS at a specified
/// price for a future settlement date. The specific pools delivered are
/// not known at trade time.
///
/// # Good Delivery Standards
///
/// TBA trades must meet SIFMA good delivery guidelines:
/// - Pool must be from the specified agency program
/// - Pool coupon must match the TBA coupon
/// - Pool term must match the TBA term
/// - Variance rules for face amount (±0.01% of trade amount)
///
/// # Pricing
///
/// TBA value is calculated as the difference between the forward value
/// of assumed pool characteristics and the trade price, discounted to
/// the valuation date.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fixed_income::tba::{AgencyTba, TbaTerm};
/// use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let tba = AgencyTba::builder()
///     .id(InstrumentId::new("FN30-4.0-202703"))
///     .agency(AgencyProgram::Fnma)
///     .coupon(0.04)
///     .term(TbaTerm::ThirtyYear)
///     .settlement_class(finstack_quant_core::dates::SifmaSettlementClass::A)
///     .settlement_year(2027)
///     .settlement_month(3)
///     .notional(Money::from((10_000_000_i64, Currency::USD)))
///     .trade_price(98.5)
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .build()
///     .expect("Valid TBA");
/// ```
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
pub struct AgencyTba {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Agency program (FNMA, FHLMC, GNMA).
    pub agency: AgencyProgram,
    /// Pass-through coupon rate (e.g., 0.04 for 4%).
    pub coupon: f64,
    /// Original loan term.
    pub term: TbaTerm,
    /// Settlement year.
    pub settlement_year: i32,
    /// Settlement month (1-12).
    pub settlement_month: u8,
    /// SIFMA settlement class of the deliverable pools (A/B/C/D).
    ///
    /// Required: it is never inferred from agency or term, because those
    /// labels do not establish security eligibility for a class.
    pub settlement_class: SifmaSettlementClass,
    /// Explicit settlement date override.
    ///
    /// When set, bypasses the SIFMA calendar lookup for
    /// `settlement_year`/`settlement_month` in
    /// [`AgencyTba::effective_settlement_date`]. Dollar rolls use this to keep leg
    /// pricing consistent with explicit roll settlement dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub settlement_date: Option<Date>,
    /// Current face amount purchased at settlement, in the trade currency.
    pub notional: Money,
    /// Trade price (percentage of par, e.g., 98.5).
    pub trade_price: f64,
    /// Trade date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub trade_date: Option<Date>,
    /// Current/original face ratio in `(0, 1]` for the assumed delivered pool.
    /// Defaults to 1.0 for a generic pool. Original face is `notional / factor`;
    /// the purchased current face remains `notional`. When an explicit pool is
    /// supplied, its factor is used and any specified factor must agree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_factor: Option<f64>,
    /// Optional assumed pool for valuation.
    /// Its current and original faces are scaled together to the trade's
    /// purchased current face. If absent, generic pool characteristics apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumed_pool: Option<Box<AgencyMbsPassthrough>>,
    /// Prepayment model of the generic assumed pool.
    ///
    /// Applies only when `assumed_pool` is absent (an explicit pool carries its
    /// own model); `None` uses the embedded generic PSA assumption. Setting it
    /// together with `assumed_pool` is rejected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepayment_spec: Option<PrepaymentModelSpec>,
    /// Discount curve identifier.
    pub discount_curve_id: CurveId,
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
    /// Attributes for tagging and selection.
    #[builder(default)]
    #[serde(default)]
    /// Attributes for scenario selection and tagging
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(AgencyTba);

impl AgencyTba {
    /// Validate the TBA economic contract and optional assumed collateral.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let context = format!("Agency TBA '{}'", self.id.as_str());
        if !self.coupon.is_finite() || !(0.0..=1.0).contains(&self.coupon) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} coupon must be a finite decimal rate in [0, 1]"
            )));
        }
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} notional must be positive and finite"
            )));
        }
        if !self.trade_price.is_finite() || self.trade_price <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} trade_price must be positive and finite"
            )));
        }
        if self
            .pool_factor
            .is_some_and(|factor| !factor.is_finite() || factor <= 0.0 || factor > 1.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} pool_factor must be finite and in (0, 1]"
            )));
        }
        if self.discount_curve_id.as_str().trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} requires a non-empty discount_curve_id"
            )));
        }
        if !(1..=12).contains(&self.settlement_month) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} settlement_month must be in 1..=12"
            )));
        }
        let settlement = self.effective_settlement_date()?;
        if let Some(trade) = self.trade_date
            && trade > settlement
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} trade_date cannot follow settlement"
            )));
        }
        if let Some(pool) = &self.assumed_pool {
            finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(
                pool.as_ref(),
            )?;
            if pool.current_face.currency() != self.notional.currency() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} assumed-pool currency must match TBA notional currency"
                )));
            }
            if self.prepayment_spec.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} prepayment_spec applies to the generic pool only; \
                     set it on the explicit assumed_pool instead"
                )));
            }
        }
        if let Some(model) = &self.prepayment_spec {
            model.validate()?;
        }
        Ok(())
    }

    /// Create a canonical example TBA for testing and documentation.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("FN30-4.0-202703"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(finstack_quant_core::dates::SifmaSettlementClass::A)
            .settlement_year(2027)
            .settlement_month(3)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .trade_price(98.5)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(
                Attributes::new()
                    .with_tag("tba")
                    .with_tag("agency")
                    .with_meta("program", "fnma"),
            )
            .build()
    }

    /// Resolve the effective settlement date.
    ///
    /// Returns the explicit `settlement_date` override when set. Otherwise
    /// returns the published SIFMA settlement date for `settlement_class` in
    /// `settlement_year`/`settlement_month`.
    pub fn effective_settlement_date(&self) -> finstack_quant_core::Result<Date> {
        if let Some(date) = self.settlement_date {
            return Ok(date);
        }
        sifma_settlement(
            self.settlement_year,
            self.settlement_month,
            self.settlement_class,
        )
    }
}

/// Published SIFMA settlement date of `class` for the `year`/`month` TBA
/// settlement month.
///
/// # Errors
///
/// Returns a validation error for an invalid month, and the core lookup's
/// not-found error when the maintained SIFMA data has no published date for
/// that month and class.
pub(crate) fn sifma_settlement(
    year: i32,
    month: u8,
    class: SifmaSettlementClass,
) -> finstack_quant_core::Result<Date> {
    let calendar_month = time::Month::try_from(month)
        .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
    finstack_quant_core::dates::sifma_settlement_date(calendar_month, year, class)
}

impl finstack_quant_cashflows::CashflowScheduleSource for AgencyTba {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        Err(finstack_quant_core::Error::Validation(format!(
            "AgencyTba '{}' is a physically settled forward and has no standalone cashflow schedule; represent the delivered pool separately after settlement",
            self.id
        )))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for AgencyTba {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::AgencyTba,
        crate::FIXED_INCOME
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(pool) = &self.assumed_pool {
            deps.merge(
                finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                    pool.as_ref(),
                )?,
            );
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::tba::pricer::price_tba(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            crate::tba::pricer::price_tba_raw(self, market, as_of)?,
            self.notional.currency(),
        ))
    }

    fn rate_risk_rebuild(
        &self,
        base: &finstack_quant_core::market_data::context::MarketContext,
        bumped: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        use crate::mbs_passthrough::metrics::duration::rate_risk_pool;
        let mut rebuilt = self.clone();
        if let Some(pool) = &self.assumed_pool {
            rebuilt.assumed_pool = Some(Box::new(rate_risk_pool(pool, base, bumped, as_of)?));
        } else {
            let generic = crate::tba::pricer::create_assumed_pool(self)?;
            rebuilt.prepayment_spec =
                Some(rate_risk_pool(&generic, base, bumped, as_of)?.prepayment_spec);
        }
        Ok(Some(Box::new(rebuilt)))
    }

    fn expiry(&self) -> Option<Date> {
        self.settlement_date.or_else(|| {
            match sifma_settlement(
                self.settlement_year,
                self.settlement_month,
                self.settlement_class,
            ) {
                Ok(date) => Some(date),
                Err(err) => {
                    tracing::error!(
                        instrument_id = %self.id,
                        year = self.settlement_year,
                        month = self.settlement_month,
                        class = ?self.settlement_class,
                        error = %err,
                        "AgencyTba expiry SIFMA lookup failed"
                    );
                    None
                }
            }
        })
    }

    fn projected_fixing_observations(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
        _horizon: Date,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        Ok(Vec::new())
    }

    fn period_cash_override(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        if end_date < self.effective_settlement_date()? {
            let zero = Money::from((0_i64, base_currency));
            return Ok(Some(finstack_quant_valuations_core::metrics::PeriodCash {
                total: zero,
                income: zero,
            }));
        }
        Ok(None)
    }

    fn theta_observed_state(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let settlement = self.effective_settlement_date()?;
        if rolled_date >= settlement {
            return Err(finstack_quant_core::Error::Validation(format!(
                "AgencyTba '{}' theta horizon reaches physical settlement on {settlement}. Represent the delivered pool separately.",
                self.id
            )));
        }
        Ok(None)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    // schema-rejection-test: prepayment_model (now prepayment_spec)
    fn rejects_retired_prepayment_model_key() {
        let tba = AgencyTba::example().expect("example");
        let mut value = serde_json::to_value(&tba).expect("serialize");
        value
            .as_object_mut()
            .expect("object")
            .insert("prepayment_model".into(), serde_json::json!({"cpr": 0.06}));
        let err = serde_json::from_value::<AgencyTba>(value)
            .expect_err("retired prepayment_model key must be rejected");
        assert!(err.to_string().contains("prepayment_model"), "{err}");
    }

    #[test]
    fn test_tba_example() {
        let tba = AgencyTba::example().expect("AgencyTba example is valid");
        assert_eq!(tba.agency, AgencyProgram::Fnma);
        assert!((tba.coupon - 0.04).abs() < 1e-10);
        assert_eq!(tba.term, TbaTerm::ThirtyYear);
    }

    #[test]
    fn market_dependencies_merge_the_explicit_assumed_pool() {
        let mut tba = AgencyTba::example().expect("example TBA");
        let mut pool = AgencyMbsPassthrough::example().expect("example pool");
        pool.discount_curve_id = CurveId::new("USD-MBS-DISC");
        let pool_discount_curve_id = pool.discount_curve_id.clone();
        tba.assumed_pool = Some(Box::new(pool));

        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&tba)
                .expect("dependencies");
        assert_eq!(
            deps.curves.discount_curves.as_slice(),
            &[tba.discount_curve_id, pool_discount_curve_id]
        );
    }

    #[test]
    fn assumed_pool_roundtrip_preserves_dependencies_and_nested_strictness() {
        let mut tba = AgencyTba::example().expect("example TBA");
        let mut pool = AgencyMbsPassthrough::example().expect("example pool");
        pool.discount_curve_id = CurveId::new("USD-MBS-DISC");
        tba.assumed_pool = Some(Box::new(pool));
        let expected_dependencies =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&tba)
                .expect("dependencies");

        let value = serde_json::to_value(&tba).expect("TBA serializes");
        assert!(
            value.get("assumed_pool").is_some(),
            "assumed_pool must be persisted"
        );
        let roundtripped: AgencyTba =
            serde_json::from_value(value.clone()).expect("TBA roundtrips");
        assert!(roundtripped.assumed_pool.is_some());
        assert_eq!(
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                &roundtripped
            )
            .expect("roundtripped dependencies"),
            expected_dependencies
        );

        let mut tampered = value;
        tampered["assumed_pool"]
            .as_object_mut()
            .expect("assumed pool is an object")
            .insert("__nonexistent__".into(), serde_json::json!(true));
        let error =
            serde_json::from_value::<AgencyTba>(tampered).expect_err("nested unknown field fails");
        assert!(error.to_string().contains("unknown field"), "{error}");
    }

    #[test]
    fn settlement_class_is_required_on_the_wire() {
        let mut value = serde_json::to_value(AgencyTba::example().expect("example")).expect("json");
        value
            .as_object_mut()
            .expect("object")
            .remove("settlement_class");
        let error = serde_json::from_value::<AgencyTba>(value).expect_err("class is required");
        assert!(error.to_string().contains("settlement_class"), "{error}");
    }

    #[test]
    fn test_settlement_date() {
        let tba = AgencyTba::example().expect("AgencyTba example is valid");
        let settle = tba.effective_settlement_date().expect("valid date");
        assert_eq!(settle.month(), Month::March);
        assert_eq!(settle.year(), 2027);
    }

    #[test]
    fn test_tba_term() {
        assert_eq!(TbaTerm::ThirtyYear.years(), 30);
        assert_eq!(TbaTerm::ThirtyYear.months(), 360);
        assert_eq!(TbaTerm::FifteenYear.years(), 15);
    }

    #[test]
    fn serde_rejects_invalid_tba() {
        let mut value =
            serde_json::to_value(AgencyTba::example().expect("example")).expect("serialize");
        value["coupon"] = serde_json::json!(-0.02);
        assert!(serde_json::from_value::<AgencyTba>(value).is_err());
    }
}
