//! Bond-specific CS01 calculators with z-spread fallback.
//!
//! When a bond has an associated credit (hazard) curve, CS01 follows the
//! [canonical CS01 convention][canonical] — a parallel 1 bp shock to par CDS
//! spreads with a symmetric (central) finite difference — by delegating to
//! `GenericParallelCs01` / `GenericBucketedCs01`.
//!
//! When the active model does not consume a credit curve, no par CDS curve is
//! available to bump. Vanilla bonds bump the market-standard z-spread used by
//! that same model; option-bearing bonds without an active hazard curve have no
//! no-hazard CS01 under VALUATIONS-BONDS-16 (implicit OAS substitution is not
//! performed) and return [`finstack_quant_core::Error::MetricNotApplicable`].
//! Every trial reprices through the request's selected model and pricer
//! registry.
//!
//! ```text
//! CS01_fallback = PV(z + 1bp) - PV(z)        (forward difference)
//! ```
//!
//! where `PV(z)` re-discounts each cashflow with the spread `z` added to the
//! zero rate in the bond's explicit quote convention (see
//! `Compounding::spread_discount_factor`) — i.e. the same compounding-aware shift used
//! by the Z-spread solver. This is a deliberate
//! deviation from the canonical methodology in two respects, called out here
//! so consumers can audit the regime:
//!
//! 1. The shock is applied to the bond's z-spread rather than to par CDS
//!    spreads (no hazard curve exists to re-bootstrap).
//! 2. A forward difference is used in place of the canonical central
//!    difference `(PV(z+1bp) − PV(z−1bp)) / 2`. For a smooth price with
//!    `h = 1 bp`, the absolute difference from the symmetric 1 bp P&L is
//!    `O(h²)`, while the relative difference to a nonzero first-order CS01 is
//!    `O(h)` (convexity-dependent); the fixed forward form is retained under
//!    VALUATIONS-BONDS-16 §6.
//!
//! # Settlement-anchored repricing
//!
//! For vanilla bonds, the bumped and base PVs retain the settlement
//! (`quote_date`) and compounding conventions used by [`price_from_z_spread`]
//! and [`ZSpreadCalculator`].
//!
//! Sign convention is identical to the canonical reference:
//! - Long bond → CS01 negative (wider spreads reduce PV).
//! - Short bond → CS01 positive.
//!
//! [canonical]: finstack_quant_valuations_core::metrics::sensitivities::cs01
//! [`price_from_z_spread`]: crate::bond::pricing::quote_conversions::price_from_z_spread
//! [`ZSpreadCalculator`]: crate::bond::ZSpreadCalculator

use super::risk_view::{
    active_model_consumes_credit, uses_standard_hazard_fast_path, with_bond_risk_view,
};
use crate::bond::Bond;
use crate::bond::pricing::hazard::PreparedHazardBond;
use crate::bond::pricing::quote_conversions::BondZSpreadPricingKernel;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::require_hazard_replay;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use std::borrow::Cow;
use std::sync::Arc;

/// Fail before the risk view's spread solve when the bond's hazard curve has no
/// calibration recipe. Generic CS01 raises this same error, but only after the
/// view has solved its spread. A curve the market does not hold is left to
/// the generic path to report.
fn require_credit_curve_replay(
    context: &MetricContext,
    operation: &str,
) -> finstack_quant_core::Result<()> {
    let bond: &Bond = context.instrument_as()?;
    let curves = bond.market_dependencies()?.curves;
    let Some(hazard_id) = curves.credit_curves.first() else {
        return Ok(());
    };
    match context.curves.get_hazard(hazard_id.as_str()) {
        Ok(hazard) => require_hazard_replay(hazard.as_ref(), operation),
        Err(_) => Ok(()),
    }
}

pub(super) fn z_spread_bumped_pvs(
    context: &MetricContext,
) -> finstack_quant_core::Result<(f64, f64)> {
    let base_spread = base_z_spread(context)?;
    let bond: &Bond = context.instrument_as()?;
    let pricing_kernel =
        BondZSpreadPricingKernel::new(bond, context.curves.as_ref(), context.as_of)?;
    let base_npv = pricing_kernel.price(base_spread)?;
    let bumped_npv = pricing_kernel.price(base_spread + ONE_BASIS_POINT)?;
    validate_spread_pvs(base_npv, bumped_npv)?;
    Ok((base_npv, bumped_npv))
}

