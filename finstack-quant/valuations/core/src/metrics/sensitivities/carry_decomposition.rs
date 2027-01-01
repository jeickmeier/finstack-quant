//! Carry decomposition calculator.
//!
//! Computes carry as a decomposition into coupon income, pull-to-par, roll-down,
//! and optional funding cost.
//!
//! Pull-to-par uses the constant-yield accretion identity: holding the solved
//! yield fixed, the dirty PV accretes by `1/DF_y(tau)` over the horizon, and
//! coupons paid inside the horizon are carved out (they are reported
//! separately as coupon income). Roll-down is the residual
//! `total_pv_change - pull_to_par`, so on a flat curve self-consistent with
//! the yield it vanishes. The accretion inverts the same discounting
//! convention the instrument's `Ytm` metric was solved under (Street
//! compounding for bonds).
//!
//! # Market-Held Fixings
//!
//! The horizon PV is repriced on curves conditioned onto `rolled_date` with
//! every coupon fixing the as-of schedule projected in `[as_of, horizon]` added
//! as an exact-date `FIXING:` observation at its as-of projection, matching
//! [`theta`](crate::metrics::sensitivities::theta).
//! Floating-rate bonds and OIS/term swaps whose horizon crosses a fixing
//! therefore reprice instead of failing on the unpublished fixing.

use crate::metrics::period_cash::collect_period_cash_cached;
use crate::metrics::sensitivities::theta::{calculate_theta_date, theta_termination_date};
use crate::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use std::borrow::Cow;
use std::sync::Arc;

/// The yield clock a carry decomposition accretes along.
///
/// Pull-to-par is the constant-yield accretion of the dirty PV over the carry
/// horizon. How a yield turns into an accretion factor depends on the
/// instrument's quoting convention (compounding, coupon frequency, day count),
/// so each family that quotes a yield supplies its clock and registers the
/// calculator with it; without a clock the decomposition runs explicitly
/// unpartitioned (total carry, income, funding, and `CarryPeriodDays`, leaving
/// `PullToPar` and `RollDown` unavailable).
pub trait YieldClock: Send + Sync {
    /// Accretion factor `1 / DF_y(as_of, rolled_date)` of the dirty PV under
    /// the constant yield `ytm`.
    ///
    /// # Arguments
    ///
    /// * `context` - Metric context of the instrument under evaluation.
    /// * `ytm` - Yield to maturity as a decimal rate in the instrument's
    ///   quoting convention.
    /// * `rolled_date` - End of the carry horizon.
    fn accretion_factor(&self, context: &MetricContext, ytm: f64, rolled_date: Date)
    -> Result<f64>;
}

pub struct CarryDecompositionCalculator {
    clock: Option<Arc<dyn YieldClock>>,
}

impl Default for CarryDecompositionCalculator {
    fn default() -> Self {
        Self::unpartitioned()
    }
}

impl CarryDecompositionCalculator {
    /// Explicitly unpartitioned carry calculator: publishes `CarryTotal`,
    /// `CouponIncome`, `FundingCost`, and `CarryPeriodDays`, leaving
    /// `PullToPar` and `RollDown` unavailable instead of fabricating an
    /// annual ACT/365F or ICMA reference-grid fallback.
    #[must_use]
    pub fn unpartitioned() -> Self {
        Self { clock: None }
    }

    /// A carry decomposition accreting along an explicit product-owned `clock`.
    ///
    /// # Arguments
    ///
    /// * `clock` - Yield clock matching the instrument family's quote convention.
    pub fn with_clock(clock: impl YieldClock + 'static) -> Self {
        Self {
            clock: Some(Arc::new(clock)),
        }
    }
}

