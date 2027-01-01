use super::*;
use crate::bond::metrics::risk_view::bond_risk_view;
use crate::bond::{Bond, CallPut, CallPutSchedule, CashflowSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::{ModelKey, PricerRegistry, PricingDispatch};
use std::sync::Arc;
use time::Month;

fn test_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96),
            (3.0, 0.88),
            (5.0, 0.80),
            (10.0, 0.65),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid curve");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

fn bullet_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    let maturity = as_of + time::Duration::days(5 * 365);
    Bond::builder()
        .id("BULLET".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .settlement_convention(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        })
        .attributes(Default::default())
        .build()
        .expect("valid bond")
}

fn callable_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    let maturity = as_of + time::Duration::days(5 * 365);
    let call_date = as_of + time::Duration::days(2 * 365);
    let mut bond = Bond::builder()
        .id("CALLABLE".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .settlement_convention(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        })
        .attributes(Default::default())
        .build()
        .expect("valid bond");

    let mut schedule = CallPutSchedule::default();
    schedule.calls.push(CallPut {
        start: call_date,
        end: maturity,
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(schedule);
    bond
}

fn test_context(
    bond: &Bond,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> MetricContext {
    let base = bond.value(market, as_of).expect("base bond value");
    MetricContext::new(
        Arc::new(bond.clone()),
        Arc::new(market.clone()),
        as_of,
        base,
        MetricContext::default_config(),
    )
}

fn check_effective_dispatch(
    bond: &Bond,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) {
    let mut direct = test_context(bond, market, as_of);
    let native = effective_duration_convexity_cached(&mut direct, Some(25.0)).unwrap();
    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut registry = PricerRegistry::new();
    registry
        .register(
            crate::bond::pricing::BondPricer::new(ModelKey::Tree).record_dates(Arc::clone(&calls)),
        )
        .unwrap();
    let mut context = test_context(bond, market, as_of);
    context.set_pricer_dispatch(PricingDispatch::registered(
        ModelKey::Tree,
        Arc::new(registry),
    ));
    let routed = effective_duration_convexity_cached(&mut context, Some(25.0)).unwrap();
    // Settlement-based OAS trials may precede the actual risk prices.
    // The base, up and down legs must all be on the valuation date.
    assert!(calls.lock().unwrap().ends_with(&[as_of; 3]));
    assert!((routed.duration - native.duration).abs() < 1e-9);
    assert!((routed.convexity - native.convexity).abs() < 1e-6);
}

#[test]
fn five_year_zero_has_the_analytical_effective_duration_and_convexity() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let mut bond = bullet_bond(as_of);
    bond.cashflow_spec = CashflowSpec::fixed(0.0, Tenor::semi_annual(), DayCount::Act365F).unwrap();
    let mut context = test_context(&bond, &test_market(as_of), as_of);
    let actual = effective_duration_convexity_cached(&mut context, Some(25.0)).unwrap();
    // Five ACT/365F years. Independent exponential zero-price differences
    // at +/-25 bp in years and years squared, allowing cancellation error.
    assert!((actual.duration - 5.00013020935059).abs() < 1e-9);
    assert!((actual.convexity - 25.000325522555045).abs() < 1e-6);
}

/// Item 10 regression: effective duration/convexity must put all three
/// prices (base, up, down) on a single valuation date.
///
/// The bumped legs are repriced with `value(.., as_of)`. The base price
/// must therefore also be the `as_of`-anchored value of the same risk bond
/// — `risk_bond.value(market, as_of)` — not the settlement-anchored
/// quote/OAS price. When the bond carries a settlement lag those differ by
/// the accrued-interest carry, which would otherwise contaminate the
/// finite-difference ratio.
#[test]
fn effective_duration_uses_single_valuation_date() {
    use crate::bond::BondSettlementConvention;

    let as_of =
        finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).expect("ok");
    let market = test_market(as_of);

    // Quoted callable bond with a 2-day settlement lag: the quote is
    // interpreted at settlement, but PV (and the bumped legs) anchor at as_of.
    let maturity = as_of + time::Duration::days(5 * 365);
    let call_date = as_of + time::Duration::days(2 * 365);
    let mut bond = Bond::builder()
        .id("CALLABLE-QUOTED-LAG".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0),
        )
        .settlement_convention_opt(Some(BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        }))
        .attributes(Default::default())
        .build()
        .expect("valid bond");
    let mut schedule = CallPutSchedule::default();
    schedule.calls.push(CallPut {
        start: call_date,
        end: maturity,
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(schedule);

    check_effective_dispatch(&bond, &market, as_of);
}

/// Item 10 regression for the OAS-quote path: even with a settlement lag,
/// direct quoted-OAS valuation and both bumped legs must place all three
/// prices on the single `as_of` valuation date.
#[test]
fn effective_duration_uses_single_valuation_date_oas_quote() {
    use crate::bond::BondSettlementConvention;

    let as_of =
        finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).expect("ok");
    let market = test_market(as_of);

    let maturity = as_of + time::Duration::days(5 * 365);
    let call_date = as_of + time::Duration::days(2 * 365);
    let mut bond = Bond::builder()
        .id("CALLABLE-OAS-LAG".into())
        .notional(Money::from((1000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        // Quote via OAS directly (decimal: 0.005 = 50 bp).
        .instrument_pricing_overrides(InstrumentPricingOverrides::default().with_quoted_oas(0.005))
        .settlement_convention_opt(Some(BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        }))
        .attributes(Default::default())
        .build()
        .expect("valid bond");
    let mut schedule = CallPutSchedule::default();
    schedule.calls.push(CallPut {
        start: call_date,
        end: maturity,
        price_pct_of_par: 100.0,
        make_whole: None,
    });
    bond.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(100);
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.call_put = Some(schedule);

    check_effective_dispatch(&bond, &market, as_of);
}

#[test]
fn quoted_oas_risk_does_not_preprice_after_the_final_cashflow() {
    use crate::bond::BondSettlementConvention;

    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
        .expect("valid valuation date");
    let maturity = as_of + time::Duration::days(1);
    let mut overrides = InstrumentPricingOverrides::default().with_quoted_oas(0.005);
    overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    overrides.model_config.tree_steps = Some(100);
    overrides.model_config.mc_paths = Some(64);
    overrides.model_config.mc_antithetic = Some(true);
    overrides.model_config.mc_seed_scenario = Some("effective_test".to_string());
    overrides.model_config.hw1f_sigma = Some(0.01);
    overrides.model_config.hw1f_mean_reversion = Some(0.0);
    overrides.model_config.hazard_sigma = Some(0.01);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    overrides.model_config.rate_credit_correlation = Some(0.0);
    let mut bond = Bond::builder()
        .id("CALLABLE-OAS-AFTER-FINAL-CASH".into())
        .notional(Money::from((1_000_i64, Currency::USD)))
        .issue_date(as_of - time::Duration::days(365))
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::new("ACME-HZD")))
        .instrument_pricing_overrides(overrides)
        .settlement_convention_opt(Some(BondSettlementConvention {
            settlement_days: 3,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        }))
        .attributes(Default::default())
        .build()
        .expect("valid bond");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: maturity,
            end: maturity,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let market = test_market(as_of)
        .insert(
            HazardCurve::flat("ACME-HZD", as_of, 0.02, 0.4, DayCount::Act365F)
                .expect("hazard curve"),
        )
        .expect("insert market curve");

    let context = test_context(&bond, &market, as_of);
    let risk_bond = bond_risk_view(&context)
        .expect("quoted OAS risk setup must not invoke an unused post-maturity kernel")
        .expect("risk bond");
    let base = context
        .reprice_instrument_raw(risk_bond.as_ref(), &market, as_of)
        .unwrap();
    let direct = risk_bond
        .value(&market, as_of)
        .expect("direct as-of price")
        .amount();
    assert!(base > 0.0);
    assert_eq!(base, direct);
}