fn model_z_spread_bumped_pvs(context: &MetricContext) -> finstack_quant_core::Result<(f64, f64)> {
    // Use the single canonical Z-spread kernel on the standard dispatch path;
    // keep registry repricing when a caller supplies a custom pricer registry.
    let is_standard_dispatch = match context.clone_pricer_dispatch() {
        finstack_quant_valuations_core::pricer::PricingDispatch::FamilyDefault => true,
        finstack_quant_valuations_core::pricer::PricingDispatch::RegistryDefault { registry } => {
            registry.has_canonical_kernel(
                finstack_quant_valuations_core::pricer::InstrumentType::Bond,
                context.instrument.default_model(),
            )
        }
        finstack_quant_valuations_core::pricer::PricingDispatch::Registered { model, registry } => {
            registry.has_canonical_kernel(
                finstack_quant_valuations_core::pricer::InstrumentType::Bond,
                model,
            )
        }
    };
    if is_standard_dispatch {
        return z_spread_bumped_pvs(context);
    }

    let base_spread = base_z_spread(context)?;
    let bond: &Bond = context.instrument_as()?;
    let quote_date = crate::bond::pricing::settlement::settlement_date(bond, context.as_of)?;
    let base_bond = super::z_pinned(bond.clone(), base_spread);
    let base_at_as_of =
        context.reprice_instrument_raw(&base_bond, context.curves.as_ref(), context.as_of)?;

    let mut bumped_bond = base_bond;
    bumped_bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(base_spread + ONE_BASIS_POINT);
    let bumped_at_as_of =
        context.reprice_instrument_raw(&bumped_bond, context.curves.as_ref(), context.as_of)?;

    let base_npv = crate::bond::pricing::settlement::model_dirty_at_quote_date(
        bond,
        context.curves.as_ref(),
        context.as_of,
        quote_date,
        base_at_as_of,
    )?;
    let bumped_npv = crate::bond::pricing::settlement::model_dirty_at_quote_date(
        bond,
        context.curves.as_ref(),
        context.as_of,
        quote_date,
        bumped_at_as_of,
    )?;
    validate_spread_pvs(base_npv, bumped_npv)?;
    Ok((base_npv, bumped_npv))
}

fn base_z_spread(context: &MetricContext) -> finstack_quant_core::Result<f64> {
    let base_spread = context.computed_metric(&MetricId::ZSpread)?;
    if !base_spread.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "bond spread risk requires a finite quote-reproducing Z-spread; got {base_spread}"
        )));
    }
    Ok(base_spread)
}

fn validate_spread_pvs(base_npv: f64, bumped_npv: f64) -> finstack_quant_core::Result<()> {
    if !base_npv.is_finite() || !bumped_npv.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "bond spread risk requires finite quote-reproducing PVs; \
             base PV={base_npv}, bumped PV={bumped_npv}"
        )));
    }
    Ok(())
}