impl MetricCalculator for CarryDecompositionCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let expiry_date = theta_termination_date(context)?;
        let period = crate::metrics::sensitivities::theta::theta_period(context);

        let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;
        let period_days = (rolled_date - context.as_of).whole_days().max(0) as f64;
        context
            .computed
            .insert(MetricId::CarryPeriodDays, period_days);

        if rolled_date <= context.as_of {
            context.computed.insert(MetricId::CouponIncome, 0.0);
            context.computed.insert(MetricId::FundingCost, 0.0);
            context
                .computed
                .insert(MetricId::CarryDecompositionDegenerate, 0.0);
            return Ok(0.0);
        }

        let base_pv = context.base_value.amount();
        let base_currency = context.base_value.currency();

        let start_date = context.as_of;
        let cash = collect_period_cash_cached(context, start_date, rolled_date, base_currency)?;
        let coupon_income = cash.income.amount();
        let principal_cash = cash.total.checked_sub(cash.income)?.amount();

        // Condition curves from `start_date` onto `rolled_date` with coupon
        // fixings crossed by the horizon held at their as-of projections and
        // apply `theta_observed_state`, matching `theta.rs`.
        let held_market = context
            .fixings_held_market(rolled_date)?
            .condition_from(start_date, rolled_date)?;
        let model = context
            .pricing_model()
            .unwrap_or_else(|| context.instrument.default_model());
        let curved_pv = crate::metrics::sensitivities::theta::rolled_value(
            context.instrument.as_ref(),
            context.curves.as_ref(),
            &held_market,
            start_date,
            rolled_date,
            model,
            &|inst, mkt, d| context.reprice_instrument_money(inst, mkt, d),
        )?
        .amount();
        let total_pv_change = curved_pv - base_pv;
        let gross_carry = cash.total.amount() + total_pv_change;
        let funding_cost = compute_funding_cost(context, rolled_date)?;
        let carry_total = gross_carry - funding_cost;

        context
            .computed
            .insert(MetricId::CouponIncome, coupon_income);
        context.computed.insert(MetricId::FundingCost, funding_cost);

        if let (Some(clock), Some(&ytm)) = (&self.clock, context.computed.get(&MetricId::Ytm)) {
            let accretion = clock.accretion_factor(context, ytm, rolled_date)?;
            let payments =
                crate::metrics::period_cash::period_cash_by_date_cached(context, rolled_date)?;
            let mut intermediate_accretion = 0.0;
            for (payment_date, amount) in payments {
                let at_payment = clock.accretion_factor(context, ytm, payment_date)?;
                intermediate_accretion += amount * (accretion / at_payment - 1.0);
            }
            let pull_to_par = base_pv * (accretion - 1.0) - coupon_income - intermediate_accretion;
            let roll_down = total_pv_change + principal_cash - pull_to_par;
            context.computed.insert(MetricId::PullToPar, pull_to_par);
            context.computed.insert(MetricId::RollDown, roll_down);
            context
                .computed
                .insert(MetricId::CarryDecompositionDegenerate, 0.0);
        } else {
            // Explicitly unpartitioned: leave `PullToPar` and `RollDown`
            // unavailable rather than inventing a synthetic yield clock or
            // zero pull-to-par.
            context
                .computed
                .insert(MetricId::CarryDecompositionDegenerate, 1.0);
        }

        Ok(carry_total)
    }

    fn dependencies(&self) -> &[MetricId] {
        static DEPS: &[MetricId] = &[MetricId::Ytm];
        if self.clock.is_some() { DEPS } else { &[] }
    }

    fn optional_dependencies<'a>(&'a self, _context: &MetricContext) -> Cow<'a, [MetricId]> {
        Cow::Borrowed(self.dependencies())
    }
}

