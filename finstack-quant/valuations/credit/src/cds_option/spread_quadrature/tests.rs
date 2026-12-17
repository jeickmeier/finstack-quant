use super::engine::{ForwardCdsContext, calibrate_lognormal_mean, price_with_calibrated_mean};
use crate::cds_option::{CdsOption, CdsOptionSpreadModel, CdsOptionStrike, pricer};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use rust_decimal::Decimal;
use time::macros::date;

fn flat_market(as_of: Date, rate: f64, intensity: f64) -> MarketContext {
    let discount = DiscountCurve::flat("USD-OIS", as_of, rate, DayCount::Act365F)
        .expect("flat discount curve");
    let hazard = HazardCurve::flat("HZ-SN", as_of, intensity, 0.4, DayCount::Act365F)
        .expect("flat hazard curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert discount curve")
        .insert(hazard)
        .expect("insert hazard curve")
}

fn market(as_of: Date) -> MarketContext {
    flat_market(as_of, 0.03, 0.02)
}

fn option(as_of: Date, option_type: OptionType, strike_bp: i64, vol: f64) -> CdsOption {
    let mut option = CdsOption::builder()
        .id(InstrumentId::new("CDSO-UNIT"))
        .strike(CdsOptionStrike::Spread(Decimal::new(strike_bp, 4)))
        .option_type(option_type)
        .expiry(as_of.add_months(12).expect("valid date shift"))
        .underlying_maturity(as_of.add_months(60).expect("valid date shift"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .settlement(SettlementType::Cash)
        .recovery_rate(0.40)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id(CurveId::new("HZ-SN"))
        .vol_surface_id(CurveId::new("CDSO-VOL"))
        .coupon_bp(Decimal::from(strike_bp))
        .build()
        .expect("valid cds option");
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(vol);
    option
}

fn price_strike_option(as_of: Date, side: OptionType, strike_pct: f64, vol: f64) -> CdsOption {
    let mut option = option(as_of, side, 500, vol);
    option.underlying_is_index = true;
    option.strike_index_factor = Some(1.0);
    option.strike =
        CdsOptionStrike::CleanPricePct(Decimal::try_from(strike_pct).expect("price strike"));
    option.validate_invariants().expect("valid index option");
    option
}

fn context_for(option: &CdsOption, market: &MarketContext, as_of: Date) -> ForwardCdsContext {
    pricer::live_context(option, market, as_of)
        .expect("forward cds context")
        .expect("live option")
}

#[test]
fn spread_state_support_accepts_only_the_attainable_endpoint() {
    let as_of = date!(2025 - 01 - 01);
    let mut contract = option(as_of, OptionType::Put, 100, 0.30);
    contract.knockout = true;
    let mut ctx = context_for(&contract, &market(as_of), as_of);
    for invalid in [-1.0, 1.0, f64::NAN, f64::INFINITY] {
        ctx.forward_par_spread = invalid;
        assert!(calibrate_lognormal_mean(&ctx).is_err(), "spread {invalid}");
    }

    let mut ctx = context_for(&contract, &flat_market(as_of, 0.03, 0.0), as_of);
    assert_eq!(calibrate_lognormal_mean(&ctx).expect("lower endpoint"), 0.0);
    let pv = ctx.price_per_n().expect("lower endpoint");
    ctx.sigma = 0.0;
    assert!(pv > 0.0);
    assert_eq!(pv, ctx.price_per_n().expect("deterministic price"));

    // With positive rates, even immediate default cannot pay undiscounted LGD.
    ctx.sigma = 0.30;
    ctx.coupon = 0.0;
    ctx.forward_par_spread = ctx.lgd;
    assert!(ctx.price_per_n().is_err());
}

#[test]
fn dated_state_reprices_the_delivered_legs_at_their_par_quote() {
    let as_of = date!(2025 - 01 - 01);
    let contract = option(as_of, OptionType::Call, 100, 0.30);
    for rate in [-0.02, 0.0, 0.05] {
        let ctx = context_for(&contract, &flat_market(as_of, rate, 0.02), as_of);
        let safe = ctx.state_annuity(0.0).expect("risk-free annuity");
        assert!((ctx.state_annuity(1e-18).expect("near zero") - safe).abs() < 1e-12);
        assert_eq!(ctx.swap_value_per_n(ctx.coupon).expect("par mark"), 0.0);
        for intensity in [1e-6, 0.02, 0.4, 5.0, 1000.0] {
            let curves = flat_market(as_of, rate, intensity);
            let reference = context_for(&contract, &curves, as_of);
            let spread = reference.forward_par_spread;
            let annuity = ctx.state_annuity(spread).expect("fit par state");
            let value = ctx.swap_value_per_n(spread).expect("dated mark");
            assert!((annuity - reference.bootstrapped_l_at_expiry).abs() < 1e-11);
            assert!((value - reference.forward_value()).abs() < 1e-11);
        }
    }
}

#[test]
fn negative_rate_iv_round_trip_does_not_require_extreme_spreads() {
    let as_of = date!(2025 - 01 - 01);
    let mut contract = option(as_of, OptionType::Call, 100, 0.30);
    contract.underlying_start_date = Some(date!(2024 - 12 - 20));
    let curves = flat_market(as_of, -0.02, 0.02);
    let ctx = context_for(&contract, &curves, as_of);
    assert!(ctx.state_annuity(1e10).is_err());
    let target = contract.value(&curves, as_of).expect("price").amount();
    for guess in [None, Some(4.0)] {
        let iv = contract
            .implied_vol(&curves, as_of, target, guess)
            .expect("IV");
        assert!((iv - 0.30).abs() < 1e-9);
    }
}

#[test]
fn negative_rates_can_give_a_payer_two_exercise_crossings() {
    let as_of = date!(2025 - 01 - 01);
    let mut contract = price_strike_option(as_of, OptionType::Call, 39.97, 2.0);
    contract.coupon_bp = Some(Decimal::from(100));
    let curves = flat_market(as_of, -0.02, 0.02);
    let ctx = context_for(&contract, &curves, as_of);
    // The exercise region is inside the tails. Both tails alone are worthless.
    let boundary = -ctx.signed_strike_adjustment_per_n();
    assert!(ctx.swap_value_per_n(0.05).expect("low spread") < boundary);
    assert!(ctx.swap_value_per_n(3.0).expect("interior spread") > boundary);
    assert!(ctx.swap_value_per_n(100.0).expect("high spread") < boundary);
    let pv = contract.value_raw(&curves, as_of).expect("payer value");
    assert!(pv > 0.0);
}

#[test]
fn zero_variance_index_can_pay_the_entire_front_end_loss() {
    let as_of = date!(2025 - 01 - 01);
    let mut contract = option(as_of, OptionType::Call, 100, 0.0);
    contract.underlying_is_index = true;
    contract.strike_index_factor = Some(1.0);
    let curves = flat_market(as_of, 0.03, 100.0);
    let immediate = context_for(&contract, &curves, as_of);
    let at_default = immediate.price_per_n().expect("front-end loss");
    contract.spread_model = Some(CdsOptionSpreadModel::Dated);
    let delayed = context_for(&contract, &curves, as_of);
    let at_settlement = delayed.price_per_n().expect("settlement-date loss");
    assert!(at_settlement > 0.0 && at_settlement < at_default);
    assert!(at_default < immediate.lgd);
    let undiscounted = flat_market(as_of, 0.0, 100.0);
    for model in [None, Some(CdsOptionSpreadModel::Dated)] {
        contract.spread_model = model;
        let ctx = context_for(&contract, &undiscounted, as_of);
        assert!((ctx.price_per_n().expect("undiscounted loss") - ctx.lgd).abs() < 1e-13);
    }
}

#[test]
fn index_front_end_protection_is_recomputed_on_bumped_curve() {
    let as_of = date!(2025 - 01 - 01);
    let option = price_strike_option(as_of, OptionType::Call, 100.0, 0.30);
    let market = market(as_of);
    let base_ctx = context_for(&option, &market, as_of);
    let hazard = market.get_hazard(&option.credit_curve_id).expect("hazard");
    let bumped_hazard = hazard
        .with_parallel_hazard_rate_bump_bp(1.0)
        .expect("bumped hazard");
    let bumped_market = market.insert(bumped_hazard).expect("insert market curve");
    let bumped_ctx = context_for(&option, &bumped_market, as_of);
    assert!(bumped_ctx.front_end_protection > base_ctx.front_end_protection);
}

#[test]
fn zero_vol_limit_matches_deterministic_payoff() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    let zero = option(as_of, OptionType::Call, 100, 0.0);
    let small = option(as_of, OptionType::Call, 100, 1e-6);
    let base = zero.value(&curves, as_of).expect("deterministic");
    let actual = small.value(&curves, as_of).expect("low volatility");
    assert!((actual.amount() - base.amount()).abs() < 1e-3);
}

#[test]
fn intrinsic_lower_bound_holds() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for side in [OptionType::Call, OptionType::Put] {
        for strike in [50, 100, 200, 400] {
            let live = option(as_of, side, strike, 0.3);
            let zero = option(as_of, side, strike, 0.0);
            let price = live.value(&curves, as_of).expect("live price");
            let intrinsic = zero.value(&curves, as_of).expect("zero volatility");
            assert!(price.amount() + 1e-3 >= intrinsic.amount());
        }
    }
}