fn resolve_prepared_hazard(
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<(Arc<PreparedHazardBond>, f64)>> {
    let bond: &Bond = context.instrument_as()?;
    let spread = bond.curve_fit_spread.unwrap_or(0.0);
    if let Some(prepared) = context.ext::<Arc<PreparedHazardBond>>() {
        return Ok(Some((Arc::clone(prepared), spread)));
    }
    if uses_standard_hazard_fast_path(context, bond) {
        let prepared = Arc::new(PreparedHazardBond::prepare(
            bond,
            context.curves.as_ref(),
            context.as_of,
        )?);
        return Ok(Some((prepared, spread)));
    }
    Ok(None)
}

/// Bond parallel CS01 with z-spread fallback on vanilla bonds.
///
/// Delegates to `GenericParallelCs01` when the active model consumes a credit
/// curve; otherwise computes CS01 by bumping z-spread by 1 bp for a vanilla
/// bond. Option-bearing bonds without an active hazard curve return
/// `Error::MetricNotApplicable` rather than substituting OAS.
/// The result is keyed by credit curve ID or instrument ID.
pub(crate) struct BondCs01Calculator;

impl MetricCalculator for BondCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let uses_credit = {
            let bond: &Bond = context.instrument_as()?;
            active_model_consumes_credit(context, bond)
        };

        if uses_credit {
            require_credit_curve_replay(context, "quote-space CS01")?;
            let (cs01, ci_half_width) = with_bond_risk_view(context, |ctx| {
                let calc = finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01;
                if let Some((prepared, spread)) = resolve_prepared_hazard(ctx)? {
                    return Ok((
                        calc.calculate_with_reval(ctx, |m| prepared.price_with_spread(m, spread))?,
                        None,
                    ));
                }
                let bond: &Bond = ctx.instrument_as()?;
                let model = super::active_model(ctx, bond);
                let target_ci = bond
                    .instrument_pricing_overrides
                    .model_config
                    .mc_target_ci_half_width;
                if model == finstack_quant_valuations_core::pricer::ModelKey::RatesCredit {
                    let bond_owned = bond.clone();
                    let as_of = ctx.as_of;
                    let dispatch = ctx.clone_pricer_dispatch();
                    let has_explicit_model = ctx.pricing_model().is_some();
                    let legs = std::cell::RefCell::new(Vec::<(f64, Option<Vec<f64>>)>::new());
                    let cs01 = calc.calculate_with_reval(ctx, |m| {
                        let (pv, est) =
                            crate::bond::pricing::tree::lsmc::capture_estimators(|| {
                                if has_explicit_model {
                                    dispatch.price_raw(&bond_owned, m, as_of)
                                } else {
                                    bond_owned.price_for_model_raw(model, m, as_of)
                                }
                            })?;
                        legs.borrow_mut().push((pv, est));
                        Ok(pv)
                    })?;
                    let captured = legs.into_inner();
                    let bump_bp = finstack_quant_valuations_core::metrics::sensitivities::bump_config::resolve(ctx)?
                        .credit_spread_bump_bp;
                    let scale = 0.5 / bump_bp;
                    let ci = if captured.len() == 2 {
                        match (&captured[0].1, &captured[1].1) {
                            (Some(up), Some(down)) => {
                                let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                                    up,
                                    down,
                                    scale,
                                    target_ci,
                                    "bond_cs01",
                                )?;
                                Some(diff.ci_half_width)
                            }
                            (Some(up), None) => {
                                let down = vec![captured[1].0; up.len()];
                                let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                                    up,
                                    &down,
                                    scale,
                                    target_ci,
                                    "bond_cs01",
                                )?;
                                Some(diff.ci_half_width)
                            }
                            (None, Some(down)) => {
                                let up = vec![captured[0].0; down.len()];
                                let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                                    &up,
                                    down,
                                    scale,
                                    target_ci,
                                    "bond_cs01",
                                )?;
                                Some(diff.ci_half_width)
                            }
                            (None, None) => None,
                        }
                    } else {
                        None
                    };
                    return Ok((cs01, ci));
                }
                Ok((calc.calculate(ctx)?, None))
            })?;
            if let Some(ci) = ci_half_width {
                context.insert_computed(MetricId::custom("cs01_ci_half_width"), ci)?;
            }
            return Ok(cs01);
        }

        let (inst_id, inst_key, has_options) = {
            let bond = context.instrument_as::<Bond>()?;
            (
                bond.id().to_string(),
                bond.key().to_string(),
                bond.has_exercise_rights(),
            )
        };
        if has_options {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id: MetricId::Cs01.as_str().to_owned(),
                instrument_type: inst_key,
            });
        }
        let (base_npv, bumped_npv) = model_z_spread_bumped_pvs(context)?;
        let cs01 = bumped_npv - base_npv;
        if !cs01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond spread CS01 must be finite; got {cs01}"
            )));
        }

        context.insert_computed(MetricId::composite(&MetricId::Cs01, &[&inst_id]), cs01)?;

        Ok(cs01)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::ZSpread]
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        let Ok(bond) = context.instrument_as::<Bond>() else {
            return Cow::Borrowed(self.dependencies());
        };
        if active_model_consumes_credit(context, bond) || bond.has_exercise_rights() {
            Cow::Borrowed(&[])
        } else {
            Cow::Borrowed(self.dependencies())
        }
    }
}

/// Bucketed sensitivity to exact par-spread quotes on the active credit model.
pub(crate) struct BondBucketedCs01Calculator;

