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
    // Negative cases for the calibration boundary itself. Neither an
    // out-of-support nor a nonfinite trial forward may reach the solver.
    for invalid in [-1.0, 1.0, f64::NAN, f64::INFINITY] {
        ctx.forward_par_spread = invalid;
        let error = calibrate_lognormal_mean(&ctx).expect_err("invalid spread");
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(reason)
                if reason.contains("outside CDS spread-state support")),
            "spread {invalid}"
        );
    }

    let curves = flat_market(as_of, 0.03, 0.0);
    let mut ctx = context_for(&contract, &curves, as_of);
    assert_eq!(calibrate_lognormal_mean(&ctx).expect("lower endpoint"), 0.0);
    let pv = ctx.price_per_n().expect("lower endpoint");
    // Risk-free discounted 100 bp annuity, including step-in rebate.
    assert!((pv - 0.036_969_184_431_675_406).abs() < 1e-12);
    let mut zero = option(as_of, OptionType::Put, 100, 0.0);
    zero.knockout = true;
    let deterministic = context_for(&zero, &curves, as_of)
        .price_per_n()
        .expect("deterministic price");
    assert!((deterministic - 0.036_969_184_431_675_406).abs() < 1e-12);

    // With positive rates, even immediate default cannot pay undiscounted LGD.
    ctx.coupon = 0.0;
    ctx.forward_par_spread = 0.6;
    let error = ctx.price_per_n().expect_err("unattainable upper endpoint");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(reason)
            if reason.contains("outside CDS spread-state support"))
    );
}