#[test]
fn calibration_mean_is_option_type_invariant() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let call = option(as_of, OptionType::Call, 125, 0.35);
    let put = option(as_of, OptionType::Put, 125, 0.35);
    let call_ctx = context_for(&call, &market, as_of);
    let put_ctx = context_for(&put, &market, as_of);
    let call_m = calibrate_lognormal_mean(&call_ctx).expect("call calibration");
    let put_m = calibrate_lognormal_mean(&put_ctx).expect("put calibration");
    assert!((call_m - put_m).abs() < 1e-12);
}

#[test]
fn distressed_calibration_reproduces_the_forward_cash_target() {
    let as_of = date!(2025 - 01 - 01);
    let curves = flat_market(as_of, 0.0, 0.25);
    let mut contract = option(as_of, OptionType::Call, 100, 0.30);
    contract.knockout = true;
    let ctx = context_for(&contract, &curves, as_of);
    assert!(ctx.forward_par_spread > 0.10);
    let mean = calibrate_lognormal_mean(&ctx).expect("interior cash target");
    let value = price_with_calibrated_mean(&ctx, mean, ctx.t_expiry).expect("payer");
    let mut receiver = ctx.clone();
    receiver.option_type = OptionType::Put;
    let put = receiver.price_per_n().expect("receiver");
    assert!((value - put - ctx.clean_forward_pv_per_n()).abs() < 1e-10);
}

