//! Count the work in a complete registry call, including the initial mark.

use super::{BermudanSwaption, CashSettlementMethod, Swaption};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::DayCount;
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
    // QuantLib 1.43 BlackCalculator, offline 2026-12-16. ACT/365F
    // curves with quarterly SOFR-3M index intervals and a 30/360
    // semiannual fixed leg. USD sensitivities to a decimal swap rate,
    // its square, and a single volatility point.
    let delta = 34_536_585.485_343_345;
    let gamma = 1_489_285_856.048_292_4;
    let vega = 5_584.016_156_861_571;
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
            assert!(
                (result.get_measures()[&id] / expected - 1.).abs() < 1e-6,
                "{id}: actual={}, expected={expected}",
                result.get_measures()[&id]
            );
        }
        for id in &menu {
            let standalone = price(std::slice::from_ref(id));
            assert!(result.get_measures()[id] > 0.0);
            assert_eq!(result.get_measures()[id], standalone.get_measures()[id]);
        }
        menu.reverse();
    }
}

#[test]
fn cash_settlement_scales_price_and_greeks_by_its_own_annuity() {
    let as_of = date!(2025 - 07 - 15);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).unwrap();
    let market = MarketContext::new().insert(disc).unwrap();
    let mut option = Swaption::example().unwrap();
    option.settlement = SettlementType::Physical;
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_implied_volatility(0.20);
    let menu = [MetricId::Delta, MetricId::Gamma, MetricId::Vega];
    let physical = option
        .price_with_metrics(&market, as_of, &menu, Default::default())
        .unwrap();
    option.settlement = SettlementType::Cash;
    // QuantLib ACT/365F DCF. USNY overnight observations; both legs accrue
    // on weekends-only dates, so the first coupon starts Monday Jan 18, 2027
    // (MLK Day) and compounds Friday's fixing for that day. Adjusted 30/360
    // fixed leg. Flat-yield settlement pays Jan 17, 2027, the single payment
    // on Jan 17, 2032.
    for (method, ratio, annuity_depends_on_forward) in [
        (CashSettlementMethod::CollateralizedCashPrice, 1.0, false),
        (CashSettlementMethod::ParYield, 0.9995940975978532, true),
    ] {
        option.cash_settlement_method = method;
        let cash = option
            .price_with_metrics(&market, as_of, &menu, Default::default())
            .unwrap();
        assert!(
            (cash.value.amount() / physical.value.amount() - ratio).abs() < 1e-12,
            "{method:?} cash={}, physical={}, ratio={ratio}",
            cash.value.amount(),
            physical.value.amount()
        );
        // Quote vega always holds the settlement annuity fixed.
        assert!(
            (cash.get_measures()[&MetricId::Vega] / physical.get_measures()[&MetricId::Vega]
                - ratio)
                .abs()
                < 1e-12
        );
        if annuity_depends_on_forward {
            // ParYield delta and gamma include A'(F) and A''(F), so they differ
            // from freezing the annuity at `ratio * physical`.
            assert!(
                (cash.get_measures()[&MetricId::Delta]
                    - ratio * physical.get_measures()[&MetricId::Delta])
                    .abs()
                    > 1.0
            );
            assert!(
                (cash.get_measures()[&MetricId::Gamma]
                    - ratio * physical.get_measures()[&MetricId::Gamma])
                    .abs()
                    > 1.0
            );
        } else {
            for id in [MetricId::Delta, MetricId::Gamma] {
                assert!(
                    (cash.get_measures()[&id] / physical.get_measures()[&id] - ratio).abs() < 1e-12
                );
            }
        }
    }
}

