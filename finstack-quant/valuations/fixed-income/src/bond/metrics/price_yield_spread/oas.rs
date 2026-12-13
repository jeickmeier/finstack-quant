//! Bond price, yield, spread, duration, and risk metric calculations.
//!
use crate::bond::Bond;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// OAS root tolerance in basis points (0.01 bp precision on OAS).
const OAS_TOLERANCE: f64 = 1e-6;
/// Iteration cap for the Brent OAS solve; Brent typically converges in 10-20.
const OAS_MAX_ITERATIONS: usize = 50;
/// Initial bracket width in basis points for the OAS root search.
const OAS_INITIAL_BRACKET_BP: f64 = 1000.0;

#[cfg(test)]
thread_local! {
    static OAS_SOLVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Resolve the bond's OAS from any supported price-driving quote.
///
/// Returns `None` when the bond has no price-driving quote. A quoted OAS is
/// returned directly; all other quote forms first normalize to settlement
/// dirty price through the shared quote-conversion path and then solve on the
/// bond's effective option model.
pub(crate) fn oas_decimal_from_quote_overrides(
    bond: &Bond,
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<f64>> {
    bond.instrument_pricing_overrides.market_quotes.validate()?;
    if let Some(oas) = bond.instrument_pricing_overrides.market_quotes.quoted_oas {
        return Ok(Some(oas));
    }

    let model = crate::bond::metrics::active_model(context, bond);
    let pricing_dispatch = context.clone_pricer_dispatch();
    let Some(dirty_at_quote) =
        crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides(
            bond,
            context.curves.as_ref(),
            context.as_of,
            model,
            Some(&pricing_dispatch),
        )?
    else {
        return Ok(None);
    };
    let config = crate::bond::pricing::tree::bond_tree_settings(bond);
    let quote_context = crate::bond::pricing::settlement::QuoteDateContext::new(
        bond,
        context.curves.as_ref(),
        context.as_of,
    )?;
    let market_at_quote = quote_context.oas_market(bond, &context.curves, context.as_of)?;
    let mut trial_template = bond.clone();
    crate::bond::pricing::quote_conversions::clear_price_driving_overrides(&mut trial_template);
    // A precision target belongs to the final estimate. Enforcing it on every
    // noisy root trial can reject a valid OAS before the solver reaches it.
    let final_ci_target = trial_template
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width
        .take();
    // The fixed-income family's tree models calibrate once and reprice the
    // prepared lattice per root trial. A custom registry stays authoritative
    // and is repriced through its own dispatch.
    let standard_dispatch = match &pricing_dispatch {
        finstack_quant_valuations_core::pricer::PricingDispatch::InstrumentDefault => true,
        finstack_quant_valuations_core::pricer::PricingDispatch::Registered {
            registry, ..
        } => registry.has_canonical_kernel(
            finstack_quant_valuations_core::pricer::InstrumentType::Bond,
            model,
        ),
    };
    let (prepared_tree, prepared_hazard) = if standard_dispatch
        && trial_template
            .scenario_pricing_overrides
            .scenario_spread_shock_bp
            .is_none()
    {
        use crate::bond::pricing::hazard::PreparedHazardBond;
        use crate::bond::pricing::tree::{TreePricer, bond_tree_config};
        use finstack_quant_valuations_core::pricer::ModelKey;
        match model {
            ModelKey::Tree => {
                trial_template.validate_model_contract(model, context.curves.as_ref())?;
                let pricer =
                    TreePricer::with_config(bond_tree_config(bond, context.curves.as_ref())?);
                (
                    Some(pricer.prepare(
                        &trial_template,
                        &market_at_quote,
                        quote_context.quote_date,
                    )?),
                    None,
                )
            }
            ModelKey::RatesCredit => {
                trial_template.validate_model_contract(model, context.curves.as_ref())?;
                let pricer = TreePricer::rates_credit(config);
                (
                    Some(pricer.prepare(
                        &trial_template,
                        &market_at_quote,
                        quote_context.quote_date,
                    )?),
                    None,
                )
            }
            ModelKey::HazardRate => {
                trial_template.validate_model_contract(model, context.curves.as_ref())?;
                trial_template
                    .instrument_pricing_overrides
                    .market_quotes
                    .validate()?;
                let prepared = PreparedHazardBond::prepare(
                    &trial_template,
                    &market_at_quote,
                    quote_context.quote_date,
                )?;
                (None, Some(prepared))
            }
            _ => (None, None),
        }
    } else {
        (None, None)
    };

    let objective = |oas_bp: f64| -> finstack_quant_core::Result<f64> {
        let priced = if let Some(prepared) = prepared_tree.as_ref() {
            prepared.price(oas_bp).map(|outcome| outcome.amount)
        } else if let Some(prepared) = prepared_hazard.as_ref() {
            prepared.price_with_oas(&market_at_quote, oas_bp / 10_000.0)
        } else {
            let mut trial = trial_template.clone();
            trial.instrument_pricing_overrides.market_quotes.quoted_oas = Some(oas_bp / 10_000.0);
            crate::bond::metrics::reprice_selected(
                context,
                &trial,
                model,
                &market_at_quote,
                quote_context.quote_date,
            )
        };
        priced.map(|value| value - dirty_at_quote)
    };
    #[cfg(test)]
    OAS_SOLVES.with(|calls| calls.set(calls.get() + 1));
    let oas_bp = finstack_quant_models::capture::without_capture(|| {
        BrentSolver::new(OAS_TOLERANCE, OAS_MAX_ITERATIONS)?.solve(
            objective,
            0.0,
            -10_000.0,
            20_000.0,
            OAS_INITIAL_BRACKET_BP,
            20,
        )
    })?;
    let oas_decimal = oas_bp / 10_000.0;

    if let Some(target) = final_ci_target {
        let mut final_trial = trial_template;
        final_trial
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width = Some(target);
        final_trial
            .instrument_pricing_overrides
            .market_quotes
            .quoted_oas = Some(oas_decimal);
        crate::bond::metrics::reprice_selected(
            context,
            &final_trial,
            model,
            &market_at_quote,
            quote_context.quote_date,
        )?;
    }

    Ok(Some(oas_decimal))
}

/// Calculates Option-Adjusted Spread for bonds with embedded options.
///
/// Uses the model selected by the metric context: scalar discounting or
/// hazard-rate pricing for non-callable bonds, a short-rate tree for `tree`,
/// and the joint rates-credit model for `rates_credit`. The option models value
/// call, put, and return-floor rights and solve for the spread (in
/// **decimal units**, e.g. `0.01 = 100bp`) that makes the model price equal to
/// the market price.
///
/// OAS accounts for embedded exercise rights through model-consistent rollback.
///
/// # Dependencies
///
/// Uses `quoted_oas` directly when supplied. Otherwise, any supported
/// price-driving bond quote is normalized to settlement clean price through
/// the shared quote-conversion path before solving OAS.
pub(crate) struct OasCalculator;

impl MetricCalculator for OasCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        if let Some(oas) = crate::bond::metrics::risk_view::cached_oas(context) {
            return Ok(oas);
        }
        let bond: &Bond = context.instrument_as()?;
        oas_decimal_from_quote_overrides(bond, context)?.ok_or_else(|| {
            finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                id: "bond.instrument_pricing_overrides.market_quotes price driver".to_string(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::pricing::quote_conversions::price_from_oas;
    use crate::bond::{ProtectionWindow, ReturnFloorSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::pricer::{
        InstrumentType, ModelKey, Pricer, PricerKey, PricerRegistry, PricingDispatch, PricingError,
        expect_inst,
    };
    use finstack_quant_valuations_core::results::ValuationResult;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use time::macros::date;

    struct LinearOasPricer {
        calls: Arc<AtomicUsize>,
    }

    impl LinearOasPricer {
        fn price(&self, instrument: &dyn Instrument) -> f64 {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)
                .expect("OAS test pricer expects a bond");
            let oas = bond
                .instrument_pricing_overrides
                .market_quotes
                .quoted_oas
                .expect("every OAS solver trial must carry quoted_oas");
            1_000.0 - 10_000.0 * oas
        }
    }

    impl Pricer for LinearOasPricer {
        fn key(&self) -> PricerKey {
            PricerKey::new(InstrumentType::Bond, ModelKey::HazardRate)
        }

        fn price_dyn(
            &self,
            instrument: &dyn Instrument,
            _market: &MarketContext,
            as_of: finstack_quant_core::dates::Date,
        ) -> std::result::Result<ValuationResult, PricingError> {
            Ok(ValuationResult::stamped(
                instrument.id(),
                as_of,
                Money::new(self.price(instrument), Currency::USD).expect("valid money fixture"),
            ))
        }

        fn price_raw_dyn(
            &self,
            instrument: &dyn Instrument,
            _market: &MarketContext,
            _as_of: finstack_quant_core::dates::Date,
        ) -> std::result::Result<f64, PricingError> {
            Ok(self.price(instrument))
        }
    }

    #[test]
    fn deterministic_floor_only_clean_quote_oas_reproduces_price() {
        let as_of = date!(2025 - 03 - 20);
        let mut bond = Bond::fixed(
            "FLOOR-OAS-ROUNDTRIP",
            Money::from((1_000_i64, Currency::USD)),
            Rate::from_decimal(0.06).expect("valid rate fixture"),
            date!(2024 - 01 - 15),
            date!(2030 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond should build");
        bond.settlement_convention = None;
        bond.return_floor = Some(
            ReturnFloorSpec::moic(1.0).window(ProtectionWindow::Between {
                start: date!(2027 - 01 - 15),
                end: date!(2027 - 01 - 16),
            }),
        );
        bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03)
            .with_tree_steps(16);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 0.82), (10.0, 0.65)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve should build"),
            )
            .expect("insert market curve");
        let expected_oas = 0.0025;
        let target_dirty = price_from_oas(&bond, &market, as_of, ModelKey::Tree, expected_oas)
            .expect("target option price");
        let quote_context =
            crate::bond::pricing::settlement::QuoteDateContext::new(&bond, &market, as_of)
                .expect("quote context");
        let target_clean_pct =
            (target_dirty - quote_context.accrued_at_quote_date) / bond.notional.amount() * 100.0;
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(target_clean_pct);

        let context = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::new(market.clone()),
            as_of,
            Money::new(target_dirty, Currency::USD).expect("valid money fixture"),
            MetricContext::default_config(),
        );
        let solved = oas_decimal_from_quote_overrides(&bond, &context)
            .expect("OAS solve")
            .expect("price-driving quote");
        let reproduced =
            price_from_oas(&bond, &market, as_of, ModelKey::Tree, solved).expect("repriced floor");
        assert!(
            (solved - expected_oas).abs() < 1.0e-7,
            "floor-only OAS must recover the generating spread: solved={solved}, expected={expected_oas}"
        );
        assert!(
            (reproduced - target_dirty).abs() < 1.0e-7,
            "floor-only OAS must reproduce quoted dirty value: reproduced={reproduced}, target={target_dirty}"
        );
    }

    #[test]
    fn floating_oas_uses_trade_date_fixings_and_settlement_discounting()
    -> finstack_quant_core::Result<()> {
        use crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::ForwardCurve;

        let trade = date!(2024 - 07 - 15);
        let settlement = date!(2024 - 07 - 17);
        let index = "USD-SOFR-3M";
        let mut bond = Bond::example_floating()?;
        bond.issue_date = settlement;
        let oas = 0.012;
        let forward = ForwardCurve::flat(index, trade, 0.03, DayCount::Act360)?;
        let projected =
            forward.rate_between_dates(settlement, date!(2024 - 10 - 17), 92.0 / 360.0)?;
        let market = MarketContext::new()
            .insert(DiscountCurve::flat(
                "USD-OIS",
                trade,
                0.04,
                DayCount::Act365F,
            )?)?
            .insert(forward)?;
        let with_quote = |rate| -> finstack_quant_core::Result<MarketContext> {
            Ok(market.clone().insert_series(ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(trade, rate)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )?))
        };
        let model = ModelKey::Discounting;
        // The settlement reference has the exact 3M deposit rate required on July 17.
        let projected_price =
            price_from_oas(&bond, &with_quote(projected)?, settlement, model, oas)?;
        let preloaded = with_quote(0.075)?;
        // Theta crosses the July 15 release on its one-day frozen roll.
        let theta = |snapshot: &MarketContext| -> finstack_quant_core::Result<f64> {
            let values = bond.price_with_metrics(
                snapshot,
                trade,
                &[finstack_quant_valuations_core::metrics::MetricId::Theta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )?;
            Ok(values.measures["theta"])
        };
        let projected_theta = theta(&market)?;
        assert!(projected_theta.abs() > 1e-8);
        assert!((theta(&preloaded)? - projected_theta).abs() < 1e-8);
        let observed_price = price_from_oas(&bond, &preloaded, settlement, model, oas)?;
        assert!(observed_price > projected_price);
        let published = preloaded
            .clone()
            .with_published_fixings(trade, vec![index.into()])?;

        for (snapshot, expected_dirty) in [
            (&market, projected_price),
            (&preloaded, projected_price),
            (&published, observed_price),
        ] {
            bond.instrument_pricing_overrides =
                InstrumentPricingOverrides::default().with_quoted_oas(oas);
            let dirty = settlement_dirty_from_quote_overrides(&bond, snapshot, trade, model, None)?
                .expect("quoted OAS produces a settlement price");
            assert!((dirty - expected_dirty).abs() < 1e-6);
            bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
                .with_quoted_dirty_price_currency(expected_dirty);
            let context = MetricContext::new(
                Arc::new(bond.clone()),
                Arc::new(snapshot.clone()),
                trade,
                Money::new(expected_dirty, Currency::USD)?,
                MetricContext::default_config(),
            );
            let solved = oas_decimal_from_quote_overrides(&bond, &context)?
                .expect("quoted dirty price produces OAS");
            assert!((solved - oas).abs() < 1e-9);
        }
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_oas(oas);
        let missing = market
            .clone()
            .with_published_fixings(trade, vec![index.into()])?;
        for (snapshot, as_of) in [(&missing, trade), (&market, date!(2024 - 07 - 16))] {
            let error = settlement_dirty_from_quote_overrides(&bond, snapshot, as_of, model, None)
                .expect_err("published July 15 fixing is required");
            assert!(error.to_string().contains("2024-07-15"), "{error}");
        }
        Ok(())
    }

    #[test]
    fn quoted_risk_metrics_share_one_oas_solve_in_any_order() {
        use finstack_quant_core::dates::{DayCount, StubKind};
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use finstack_quant_valuations_core::instruments::pricing_overrides::BondRiskBasis;
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date!(2025 - 01 - 15);
        let mut bond = Bond::fixed(
            "PIN",
            Money::from((1_000_i64, Currency::USD)),
            Rate::from_decimal(0.05).unwrap(),
            as_of,
            date!(2030 - 01 - 15),
            StubKind::ShortFront,
            "USD-OIS",
        )
        .unwrap();
        bond.credit_curve_id = Some("ACME".into());
        bond.settlement_convention = None;
        bond.metric_pricing_overrides = bond
            .metric_pricing_overrides
            .with_bond_risk_basis(BondRiskBasis::CallableOas);
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(HazardCurve::flat("ACME", as_of, 0.02, 0.4, DayCount::Act365F).unwrap())
            .unwrap();
        for quote in [
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0),
            InstrumentPricingOverrides::default().with_quoted_dirty_price_currency(980.0),
            InstrumentPricingOverrides::default().with_quoted_oas(0.001),
        ] {
            bond.instrument_pricing_overrides = quote;
            let expected = usize::from(
                bond.instrument_pricing_overrides
                    .market_quotes
                    .quoted_oas
                    .is_none(),
            );
            let mut prior = None;
            for menu in [
                vec![MetricId::Dv01, MetricId::BucketedDv01],
                vec![MetricId::BucketedDv01, MetricId::Dv01, MetricId::Oas],
                vec![MetricId::Oas, MetricId::BucketedDv01, MetricId::Dv01],
            ] {
                OAS_SOLVES.with(|calls| calls.set(0));
                let result = bond
                    .price_with_metrics(&market, as_of, &menu, Default::default())
                    .expect("quoted hazard-rate risk");
                assert_eq!(OAS_SOLVES.with(std::cell::Cell::get), expected, "{menu:?}");
                let risks = [MetricId::Dv01, MetricId::BucketedDv01].map(|id| result.measures[&id]);
                assert!(
                    risks
                        .iter()
                        .all(|value| value.is_finite() && value.abs() > 1e-6)
                );
                assert_eq!(
                    result.measures.contains_key(&MetricId::Oas),
                    menu.contains(&MetricId::Oas)
                );
                if let Some(previous) = prior {
                    assert_eq!(risks, previous);
                }
                prior = Some(risks);
            }
        }
    }

    #[test]
    fn oas_trials_preserve_selected_custom_registry_model() {
        let as_of = date!(2025 - 01 - 15);
        let mut bond = Bond::fixed(
            "OAS-DISPATCH",
            Money::from((1_000_i64, Currency::USD)),
            Rate::from_decimal(0.04).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("valid bond");
        bond.settlement_convention = None;
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0);
        assert_eq!(bond.default_pricing_model(), ModelKey::Discounting);

        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("valid discount curve"),
            )
            .expect("insert market curve");
        let calls = Arc::new(AtomicUsize::new(0));
        let mut registry = PricerRegistry::new();
        registry
            .register(LinearOasPricer {
                calls: Arc::clone(&calls),
            })
            .expect("unique custom pricer");
        let mut context = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::new(market),
            as_of,
            Money::from((980_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        context.set_pricer_dispatch(PricingDispatch::registered(
            ModelKey::HazardRate,
            Arc::new(registry),
        ));

        let solved = oas_decimal_from_quote_overrides(&bond, &context)
            .expect("custom-model OAS solve")
            .expect("price-driving quote");
        assert!((solved - 0.002).abs() < 1.0e-10, "solved={solved}");
        assert!(
            calls.load(Ordering::SeqCst) >= 2,
            "every objective evaluation must use the selected registry pricer"
        );
    }
}