#[test]
fn put_call_parity_holds_with_distinct_coupon_and_strike() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for strike in [50, 75, 100, 125, 200, 400] {
        let mut payer = option(as_of, OptionType::Call, strike, 0.30);
        payer.coupon_bp = Some(Decimal::from(100));
        let mut receiver = payer.clone();
        receiver.option_type = OptionType::Put;
        let call = context_for(&payer, &curves, as_of);
        let put = context_for(&receiver, &curves, as_of);
        assert_eq!(call.forward_value(), put.forward_value());
        assert_eq!(
            call.signed_strike_adjustment_per_n(),
            -put.signed_strike_adjustment_per_n()
        );
        let live = payer.value(&curves, as_of).expect("call");
        let live_put = receiver.value(&curves, as_of).expect("put");
        payer
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        receiver
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let zero = payer.value(&curves, as_of).expect("zero volatility call");
        let zero_put = receiver.value(&curves, as_of).expect("zero volatility put");
        assert!(
            ((live.amount() - live_put.amount()) - (zero.amount() - zero_put.amount())).abs()
                < 1e-3
        );
    }
}

#[test]
fn non_knockout_single_name_pays_front_end_protection_only_to_payer() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for side in [OptionType::Call, OptionType::Put] {
        let mut contract = option(as_of, side, 100, 0.30);
        contract.knockout = true;
        let ko = context_for(&contract, &curves, as_of);
        let knockout = contract.value(&curves, as_of).expect("knockout");
        contract.knockout = false;
        let nko = context_for(&contract, &curves, as_of);
        let protected = contract.value(&curves, as_of).expect("non-knockout");
        assert_eq!(ko.front_end_protection, 0.0);
        assert!(nko.front_end_protection > 0.0);
        assert_eq!(ko.forward_value(), nko.forward_value());
        match side {
            OptionType::Call => assert!(protected.amount() > knockout.amount()),
            OptionType::Put => assert_eq!(protected, knockout),
        }
    }
}

#[test]
fn daily_theta_uses_the_instrument_diffusion_clock_through_the_last_day() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    // Keep the last-day option close enough to par for observable time decay.
    let mut contract = option(as_of, OptionType::Call, 118, 0.3);
    for days in [365, 1] {
        contract.expiry = as_of + time::Duration::days(days);
        let actual = contract
            .price_with_metrics(
                &curves,
                as_of,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("registered daily theta");
        let expected = pricer::theta(&contract, &curves, as_of).expect("daily theta");
        assert!(expected < 0.0);
        assert_eq!(actual.metric(MetricId::Theta), Some(expected));
    }
}