#[test]
fn bermudan_joint_risk_matches_standalone_requests() {
    let as_of = date!(2027 - 01 - 15);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.035, DayCount::Act365F).unwrap())
        .unwrap();
    let mut option = BermudanSwaption::example().unwrap();
    // Independent QuantLib 1.43 FdHullWhiteSwaptionEngine (400×800 grid, `bermudan_hw1f_greeks.py`),
    // 2027-01-15, semiannual exercise, flat 3.5% ACT/365F, USD.
    // The production 100-step tree resolves the exercise boundary differently from
    // the PDE; check PV within 1%, Delta/DV01 within 2.5%, and Gamma magnitude/band.
    for (sigma, width, reference, ql_delta, ql_gamma) in [
        (0.01, 1.0, 651_825.444_586_467_6, 34_632_370.54, 1.10e9),
        (0.015, 2.0, 884_094.628_222_697_9, 30_515_567.38, 6.43e8),
    ] {
        option.instrument_pricing_overrides = option
            .instrument_pricing_overrides
            .with_hw1f_sigma(sigma)
            .with_hw1f_mean_reversion(0.03);
        option.instrument_pricing_overrides.model_config.tree_steps = Some(100);
        option.metric_pricing_overrides = option.metric_pricing_overrides.with_rate_bump_bp(width);
        let opts = || {
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(finstack_quant_valuations_core::pricer::ModelKey::HullWhite1F)
        };
        // A reuse contract. Isolated requests exercise each calculator
        // without a cached result from any of the other measures.
        let standalone = |id: MetricId| {
            option
                .price_with_metrics(&market, as_of, std::slice::from_ref(&id), opts())
                .unwrap()
                .get_measures()[&id]
        };
        let dv01 = standalone(MetricId::Dv01);
        let delta = standalone(MetricId::Delta);
        let gamma = standalone(MetricId::Gamma);
        let ql_dv01 = ql_delta * 1e-4;
        assert!(
            (delta / ql_delta - 1.0).abs() < 0.025,
            "sigma={sigma}: delta={delta} vs QuantLib FD {ql_delta}"
        );
        assert!(
            (dv01 / ql_dv01 - 1.0).abs() < 0.025,
            "sigma={sigma}: dv01={dv01} vs QuantLib FD {ql_dv01}"
        );
        assert!(
            gamma.is_finite() && gamma.abs() > 1.0e6 && (gamma - ql_gamma).abs() < 2.0e9,
            "sigma={sigma}: gamma={gamma} vs QuantLib FD {ql_gamma}"
        );
        let mut menu = [MetricId::Delta, MetricId::Dv01];
        for _ in 0..2 {
            TREE_PRICES.set(0);
            let result = option
                .price_with_metrics(&market, as_of, &menu, opts())
                .unwrap();
            assert_eq!(TREE_PRICES.get(), 3);
            assert!((result.get_measures()[&MetricId::Dv01] - dv01).abs() < 1e-8);
            assert_eq!(result.get_measures()[&MetricId::Delta], delta);
            // Unit identity between two production measures: delta per
            // unit rate over 1 bp is the DV01. Not an independent number.
            assert!((result.get_measures()[&MetricId::Delta] * 1e-4 - dv01).abs() < 1e-8);
            assert!(
                (result.value.amount() / reference - 1.).abs() < 0.01,
                "sigma={sigma}, price={}, benchmark={reference}",
                result.value.amount()
            );
            menu.reverse();
        }
        TREE_PRICES.set(0);
        let mixed = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta, MetricId::Gamma, MetricId::Dv01],
                opts(),
            )
            .unwrap();
        // 5 bumped/shared trees + 1 raw center reprice for Gamma (Rec 08 / Rec 09 cl. 10).
        assert_eq!(TREE_PRICES.get(), 6);
        assert!(
            (mixed.get_measures()[&MetricId::Gamma] - gamma).abs() < gamma.abs().max(1.0) * 1e-10
        );
        assert_eq!(mixed.get_measures()[&MetricId::Delta], delta);
        assert!((mixed.get_measures()[&MetricId::Dv01] - dv01).abs() < 1e-8);
    }
}