#[test]
fn bullet_effective_duration_matches_modified() {
    let as_of =
        finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).expect("ok");
    let market = test_market(as_of);
    let bond = bullet_bond(as_of);

    let mut risk_context = test_context(&bond, &market, as_of);
    let eff =
        effective_duration_convexity_cached(&mut risk_context, Some(25.0)).expect("effective calc");

    // Compute modified duration via the metrics registry
    let base_pv = bond.value(&market, as_of).expect("value");
    let instrument_arc: Arc<dyn Instrument> = Arc::new(bond);
    let curves_arc = Arc::new(market);
    let registry = crate::FIXED_INCOME.metrics();
    let mut ctx = MetricContext::new(
        instrument_arc,
        curves_arc,
        as_of,
        base_pv,
        MetricContext::default_config(),
    );
    registry
        .compute(
            &[
                MetricId::Accrued,
                MetricId::Ytm,
                MetricId::DurationMac,
                MetricId::DurationMod,
            ],
            &mut ctx,
        )
        .expect("metrics");

    let d_mod = ctx
        .computed
        .get(&MetricId::DurationMod)
        .copied()
        .expect("DurationMod metric should be computed");

    // For a bullet bond, effective duration ≈ modified duration (within ~0.5 due to bump size)
    assert!(
        (eff.duration - d_mod).abs() < 0.5,
        "Effective duration ({:.4}) should be close to modified duration ({:.4})",
        eff.duration,
        d_mod,
    );
}

