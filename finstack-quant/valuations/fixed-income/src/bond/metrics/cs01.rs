//! Bond-specific CS01 calculators with z-spread fallback.
//!
//! When a bond has an associated credit (hazard) curve, CS01 follows the
//! [canonical CS01 convention][canonical] — a parallel 1 bp shock to par CDS
//! spreads with a symmetric (central) finite difference — by delegating to
//! `GenericParallelCs01` / `GenericBucketedCs01`.
//!
//! When the active model does not consume a credit curve, no par CDS curve is
//! available to bump. CS01 therefore bumps the spread used by that same model:
//! OAS for option-bearing bonds and the market-standard z-spread for vanilla
//! bonds. Every trial reprices through the request's selected model and pricer
//! registry.
//!
//! ```text
//! CS01_fallback = PV(z + 1bp) - PV(z)        (forward difference)
//! ```
//!
//! where `PV(z)` re-discounts each cashflow with the spread `z` added to the
//! periodically-compounded zero rate implied by the base discount factor (see
//! `z_spread_discount_factor`) — i.e. the same compounding-aware shift used
//! by the Z-spread solver, not a continuous `exp(-z·t)` shift. This is a deliberate
//! deviation from the canonical methodology in two respects, called out here
//! so consumers can audit the regime:
//!
//! 1. The shock is applied to the bond's z-spread rather than to par CDS
//!    spreads (no hazard curve exists to re-bootstrap).
//! 2. A forward difference is used in place of the canonical central
//!    difference `(PV(z+1bp) − PV(z−1bp)) / 2`. The two agree to
//!    `O(bump²) ≈ 10⁻⁸` of CS01 magnitude for a 1 bp shock; the forward
//!    form is preserved for deterministic golden parity.
//!
//! # Settlement-anchored repricing
//!
//! For vanilla bonds, the bumped and base PVs retain the settlement
//! (`quote_date`) and compounding conventions used by [`price_from_z_spread`]
//! and [`ZSpreadCalculator`]. For option-bearing bonds, both values retain the
//! model's exercise policy and differ only by a 1 bp OAS bump.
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

/// Fail before the risk view's OAS pin when the bond's hazard curve has no
/// calibration recipe. Generic CS01 raises this same error, but only after the
/// pin has solved OAS on the tree. A curve the market does not hold is left to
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

fn oas_bumped_pvs(context: &MetricContext) -> finstack_quant_core::Result<(f64, f64)> {
    let bond: &Bond = context.instrument_as()?;
    let has_price_driver = bond
        .instrument_pricing_overrides
        .market_quotes
        .has_price_driver();
    let base_oas = match context.computed.get(&MetricId::Oas).copied() {
        Some(oas) => oas,
        None if !has_price_driver => 0.0,
        None => {
            return Err(finstack_quant_valuations_core::metrics::metric_not_found(
                MetricId::Oas,
            ));
        }
    };
    if !base_oas.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "bond option spread risk requires a finite OAS; got {base_oas}"
        )));
    }
    let base_bond = super::oas_pinned(bond.clone(), base_oas);
    let base_npv =
        context.reprice_instrument_raw(&base_bond, context.curves.as_ref(), context.as_of)?;

    let mut bumped_bond = base_bond;
    bumped_bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas = Some(base_oas + ONE_BASIS_POINT);
    let bumped_npv =
        context.reprice_instrument_raw(&bumped_bond, context.curves.as_ref(), context.as_of)?;

    if !base_npv.is_finite() || !bumped_npv.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "bond option spread risk requires finite model PVs; base PV={base_npv}, bumped PV={bumped_npv}"
        )));
    }

    Ok((base_npv, bumped_npv))
}