#[test]
fn dated_state_reprices_the_delivered_legs_at_their_par_quote() {
    let as_of = date!(2025 - 01 - 01);
    let contract = option(as_of, OptionType::Call, 100, 0.30);
    // Independent daily survival-weighted cashflows on a QuantLib 1.43
    // Federal Reserve calendar. Continuous discount and hazard rates, ACT/365F,
    // ACT/360 premium, three business days to settle defaults. Values per unit
    // notional. Tolerances cover the inversion of the par-spread equation.
    for (rate, safe) in [
        (-0.02, 4.235984748815038),
        (0., 4.058333333333333),
        (0.05, 3.654572071905901),
    ] {
        let ctx = context_for(&contract, &flat_market(as_of, rate, 0.02), as_of);
        for spread in [0.0, 1e-18] {
            assert!((ctx.state_annuity(spread).expect("risk-free limit") - safe).abs() < 1e-12);
        }
        assert_eq!(ctx.swap_value_per_n(0.01).expect("par mark"), 0.0);
    }
    for (rate, intensity, spread, annuity, value) in [
        (
            -0.02,
            1e-6,
            5.904242147162215e-7,
            4.235976157898908,
            -0.0423572605560925,
        ),
        (
            -0.02,
            0.02,
            0.011808487055883266,
            4.068690317999784,
            0.007358173774500182,
        ),
        (
            -0.02,
            0.4,
            0.23617104694540858,
            2.090493635996926,
            0.4728091342861387,
        ),
        (
            -0.02,
            5.0,
            2.9525354708255485,
            0.20408291596877218,
            0.6005212192276219,
        ),
        (
            -0.02,
            1000.0,
            585.9755415007519,
            0.001024270229289543,
            0.6001870595487463,
        ),
        (
            0.,
            1e-6,
            5.91780821917808e-7,
            4.058325211118143,
            -0.04058085047215239,
        ),
        (
            0.,
            0.02,
            0.011835616438356164,
            3.9001382486107965,
            0.007159157881011596,
        ),
        (
            0.,
            0.4,
            0.2367123287671233,
            2.0235311479445657,
            0.4587594588833228,
        ),
        (
            0.,
            5.0,
            2.958904109589041,
            0.202777777365508,
            0.5979722210064782,
        ),
        (
            0.,
            1000.0,
            591.7808219178092,
            0.001013888888888887,
            0.5999898611111111,
        ),
        (
            0.05,
            1e-6,
            5.951984208498579e-7,
            3.654565001698733,
            -0.03654347482566943,
        ),
        (
            0.05,
            0.02,
            0.011903960774014065,
            3.516805011000142,
            0.0066958587908003755,
        ),
        (
            0.05,
            0.4,
            0.23807568185268163,
            1.8691549649857844,
            0.426308793127458,
        ),
        (
            0.05,
            5.0,
            2.9749281926656828,
            0.1995624018771892,
            0.5916881915217573,
        ),
        (
            0.05,
            1000.0,
            606.8189131227916,
            0.0009879504661470008,
            0.5994971485818169,
        ),
    ] {
        let ctx = context_for(&contract, &flat_market(as_of, rate, 0.02), as_of);
        let projected = context_for(&contract, &flat_market(as_of, rate, intensity), as_of);
        assert!((projected.bootstrapped_l_at_expiry - annuity).abs() < 1e-11);
        assert!((projected.forward_value() - value).abs() < 1e-11);
        assert!((ctx.state_annuity(spread).expect("par state") - annuity).abs() < 1e-11);
        assert!((ctx.swap_value_per_n(spread).expect("dated mark") - value).abs() < 1e-11);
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
    // Independent 58-point spread quadrature at -2% discount and 30% vol.
    let target = 218_656.599_048_781_85;
    let price = contract.value(&curves, as_of).expect("price").amount();
    assert!((price - target).abs() < 1e-6);
    for guess in [None, Some(4.0)] {
        let iv = contract
            .implied_vol(
                &curves,
                as_of,
                Money::new(target, Currency::USD).expect("premium"),
                Money::new(0.01, Currency::USD).expect("one cent"),
                guess,
            )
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
    // A 39.97 price strike represents 60.03 points paid by the payer.
    let boundary = 0.6003;
    assert!((ctx.signed_strike_adjustment_per_n() - (-0.6003)).abs() < 1e-14);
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
    // Flat intensity 100, 60% LGD. Integrate immediate default payment
    // at 3% discount or pay the same default loss at the one-year expiry.
    assert!((at_settlement - 0.582_267_320_129_104_9).abs() < 1e-13);
    assert!((at_default - 0.599_820_053_983_804_9).abs() < 1e-13);
    let undiscounted = flat_market(as_of, 0.0, 100.0);
    for model in [None, Some(CdsOptionSpreadModel::Dated)] {
        contract.spread_model = model;
        let ctx = context_for(&contract, &undiscounted, as_of);
        assert!((ctx.price_per_n().expect("undiscounted loss") - 0.6).abs() < 1e-13);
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
    assert!((base_ctx.front_end_protection - 0.012061406555222772).abs() < 1e-13);
    assert!((bumped_ctx.front_end_protection - 0.012121112572773304).abs() < 1e-13);
}

#[test]
fn zero_vol_limit_matches_deterministic_payoff() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    let zero = option(as_of, OptionType::Call, 100, 0.0);
    let small = option(as_of, OptionType::Call, 100, 1e-6);
    let base = zero.value(&curves, as_of).expect("deterministic");
    let actual = small.value(&curves, as_of).expect("low volatility");
    assert!((base.amount() - 180_698.566_564_799_8).abs() < 1e-6);
    assert!((actual.amount() - 180_698.566_564_799_8).abs() < 1e-6);
}

#[test]
fn intrinsic_lower_bound_holds() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    // Independent 58-node spread quadrature and deterministic exercise, USD.
    for (strike, call, put, call_zero, put_zero) in [
        (
            50,
            355006.16837040836,
            45.0159715024638,
            354961.1523989059,
            0.0,
        ),
        (
            100,
            200582.27566043288,
            19883.709095633043,
            180698.5665647998,
            0.0,
        ),
        (
            200,
            117933.46732375988,
            285760.0724271722,
            115296.65428676529,
            283123.2593901776,
        ),
        (
            400,
            115297.88969101052,
            980174.8381308471,
            115296.65428676529,
            980173.6027266019,
        ),
    ] {
        for (side, live, zero) in [
            (OptionType::Call, call, call_zero),
            (OptionType::Put, put, put_zero),
        ] {
            for (sigma, expected) in [(0.3, live), (0.0, zero)] {
                let price = option(as_of, side, strike, sigma)
                    .value(&curves, as_of)
                    .expect("CDS option");
                assert!((price.amount() - expected).abs() < 1e-6);
            }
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
    assert!((call_m - 0.011936344542505382).abs() < 1e-12);
    assert!((put_m - 0.011936344542505382).abs() < 1e-12);
}

#[test]
fn distressed_calibration_reproduces_the_forward_cash_target() {
    let as_of = date!(2025 - 01 - 01);
    let curves = flat_market(as_of, 0.0, 0.25);
    for (side, expected) in [
        (OptionType::Call, 0.2755220001505086),
        (OptionType::Put, 0.0),
    ] {
        let mut contract = option(as_of, side, 100, 0.30);
        contract.knockout = true;
        let ctx = context_for(&contract, &curves, as_of);
        assert!((ctx.forward_par_spread - 0.14794520547945203).abs() < 1e-12);
        assert!((ctx.clean_forward_pv_per_n() - 0.2755220001505087).abs() < 1e-12);
        let mean = calibrate_lognormal_mean(&ctx).expect("interior cash target");
        assert!((mean - 0.15477084394872795).abs() < 1e-12);
        let calibrated =
            price_with_calibrated_mean(&ctx, mean, ctx.t_expiry).expect("calibrated price");
        assert!((calibrated - expected).abs() < 1e-10);
        assert!((ctx.price_per_n().expect("price") - expected).abs() < 1e-10);
    }
}

#[test]
fn put_call_parity_holds_with_distinct_coupon_and_strike() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    // Strike conversion uses the dated annuity at the strike spread.
    // Each side and volatility has its own offline quadrature reference.
    for (strike, payer_adjustment, receiver_adjustment, call, put, call_zero, put_zero) in [
        (
            50,
            0.018736447788577696,
            -0.018736447788577696,
            358970.9354437125,
            45.76440774832736,
            358925.17103596416,
            0.0,
        ),
        (
            75,
            0.009291737544399282,
            -0.009291737544399282,
            271751.5247838581,
            2667.2166493521654,
            269084.3081345059,
            0.0,
        ),
        (
            100,
            0.0,
            0.0,
            200582.27566043288,
            19883.709095633043,
            180698.5665647998,
            0.0,
        ),
        (
            125,
            -0.009141281059971338,
            0.009141281059971338,
            155390.74572178454,
            61646.73437574283,
            115296.65428676529,
            21552.642940723603,
        ),
        (
            200,
            -0.03568692688962123,
            0.03568692688962123,
            117848.7524650508,
            276614.7351743856,
            115296.65428676529,
            274062.6369961001,
        ),
        (
            400,
            -0.10044454229639882,
            0.10044454229639882,
            115297.77404781817,
            890057.2491114292,
            115296.65428676529,
            890056.1293503763,
        ),
    ] {
        for (side, adjustment, live, zero) in [
            (OptionType::Call, payer_adjustment, call, call_zero),
            (OptionType::Put, receiver_adjustment, put, put_zero),
        ] {
            for (sigma, expected) in [(0.3, live), (0.0, zero)] {
                let mut contract = option(as_of, side, strike, sigma);
                contract.coupon_bp = Some(Decimal::from(100));
                let ctx = context_for(&contract, &curves, as_of);
                assert!((ctx.forward_value() - 0.00687551400256179).abs() < 1e-12);
                assert!((ctx.signed_strike_adjustment_per_n() - adjustment).abs() < 1e-12);
                let price = contract.value(&curves, as_of).expect("CDS option");
                assert!(
                    (price.amount() - expected).abs() < 1e-6,
                    "{strike}: {side:?} {sigma} got {price:?}"
                );
            }
        }
    }
}

#[test]
fn non_knockout_single_name_pays_front_end_protection_only_to_payer() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for (side, knockout, loss, expected) in [
        (OptionType::Call, true, 0.0, 85285.62137366757),
        (
            OptionType::Call,
            false,
            0.011880796015946849,
            200582.27566043288,
        ),
        (OptionType::Put, true, 0.0, 19883.709095633043),
        (
            OptionType::Put,
            false,
            0.011880796015946849,
            19883.709095633043,
        ),
    ] {
        let mut contract = option(as_of, side, 100, 0.30);
        contract.knockout = knockout;
        let ctx = context_for(&contract, &curves, as_of);
        assert!((ctx.front_end_protection - loss).abs() < 1e-13);
        assert!((ctx.forward_value() - 0.00687551400256179).abs() < 1e-12);
        let price = contract.value(&curves, as_of).expect("CDS option");
        assert!((price.amount() - expected).abs() < 1e-6);
    }
}

// Independent NumPy 58-node Gauss-Legendre integration of the single-name
// spread distribution, fitting cash value separately at each variance.
// 3% continuous discount, 2% flat hazard, 40% recovery, 30% volatility.
// QuantLib 1.43 Federal Reserve calendar for quarterly payments and T+3
// default settlement. USD tolerance allows for integration and fit error.
const DIFFUSION_THETA: f64 = -51.966_704_902_006_31;
const THETA_TOLERANCE: f64 = 1e-6;

#[test]
fn daily_theta_uses_the_instrument_diffusion_clock_through_the_last_day() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    // Keep the last-day option close enough to par for observable time decay.
    // The underlying accrues from the 2024-12-20 roll (standard spot start).
    let mut contract = option(as_of, OptionType::Call, 118, 0.3);
    for (expiry, expected) in [
        (date!(2026 - 01 - 01), -66.549_906_190_950_42),
        (date!(2025 - 01 - 02), -1_878.505_340_855_131_6),
    ] {
        contract.expiry = expiry;
        let actual = contract
            .price_with_metrics(
                &curves,
                as_of,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("registered daily theta");
        let daily = pricer::theta(&contract, &curves, as_of)
            .expect("daily theta")
            .value;
        assert!((daily - expected).abs() < THETA_TOLERANCE);
        assert!(
            (actual.metric(MetricId::Theta).expect("theta") - expected).abs() < THETA_TOLERANCE
        );
    }
}

#[test]
fn theta_components_retain_the_diffusion_clock_alone_and_with_calendar_carry() {
    let as_of = date!(2025 - 01 - 01);
    let market = market(as_of);
    let option = option(as_of, OptionType::Call, 100, 0.30);
    let price = |ids: &[MetricId]| {
        option
            .price_with_metrics(&market, as_of, ids, PricingOptions::default())
            .expect("CDSO metrics")
    };
    let components = [
        (MetricId::ThetaPeriodDays, 1.0, 0.0),
        (MetricId::ThetaRollDown, DIFFUSION_THETA, THETA_TOLERANCE),
        (MetricId::ThetaCarry, 0.0, 0.0),
        (MetricId::Theta, DIFFUSION_THETA, THETA_TOLERANCE),
    ];
    let mut ids = vec![MetricId::CarryTotal];
    ids.extend(components.iter().map(|(id, _, _)| id.clone()));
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
    for (id, value, tolerance) in components {
        let direct = price(std::slice::from_ref(&id));
        for result in [&direct, &carry_first, &theta_first] {
            let actual = result.metric(id.clone()).expect("theta component");
            assert!((actual - value).abs() <= tolerance, "{id}: {actual}");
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
    // January 6 holder entitlement computed independently with 60-digit
    // Decimal arithmetic and QuantLib 1.44.1 Federal Reserve dates. Closed
    // daily exponential default and accrued-premium moments at 2% intensity,
    // 3% ACT/365F discount, 40% recovery, three business days to payment,
    // 100 bp ACT/360 coupons from the Dec 20 roll and the step-in rebate.
    option.outcome = Some(crate::cds_option::CdsOptionOutcome::Cash {
        amount: Money::new(83_926.095_742_867_66, Currency::USD).expect("confirmed cash"),
    });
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
    // Deterministic exercise, including the January 6 accrued-premium rebate
    // on an underlying accruing from the 2024-12-20 roll.
    assert!((exercised.amount() - 83_891.612_652_586_8).abs() < THETA_TOLERANCE);
    assert!((result.value.amount() - 83_891.612_652_586_8).abs() < THETA_TOLERANCE);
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
    let expected = -2_407.813_299_199_479;
    assert_eq!(result.metric(MetricId::ThetaPeriodDays), Some(7.0));
    assert_eq!(result.metric(MetricId::ThetaCarry), Some(0.0));
    assert!((calendar_theta(&option, &market, as_of) - expected).abs() < THETA_TOLERANCE);
    assert!(
        (result.metric(MetricId::ThetaRollDown).expect("roll") - expected).abs() < THETA_TOLERANCE
    );
    assert!((result.metric(MetricId::Theta).expect("theta") - expected).abs() < THETA_TOLERANCE);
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
    let diffusion = pricer::theta(&option, &market, as_of)
        .expect("daily theta")
        .value;
    let calendar = calendar_theta(&option, &market, as_of);
    assert!((diffusion - DIFFUSION_THETA).abs() < THETA_TOLERANCE);
    assert!((calendar - (-343.580_470_755_463_47)).abs() < THETA_TOLERANCE);
}

// The CDX references use independent 96-node NumPy quadrature with
// a separate root solve for the spread location and each exercise boundary.
// Cash calculations use the same contractual dates as the dated reference
// above. CDX spreads use a 360-day clock and default payments at default.
// Allow 1e-6 USD per $10m, or 1e-12 in unit-notional price and discount.
#[test]
fn index_spread_and_price_strikes_agree_at_par() {
    let as_of = date!(2025 - 01 - 01);
    for (rate, side, expected) in [
        (0.03, OptionType::Call, 8.969_109_909_404_224),
        (0.03, OptionType::Put, 1_066_044.058_115_796_2),
        (0.04, OptionType::Call, 9.978_586_599_080_806),
        (0.04, OptionType::Put, 1_028_685.172_109_787),
    ] {
        let curves = flat_market(as_of, rate, 0.02);
        let mut clean = price_strike_option(as_of, side, 100.0, 0.3);
        clean.strike_index_factor = Some(0.99);
        clean.index_factor = 0.96;
        clean.realized_loss = 0.01;
        let mut spread = clean.clone();
        spread.strike = CdsOptionStrike::Spread(Decimal::new(500, 4));
        let spread_pv = spread.value(&curves, as_of).expect("coupon strike");
        let clean_pv = clean.value(&curves, as_of).expect("par price");
        assert!((spread_pv.amount() - expected).abs() < 1e-6);
        assert!((clean_pv.amount() - expected).abs() < 1e-6);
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
    deal.exercise_settlement_date = Some(date!(2027 - 12 - 21));
    let market = context_for(&deal, &curves, as_of);
    deal.spread_model = Some(CdsOptionSpreadModel::Dated);
    let dated = context_for(&deal, &curves, as_of);

    // CDX carries expiry cash to the later settlement. Dated contracts
    // already specify settlement cash and leave both amounts unchanged.
    for (ctx, discount, strike, loss) in [
        (
            immediate,
            0.9704455335485082,
            0.030303030303030304,
            0.00404040404040404,
        ),
        (
            market,
            0.970046802252243,
            0.03031548616240269,
            0.004042064821653692,
        ),
        (
            dated,
            0.970046802252243,
            0.030303030303030304,
            0.00404040404040404,
        ),
    ] {
        assert!((ctx.df_to_settlement - discount).abs() < 1e-12);
        assert!((ctx.signed_strike_adjustment_per_n() - strike).abs() < 1e-12);
        assert!((ctx.signed_loss_settlement_per_n() - loss).abs() < 1e-12);
    }
}

#[test]
fn price_strike_matches_the_adjusted_strike_in_the_sp_primer() {
    // The S&P CDS Indices Primer quotes the adjusted strike to four decimals.
    // Independently price the published and original terms and the adverse
    // case of applying realized loss to an already adjusted strike.
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for (strike, factor, loss, call, put) in [
        (
            107.0,
            1.0,
            0.009075,
            0.0006597879085109154,
            0.04386439546161252,
        ),
        (
            107.9874,
            0.99,
            0.0,
            0.0006597985319313827,
            0.04386415376919434,
        ),
        (
            107.9874,
            1.0,
            0.009075,
            0.0012078651898514681,
            0.03483029354469514,
        ),
    ] {
        for (side, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
            let mut option = price_strike_option(as_of, side, strike, 0.35);
            option.index_factor = 0.99;
            option.strike_index_factor = Some(factor);
            option.realized_loss = loss;
            let price = context_for(&option, &curves, as_of)
                .price_per_n()
                .expect("price strike");
            assert!((price - expected).abs() < 1e-12);
        }
    }
}

#[test]
fn pre_default_price_strike_adjustment_reverses_for_the_receiver() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for (side, expected) in [(OptionType::Call, 0.07), (OptionType::Put, -0.07)] {
        let option = price_strike_option(as_of, side, 107.0, 0.35);
        let ctx = context_for(&option, &curves, as_of);
        assert!((ctx.signed_strike_adjustment_per_n() - expected).abs() < 1e-14);
        assert_eq!(ctx.signed_loss_settlement_per_n(), 0.0);
    }
}

#[test]
fn price_strike_monotonicity_in_strike_and_spread() {
    let as_of = date!(2025 - 01 - 01);
    for (hazard, strike, call, put) in [
        (0.02, 103.0, 951.2262556642729, 921358.86031688),
        (0.02, 107.0, 7211.351428763308, 539440.772070575),
        (0.03, 103.0, 15612.7046073849, 638982.5767484496),
        (0.03, 107.0, 63780.92299789108, 298972.58171955094),
    ] {
        let curves = flat_market(as_of, 0.03, hazard);
        for (side, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
            let price = price_strike_option(as_of, side, strike, 0.4)
                .value(&curves, as_of)
                .expect("price-struck index");
            assert!((price.amount() - expected).abs() < 1e-6);
        }
    }
}

#[test]
fn price_strike_small_vol_limit_matches_deterministic_payoff() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for (side, expected) in [
        (OptionType::Call, 0.0),
        (OptionType::Put, 0.06753852930682917),
    ] {
        for sigma in [0.0, 1e-4] {
            let mut option = price_strike_option(as_of, side, 105.0, sigma);
            option.index_factor = 0.99;
            option.realized_loss = 0.004;
            let price = context_for(&option, &curves, as_of)
                .price_per_n()
                .expect("small volatility");
            assert!((price - expected).abs() < 1e-12);
        }
    }
}

#[test]
fn exercise_payment_date_changes_the_rebate_and_strike() {
    let as_of = date!(2025 - 01 - 01);
    let curves = market(as_of);
    for (settlement, discount, clean, strike) in [
        (
            None,
            0.9704455335485082,
            0.006540022690313298,
            -0.009141323547871956,
        ),
        (
            Some(date!(2026 - 01 - 06)),
            0.970046802252243,
            0.006539914124788965,
            -0.00914510841127764,
        ),
    ] {
        let mut payer = option(as_of, OptionType::Call, 125, 0.3);
        payer.coupon_bp = Some(Decimal::from(100));
        payer.knockout = true;
        payer.underlying_start_date = Some(date!(2025 - 12 - 23));
        payer.exercise_settlement_date = settlement;
        let ctx = context_for(&payer, &curves, as_of);
        assert!((ctx.survival_to_expiry - 0.9801986733067553).abs() < 1e-12);
        assert!((ctx.df_to_settlement - discount).abs() < 1e-12);
        assert!((ctx.clean_forward_pv_per_n() - clean).abs() < 1e-12);
        assert!((ctx.signed_strike_adjustment_per_n() - strike).abs() < 1e-12);
    }
}

#[test]
fn valuation_clock_ignores_exercise_settlement_date() {
    let initial = date!(2025 - 01 - 01);
    let later = date!(2025 - 07 - 01);
    let mut option = option(initial, OptionType::Call, 100, 0.3);
    for settlement in [None, Some(date!(2026 - 01 - 06))] {
        option.exercise_settlement_date = settlement;
        let time = option.time_to_expiry(later).expect("time to expiry");
        // 184 ACT/365F days to expiry.
        assert!((time - 0.5041095890410959).abs() < 1e-14);
        assert_eq!(option.time_to_expiry(option.expiry).expect("expiry"), 0.0);
    }
}

#[test]
fn front_end_protection_window_advances_with_valuation_date() {
    let initial = date!(2025 - 01 - 01);
    let later = date!(2025 - 07 - 01);
    let mut option = price_strike_option(initial, OptionType::Call, 100.0, 0.3);
    let curves = market(initial);
    for (model, expected_open, expected_later) in [
        (None, 0.012061406555222772, 0.006064742429356867),
        (
            Some(CdsOptionSpreadModel::Dated),
            0.011880796015946849,
            0.006018922119435932,
        ),
    ] {
        option.spread_model = model;
        let base = context_for(&option, &curves, initial);
        let rolled = context_for(&option, &curves, later);
        assert!((base.front_end_protection - expected_open).abs() < 1e-12);
        assert!((rolled.front_end_protection - expected_later).abs() < 1e-12);
        assert!((base.survival_to_expiry - 0.9801986733067553).abs() < 1e-12);
        assert!((rolled.survival_to_expiry - 0.9899684631342734).abs() < 1e-12);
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
    assert!((live.front_end_protection - 0.012061406555222772).abs() < 1e-12);
    assert_eq!(live.exercise_survival_multiplier(), 1.0);
    let market_spread = pricer::forward_spread_bp(&payer, &curves, as_of).expect("market forward");
    assert!((market_spread - 152.39043788488252).abs() < 1e-9);

    payer.knockout = true;
    let knockout = context_for(&payer, &curves, as_of);
    let clean_spread = pricer::forward_spread_bp(&payer, &curves, as_of).expect("clean forward");
    assert_eq!(knockout.front_end_protection, 0.0);
    assert!((knockout.exercise_survival_multiplier() - 0.9801986733067553).abs() < 1e-12);
    assert!((clean_spread - 118.76533392552078).abs() < 1e-9);

    payer.underlying_is_index = false;
    payer.strike_index_factor = None;
    let single_name = context_for(&payer, &curves, as_of);
    for ctx in [knockout, single_name] {
        assert!((ctx.forward_value() - 0.00687551400256179).abs() < 1e-12);
        assert!((ctx.clean_forward_pv_per_n() - 0.006540191227803453).abs() < 1e-12);
    }
}

#[test]
fn dated_log_hazard_fast_path_returns_some_and_rejects_increasing_df() {
    let as_of = date!(2025 - 01 - 01);
    let pos_market = flat_market(as_of, 0.03, 0.02);
    let mut payer_ref = None;
    for side in [OptionType::Call, OptionType::Put] {
        let mut contract = option(as_of, side, 100, 0.30);
        contract.spread_model = Some(CdsOptionSpreadModel::Dated);
        contract.knockout = true;
        let ctx = context_for(&contract, &pos_market, as_of);
        let fast = super::engine::try_dated_price_in_log_hazard(&ctx)
            .expect("log-hazard evaluation")
            .expect("dated non-increasing DF option must use log-hazard fast path")
            .value;
        let standard = ctx.price_per_n().expect("standard dated price");
        assert!(
            (fast - standard).abs() < 1e-9,
            "{side:?}: fast={fast} != standard={standard}"
        );
        if matches!(side, OptionType::Call) {
            payer_ref = Some(fast);
        }
    }
    assert!(payer_ref.expect("payer") > 0.0);

    // Negative rate produces increasing discount factors; fast path must decline.
    let neg_market = flat_market(as_of, -0.02, 0.02);
    let mut neg_contract = option(as_of, OptionType::Call, 100, 0.30);
    neg_contract.spread_model = Some(CdsOptionSpreadModel::Dated);
    neg_contract.knockout = true;
    let neg_ctx = context_for(&neg_contract, &neg_market, as_of);
    assert!(
        super::engine::try_dated_price_in_log_hazard(&neg_ctx)
            .expect("log-hazard check")
            .is_none(),
        "increasing discount factor curve must decline log-hazard fast path"
    );
}

#[test]
fn inversion_requires_currency_and_stochastic_support() -> finstack_quant_core::Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let mut contract = option(as_of, OptionType::Call, 100, 0.30);
    contract
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let curves = flat_market(as_of, 0.0, 0.0);
    let usd = Money::new(0.0, Currency::USD)?;
    let cent = Money::new(0.01, Currency::USD)?;
    let eur = Money::new(0.01, Currency::EUR)?;
    for (premium, tolerance) in [(eur, cent), (usd, eur), (usd, usd)] {
        assert!(
            contract
                .implied_vol(&curves, as_of, premium, tolerance, None)
                .is_err()
        );
    }
    // No default intensity, no front-end loss, and a positive payer strike.
    // A zero premium holds at every volatility, so zero is not an IV estimate.
    let error = contract
        .implied_vol(&curves, as_of, usd, cent, None)
        .expect_err("flat premium");
    assert!(error.to_string().contains("not identifiable"), "{error}");
    Ok(())
}

#[test]
fn depleted_index_values_confirmed_loss_and_fixed_strike_without_live_inputs()
-> finstack_quant_core::Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let curves = MarketContext::new().insert(DiscountCurve::flat(
        "USD-OIS",
        as_of,
        0.0,
        DayCount::Act365F,
    )?)?;
    // On USD 10m, 20% confirmed unpaid loss less 10 price points on
    // 80% strike notional gives USD 1.2m at zero rates. Rounding budget 1e-8 USD.
    for (side, expected) in [(OptionType::Call, 1_200_000.0), (OptionType::Put, 0.0)] {
        let mut contract = price_strike_option(as_of, side, 90.0, 0.3);
        contract
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = None;
        contract.strike_index_factor = Some(0.8);
        contract.index_factor = 0.0;
        contract.realized_loss = 0.2;
        for model in [CdsOptionSpreadModel::Dated, CdsOptionSpreadModel::CdxMarket] {
            contract.spread_model = Some(model);
            let pv = contract.value(&curves, as_of)?;
            assert!((pv.amount() - expected).abs() < 1e-8);
            let error = contract
                .implied_vol(&curves, as_of, pv, Money::new(0.01, Currency::USD)?, None)
                .expect_err("no live underlying");
            assert!(error.to_string().contains("not identifiable"), "{error}");
        }
    }
    Ok(())
}

#[test]
fn registered_option_reports_ambiguous_sign_for_zero_intensity_payer() {
    let as_of = date!(2025 - 01 - 01);
    let curves = flat_market(as_of, 0.0, 0.0);
    let contract = option(as_of, OptionType::Call, 100, 0.30);
    // With zero default probability the positive payer hurdle cannot be
    // crossed for either volatility or time endpoint. The finite pricing
    // allowances still straddle zero and cannot resolve a direction.
    let result = contract
        .price_with_metrics(
            &curves,
            as_of,
            &[MetricId::Theta, MetricId::Vega],
            PricingOptions::default(),
        )
        .expect("zero intensity risks");
    let measures = result.get_measures();
    for key in ["theta", "vega"] {
        assert_eq!(measures[key], 0.0);
        let absolute = MetricId::composite(
            &MetricId::custom("cds_option_allowance"),
            &["absolute", key],
        );
        let unresolved = MetricId::composite(
            &MetricId::custom("cds_option_allowance"),
            &["unresolved", key],
        );
        assert!(measures[&absolute] > 0.0);
        assert_eq!(measures[&unresolved], 1.0);
    }
}