impl MetricCalculator for BondBucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        if !active_model_consumes_credit(context, bond) {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id: MetricId::BucketedCs01.as_str().to_owned(),
                instrument_type: bond.key().to_string(),
            });
        }
        require_credit_curve_replay(context, "quote-space bucketed CS01")?;
        with_bond_risk_view(context, |ctx| {
            let calc =
                finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericBucketedCs01;
            if let Some((prepared, spread)) = resolve_prepared_hazard(ctx)? {
                calc.calculate_with_reval(ctx, |m| prepared.price_with_spread(m, spread))
            } else {
                calc.calculate(ctx)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{CallPut, CallPutSchedule};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::StubKind;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricRegistry;
    use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerRegistry};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use time::macros::date;

    struct RecordingSpread<T> {
        calculator: T,
        calls: Arc<AtomicUsize>,
    }
    impl<T: MetricCalculator> MetricCalculator for RecordingSpread<T> {
        fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.calculator.calculate(context)
        }
    }

    #[test]
    fn option_bearing_bond_without_hazard_rejects_cs01() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("CS01-DISPATCH".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2028 - 01 - 15),
                end: date!(2028 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.instrument_pricing_overrides = bond
            .instrument_pricing_overrides
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03)
            .with_quoted_oas(0.002);
        bond.instrument_pricing_overrides.model_config.tree_model =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
        bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
        let market = MarketContext::new()
            .insert(
                finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .unwrap(),
            )
            .unwrap();
        let expected = "Metric 'cs01' is not applicable to instrument type 'bond'";
        let direct_err = bond
            .price_with_metrics(&market, as_of, &[MetricId::Cs01], PricingOptions::default())
            .expect_err("option-bearing bond without hazard must not substitute OAS for CS01");
        assert!(
            direct_err.to_string().contains(expected),
            "expected '{expected}'; got {direct_err}"
        );

        let pricer_calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut pricers = PricerRegistry::new();
        pricers
            .register(
                crate::bond::pricing::BondPricer::new(ModelKey::Tree)
                    .record_dates(Arc::clone(&pricer_calls)),
            )
            .unwrap();
        let oas_calls = Arc::new(AtomicUsize::new(0));
        let mut metrics = MetricRegistry::new();
        metrics
            .register_metric(
                MetricId::Oas,
                Arc::new(RecordingSpread {
                    calculator: crate::bond::metrics::OasCalculator,
                    calls: Arc::clone(&oas_calls),
                }),
                &[InstrumentType::Bond],
            )
            .expect("unique custom OAS metric");
        metrics
            .register_metric(
                MetricId::Cs01,
                Arc::new(BondCs01Calculator),
                &[InstrumentType::Bond],
            )
            .expect("unique custom CS01 metric");

        let custom_err = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01],
                PricingOptions::default()
                    .with_model(ModelKey::Tree)
                    .with_registry(Arc::new(pricers))
                    .with_metric_registry(Arc::new(metrics)),
            )
            .expect_err("custom tree registry must not substitute OAS for CS01");
        assert!(
            custom_err.to_string().contains(expected),
            "expected '{expected}'; got {custom_err}"
        );
        assert_eq!(oas_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            pricer_calls.lock().unwrap().len(),
            1,
            "only the base PV should run when CS01 is inapplicable"
        );
    }

    #[test]
    fn vanilla_spread_cs01_reprices_through_selected_custom_registry() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("CS01-Z-DISPATCH".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });

        let market = MarketContext::new()
            .insert(
                finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .unwrap(),
            )
            .unwrap();
        let direct = bond
            .price_with_metrics(&market, as_of, &[MetricId::Cs01], PricingOptions::default())
            .unwrap();
        let pricer_calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut pricers = PricerRegistry::new();
        pricers
            .register(
                crate::bond::pricing::BondPricer::new(ModelKey::Discounting)
                    .record_dates(Arc::clone(&pricer_calls)),
            )
            .unwrap();
        let z_spread_calls = Arc::new(AtomicUsize::new(0));
        let mut metrics = MetricRegistry::new();
        metrics
            .register_metric(
                MetricId::ZSpread,
                Arc::new(RecordingSpread {
                    calculator: crate::bond::metrics::ZSpreadCalculator,
                    calls: Arc::clone(&z_spread_calls),
                }),
                &[InstrumentType::Bond],
            )
            .expect("unique custom Z-spread metric");
        metrics
            .register_metric(
                MetricId::Cs01,
                Arc::new(BondCs01Calculator),
                &[InstrumentType::Bond],
            )
            .expect("unique custom CS01 metric");

        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01],
                PricingOptions::default()
                    .with_model(ModelKey::Discounting)
                    .with_registry(Arc::new(pricers))
                    .with_metric_registry(Arc::new(metrics)),
            )
            .expect("selected-model vanilla spread CS01");
        assert!(result.get_measures()["cs01"] < 0.0);
        // Offline semi-annual Z-spread one-sided +1 bp CS01 reference (-0.448252867 USD;
        // central difference would be -0.448370199).
        assert!(
            (result.get_measures()["cs01"] - (-0.448_252_867_297)).abs() < 1e-6,
            "vanilla Z-spread CS01 {} vs offline reference -0.448252867",
            result.get_measures()["cs01"]
        );
        assert!((result.get_measures()["cs01"] - direct.get_measures()["cs01"]).abs() < 1e-12);
        assert_eq!(z_spread_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            pricer_calls.lock().unwrap().len(),
            3,
            "base PV plus Z-spread base and bump must use the selected pricer"
        );
    }

    /// On the active-hazard path, a hazard curve built from rates has no
    /// recipe to replay, so quote-space CS01 fails before the risk view's OAS
    /// solve reprices the tree: the base PV is the only pricer call.
    #[test]
    fn unreplayable_hazard_fails_cs01_before_the_oas_pin() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("CS01-NO-RECIPE".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        bond.credit_curve_id = Some("ISSUER-HZD".into());
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2028 - 01 - 15),
                end: date!(2028 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(98.0);
        let hazard = HazardCurve::builder("ISSUER-HZD")
            .base_date(as_of)
            .knots([(10.0, 0.02)])
            .recovery_rate(0.4)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve");
        let market = MarketContext::new()
            .insert(
                finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .unwrap(),
            )
            .unwrap();
        let market = market.insert(hazard).expect("insert market curve");

        for (metric, calculator, operation) in [
            (
                MetricId::Cs01,
                Arc::new(BondCs01Calculator) as Arc<dyn MetricCalculator>,
                "quote-space CS01",
            ),
            (
                MetricId::BucketedCs01,
                Arc::new(BondBucketedCs01Calculator) as Arc<dyn MetricCalculator>,
                "quote-space bucketed CS01",
            ),
        ] {
            let pricer_calls = Arc::new(std::sync::Mutex::new(Vec::new()));
            let mut pricers = PricerRegistry::new();
            pricers
                .register(
                    crate::bond::pricing::BondPricer::new(ModelKey::RatesCredit)
                        .record_dates(Arc::clone(&pricer_calls)),
                )
                .unwrap();
            let mut metrics = MetricRegistry::new();
            metrics
                .register_metric(metric.clone(), calculator, &[InstrumentType::Bond])
                .expect("unique custom CS01 metric");

            let error = bond
                .price_with_metrics(
                    &market,
                    as_of,
                    &[metric],
                    PricingOptions::default()
                        .with_model(ModelKey::RatesCredit)
                        .with_registry(Arc::new(pricers))
                        .with_metric_registry(Arc::new(metrics)),
                )
                .expect_err("no recipe to replay");

            let expected = format!(
                "{operation} requires a lossless calibration recipe for hazard curve \
                 'ISSUER-HZD' (a curve produced by the calibration pipeline, not one built \
                 directly from hazard rates)"
            );
            assert!(
                error.to_string().contains(&expected),
                "unexpected error: {error}"
            );
            assert_eq!(
                pricer_calls.lock().unwrap().as_slice(),
                &[as_of],
                "{operation}"
            );
        }
    }
    #[test]
    fn uncalibrated_z_spread_is_not_a_bucketed_cs01() {
        let bond = Bond::example().expect("bond example");
        let as_of = bond.issue_date;
        let curve = finstack_quant_core::market_data::term_structures::DiscountCurve::builder(
            bond.discount_curve_id.clone(),
        )
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.64)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
        let market = MarketContext::new().insert(curve).unwrap();
        let error = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::BucketedCs01],
                PricingOptions::default(),
            )
            .expect_err("a single Z-spread does not form a bucketed measure")
            .to_string();
        assert!(error.contains("bucketed_cs01"), "{error}");
    }
}