fn resolve_prepared_hazard(
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<(Arc<PreparedHazardBond>, f64)>> {
    let bond: &Bond = context.instrument_as()?;
    let oas = bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_oas
        .unwrap_or(0.0);
    if let Some(prepared) = context.ext::<Arc<PreparedHazardBond>>() {
        return Ok(Some((Arc::clone(prepared), oas)));
    }
    if uses_standard_hazard_fast_path(context, bond) {
        let prepared = Arc::new(PreparedHazardBond::prepare(
            bond,
            context.curves.as_ref(),
            context.as_of,
        )?);
        return Ok(Some((prepared, oas)));
    }
    Ok(None)
}

/// Bond parallel CS01 with z-spread fallback.
///
/// Delegates to `GenericParallelCs01` when the active model consumes a credit
/// curve; otherwise computes CS01 by bumping the selected model's OAS for an
/// option-bearing bond or z-spread for a vanilla bond by 1 bp.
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
            return with_bond_risk_view(context, |ctx| {
                let calc = finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01;
                if let Some((prepared, oas)) = resolve_prepared_hazard(ctx)? {
                    calc.calculate_with_reval(ctx, |m| prepared.price_with_oas(m, oas))
                } else {
                    calc.calculate(ctx)
                }
            });
        }

        let (inst_id, has_options) = {
            let bond = context.instrument_as::<Bond>()?;
            (bond.id().to_string(), bond.has_exercise_rights())
        };
        let (base_npv, bumped_npv) = if has_options {
            oas_bumped_pvs(context)?
        } else {
            model_z_spread_bumped_pvs(context)?
        };
        let cs01 = bumped_npv - base_npv;
        if !cs01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond spread CS01 must be finite; got {cs01}"
            )));
        }

        context
            .computed
            .insert(MetricId::composite(&MetricId::Cs01, &[&inst_id]), cs01);

        Ok(cs01)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::ZSpread]
    }

    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        let Ok(bond) = context.instrument_as::<Bond>() else {
            return Cow::Borrowed(self.dependencies());
        };
        if active_model_consumes_credit(context, bond) {
            Cow::Borrowed(&[])
        } else if bond.has_exercise_rights() {
            if bond
                .instrument_pricing_overrides
                .market_quotes
                .has_price_driver()
            {
                Cow::Borrowed(&[MetricId::Oas])
            } else {
                Cow::Borrowed(&[])
            }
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
            if let Some((prepared, oas)) = resolve_prepared_hazard(ctx)? {
                calc.calculate_with_reval(ctx, |m| prepared.price_with_oas(m, oas))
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
    fn option_spread_cs01_reprices_through_selected_custom_registry() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = Bond::fixed(
            "CS01-DISPATCH",
            Money::from((1_000_i64, Currency::USD)),
            Rate::from_decimal(0.04).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 15),
            StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("valid bond");
        bond.settlement_convention = None;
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

        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01],
                PricingOptions::default()
                    .with_model(ModelKey::Tree)
                    .with_registry(Arc::new(pricers))
                    .with_metric_registry(Arc::new(metrics)),
            )
            .expect("selected-model option spread CS01");
        assert!(result.measures["cs01"] < 0.0);
        assert!((result.measures["cs01"] - direct.measures["cs01"]).abs() < 1e-12);
        assert_eq!(oas_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            pricer_calls.lock().unwrap().len(),
            3,
            "base PV plus OAS base and bumped OAS must use the selected pricer"
        );
    }

    #[test]
    fn vanilla_spread_cs01_reprices_through_selected_custom_registry() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = Bond::fixed(
            "CS01-Z-DISPATCH",
            Money::from((1_000_i64, Currency::USD)),
            Rate::from_decimal(0.04).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 15),
            StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("valid bond");
        bond.settlement_convention = None;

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
        assert!(result.measures["cs01"] < 0.0);
        assert!((result.measures["cs01"] - direct.measures["cs01"]).abs() < 1e-12);
        assert_eq!(z_spread_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            pricer_calls.lock().unwrap().len(),
            3,
            "base PV plus Z-spread base and bump must use the selected pricer"
        );
    }

    /// Fixed-response anchors for the spread bump itself.
    ///
    /// The registered pricer is an input fixture: it reports the quoted spread
    /// `s` it was called with as `PV(s) = 1000 - 10_000 s - 1_000_000 s^2`, and
    /// the spread metric is fixed at `s0 = 0.002`. A one-sided +1 bp bump then
    /// has a value that can be checked by hand:
    ///
    /// ```text
    /// PV(0.0021) - PV(0.0020) = -10_000 (0.0001) - 1_000_000 (0.0021^2 - 0.0020^2)
    ///                         = -1 - 0.41 = -1.41
    /// ```
    ///
    /// A central difference would give `-1.40`, and a pricer that ignored the
    /// bumped spread would give `0`, so the literal pins both the bump
    /// direction and the fact that the selected pricer sees the bumped quote.
    mod fixed_response {
        use super::*;
        use finstack_quant_valuations_core::pricer::{
            Pricer, PricerKey, PricingError, expect_inst,
        };
        use finstack_quant_valuations_core::results::ValuationResult;

        fn response(spread: f64) -> Money {
            Money::new(
                1_000.0 - 10_000.0 * spread - 1_000_000.0 * spread * spread,
                Currency::USD,
            )
            .expect("valid money fixture")
        }

        struct OasResponsePricer {
            calls: Arc<AtomicUsize>,
        }

        impl Pricer for OasResponsePricer {
            fn key(&self) -> PricerKey {
                PricerKey::new(InstrumentType::Bond, ModelKey::Tree)
            }

            fn price_dyn(
                &self,
                instrument: &dyn Instrument,
                _market: &MarketContext,
                as_of: finstack_quant_core::dates::Date,
            ) -> std::result::Result<ValuationResult, PricingError> {
                let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
                self.calls.fetch_add(1, Ordering::SeqCst);
                let oas = bond
                    .instrument_pricing_overrides
                    .market_quotes
                    .quoted_oas
                    .unwrap_or(0.0);
                Ok(ValuationResult::stamped(bond.id(), as_of, response(oas)))
            }
        }

        struct ZSpreadResponsePricer {
            calls: Arc<AtomicUsize>,
        }

        impl Pricer for ZSpreadResponsePricer {
            fn key(&self) -> PricerKey {
                PricerKey::new(InstrumentType::Bond, ModelKey::Discounting)
            }

            fn price_dyn(
                &self,
                instrument: &dyn Instrument,
                _market: &MarketContext,
                as_of: finstack_quant_core::dates::Date,
            ) -> std::result::Result<ValuationResult, PricingError> {
                let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
                self.calls.fetch_add(1, Ordering::SeqCst);
                let z_spread = bond
                    .instrument_pricing_overrides
                    .market_quotes
                    .quoted_z_spread
                    .unwrap_or(0.0);
                Ok(ValuationResult::stamped(
                    bond.id(),
                    as_of,
                    response(z_spread),
                ))
            }
        }

        struct FixedSpread {
            calls: Arc<AtomicUsize>,
        }

        impl MetricCalculator for FixedSpread {
            fn calculate(&self, _context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(0.002)
            }
        }

        fn bond(id: &str) -> Bond {
            let as_of = date!(2025 - 01 - 15);
            let mut bond = Bond::fixed(
                id,
                Money::from((1_000_i64, Currency::USD)),
                Rate::from_decimal(0.04).expect("valid rate fixture"),
                as_of,
                date!(2030 - 01 - 15),
                StubKind::ShortFront,
                "USD-OIS",
            )
            .expect("valid bond");
            bond.settlement_convention = None;
            bond
        }

        fn metrics(spread: MetricId, calls: &Arc<AtomicUsize>) -> MetricRegistry {
            let mut metrics = MetricRegistry::new();
            metrics
                .register_metric(
                    spread,
                    Arc::new(FixedSpread {
                        calls: Arc::clone(calls),
                    }),
                    &[InstrumentType::Bond],
                )
                .expect("unique spread metric");
            metrics
                .register_metric(
                    MetricId::Cs01,
                    Arc::new(BondCs01Calculator),
                    &[InstrumentType::Bond],
                )
                .expect("unique CS01 metric");
            metrics
        }

        #[test]
        fn option_spread_cs01_bumps_the_oas_seen_by_the_selected_pricer() {
            let mut bond = bond("CS01-DISPATCH");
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

            let pricer_calls = Arc::new(AtomicUsize::new(0));
            let mut pricers = PricerRegistry::new();
            pricers
                .register(OasResponsePricer {
                    calls: Arc::clone(&pricer_calls),
                })
                .expect("unique custom pricer");
            let oas_calls = Arc::new(AtomicUsize::new(0));

            let result = bond
                .price_with_metrics(
                    &MarketContext::new(),
                    date!(2025 - 01 - 15),
                    &[MetricId::Cs01],
                    PricingOptions::default()
                        .with_model(ModelKey::Tree)
                        .with_registry(Arc::new(pricers))
                        .with_metric_registry(Arc::new(metrics(MetricId::Oas, &oas_calls))),
                )
                .expect("selected-model option spread CS01");
            assert!((result.measures["cs01"] + 1.41).abs() < 1.0e-12);
            assert_eq!(oas_calls.load(Ordering::SeqCst), 1);
            assert_eq!(
                pricer_calls.load(Ordering::SeqCst),
                3,
                "base PV plus OAS base and bumped OAS must use the selected pricer"
            );
        }

        #[test]
        fn vanilla_spread_cs01_bumps_the_z_spread_seen_by_the_selected_pricer() {
            let bond = bond("CS01-Z-DISPATCH");
            let pricer_calls = Arc::new(AtomicUsize::new(0));
            let mut pricers = PricerRegistry::new();
            pricers
                .register(ZSpreadResponsePricer {
                    calls: Arc::clone(&pricer_calls),
                })
                .expect("unique custom pricer");
            let z_spread_calls = Arc::new(AtomicUsize::new(0));

            let result = bond
                .price_with_metrics(
                    &MarketContext::new(),
                    date!(2025 - 01 - 15),
                    &[MetricId::Cs01],
                    PricingOptions::default()
                        .with_model(ModelKey::Discounting)
                        .with_registry(Arc::new(pricers))
                        .with_metric_registry(Arc::new(metrics(
                            MetricId::ZSpread,
                            &z_spread_calls,
                        ))),
                )
                .expect("selected-model vanilla spread CS01");
            assert!((result.measures["cs01"] + 1.41).abs() < 1.0e-12);
            assert_eq!(z_spread_calls.load(Ordering::SeqCst), 1);
            assert_eq!(
                pricer_calls.load(Ordering::SeqCst),
                3,
                "base PV plus Z-spread base and bump must use the selected pricer"
            );
        }
    }

    /// A hazard curve built from rates has no recipe to replay, so quote-space
    /// CS01 fails the same way it always has, but before the risk view's OAS
    /// solve reprices the tree: the base PV is the only pricer call.
    #[test]
    fn unreplayable_hazard_fails_cs01_before_the_oas_pin() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = Bond::fixed(
            "CS01-NO-RECIPE",
            Money::from((1_000_i64, Currency::USD)),
            Rate::from_decimal(0.04).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 15),
            StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("valid bond");
        bond.settlement_convention = None;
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