#[test]
fn theta_components_retain_the_diffusion_clock_alone_and_with_calendar_carry() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let option = option(as_of, OptionType::Call, 100, 0.30);
    let expected = crate::cds_option::pricer::theta(&option, &market, as_of).expect("CDSO theta");
    assert!(expected.abs() > 1e-6);
    let price = |ids: &[MetricId]| {
        option
            .price_with_metrics(&market, as_of, ids, PricingOptions::default())
            .expect("CDSO metrics")
    };
    let components = [
        (MetricId::ThetaPeriodDays, 1.0),
        (MetricId::ThetaRollDown, expected),
        (MetricId::ThetaCarry, 0.0),
        (MetricId::Theta, expected),
    ];
    let mut ids = vec![MetricId::CarryTotal];
    ids.extend(components.iter().map(|(id, _)| id.clone()));
    let carry_first = price(&ids);
    ids.reverse();
    let theta_first = price(&ids);
    let mut horizons = [MetricId::CarryTotal, MetricId::ThetaPeriodDays];
    for _ in 0..2 {
        assert_eq!(
            price(&horizons).metric(MetricId::ThetaPeriodDays),
            Some(1.0)
        );
        horizons.reverse();
    }
    for (id, value) in components {
        let direct = price(std::slice::from_ref(&id));
        for result in [&direct, &carry_first, &theta_first] {
            assert_eq!(result.metric(id.clone()), Some(value), "{id}");
        }
    }
}

#[test]
fn theta_components_stop_at_cash_expiry() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let mut option = option(as_of, OptionType::Call, 100, 0.30);
    option.expiry = as_of;
    option.exercise_settlement_date = Some(date!(2025 - 01 - 06));
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let ids = [
        MetricId::ThetaCarry,
        MetricId::ThetaRollDown,
        MetricId::ThetaPeriodDays,
        MetricId::Theta,
    ];
    let result = option
        .price_with_metrics(&market, as_of, &ids, PricingOptions::default())
        .expect("cash option at expiry needs no volatility quote");
    let exercised = option.value(&market, as_of).expect("cash exercise");
    assert!(exercised.amount() > 0.0);
    assert_eq!(result.value, exercised);
    for id in ids {
        assert_eq!(result.metric(id), Some(0.0));
    }
}

#[test]
fn theta_components_use_the_calendar_roll_for_a_weekly_request() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let mut option = option(as_of, OptionType::Call, 100, 0.30);
    option.metric_pricing_overrides.theta_period =
        Some(finstack_quant_core::dates::Tenor::weekly());
    let ids = [
        MetricId::ThetaPeriodDays,
        MetricId::ThetaCarry,
        MetricId::ThetaRollDown,
        MetricId::Theta,
    ];
    let result = option
        .price_with_metrics(&market, as_of, &ids, PricingOptions::default())
        .expect("weekly theta");
    let expected = calendar_theta(&option, &market, as_of);
    assert_eq!(result.metric(MetricId::ThetaPeriodDays), Some(7.0));
    assert_eq!(result.metric(MetricId::ThetaCarry), Some(0.0));
    assert_eq!(result.metric(MetricId::ThetaRollDown), Some(expected));
    assert_eq!(result.metric(MetricId::Theta), Some(expected));
}

fn calendar_theta(option: &CdsOption, market: &MarketContext, as_of: Date) -> f64 {
    use finstack_quant_valuations_core::metrics::sensitivities::theta::GenericThetaAny;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;

    let mut context = MetricContext::new(
        Arc::new(option.clone()),
        Arc::new(market.clone()),
        as_of,
        option.value(market, as_of).expect("opening price"),
        MetricContext::default_config(),
    );
    context.set_metric_pricing_overrides(option.get_metric_pricing_overrides().cloned());
    GenericThetaAny
        .calculate(&mut context)
        .expect("calendar theta")
}

#[test]
fn theta_does_not_advance_curves_with_as_of_shift() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let option = option(as_of, OptionType::Call, 100, 0.30);
    let diffusion = pricer::theta(&option, &market, as_of).expect("daily theta");
    let calendar = calendar_theta(&option, &market, as_of);
    assert!((diffusion - calendar).abs() > 0.01 * diffusion.abs().max(calendar.abs()));
}