/// Compute explicit funding charge `F = B * (1 / D_f(as_of, rolled_date) - 1)`.
///
/// Requires an explicit signed funding amount `B` on
/// `metric_pricing_overrides.carry_funding_amount` AND a funding discount curve
/// (`repo_curve_id`). Never infers `B = base_PV` from curve presence alone
/// (VALUATIONS-FRAMEWORK-13 §8).
fn compute_funding_cost(context: &MetricContext, rolled_date: Date) -> Result<f64> {
    let Some(funding_amount) = context
        .get_metric_pricing_overrides()
        .and_then(|o| o.carry_funding_amount)
    else {
        return Ok(0.0);
    };
    if funding_amount.currency() != context.base_value.currency() {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: context.base_value.currency(),
            actual: funding_amount.currency(),
        });
    }
    let repo_curve_id = context.instrument.repo_curve_id().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "Carry funding amount supplied for '{}' without a repo/funding curve",
            context.instrument.id()
        ))
    })?;
    let funding_curve = context.curves.get_discount(repo_curve_id.as_str())?;
    let horizon_df = funding_curve.df_between_dates(context.as_of, rolled_date)?;
    if !horizon_df.is_finite() || horizon_df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Carry funding discount factor must be finite and positive, got {horizon_df}"
        )));
    }
    Ok(funding_amount.amount() * (1.0 / horizon_df - 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{Instrument, MarketDependencies};
    use crate::pricer::InstrumentType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{Attributes, CurveId};
    use std::sync::Arc;
    use time::macros::date;

    #[derive(Clone)]
    struct ZeroCouponSettlementStub {
        attrs: Attributes,
        maturity: Date,
        curve_id: CurveId,
        observed_multiplier: f64,
    }

    crate::impl_empty_cashflow_provider!(
        ZeroCouponSettlementStub,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for ZeroCouponSettlementStub {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }
        fn id(&self) -> &str {
            "zc-settlement-stub"
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::Bond
        }
        fn default_model(&self) -> crate::pricer::ModelKey {
            crate::pricer::ModelKey::Discounting
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attrs
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }
        fn market_dependencies(&self) -> Result<MarketDependencies> {
            let mut deps = MarketDependencies::new();
            deps.add_discount_curve(self.curve_id.clone());
            Ok(deps)
        }
        fn last_payment_date(&self, _: &MarketContext, _: Date) -> Result<Option<Date>> {
            Ok(Some(self.maturity))
        }
        fn theta_observed_state(
            &self,
            _: &MarketContext,
            _: Date,
            _: Date,
            _: crate::pricer::ModelKey,
        ) -> Result<Option<Box<dyn Instrument>>> {
            let mut observed = self.clone();
            observed.observed_multiplier = 1.5;
            Ok(Some(Box::new(observed)))
        }
        fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
            let df = market
                .get_discount(self.curve_id.as_str())?
                .df_between_dates(as_of, self.maturity)?;
            Money::new(self.observed_multiplier * 100.0 * df, Currency::USD)
        }
        fn base_value_raw_with_currency(
            &self,
            market: &MarketContext,
            as_of: Date,
        ) -> Result<(f64, Currency)> {
            let df = market
                .get_discount(self.curve_id.as_str())?
                .df_between_dates(as_of, self.maturity)?;
            Ok((self.observed_multiplier * 100.0 * df, Currency::USD))
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
    }

    #[test]
    fn carry_decomposition_conditions_from_as_of_and_applies_observed_state() {
        let curve_base = date!(2025 - 01 - 02);
        let as_of = date!(2025 - 01 - 15);
        let maturity = date!(2026 - 01 - 15);
        // Sloped LogLinear curve anchored at curve_base (13d before as_of):
        // log DF(0) = 0, log DF(1) = -0.02, log DF(2) = -0.10.
        // Independently computed (Python math.exp, 2026-12-31):
        // base_pv = 100 * DF(378/365) / DF(13/365) = 97.8106238717599865
        // curved_pv (with theta_observed_state multiplier 1.5) = 146.7239752572561713
        // carry_total = 48.9133513854961848 (vs 0.0053596330774752 without theta_observed_state).
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(curve_base)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.02_f64).exp()),
                (2.0, (-0.10_f64).exp()),
            ])
            .build()
            .expect("sloped settlement-dated curve");
        let market = Arc::new(MarketContext::new().insert(curve).expect("insert"));
        let inst = Arc::new(ZeroCouponSettlementStub {
            attrs: Attributes::default(),
            maturity,
            curve_id: CurveId::new("USD-OIS"),
            observed_multiplier: 1.0,
        });
        let base_value = inst.value(&market, as_of).expect("base value");
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            ZeroCouponSettlementStub,
        >::discounting(InstrumentType::Bond));
        let mut ctx = MetricContext::new(
            inst,
            market,
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        ctx.set_pricer_dispatch(crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        ));
        let carry = CarryDecompositionCalculator::default()
            .calculate(&mut ctx)
            .expect("carry decomposition must succeed via condition_from");
        assert!(
            (carry - 48.913_351_385_496_185).abs() < 1e-12,
            "expected exact observed-state carry 48.913351385496185, got {carry}"
        );
        assert!(
            !ctx.computed.contains_key(&MetricId::ThetaPeriodDays),
            "CarryDecompositionCalculator must not write ThetaPeriodDays"
        );
        assert_eq!(ctx.computed.get(&MetricId::CarryPeriodDays), Some(&1.0));
        assert!(
            !ctx.computed.contains_key(&MetricId::PullToPar),
            "unpartitioned carry must leave PullToPar unavailable"
        );
        assert!(
            !ctx.computed.contains_key(&MetricId::RollDown),
            "unpartitioned carry must leave RollDown unavailable"
        );
        assert_eq!(ctx.computed.get(&MetricId::FundingCost), Some(&0.0));
    }

    #[test]
    fn explicit_funding_amount_matches_record_13_reference() {
        // Record 13 independent review evidence: B = 80, D_f = 25/26 => F = 80*(26/25 - 1) = 3.20.
        #[derive(Clone)]
        struct RepoFundedStub {
            attrs: Attributes,
            maturity: Date,
            curve_id: CurveId,
            overrides: crate::instruments::pricing_overrides::MetricPricingOverrides,
        }
        crate::impl_empty_cashflow_provider!(
            RepoFundedStub,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for RepoFundedStub {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn id(&self) -> &str {
                "repo-funded-stub"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::Bond
            }
            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }
            fn repo_curve_id(&self) -> Option<CurveId> {
                Some(self.curve_id.clone())
            }
            fn get_metric_pricing_overrides(
                &self,
            ) -> Option<&crate::instruments::pricing_overrides::MetricPricingOverrides>
            {
                Some(&self.overrides)
            }
            fn market_dependencies(&self) -> Result<MarketDependencies> {
                let mut deps = MarketDependencies::new();
                deps.add_discount_curve(self.curve_id.clone());
                Ok(deps)
            }
            fn last_payment_date(&self, _: &MarketContext, _: Date) -> Result<Option<Date>> {
                Ok(Some(self.maturity))
            }
            fn base_value(&self, _: &MarketContext, _: Date) -> Result<Money> {
                Money::new(100.0, Currency::USD)
            }
            fn base_value_raw_with_currency(
                &self,
                _: &MarketContext,
                _: Date,
            ) -> Result<(f64, Currency)> {
                Ok((100.0, Currency::USD))
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }

        let as_of = date!(2025 - 01 - 01);
        let maturity = date!(2025 - 01 - 10);
        let curve = DiscountCurve::builder("USD-REPO")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (1.0 / 365.0, 25.0 / 26.0)])
            .build()
            .expect("repo curve");
        let market = Arc::new(MarketContext::new().insert(curve).expect("insert"));

        // Without explicit carry_funding_amount, funding cost must be 0.0 (no base_PV inference).
        let unfunded = Arc::new(RepoFundedStub {
            attrs: Attributes::default(),
            maturity,
            curve_id: CurveId::new("USD-REPO"),
            overrides: crate::instruments::pricing_overrides::MetricPricingOverrides::default(),
        });
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            RepoFundedStub,
        >::discounting(InstrumentType::Bond));
        let dispatch = crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        );
        let mut unfunded_ctx = MetricContext::new(
            unfunded,
            Arc::clone(&market),
            as_of,
            Money::new(100.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        unfunded_ctx.set_pricer_dispatch(dispatch.clone());
        CarryDecompositionCalculator::unpartitioned()
            .calculate(&mut unfunded_ctx)
            .expect("unfunded carry");
        assert_eq!(unfunded_ctx.computed[&MetricId::FundingCost], 0.0);

        // With explicit B = 80.0, funding cost = 80 * (26/25 - 1) = 3.20.
        let overrides = crate::instruments::pricing_overrides::MetricPricingOverrides {
            carry_funding_amount: Some(Money::new(80.0, Currency::USD).expect("money")),
            ..Default::default()
        };
        let funded = Arc::new(RepoFundedStub {
            attrs: Attributes::default(),
            maturity,
            curve_id: CurveId::new("USD-REPO"),
            overrides,
        });
        let mut funded_ctx = MetricContext::new(
            funded,
            market,
            as_of,
            Money::new(100.0, Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        funded_ctx.set_pricer_dispatch(dispatch);
        funded_ctx.set_metric_pricing_overrides(Some(
            crate::instruments::pricing_overrides::MetricPricingOverrides {
                carry_funding_amount: Some(Money::new(80.0, Currency::USD).expect("money")),
                ..Default::default()
            },
        ));
        let net_carry = CarryDecompositionCalculator::unpartitioned()
            .calculate(&mut funded_ctx)
            .expect("funded carry");
        assert!(
            (funded_ctx.computed[&MetricId::FundingCost] - 3.20).abs() < 1e-12,
            "expected funding cost 3.20, got {}",
            funded_ctx.computed[&MetricId::FundingCost]
        );
        assert!((net_carry - (-3.20)).abs() < 1e-12);
        assert_eq!(funded_ctx.computed[&MetricId::CarryPeriodDays], 1.0);
        assert!(!funded_ctx.computed.contains_key(&MetricId::ThetaPeriodDays));
    }
}
