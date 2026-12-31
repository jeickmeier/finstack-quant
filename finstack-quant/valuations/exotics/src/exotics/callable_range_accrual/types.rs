//! Callable Range Accrual instrument definition.

use crate::exotics::BermudanCallProvision;
use crate::exotics::range_accrual::{BoundsType, RangeAccrualTerms};
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;

/// Callable Range Accrual.
///
/// Extends the existing range accrual concept with a Bermudan call provision
/// allowing the issuer to terminate early on specified call dates.
///
/// The call decision interacts with the range accrual feature: the issuer
/// will call when the expected future value of remaining range accrual
/// coupons exceeds the call price (par). Pricing requires backward
/// induction (LSMC or HW tree) combined with forward range accrual
/// coupon simulation.
///
/// # Pricing
///
/// - **LSMC**: Simulate paths with HW1F short rate model. At each call
///   date, compute continuation value via regression. Exercise if
///   the call amount `notional * price_pct_of_par / 100` is below the
///   continuation value.
/// - **HW Tree**: Build trinomial tree, attach range accrual cashflows
///   at each node, apply backward induction with call decision.
#[derive(
    finstack_quant_valuations_macros::FinancialBuilder,
    Clone,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CallableRangeAccrual {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Range accrual contract terms (no identity, attributes or overrides of their own).
    pub range_accrual: RangeAccrualTerms,
    /// Bermudan call provision.
    pub call_provision: BermudanCallProvision,
    /// Instrument-owned pricing inputs.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CallableRangeAccrual);

impl CallableRangeAccrual {
    /// Validate the callable range accrual parameters.
    ///
    /// Validates both the underlying range accrual spec and the call provision.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.range_accrual.validate()?;
        self.call_provision.validate()?;
        if self.range_accrual.index_id.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "CallableRangeAccrual requires explicit index_id, forward_curve_id, and index_tenor; asset-style spot/dividend inputs cannot be priced with Hull-White"
                    .to_string(),
            ));
        }
        if self.range_accrual.quanto.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "CallableRangeAccrual does not support quanto adjustments; remove range_accrual.quanto"
                    .to_string(),
            ));
        }
        if self.range_accrual.div_yield_id.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "CallableRangeAccrual does not support div_yield_id; remove range_accrual.div_yield_id"
                    .to_string(),
            ));
        }
        if self.range_accrual.forward_curve_id.as_ref()
            != Some(&self.range_accrual.discount_curve_id)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CallableRangeAccrual '{}' HW1F implementation is currently single-curve; forward_curve_id must equal discount_curve_id until basis-adjusted projection is implemented",
                self.id
            )));
        }
        let final_payment_date = self
            .range_accrual
            .payment_date
            .or_else(|| self.range_accrual.observation_dates.last().copied())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CallableRangeAccrual {} requires at least one observation date",
                    self.id.as_str()
                ))
            })?;
        for call_date in self.call_provision.eligible_call_dates() {
            if call_date <= self.range_accrual.start_date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CallableRangeAccrual '{}' call date {call_date} must be strictly after start_date {}",
                    self.id, self.range_accrual.start_date
                )));
            }
            if call_date > final_payment_date {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CallableRangeAccrual '{}' call date {call_date} is after the final payment date {final_payment_date}; the note has already redeemed",
                    self.id
                )));
            }
        }
        Ok(())
    }

    /// Create a canonical example callable range accrual for testing.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::currency::Currency;
        use time::macros::date;

        let observation_dates = vec![
            time::macros::date!(2026 - 01 - 31),
            time::macros::date!(2026 - 02 - 28),
            time::macros::date!(2026 - 03 - 31),
            time::macros::date!(2026 - 04 - 30),
            time::macros::date!(2026 - 05 - 31),
            time::macros::date!(2026 - 06 - 30),
            time::macros::date!(2026 - 07 - 31),
            time::macros::date!(2026 - 08 - 31),
            time::macros::date!(2026 - 09 - 30),
            time::macros::date!(2026 - 10 - 31),
            time::macros::date!(2026 - 11 - 30),
            time::macros::date!(2026 - 12 - 31),
        ];

        let call_dates = vec![
            time::macros::date!(2026 - 06 - 30),
            time::macros::date!(2026 - 09 - 30),
            time::macros::date!(2026 - 12 - 31),
        ];

        Ok(CallableRangeAccrual {
            id: InstrumentId::new("CALLABLE-RA-SOFR-1Y"),
            range_accrual: RangeAccrualTerms::builder()
                .underlying_ticker("SOFR".to_string())
                .observation_dates(observation_dates)
                .lower_bound(0.04)
                .upper_bound(0.06)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(0.065)
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .day_count(DayCount::Act360)
                .start_date(date!(2025 - 12 - 31))
                .index_id(finstack_quant_core::types::IndexId::new("SOFR"))
                .forward_curve_id(CurveId::new("USD-OIS"))
                .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
                .discount_curve_id(CurveId::new("USD-OIS"))
                .spot_id("SOFR-RATE".into())
                .vol_surface_id(CurveId::new("SOFR-VOL"))
                .div_yield_id_opt(None)
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()?,
            call_provision: BermudanCallProvision::new(
                call_dates,
                100.0,
                Some(time::macros::date!(2026 - 01 - 31)),
            ),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for CallableRangeAccrual {
    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::CallableRangeAccrual,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        CallableRangeAccrual::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        // Hull-White pricing reads the curves, and theta reads the observed rate
        // scalar for fixings it rolls across. The range-accrual volatility
        // surface is not a Hull-White input.
        let terms = &self.range_accrual;
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(terms.discount_curve_id.clone());
        if let Some(projection_curve) = &terms.forward_curve_id {
            deps.add_forward_curve(projection_curve.clone());
        }
        deps.add_market_scalar_id(terms.spot_id.as_str());
        Ok(deps)
    }

    fn base_value(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        self.validate()?;
        Err(finstack_quant_core::Error::Validation(
            "Callable Range Accrual pricing requires LSMC or HW tree. \
             Use price_with_metrics with a MC pricer."
                .to_string(),
        ))
    }

    fn theta_observed_state(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        rolled_date: finstack_quant_core::dates::Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let Some(terms) = self.range_accrual.rolled_for_theta(
            market,
            as_of,
            rolled_date,
            "CallableRangeAccrual",
            &self.id,
        )?
        else {
            return Ok(None);
        };
        let mut observed = self.clone();
        observed.range_accrual = terms;
        Ok(Some(Box::new(observed)))
    }

    /// Coupon the note pays when it is held to its payment date.
    fn period_cash_override(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start_date: finstack_quant_core::dates::Date,
        end_date: finstack_quant_core::dates::Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>>
    {
        self.range_accrual
            .paid_coupon(
                "CallableRangeAccrual",
                &self.id,
                market,
                (start_date, end_date),
                base_currency,
            )
            .map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CallableRangeAccrual {
    fn raw_cashflow_schedule(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };

        self.validate()?;
        let final_date = self
            .range_accrual
            .payment_date
            .or_else(|| self.range_accrual.observation_dates.last().copied())
            .unwrap_or(as_of);
        if as_of > final_date {
            return CashFlowSchedule::from_flows(
                Vec::new(),
                None,
                CashFlowMeta::new(CashflowRepresentation::NoResidual),
            );
        }
        Err(finstack_quant_core::Error::Validation(
            "CallableRangeAccrual complete contractual cashflow schedule is unavailable while coupons and call decisions are contingent"
                .into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_validates() {
        let cra = CallableRangeAccrual::example().expect("example");
        assert!(cra.validate().is_ok());
    }

    #[test]
    fn invalid_range_fails() {
        let mut cra = CallableRangeAccrual::example().expect("example");
        cra.range_accrual.lower_bound = 0.06;
        cra.range_accrual.upper_bound = 0.04;
        assert!(cra.validate().is_err());
    }

    #[test]
    fn invalid_call_provision_fails() {
        let mut cra = CallableRangeAccrual::example().expect("example");
        cra.call_provision.call_dates = vec![];
        assert!(cra.validate().is_err());
    }

    #[test]
    fn instrument_trait() {
        use finstack_quant_valuations_core::instruments::Instrument;
        let cra = CallableRangeAccrual::example().expect("example");
        assert_eq!(cra.id(), "CALLABLE-RA-SOFR-1Y");
        assert_eq!(
            cra.key(),
            finstack_quant_valuations_core::pricer::InstrumentType::CallableRangeAccrual
        );
    }

    #[test]
    fn serde_roundtrip() {
        let cra = CallableRangeAccrual::example().expect("example");
        let json = serde_json::to_string(&cra).expect("serialize");
        let deser: CallableRangeAccrual = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(deser.id, cra.id);
        assert!((deser.range_accrual.coupon_rate - cra.range_accrual.coupon_rate).abs() < 1e-12);
    }

    #[test]
    fn nested_range_accrual_rejects_retired_envelope_keys() {
        // `range_accrual` now carries RangeAccrualTerms only: the callable note has
        // one id, one attributes map and one override set, all at its top level.
        for (key, retired) in [
            ("id", serde_json::json!("CALLABLE-RA-SOFR-1Y-RANGE")),
            ("attributes", serde_json::json!({})),
            (
                // schema-rejection-test
                "instrument_pricing_overrides",
                serde_json::json!({"model_config": {"mc_paths": 8}}),
            ),
            (
                // schema-rejection-test
                "metric_pricing_overrides",
                serde_json::json!({"theta_period": {"count": 1, "unit": "weeks"}}),
            ),
            (
                // schema-rejection-test
                "scenario_pricing_overrides",
                serde_json::json!({"scenario_price_shock_decimal": 0.01}),
            ),
        ] {
            let mut value = serde_json::to_value(CallableRangeAccrual::example().expect("example"))
                .expect("serialize");
            value["range_accrual"][key] = retired;
            let error = serde_json::from_value::<CallableRangeAccrual>(value)
                .expect_err("retired range_accrual envelope key must be rejected");
            assert!(
                error
                    .to_string()
                    .contains(&format!("unknown field `{key}`")),
                "range_accrual.{key}: {error}"
            );
        }
    }

    #[test]
    fn value_requires_explicit_pricer() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_valuations_core::instruments::Instrument;
        use time::macros::date;

        let cra = CallableRangeAccrual::example().expect("example");
        let market = MarketContext::default();
        let as_of = date!(2025 - 01 - 01);
        let err = cra
            .value(&market, as_of)
            .expect_err("value must require LSMC or HW tree pricer");
        let msg = err.to_string();
        assert!(
            msg.contains("LSMC") && msg.contains("HW tree"),
            "expected LSMC/HW tree pricer in error message, got: {msg}"
        );
    }

    #[test]
    fn rejects_quanto_div_yield_and_out_of_window_call_dates() {
        let mut cra_div = CallableRangeAccrual::example().expect("example");
        cra_div.range_accrual.div_yield_id = Some(finstack_quant_core::types::PriceId::new("DIV"));
        assert!(cra_div.validate().is_err());

        let mut cra_quanto = CallableRangeAccrual::example().expect("example");
        cra_quanto.range_accrual.quanto = Some(
            finstack_quant_valuations_core::instruments::QuantoSpec::new(
                0.2,
                "FX-VOL",
                finstack_quant_core::currency::Currency::EUR,
                "EUR-OIS",
                "EURUSD",
            )
            .expect("quanto"),
        );
        assert!(cra_quanto.validate().is_err());

        let mut cra_early = CallableRangeAccrual::example().expect("example");
        cra_early.call_provision.lockout_end = None;
        cra_early.call_provision.call_dates = vec![cra_early.range_accrual.start_date];
        assert!(cra_early.validate().is_err());
    }
}
