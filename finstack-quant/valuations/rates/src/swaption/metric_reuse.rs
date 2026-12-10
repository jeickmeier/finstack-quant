//! Count the work in a complete registry call, including the initial mark.

use super::{BermudanSwaption, CashSettlementMethod, Swaption};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_valuations_core::instruments::{Instrument, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use std::cell::Cell;
use time::macros::date;

thread_local! {
    pub(super) static FIXED_BUILDS: Cell<usize> = const { Cell::new(0) };
    pub(super) static FLOAT_PROJECTIONS: Cell<usize> = const { Cell::new(0) };
    pub(super) static QUOTE_GREEKS: Cell<usize> = const { Cell::new(0) };
    pub(super) static TREE_PRICES: Cell<usize> = const { Cell::new(0) };
}

#[test]
fn physical_risk_matches_individual_measures_in_both_orders() {
    let as_of = date!(2025 - 07 - 15);
    let mut option = Swaption::example().unwrap();
    option.settlement = SettlementType::Physical;
    option.underlying_float_leg.forward_curve_id = "USD-SOFR-3M".into();
    option.underlying_float_leg.index_id = "USD-SOFR-3M".into();
    option.underlying_float_leg.compounding = FloatingLegCompounding::Simple;
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.20);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.035, DayCount::Act365F).unwrap())
        .unwrap();
    let price = |ids: &[MetricId]| {
        option
            .price_with_metrics(&market, as_of, ids, Default::default())
            .unwrap()
    };
    QUOTE_GREEKS.set(0);
    let base = price(&[]);
    assert_eq!(QUOTE_GREEKS.get(), 0);
    // Bump only the projection curve so that the physical annuity stays fixed.
    // Take differences in the resulting swap rate, not the curve's quoted bump.
    let shifted = |bp| {
        let bumped = market
            .bump([MarketBump::ForwardCurve {
                id: option.underlying_float_leg.forward_curve_id.clone(),
                spec: BumpSpec::parallel_bp(bp),
            }])
            .unwrap();
        (
            option.forward_swap_rate(&bumped, as_of).unwrap(),
            option.price_black(&bumped, 0.20, as_of).unwrap().amount(),
        )
    };
    let (lower, down) = shifted(-0.1);
    let (upper, up) = shifted(0.1);
    let forward = option.forward_swap_rate(&market, as_of).unwrap();
    let delta = (up - down) / (upper - lower);
    let gamma = 2.0
        * ((up - base.value.amount()) / (upper - forward)
            - (base.value.amount() - down) / (forward - lower))
        / (upper - lower);
    let vol_price = |sigma| option.price_black(&market, sigma, as_of).unwrap().amount();
    let vega = (vol_price(0.20001) - vol_price(0.19999)) / 0.00002 * 0.01;
    let mut menu = [MetricId::Delta, MetricId::Gamma, MetricId::Vega];
    for _ in 0..2 {
        FIXED_BUILDS.set(0);
        FLOAT_PROJECTIONS.set(0);
        QUOTE_GREEKS.set(0);
        let result = price(&menu);
        assert_eq!((FLOAT_PROJECTIONS.get(), FIXED_BUILDS.get()), (1, 1));
        assert_eq!(QUOTE_GREEKS.get(), 1);
        assert_eq!(result.value, base.value);
        for (id, expected) in [
            (MetricId::Delta, delta),
            (MetricId::Gamma, gamma),
            (MetricId::Vega, vega),
        ] {
            assert!((result.measures[&id] / expected - 1.0).abs() < 1e-6, "{id}");
        }
        for id in &menu {
            let standalone = price(std::slice::from_ref(id));
            assert!(result.measures[id] > 0.0);
            assert_eq!(result.measures[id], standalone.measures[id]);
        }
        menu.reverse();
    }
}

#[test]
fn cash_settlement_scales_price_and_greeks_by_its_own_annuity() {
    let as_of = date!(2025 - 07 - 15);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).unwrap();
    let market = MarketContext::new().insert(disc.clone()).unwrap();
    let mut option = Swaption::example().unwrap();
    option.settlement = SettlementType::Physical;
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.20);
    let forward = option.forward_swap_rate(&market, as_of).unwrap();
    let physical_annuity = option.swap_annuity(&disc, as_of).unwrap();
    let menu = [MetricId::Delta, MetricId::Gamma, MetricId::Vega];
    let physical = option
        .price_with_metrics(&market, as_of, &menu, Default::default())
        .unwrap();
    option.settlement = SettlementType::Cash;
    for method in [
        CashSettlementMethod::CollateralizedCashPrice,
        CashSettlementMethod::ParYield,
        CashSettlementMethod::IsdaParPar,
        CashSettlementMethod::ZeroCoupon,
    ] {
        option.cash_settlement_method = method;
        let ratio = option.annuity(&disc, as_of, forward).unwrap() / physical_annuity;
        let cash = option
            .price_with_metrics(&market, as_of, &menu, Default::default())
            .unwrap();
        assert!((cash.value.amount() / physical.value.amount() - ratio).abs() < 1e-12);
        for id in &menu {
            assert!((cash.measures[id] / physical.measures[id] - ratio).abs() < 1e-12);
        }
    }
}

#[test]
fn bermudan_delta_and_dv01_match_independent_rate_shocks() {
    let as_of = date!(2027 - 01 - 15);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.035, DayCount::Act365F).unwrap())
        .unwrap();
    let mut option = BermudanSwaption::example().unwrap();
    for (sigma, width) in [(0.01, 1.0), (0.015, 2.0)] {
        option.instrument_pricing_overrides = option
            .instrument_pricing_overrides
            .with_hw1f_sigma(sigma)
            .with_hw1f_mean_reversion(0.03)
            .with_tree_steps(40);
        option.metric_pricing_overrides = option.metric_pricing_overrides.with_rate_bump_bp(width);
        let price = |bp| {
            let shifted = market
                .bump([MarketBump::DiscountCurve {
                    id: option.get_discount_curve_id().clone(),
                    spec: BumpSpec::parallel_bp(bp),
                }])
                .unwrap();
            option
                .price_with_metrics(&shifted, as_of, &[], Default::default())
                .unwrap()
                .value
                .amount()
        };
        let dv01 = (price(width) - price(-width)) / (2.0 * width);
        assert!(dv01.abs() > 1.0);
        let mut menu = [MetricId::Delta, MetricId::Dv01];
        for _ in 0..2 {
            TREE_PRICES.set(0);
            let result = option
                .price_with_metrics(&market, as_of, &menu, Default::default())
                .unwrap();
            assert_eq!(TREE_PRICES.get(), 3);
            assert!((result.measures[&MetricId::Dv01] - dv01).abs() < 1e-8);
            assert!((result.measures[&MetricId::Delta] * 1e-4 - dv01).abs() < 1e-8);
            menu.reverse();
        }
        let gamma = (price(10.0) - 2.0 * price(0.0) + price(-10.0)) / 0.001_f64.powi(2);
        TREE_PRICES.set(0);
        let mixed = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta, MetricId::Gamma, MetricId::Dv01],
                Default::default(),
            )
            .unwrap();
        assert_eq!(TREE_PRICES.get(), 5);
        assert!((mixed.measures[&MetricId::Gamma] - gamma).abs() < gamma.abs().max(1.0) * 1e-10);
        assert!((mixed.measures[&MetricId::Dv01] - dv01).abs() < 1e-8);
    }
}