#[test]
fn callable_effective_duration_lower_than_bullet() {
    let as_of =
        finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).expect("ok");
    let market = test_market(as_of);

    let bullet = bullet_bond(as_of);
    let callable = callable_bond(as_of);
    let mut bullet_context = test_context(&bullet, &market, as_of);
    let mut callable_context = test_context(&callable, &market, as_of);

    let eff_bullet = effective_duration_convexity_cached(&mut bullet_context, Some(25.0))
        .expect("bullet eff dur")
        .duration;
    let eff_callable = effective_duration_convexity_cached(&mut callable_context, Some(25.0))
        .expect("callable eff dur")
        .duration;

    // Callable bond effective duration <= bullet (call caps upside)
    assert!(
        eff_callable <= eff_bullet + 0.01,
        "Callable effective duration ({:.4}) should be <= bullet ({:.4})",
        eff_callable,
        eff_bullet,
    );
}

#[test]
fn callable_effective_convexity_lower_than_bullet() {
    let as_of =
        finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1).expect("ok");
    let market = test_market(as_of);

    let bullet = bullet_bond(as_of);
    let callable = callable_bond(as_of);
    let mut bullet_context = test_context(&bullet, &market, as_of);
    let mut callable_context = test_context(&callable, &market, as_of);

    let eff_bullet =
        effective_duration_convexity_cached(&mut bullet_context, Some(25.0)).expect("bullet");
    let eff_callable =
        effective_duration_convexity_cached(&mut callable_context, Some(25.0)).expect("callable");

    // Callable convexity should be lower (possibly negative) relative to bullet
    assert!(
        eff_callable.convexity <= eff_bullet.convexity + 1.0,
        "Callable effective convexity ({:.4}) should be <= bullet ({:.4})",
        eff_callable.convexity,
        eff_bullet.convexity,
    );
}

#[test]
fn effective_risk_reprices_all_legs_through_selected_custom_model() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
        .expect("valid date");
    let market = test_market(as_of);
    let mut bond = callable_bond(as_of);
    bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.002);

    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut registry = PricerRegistry::new();
    registry
        .register(
            crate::bond::pricing::BondPricer::new(ModelKey::Tree).record_dates(Arc::clone(&calls)),
        )
        .unwrap();
    let mut context = test_context(&bond, &market, as_of);
    let native =
        effective_duration_convexity_cached(&mut test_context(&bond, &market, as_of), Some(25.0))
            .unwrap();
    context.set_pricer_dispatch(PricingDispatch::registered(
        ModelKey::Tree,
        Arc::new(registry),
    ));

    let result = effective_duration_convexity_cached(&mut context, Some(25.0))
        .expect("selected-model effective risk");
    assert!(result.duration > 0.0);
    assert!((result.convexity - native.convexity).abs() < 1e-6);
    assert!((result.duration - native.duration).abs() < 1e-9);
    assert_eq!(
        calls.lock().unwrap().len(),
        3,
        "base, up, and down must each use the selected registry pricer"
    );
}

#[test]
fn callable_oas_metrics_requested_alone_preserve_selected_tree_dispatch() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, Month::January, 1)
        .expect("valid date");
    let market = test_market(as_of);
    let mut bond = callable_bond(as_of);
    bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.002);

    for metric in [MetricId::DurationMod, MetricId::Convexity, MetricId::Dv01] {
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut registry = PricerRegistry::new();
        registry
            .register(
                crate::bond::pricing::BondPricer::new(ModelKey::Tree)
                    .record_dates(Arc::clone(&calls)),
            )
            .unwrap();

        let result = registry
            .price_with_metrics(
                &bond,
                ModelKey::Tree,
                &market,
                as_of,
                std::slice::from_ref(&metric),
                PricingOptions::default(),
            )
            .expect("standalone callable-OAS metric");

        assert!(result.get_measures()[&metric].is_finite());
        assert_eq!(
            calls.lock().unwrap().len(),
            if metric == MetricId::Dv01 { 3 } else { 1 },
            "{metric}: dv01 takes base+2 shocks; duration_mod and convexity use quoted-yield basis after retiring bond_risk_basis"
        );
    }
}