#[test]
fn index_spread_and_price_strikes_agree_at_par() {
    let as_of = date!(2025 - 01 - 01);
    for rate in [0.03, 0.04] {
        let curves = flat_market(as_of, rate, 0.02);
        for side in [OptionType::Call, OptionType::Put] {
            let mut clean = price_strike_option(as_of, side, 100.0, 0.3);
            clean.strike_index_factor = Some(0.99);
            clean.index_factor = 0.96;
            clean.realized_loss = 0.01;
            let mut spread = clean.clone();
            spread.strike = CdsOptionStrike::Spread(Decimal::new(500, 4));
            let spread_pv = spread.value(&curves, as_of).expect("coupon strike");
            let clean_pv = clean.value(&curves, as_of).expect("par price");
            assert_eq!(spread_pv, clean_pv);
        }
    }
}

#[test]
fn clean_strike_and_confirmed_loss_use_the_model_payment_date() {
    let as_of = date!(2026 - 12 - 16);
    let curves = market(as_of);
    let mut deal = price_strike_option(as_of, OptionType::Call, 103.0, 0.4);
    deal.index_factor = 0.99;
    deal.realized_loss = 0.004;
    let immediate = context_for(&deal, &curves, as_of);
    deal.exercise_settlement_date = Some(deal.expiry + time::Duration::days(5));
    let market = context_for(&deal, &curves, as_of);
    deal.spread_model = Some(CdsOptionSpreadModel::Dated);
    let dated = context_for(&deal, &curves, as_of);

    // CDX carries expiry cash to the later settlement. Dated contracts
    // already specify settlement cash and leave both amounts unchanged.
    assert!(market.df_to_settlement < immediate.df_to_settlement);
    assert_eq!(market.df_to_settlement, dated.df_to_settlement);
    assert!(market.signed_strike_adjustment_per_n() > immediate.signed_strike_adjustment_per_n());
    assert!(market.signed_loss_settlement_per_n() > immediate.signed_loss_settlement_per_n());
    assert_eq!(
        dated.signed_strike_adjustment_per_n(),
        immediate.signed_strike_adjustment_per_n()
    );
    assert_eq!(
        dated.signed_loss_settlement_per_n(),
        immediate.signed_loss_settlement_per_n()
    );
}

#[test]
fn price_strike_matches_the_adjusted_strike_in_the_sp_primer() {
    // The S&P CDS Indices Primer quotes the adjusted strike to four decimals.
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for side in [OptionType::Call, OptionType::Put] {
        let mut direct = price_strike_option(as_of, side, 107.0, 0.35);
        direct.index_factor = 0.99;
        direct.realized_loss = 0.009075;
        let mut adjusted = price_strike_option(as_of, side, 107.9874, 0.35);
        adjusted.index_factor = 0.99;
        adjusted.strike_index_factor = Some(0.99);
        let direct_value = context_for(&direct, &curves, as_of)
            .price_per_n()
            .expect("original strike");
        let adjusted_value = context_for(&adjusted, &curves, as_of)
            .price_per_n()
            .expect("adjusted strike");
        assert!((direct_value - adjusted_value).abs() < 5e-7);

        direct.strike = adjusted.strike;
        let double_counted = context_for(&direct, &curves, as_of)
            .price_per_n()
            .expect("loss counted twice");
        assert!((direct_value - double_counted).abs() > 1e-4);
    }
}

#[test]
fn pre_default_price_strike_adjustment_reverses_for_the_receiver() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    let payer = price_strike_option(as_of, OptionType::Call, 107.0, 0.35);
    let receiver = price_strike_option(as_of, OptionType::Put, 107.0, 0.35);
    let call = context_for(&payer, &curves, as_of);
    let put = context_for(&receiver, &curves, as_of);
    assert!(call.signed_strike_adjustment_per_n() > 0.0);
    assert_eq!(
        call.signed_strike_adjustment_per_n(),
        -put.signed_strike_adjustment_per_n()
    );
    assert_eq!(call.signed_loss_settlement_per_n(), 0.0);
    assert_eq!(put.signed_loss_settlement_per_n(), 0.0);
}

