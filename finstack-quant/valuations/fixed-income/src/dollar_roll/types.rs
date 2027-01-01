//! Dollar roll types, independent leg risk rebuild, and physical exchange (Rec 15).

use crate::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, MbsPaymentRule, PrepaymentResponseSpec,
};
use crate::tba::{
    AgencyTba, GenericPoolAssumptions, PhysicalExchangeSide, TbaDeliveryState, TbaPhysicalExchange,
    TbaTerm,
};
use finstack_quant_cashflows::builder::{CashFlowSchedule, PrepaymentModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, SifmaSettlementClass};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::impl_instrument_base;
use time::macros::date;

/// Typed physical exchange report for a dollar roll (Rec 15 §7).
///
/// Combines the front-month sale exchange (`+dirty` cash, `-security`) and
/// back-month purchase exchange (`-dirty` cash, `+security`) while keeping
/// invoice cash and security stock strictly separate.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DollarRollPhysicalExchange {
    /// Dollar roll instrument identifier.
    pub roll_id: InstrumentId,
    /// Front-month TBA sale exchange.
    pub front_leg: TbaPhysicalExchange,
    /// Back-month TBA purchase exchange.
    pub back_leg: TbaPhysicalExchange,
}

/// Dollar roll — simultaneous sale of a front-month TBA and purchase of a
/// back-month TBA on matching contractual terms (Rec 15 §§4–7).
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
pub struct DollarRoll {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Agency program.
    pub agency: AgencyProgram,
    /// Pass-through coupon rate (annual decimal).
    pub coupon: f64,
    /// Original loan term.
    pub term: TbaTerm,
    /// Agreed trade current face (par amount).
    pub notional: Money,
    /// Front-month settlement year.
    pub front_settlement_year: i32,
    /// Front-month settlement month (`1..=12`).
    pub front_settlement_month: u8,
    /// Back-month settlement year.
    pub back_settlement_year: i32,
    /// Back-month settlement month (`1..=12`).
    pub back_settlement_month: u8,
    /// SIFMA settlement class of the deliverable pools (A/B/C/D).
    pub settlement_class: SifmaSettlementClass,
    /// Explicit front-month settlement date override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub front_settlement_date: Option<Date>,
    /// Explicit back-month settlement date override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub back_settlement_date: Option<Date>,
    /// Front-month clean price (sell price, % of par).
    pub front_price: f64,
    /// Back-month clean price (buy price, % of par).
    pub back_price: f64,
    /// Optional trade date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub trade_date: Option<Date>,
    /// Optional explicit assumed pool for the front TBA leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_assumed_pool: Option<Box<AgencyMbsPassthrough>>,
    /// Optional explicit assumed pool for the back TBA leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_assumed_pool: Option<Box<AgencyMbsPassthrough>>,
    /// Expressly authored generic collateral assumptions for the front TBA leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_generic_assumptions: Option<GenericPoolAssumptions>,
    /// Expressly authored generic collateral assumptions for the back TBA leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_generic_assumptions: Option<GenericPoolAssumptions>,
    /// Delivery lifecycle state of the front TBA leg (Rec 15 §§1, 4).
    #[builder(default)]
    #[serde(default)]
    pub front_delivery_state: TbaDeliveryState,
    /// Delivery lifecycle state of the back TBA leg (Rec 15 §§1, 4).
    #[builder(default)]
    #[serde(default)]
    pub back_delivery_state: TbaDeliveryState,
    /// Discount curve identifier for leg invoice valuation.
    pub discount_curve_id: CurveId,
    /// Optional explicit carry curve identifier for transporting foregone P&I
    /// `W` to back settlement in surviving-face financing (Rec 15 §5).
    /// When `None`, shares `repo_curve_id` if present (never falls back to
    /// `discount_curve_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry_curve_id: Option<CurveId>,
    /// Optional explicit repo benchmark discount curve identifier for roll
    /// specialness (and shared carry when `carry_curve_id` is omitted).
    /// Required for `RollSpecialness`; never falls back to `discount_curve_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_curve_id: Option<CurveId>,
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
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(DollarRoll);

impl DollarRoll {
    /// Validate both TBA legs, delivery states, curve identifiers, and
    /// chronological roll dates.
    pub fn validate(&self) -> Result<()> {
        let context = format!("Dollar roll '{}'", self.id.as_str());
        if !self.coupon.is_finite() || !(0.0..=1.0).contains(&self.coupon) {
            return Err(Error::Validation(format!(
                "{context} coupon must be a finite decimal rate in [0, 1]"
            )));
        }
        if !self.notional.amount().is_finite() || self.notional.amount() <= 0.0 {
            return Err(Error::Validation(format!(
                "{context} notional must be positive and finite"
            )));
        }
        for (field, price) in [
            ("front_price", self.front_price),
            ("back_price", self.back_price),
        ] {
            if !price.is_finite() || price <= 0.0 {
                return Err(Error::Validation(format!(
                    "{context} {field} must be positive and finite"
                )));
            }
        }
        if self.discount_curve_id.as_str().trim().is_empty()
            || self
                .repo_curve_id
                .as_ref()
                .is_some_and(|id| id.as_str().trim().is_empty())
            || self
                .carry_curve_id
                .as_ref()
                .is_some_and(|id| id.as_str().trim().is_empty())
        {
            return Err(Error::Validation(format!(
                "{context} curve identifiers cannot be empty"
            )));
        }
        if !(1..=12).contains(&self.front_settlement_month)
            || !(1..=12).contains(&self.back_settlement_month)
        {
            return Err(Error::Validation(format!(
                "{context} settlement months must be in 1..=12"
            )));
        }
        if (self.back_settlement_year, self.back_settlement_month)
            <= (self.front_settlement_year, self.front_settlement_month)
        {
            return Err(Error::Validation(format!(
                "{context} back settlement month must follow front settlement month"
            )));
        }
        let front = self.effective_front_settlement_date()?;
        let back = self.effective_back_settlement_date()?;
        if back <= front {
            return Err(Error::Validation(format!(
                "{context} back settlement ({back}) must follow front settlement ({front})"
            )));
        }
        if let Some(trade) = self.trade_date
            && trade > front
        {
            return Err(Error::Validation(format!(
                "{context} trade_date cannot follow front settlement"
            )));
        }
        self.front_delivery_state
            .validate(self.notional.currency())?;
        self.back_delivery_state
            .validate(self.notional.currency())?;
        // Validate each leg builds cleanly with its own explicit collateral.
        let _ = self.front_leg()?;
        let _ = self.back_leg()?;
        Ok(())
    }

