//! Dollar roll types.
//!
//! A dollar roll is a simultaneous sale and purchase of agency MBS TBAs
//! for different settlement months, used for financing and carry trades.

use crate::mbs_passthrough::AgencyProgram;
use crate::tba::{AgencyTba, TbaTerm};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, SifmaSettlementClass};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;

/// Dollar roll - simultaneous sale and purchase of TBAs for different months.
///
/// A dollar roll involves:
/// 1. Selling TBA for near-month settlement
/// 2. Buying TBA for far-month settlement
///
/// The price difference between the two legs represents the "drop" and
/// implies a financing rate.
///
/// # Financing and Carry
///
/// Dollar rolls are used for:
/// - **Financing**: Implied repo rate is often cheaper than repo
/// - **Carry trades**: Profit from drop vs. expected prepayment
/// - **Roll specialness**: When roll drops exceed fair value
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fixed_income::dollar_roll::DollarRoll;
/// use finstack_quant_valuations_fixed_income::tba::TbaTerm;
/// use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
///
/// let roll = DollarRoll::builder()
///     .id(InstrumentId::new("FN30-4.0-ROLL-0326-0426"))
///     .agency(AgencyProgram::Fnma)
///     .coupon(0.04)
///     .term(TbaTerm::ThirtyYear)
///     .settlement_class(finstack_quant_core::dates::SifmaSettlementClass::A)
///     .notional(Money::from((10_000_000_i64, Currency::USD)))
///     .front_settlement_year(2026)
///     .front_settlement_month(3)
///     .back_settlement_year(2026)
///     .back_settlement_month(4)
///     .front_price(98.5)
///     .back_price(98.0)
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .build()
///     .expect("Valid dollar roll");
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
pub struct DollarRoll {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Agency program.
    pub agency: AgencyProgram,
    /// Pass-through coupon rate.
    pub coupon: f64,
    /// Original loan term.
    pub term: TbaTerm,
    /// Trade notional (par amount).
    pub notional: Money,
    /// Front-month settlement year.
    pub front_settlement_year: i32,
    /// Front-month settlement month (1-12).
    pub front_settlement_month: u8,
    /// Back-month settlement year.
    pub back_settlement_year: i32,
    /// Back-month settlement month (1-12).
    pub back_settlement_month: u8,
    /// SIFMA settlement class of the deliverable pools (A/B/C/D), used for
    /// both legs. Required: never inferred from agency or term.
    pub settlement_class: SifmaSettlementClass,
    /// Explicit front-month settlement date override.
    ///
    /// When set, bypasses the SIFMA calendar lookup for the front leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub front_settlement_date: Option<Date>,
    /// Explicit back-month settlement date override.
    ///
    /// When set, bypasses the SIFMA calendar lookup for the back leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub back_settlement_date: Option<Date>,
    /// Front-month price (sell price).
    pub front_price: f64,
    /// Back-month price (buy price).
    pub back_price: f64,
    /// Trade date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub trade_date: Option<Date>,
    /// Prepayment model of the generic pool both legs deliver.
    ///
    /// `None` uses the embedded generic PSA assumption of the TBA legs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepayment_spec: Option<PrepaymentModelSpec>,
    /// Discount curve identifier.
    pub discount_curve_id: CurveId,
    /// Optional repo/financing curve identifier (carry-only).
    ///
    /// Discount curve used by roll specialness to calculate the simple
    /// financing rate `(DF(front)/DF(back) − 1)/τ` over the front/back
    /// settlement interval, with `τ` on ACT/360.
    /// The implied financing rate itself is determined by prices and carry.
    /// See the carry calculations (see [`crate::dollar_roll::carry`]
    /// module). Does **not** affect
    /// the mark-to-market PV, which always discounts both legs at
    /// `discount_curve_id`.
    ///
    /// When `None`, the discount curve rate is used as the reference
    /// financing rate for carry analytics.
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
    /// Attributes for scenario selection and tagging
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(DollarRoll);

impl DollarRoll {
    /// Validate both TBA legs and the chronological roll contract.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let context = format!("Dollar roll '{}'", self.id.as_str());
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
        for (field, price) in [
            ("front_price", self.front_price),
            ("back_price", self.back_price),
        ] {
            if !price.is_finite() || price <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} {field} must be positive and finite"
                )));
            }
        }
        if self.discount_curve_id.as_str().trim().is_empty()
            || self
                .repo_curve_id
                .as_ref()
                .is_some_and(|id| id.as_str().trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} curve identifiers cannot be empty"
            )));
        }
        if !(1..=12).contains(&self.front_settlement_month)
            || !(1..=12).contains(&self.back_settlement_month)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} settlement months must be in 1..=12"
            )));
        }
        if (self.back_settlement_year, self.back_settlement_month)
            <= (self.front_settlement_year, self.front_settlement_month)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} back settlement month must follow front settlement month"
            )));
        }
        if let (Some(front), Some(back)) = (self.front_settlement_date, self.back_settlement_date)
            && back <= front
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} explicit back settlement must follow explicit front settlement"
            )));
        }
        let front = self.effective_front_settlement_date()?;
        if let Some(trade) = self.trade_date
            && trade > front
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} trade_date cannot follow front settlement"
            )));
        }
        if let Some(model) = &self.prepayment_spec {
            model.validate()?;
        }
        Ok(())
    }

    /// Create a canonical example dollar roll for testing.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Self::builder()
            .id(InstrumentId::new("FN30-4.0-ROLL-0326-0426"))
            .agency(AgencyProgram::Fnma)
            .coupon(0.04)
            .term(TbaTerm::ThirtyYear)
            .settlement_class(finstack_quant_core::dates::SifmaSettlementClass::A)
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .front_settlement_year(2026)
            .front_settlement_month(3)
            .back_settlement_year(2026)
            .back_settlement_month(4)
            .front_price(98.5)
            .back_price(98.0)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .attributes(
                Attributes::new()
                    .with_tag("dollar_roll")
                    .with_tag("agency")
                    .with_meta("program", "fnma"),
            )
            .build()
    }

    /// Get the drop (price difference between front and back month).
    ///
    /// Positive drop means front month trades at premium to back month.
    pub fn drop(&self) -> f64 {
        self.front_price - self.back_price
    }

    /// Resolve the front-month settlement date.
    pub fn effective_front_settlement_date(&self) -> finstack_quant_core::Result<Date> {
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
    pub fn effective_back_settlement_date(&self) -> finstack_quant_core::Result<Date> {
        if let Some(d) = self.back_settlement_date {
            return Ok(d);
        }
        crate::tba::sifma_settlement(
            self.back_settlement_year,
            self.back_settlement_month,
            self.settlement_class,
        )
    }

    /// Create the front-month TBA leg.
    ///
    /// An explicit `front_settlement_date` override is threaded into the leg
    /// so pricing (mark-to-market) discounts to the same settlement date the
    /// carry analytics use.
    pub fn front_leg(&self) -> finstack_quant_core::Result<AgencyTba> {
        self.leg(
            "FRONT",
            (self.front_settlement_year, self.front_settlement_month),
            self.front_settlement_date,
            self.front_price,
        )
    }

    /// Create the back-month TBA leg.
    ///
    /// An explicit `back_settlement_date` override is threaded into the leg
    /// so pricing (mark-to-market) discounts to the same settlement date the
    /// carry analytics use.
    pub fn back_leg(&self) -> finstack_quant_core::Result<AgencyTba> {
        self.leg(
            "BACK",
            (self.back_settlement_year, self.back_settlement_month),
            self.back_settlement_date,
            self.back_price,
        )
    }

    /// One TBA leg of the roll: id suffix, settlement `(year, month)`,
    /// optional explicit settlement date and trade price (% of par).
    fn leg(
        &self,
        suffix: &str,
        (year, month): (i32, u8),
        settlement_date: Option<Date>,
        price: f64,
    ) -> finstack_quant_core::Result<AgencyTba> {
        AgencyTba::builder()
            .id(InstrumentId::new(format!("{}-{suffix}", self.id.as_str())))
            .agency(self.agency)
            .coupon(self.coupon)
            .term(self.term)
            .settlement_year(year)
            .settlement_month(month)
            .settlement_class(self.settlement_class)
            .settlement_date_opt(settlement_date)
            .notional(self.notional)
            .trade_price(price)
            .prepayment_spec_opt(self.prepayment_spec.clone())
            .discount_curve_id(self.discount_curve_id.clone())
            .build()
    }

    /// Roll period in calendar days between the effective front and back
    /// settlement dates (the ACT/360 denominator of the implied financing rate).
    pub fn roll_days(&self) -> finstack_quant_core::Result<i64> {
        let front = self.effective_front_settlement_date()?;
        let back = self.effective_back_settlement_date()?;
        let days = (back - front).whole_days();
        if days <= 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Back settlement date must be after front settlement date".to_string(),
            ));
        }
        Ok(days)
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

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(repo_curve_id) = &self.repo_curve_id {
            deps.add_discount_curve(repo_curve_id.clone());
        }
        Ok(deps)
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::dollar_roll::pricer::price_dollar_roll(self, market, as_of)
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
        let front_generic = crate::tba::pricer::create_assumed_pool(&self.front_leg()?)?;
        let back_generic = crate::tba::pricer::create_assumed_pool(&self.back_leg()?)?;
        let front_spec = rate_risk_pool(&front_generic, base, bumped, as_of)?.prepayment_spec;
        let back_spec = rate_risk_pool(&back_generic, base, bumped, as_of)?.prepayment_spec;
        let mut rebuilt = self.clone();
        rebuilt.prepayment_spec = Some(front_spec);
        // Back leg carries its own prepayment shift if it differs from front.
        // Note: DollarRoll stores one `prepayment_spec` field; when the two legs
        // diverge under a rate shock, validate/surface via per-leg pricing.
        if back_spec != *rebuilt.prepayment_spec.as_ref().unwrap_or(&back_spec) {
            tracing::debug!(
                instrument_id = %self.id,
                "DollarRoll legs experienced distinct prepayment shifts under rate shock"
            );
        }
        Ok(Some(Box::new(rebuilt)))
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
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    /// Reject money-only cashflow export for the physical exchange (Rec 15 §7),
    /// matching [`AgencyTba`](crate::tba::AgencyTba).
    fn raw_cashflow_schedule(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        Err(finstack_quant_core::Error::Validation(format!(
            "DollarRoll '{}' is a physically settled forward pair and has no standalone \
             money-only cashflow schedule; report each leg's invoice cash and delivered \
             security separately",
            self.id
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dollar_roll_example() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        assert_eq!(roll.agency, AgencyProgram::Fnma);
        assert!((roll.coupon - 0.04).abs() < 1e-10);
    }

    #[test]
    fn test_drop_calculation() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let drop = roll.drop();

        // Front price 98.5 - back price 98.0 = 0.5
        assert!((drop - 0.5).abs() < 1e-10);
    }

    #[test]
    fn test_leg_creation() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");

        let front = roll.front_leg().expect("front leg construction");
        let back = roll.back_leg().expect("back leg construction");

        assert_eq!(front.agency, roll.agency);
        assert_eq!(back.agency, roll.agency);
        assert!((front.trade_price - roll.front_price).abs() < 1e-10);
        assert!((back.trade_price - roll.back_price).abs() < 1e-10);
    }

    /// Finding regression: explicit settlement-date overrides must reach the
    /// priced TBA legs, not just the carry analytics.
    ///
    /// Before the fix, `front_leg`/`back_leg` built `AgencyTba` legs from
    /// year/month only, so the MTM pricer discounted to SIFMA calendar dates
    /// while `effective_front_settlement_date()`/`effective_back_settlement_date()` honored the explicit
    /// overrides — one trade, two discount horizons.
    #[test]
    fn explicit_settlement_overrides_flow_into_priced_legs() {
        let mut roll = DollarRoll::example().expect("DollarRoll example is valid");
        // Off-calendar override dates (distinct from SIFMA good-delivery dates).
        let front_override =
            Date::from_calendar_date(2026, time::Month::March, 3).expect("valid date");
        let back_override =
            Date::from_calendar_date(2026, time::Month::April, 7).expect("valid date");
        roll.front_settlement_date = Some(front_override);
        roll.back_settlement_date = Some(back_override);

        let front_leg = roll.front_leg().expect("front leg");
        let back_leg = roll.back_leg().expect("back leg");

        // The priced legs must discount to the SAME dates the carry
        // analytics use.
        assert_eq!(
            front_leg
                .effective_settlement_date()
                .expect("front leg settle"),
            roll.effective_front_settlement_date()
                .expect("front settle")
        );
        assert_eq!(
            back_leg
                .effective_settlement_date()
                .expect("back leg settle"),
            roll.effective_back_settlement_date().expect("back settle")
        );
        assert_eq!(
            front_leg
                .effective_settlement_date()
                .expect("front leg settle"),
            front_override
        );
        assert_eq!(
            back_leg
                .effective_settlement_date()
                .expect("back leg settle"),
            back_override
        );

        // Sanity: the overrides genuinely differ from the SIFMA dates a
        // no-override roll would use.
        let no_override = DollarRoll::example().expect("DollarRoll example is valid");
        assert_ne!(
            no_override
                .front_leg()
                .expect("front leg")
                .effective_settlement_date()
                .expect("sifma front"),
            front_override
        );
    }

    #[test]
    fn test_settlement_days() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let days = roll.roll_days().expect("valid dates");

        // One month apart should be roughly 28-31 days
        assert!((25..=35).contains(&days));
    }

    #[test]
    fn test_cashflow_provider_rejects_money_only_physical_delivery_export() {
        let as_of = Date::from_calendar_date(2024, time::Month::January, 15).expect("valid date");
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let err = finstack_quant_cashflows::CashflowScheduleSource::raw_cashflow_schedule(
            &roll,
            &finstack_quant_core::market_data::context::MarketContext::new(),
            as_of,
        )
        .expect_err("DollarRoll must reject money-only physical delivery export (Rec 15 §7)");
        assert!(
            err.to_string().contains("physically settled forward pair"),
            "{err}"
        );
    }

    #[test]
    fn settled_legs_also_reject_money_only_cashflow_schedule() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let back = roll.effective_back_settlement_date().expect("back");
        let err = finstack_quant_cashflows::CashflowScheduleSource::raw_cashflow_schedule(
            &roll,
            &finstack_quant_core::market_data::context::MarketContext::new(),
            back,
        )
        .expect_err("DollarRoll must reject money-only physical delivery export (Rec 15 §7)");
        assert!(
            err.to_string().contains("physically settled forward pair"),
            "{err}"
        );
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;

    #[test]
    fn raw_cashflow_schedule_rejects_physical_exchange() {
        let mut roll = DollarRoll::example().expect("roll");
        roll.front_settlement_date = Some(date!(2026 - 03 - 11));
        roll.back_settlement_date = Some(date!(2026 - 04 - 13));
        let err = roll
            .raw_cashflow_schedule(&MarketContext::new(), date!(2026 - 04 - 13))
            .expect_err("physical exchange cannot use money-only cashflow export");
        assert!(
            err.to_string().contains("physically settled forward pair"),
            "{err}"
        );
    }

    #[test]
    fn serde_rejects_invalid_dollar_roll() {
        let mut value =
            serde_json::to_value(DollarRoll::example().expect("example")).expect("serialize");
        value["back_settlement_month"] = value["front_settlement_month"].clone();
        value["back_settlement_year"] = value["front_settlement_year"].clone();
        assert!(serde_json::from_value::<DollarRoll>(value).is_err());
    }
}