#[test]
fn price_strike_monotonicity_in_strike_and_spread() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    let wider = flat_market(as_of, 0.03, 0.03);
    let price = |side, strike, market: &MarketContext| {
        price_strike_option(as_of, side, strike, 0.4)
            .value(market, as_of)
            .expect("price-struck index")
            .amount()
    };
    let payer = price(OptionType::Call, 103.0, &curves);
    let receiver = price(OptionType::Put, 107.0, &curves);
    assert!(price(OptionType::Call, 107.0, &curves) > payer);
    assert!(price(OptionType::Put, 103.0, &curves) > receiver);
    assert!(price(OptionType::Call, 103.0, &wider) > payer);
    assert!(price(OptionType::Put, 107.0, &wider) < receiver);
}

#[test]
fn price_strike_small_vol_limit_matches_deterministic_payoff() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for side in [OptionType::Call, OptionType::Put] {
        let mut option = price_strike_option(as_of, side, 105.0, 1e-4);
        option.index_factor = 0.99;
        option.realized_loss = 0.004;
        let small = context_for(&option, &curves, as_of)
            .price_per_n()
            .expect("low volatility");
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let zero = context_for(&option, &curves, as_of)
            .price_per_n()
            .expect("deterministic");
        assert!((small - zero).abs() < 1e-6);
    }
}

#[test]
fn exercise_payment_date_changes_the_rebate_and_strike() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    let mut payer = option(as_of, OptionType::Call, 125, 0.3);
    payer.coupon_bp = Some(Decimal::from(100));
    payer.knockout = true;
    payer.underlying_start_date = Some(date!(2025 - 12 - 23));
    let immediate = context_for(&payer, &curves, as_of);
    payer.exercise_settlement_date = Some(payer.expiry + time::Duration::days(5));
    let delayed = context_for(&payer, &curves, as_of);
    assert_eq!(delayed.survival_to_expiry, immediate.survival_to_expiry);
    assert!(delayed.df_to_settlement < immediate.df_to_settlement);
    assert!(delayed.clean_forward_pv_per_n() < immediate.clean_forward_pv_per_n());
    assert!(delayed.signed_strike_adjustment_per_n() < immediate.signed_strike_adjustment_per_n());
}

#[test]
fn valuation_clock_ignores_exercise_settlement_date() {
    let initial = date!(2025 - 01 - 01);
    let later = date!(2025 - 07 - 01);
    let mut option = option(initial, OptionType::Call, 100, 0.3);
    let time = option.time_to_expiry(later).expect("time to expiry");
    option.exercise_settlement_date = Some(option.expiry + time::Duration::days(5));
    assert_eq!(
        option.time_to_expiry(later).expect("delayed settlement"),
        time
    );
    assert_eq!(option.time_to_expiry(option.expiry).expect("expiry"), 0.0);
}

#[test]
fn front_end_protection_window_advances_with_valuation_date() {
    let initial = date!(2025 - 01 - 01);
    let later = date!(2025 - 07 - 01);
    let mut option = price_strike_option(initial, OptionType::Call, 100.0, 0.3);
    let curves = market(initial);
    for model in [None, Some(CdsOptionSpreadModel::Dated)] {
        option.spread_model = model;
        let base = context_for(&option, &curves, initial);
        let rolled = context_for(&option, &curves, later);
        assert!(rolled.front_end_protection > 0.0);
        assert!(rolled.front_end_protection < base.front_end_protection);
        assert!(rolled.survival_to_expiry > base.survival_to_expiry);
    }
}

#[test]
fn index_forward_includes_front_end_protection_until_knockout() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    let mut payer = option(as_of, OptionType::Call, 100, 0.3);
    payer.underlying_is_index = true;
    payer.strike_index_factor = Some(1.0);
    let live = context_for(&payer, &curves, as_of);
    assert!(live.front_end_protection > 0.0);
    assert_eq!(live.exercise_survival_multiplier(), 1.0);
    let market_spread = pricer::forward_spread_bp(&payer, &curves, as_of).expect("market forward");

    payer.knockout = true;
    let knockout = context_for(&payer, &curves, as_of);
    let clean_spread = pricer::forward_spread_bp(&payer, &curves, as_of).expect("clean forward");
    assert_eq!(knockout.front_end_protection, 0.0);
    assert_eq!(
        knockout.exercise_survival_multiplier(),
        knockout.survival_to_expiry
    );
    assert!(market_spread > clean_spread);

    payer.underlying_is_index = false;
    payer.strike_index_factor = None;
    let single_name = context_for(&payer, &curves, as_of);
    assert_eq!(knockout.forward_value(), single_name.forward_value());
    assert_eq!(
        knockout.clean_forward_pv_per_n(),
        single_name.clean_forward_pv_per_n()
    );
}