    /// Create a canonical example dollar roll with explicit front and back
    /// generic collateral assumptions.
    pub fn example() -> Result<Self> {
        let rule = MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny")?;
        let resp = PrepaymentResponseSpec::responsive(std::f64::consts::LN_2 / 0.01, 120, None)?;
        let front_generic = GenericPoolAssumptions {
            pool_factor: 1.0,
            wac: 0.045,
            servicing_fee_bp: Some(25.0),
            guarantee_fee_bp: Some(25.0),
            wam_months: 360,
            issue_date: date!(2026 - 03 - 01),
            issue_loan_age_months: 0,
            maturity: date!(2056 - 03 - 01),
            payment_rule: rule.clone(),
            prepayment_spec: PrepaymentModelSpec::psa(1.0)?,
            prepayment_response: Some(resp.clone()),
        };
        let back_generic = GenericPoolAssumptions {
            pool_factor: 1.0,
            wac: 0.045,
            servicing_fee_bp: Some(25.0),
            guarantee_fee_bp: Some(25.0),
            wam_months: 360,
            issue_date: date!(2026 - 04 - 01),
            issue_loan_age_months: 0,
            maturity: date!(2056 - 04 - 01),
            payment_rule: rule,
            prepayment_spec: PrepaymentModelSpec::psa(1.0)?,
            prepayment_response: Some(resp),
        };
        Self::builder()
            .id(InstrumentId::new("FN30-4.0-ROLL-0326-0426"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(SifmaSettlementClass::A)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .front_settlement_year(2026)
            .front_settlement_month(3)
            .back_settlement_year(2026)
            .back_settlement_month(4)
            .front_price(98.5)
            .back_price(98.0)
            .front_generic_assumptions(front_generic)
            .back_generic_assumptions(back_generic)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(
                Attributes::new()
                    .with_tag("dollar_roll")
                    .with_tag("agency")
                    .with_meta("program", "fnma"),
            )
            .build()
    }

    /// Clean drop (`front_price - back_price`) in points per 100 face.
    pub fn drop(&self) -> f64 {
        self.front_price - self.back_price
    }

    /// Resolve the front-month settlement date.
    pub fn effective_front_settlement_date(&self) -> Result<Date> {
        if let Some(d) = self.front_settlement_date {
            return Ok(d);
        }
        crate::tba::sifma_settlement(
            self.front_settlement_year,
            self.front_settlement_month,
            self.settlement_class,
        )
    }

    /// Resolve the back-month settlement date.
    pub fn effective_back_settlement_date(&self) -> Result<Date> {
        if let Some(d) = self.back_settlement_date {
            return Ok(d);
        }
        crate::tba::sifma_settlement(
            self.back_settlement_year,
            self.back_settlement_month,
            self.settlement_class,
        )
    }

    /// Resolve the explicit carry curve identifier (`carry_curve_id`, falling
    /// back only to explicitly supplied `repo_curve_id` per Rec 15 §6; never
    /// to `discount_curve_id`).
    pub fn effective_carry_curve_id(&self) -> Result<&CurveId> {
        self.carry_curve_id
            .as_ref()
            .or(self.repo_curve_id.as_ref())
            .ok_or_else(|| {
                Error::Validation(format!(
                    "DollarRoll '{}': explicit carry_curve_id or repo_curve_id is required for \
                     surviving-face financing carry (no fallback to discount_curve_id)",
                    self.id
                ))
            })
    }

    /// Build the front-month TBA leg with its own collateral and delivery state.
    pub fn front_leg(&self) -> Result<AgencyTba> {
        AgencyTba::builder()
            .id(InstrumentId::new(format!("{}-FRONT", self.id.as_str())))
            .agency(self.agency)
            .coupon(self.coupon)
            .term(self.term)
            .settlement_year(self.front_settlement_year)
            .settlement_month(self.front_settlement_month)
            .settlement_class(self.settlement_class)
            .settlement_date_opt(self.front_settlement_date)
            .notional(self.notional)
            .trade_price(self.front_price)
            .assumed_pool_opt(self.front_assumed_pool.clone())
            .generic_assumptions_opt(self.front_generic_assumptions.clone())
            .delivery_state(self.front_delivery_state.clone())
            .discount_curve_id(self.discount_curve_id.clone())
            .build()
    }

    /// Build the back-month TBA leg with its own collateral and delivery state.
    pub fn back_leg(&self) -> Result<AgencyTba> {
        AgencyTba::builder()
            .id(InstrumentId::new(format!("{}-BACK", self.id.as_str())))
            .agency(self.agency)
            .coupon(self.coupon)
            .term(self.term)
            .settlement_year(self.back_settlement_year)
            .settlement_month(self.back_settlement_month)
            .settlement_class(self.settlement_class)
            .settlement_date_opt(self.back_settlement_date)
            .notional(self.notional)
            .trade_price(self.back_price)
            .assumed_pool_opt(self.back_assumed_pool.clone())
            .generic_assumptions_opt(self.back_generic_assumptions.clone())
            .delivery_state(self.back_delivery_state.clone())
            .discount_curve_id(self.discount_curve_id.clone())
            .build()
    }

    /// Roll period in actual civil days between effective front and back
    /// settlement dates.
    pub fn roll_days(&self) -> Result<i64> {
        let front = self.effective_front_settlement_date()?;
        let back = self.effective_back_settlement_date()?;
        let days = (back - front).whole_days();
        if days <= 0 {
            return Err(Error::Validation(
                "Back settlement date must be after front settlement date".to_string(),
            ));
        }
        Ok(days)
    }

    /// Report the typed physical exchange of both legs (front sale, back
    /// purchase) per Rec 15 §7.
    pub fn physical_exchange(&self) -> Result<DollarRollPhysicalExchange> {
        let front_leg = self
            .front_leg()?
            .physical_exchange(PhysicalExchangeSide::Sell)?;
        let back_leg = self
            .back_leg()?
            .physical_exchange(PhysicalExchangeSide::Buy)?;
        Ok(DollarRollPhysicalExchange {
            roll_id: self.id.clone(),
            front_leg,
            back_leg,
        })
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for DollarRoll {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::DollarRoll,
        crate::FIXED_INCOME
    );

    fn validate_invariants(&self) -> Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        // Exclude admitted closed legs from market demands (Rec 15 §6).
        if !self.front_delivery_state.is_closed() {
            deps.merge(
                finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                    &self.front_leg()?,
                )?,
            );
        }
        if !self.back_delivery_state.is_closed() {
            deps.merge(
                finstack_quant_valuations_core::instruments::Instrument::market_dependencies(
                    &self.back_leg()?,
                )?,
            );
        }
        if let Some(carry_id) = &self.carry_curve_id {
            deps.add_discount_curve(carry_id.clone());
        }
        if let Some(repo_id) = &self.repo_curve_id {
            deps.add_discount_curve(repo_id.clone());
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        crate::dollar_roll::pricer::price_dollar_roll(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<(f64, Currency)> {
        Ok((
            crate::dollar_roll::pricer::price_dollar_roll_raw(self, market, as_of)?,
            self.notional.currency(),
        ))
    }

    /// Independently rebuild each live leg's prepayment response under the
    /// bumped market (Rec 15 §6); never apply the front leg's shift to the
    /// back leg, and skip closed legs.
    fn rate_risk_rebuild(
        &self,
        base: &finstack_quant_core::market_data::context::MarketContext,
        bumped: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>> {
        use crate::mbs_passthrough::metrics::duration::rate_risk_pool;
        use crate::tba::pricer::resolve_assumed_pool;

        let mut rebuilt = self.clone();
        if !self.front_delivery_state.is_closed() {
            let front_pool = resolve_assumed_pool(&self.front_leg()?)?;
            let shifted_front = rate_risk_pool(&front_pool, base, bumped, as_of)?;
            rebuilt.front_assumed_pool = Some(Box::new(shifted_front));
            rebuilt.front_generic_assumptions = None;
        }
        if !self.back_delivery_state.is_closed() {
            let back_pool = resolve_assumed_pool(&self.back_leg()?)?;
            let shifted_back = rate_risk_pool(&back_pool, base, bumped, as_of)?;
            rebuilt.back_assumed_pool = Some(Box::new(shifted_back));
            rebuilt.back_generic_assumptions = None;
        }
        Ok(Some(Box::new(rebuilt)))
    }

    fn projected_fixing_observations(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
        _horizon: Date,
    ) -> Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        Ok(Vec::new())
    }

    fn period_cash_override(
        &self,
        _curves: &finstack_quant_core::market_data::context::MarketContext,
        _start_date: Date,
        end_date: Date,
        base_currency: Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        if end_date < self.effective_front_settlement_date()? {
            let zero = Money::from((0_i64, base_currency));
            return Ok(Some(finstack_quant_valuations_core::metrics::PeriodCash {
                total: zero,
                income: zero,
            }));
        }
        Ok(None)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for DollarRoll {
    fn notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    /// Reject money-only cashflow export for the physical exchange (Rec 15 §7).
    fn raw_cashflow_schedule(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> Result<CashFlowSchedule> {
        Err(Error::Validation(format!(
            "DollarRoll '{}' is a physically settled forward pair and has no standalone \
             money-only cashflow schedule; use DollarRoll::physical_exchange to inspect \
             each leg's invoice cash and delivered securities",
            self.id
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dollar_roll_example_drop_and_physical_exchange() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        assert_eq!(roll.agency, AgencyProgram::Fnma);
        assert!((roll.coupon - 0.04).abs() < 1e-10);
        assert!((roll.drop() - 0.5).abs() < 1e-10);
        assert!((25..=35).contains(&roll.roll_days().expect("days")));

        let exch = roll.physical_exchange().expect("physical exchange");
        assert!(exch.front_leg.signed_invoice_cash.amount() > 0.0);
        assert!(exch.back_leg.signed_invoice_cash.amount() < 0.0);
        assert!(exch.front_leg.security_legs[0].signed_current_face.amount() < 0.0);
        assert!(exch.back_leg.security_legs[0].signed_current_face.amount() > 0.0);
    }

    #[test]
    fn explicit_settlement_overrides_flow_into_priced_legs() {
        let mut roll = DollarRoll::example().expect("roll");
        let front_override = date!(2026 - 03 - 03);
        let back_override = date!(2026 - 04 - 07);
        roll.front_settlement_date = Some(front_override);
        roll.back_settlement_date = Some(back_override);

        assert_eq!(
            roll.front_leg()
                .expect("front")
                .effective_settlement_date()
                .expect("settle"),
            front_override
        );
        assert_eq!(
            roll.back_leg()
                .expect("back")
                .effective_settlement_date()
                .expect("settle"),
            back_override
        );
    }

    #[test]
    fn dollar_roll_rejects_money_only_cashflow_schedule() {
        let roll = DollarRoll::example().expect("roll");
        let err = finstack_quant_cashflows::CashflowScheduleSource::raw_cashflow_schedule(
            &roll,
            &finstack_quant_core::market_data::context::MarketContext::new(),
            date!(2026 - 01 - 15),
        )
        .expect_err("DollarRoll must reject money-only schedule");
        assert!(
            err.to_string().contains("physically settled forward pair"),
            "{err}"
        );
    }
}
