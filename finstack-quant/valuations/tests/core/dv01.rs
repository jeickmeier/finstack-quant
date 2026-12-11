//! Unified DV01 over a built-in swap.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, NelsonSiegelModel, OvernightProjection, ParametricCurve,
};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::{Instrument, RatesCurveKind};
use finstack_quant_valuations::metrics::{MetricId, STANDARD_BUCKETS_YEARS};
use finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS;
use time::macros::date;

use finstack_quant_valuations::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};

/// A shared discount and projection ID receives one shock per direction.
#[test]
fn collect_curves_never_duplicates_a_dual_role_curve_id() {
    // The OIS projection uses the discount evaluator for overnight compounding.
    let mut swap = InterestRateSwap::example().expect("valid example swap");
    swap.float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        };
    swap.float_leg.forward_curve_id = swap.fixed_leg.discount_curve_id.clone();

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2024 - 01 - 02))
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.70)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let calc = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined());
    let curves = calc
        .collect_curves(&swap, &market)
        .expect("dual-role curve must still resolve for DV01");

    let mut ids: Vec<&str> = curves.iter().map(|(id, _)| id.as_str()).collect();
    ids.sort_unstable();
    let unique = {
        let mut deduped = ids.clone();
        deduped.dedup();
        deduped
    };
    assert_eq!(
        ids, unique,
        "collect_curves must never emit duplicate curve ids (each physical \
         curve is bumped once per direction): {ids:?}"
    );
    assert_eq!(
        curves.len(),
        1,
        "self-discounting swap has exactly one physical rate curve, got {curves:?}"
    );
}

#[test]
fn seasoned_discount_key_rate_is_anchored_at_valuation() {
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let base = date!(2024 - 01 - 03);
    let valuation = date!(2025 - 01 - 02);
    let payment = date!(2026 - 01 - 02);
    let mut deposit = Deposit::example().expect("deposit");
    deposit.maturity = payment;
    deposit.calendar_id = None;
    let curve = DiscountCurve::builder(deposit.discount_curve_id.clone())
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.93), (3.0, 0.87)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let conditioned = market.condition(valuation).expect("condition at valuation");
    let bump = BumpSpec::triangular_key_rate_bucket_bp(Some(0.5), 1.0, Some(2.0), 1.0);
    let mut seasoned_bumped = market.clone();
    seasoned_bumped
        .apply_curve_bump_in_place(&deposit.discount_curve_id, bump)
        .expect("apply seasoned shock");
    let mut conditioned_bumped = conditioned.clone();
    conditioned_bumped
        .apply_curve_bump_in_place(&deposit.discount_curve_id, bump)
        .expect("apply conditioned shock");
    let pv = |market| {
        deposit
            .value(market, valuation)
            .expect("deposit PV")
            .amount()
    };
    assert!(pv(&seasoned_bumped) > pv(&market));
    assert!(pv(&conditioned_bumped) < pv(&conditioned));

    let result = deposit
        .price_with_metrics(
            &market,
            valuation,
            &[MetricId::BucketedDv01],
            Default::default(),
        )
        .expect("key-rate DV01");
    let key = format!("bucketed_dv01::{}::1y", deposit.discount_curve_id);
    assert!(
        result.measures[key.as_str()] < 0.0,
        "{key} = {}",
        result.measures[key.as_str()]
    );
}

/// Reprice independent, typed market bumps on the specified physical curves.
fn swap_delta(
    swap: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    targets: &[MarketDataTarget],
    shock: impl Fn(f64) -> BumpSpec,
) -> f64 {
    let pv = |bp| {
        let bumps = targets
            .iter()
            .cloned()
            .map(|target| MarketBump::from_target(target, shock(bp)));
        let bumped = market.bump(bumps).expect("apply typed shock");
        swap.value_raw(&bumped, as_of).expect("bumped swap PV")
    };
    (pv(1.0) - pv(-1.0)) / 2.0
}

fn check_registered_swap_risk(
    swap: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    targets: &[MarketDataTarget],
) {
    let metrics = [MetricId::Dv01, MetricId::Pv01, MetricId::BucketedDv01];
    let result = swap
        .price_with_metrics(market, as_of, &metrics, Default::default())
        .expect("price all registered rate sensitivities");
    let check = |key: &str, expected: f64| {
        let actual = result.measures[key];
        assert!(
            (actual - expected).abs() < 1e-5,
            "{key}: {actual} vs {expected} USD/bp"
        );
    };
    check(
        "dv01",
        swap_delta(swap, market, as_of, targets, BumpSpec::parallel_bp),
    );
    let mut parallel_sum = 0.0;
    let mut bucket_sum = 0.0;
    for target in targets {
        let id = target.id();
        let one = std::slice::from_ref(target);
        let parallel = swap_delta(swap, market, as_of, one, BumpSpec::parallel_bp);
        assert!(parallel.abs() > 1.0, "fixture must expose {id} risk");
        check(&format!("pv01::{id}"), parallel);
        parallel_sum += parallel;

        for (i, &years) in STANDARD_BUCKETS_YEARS.iter().enumerate() {
            let label = STANDARD_BUCKET_LABELS[i];
            let bucket = swap_delta(swap, market, as_of, one, |bp| {
                BumpSpec::triangular_key_rate_bucket_bp(
                    STANDARD_BUCKETS_YEARS[..i].last().copied(),
                    years,
                    STANDARD_BUCKETS_YEARS.get(i + 1).copied(),
                    bp,
                )
            });
            check(&format!("bucketed_dv01::{id}::{label}"), bucket);
            bucket_sum += bucket;
        }
    }
    check("pv01", parallel_sum);
    check("bucketed_dv01", bucket_sum);
    for (prefix, count) in [
        ("pv01::", targets.len()),
        (
            "bucketed_dv01::",
            targets.len() * STANDARD_BUCKETS_YEARS.len(),
        ),
    ] {
        assert_eq!(
            result
                .measures
                .keys()
                .filter(|key| key.as_str().starts_with(prefix))
                .count(),
            count
        );
    }
}

#[test]
fn irs_rate_risk_named_overnight_projection_uses_its_source() {
    let base = date!(2023 - 12 - 15);
    let as_of = date!(2023 - 12 - 20);
    let mut swap = InterestRateSwap::example().expect("swap");
    swap.float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        };
    swap.float_leg.index_id = "USD-SOFR-OIS".into();
    swap.float_leg.forward_curve_id = "SOFR-PROJECTION".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("sofr".into());

    let source = swap.fixed_leg.discount_curve_id.clone();
    let discount =
        DiscountCurve::flat(source.as_str(), base, 0.035, DayCount::Act365F).expect("discount");
    let market = MarketContext::new().insert(discount).expect("market");
    let mut state = MarketContextState::try_from(&market).expect("snapshot");
    state.overnight_projections.insert(
        source.clone(),
        OvernightProjection {
            index_id: swap.float_leg.index_id.clone(),
            projection_curve_id: swap.float_leg.forward_curve_id.clone(),
        },
    );
    let market = MarketContext::try_from(state)
        .expect("restore named projection")
        .condition(as_of)
        .expect("condition linked curves");
    let forward_only = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_forward_only());
    assert_eq!(
        forward_only
            .collect_curves(&swap, &market)
            .expect("resolve forward role"),
        [(source.clone(), RatesCurveKind::Discount)]
    );
    let overnight = MarketDataTarget::DiscountCurve(source);
    check_registered_swap_risk(&swap, &market, as_of, std::slice::from_ref(&overnight));

    // With separate collateral the overnight source contributes only through projection.
    let collateral =
        DiscountCurve::flat("USD-COLLATERAL", as_of, 0.04, DayCount::Act365F).expect("collateral");
    swap.fixed_leg.discount_curve_id = collateral.id().clone();
    swap.float_leg.discount_curve_id = collateral.id().clone();
    let cash = MarketDataTarget::DiscountCurve(collateral.id().clone());
    let market = market
        .insert(collateral)
        .expect("separate collateral market");
    check_registered_swap_risk(&swap, &market, as_of, &[cash, overnight]);
}

#[test]
fn irs_rate_risk_ns_and_nss_discount_curves_reprice_all_registered_metrics() {
    let as_of = date!(2023 - 12 - 20);
    let swap = InterestRateSwap::example().expect("swap");
    for model in [
        NelsonSiegelModel::ns(0.04, -0.012, 0.006, 2.0).expect("NS parameters"),
        NelsonSiegelModel::nss(0.04, -0.014, 0.006, 0.01, 2.0, 5.0).expect("NSS parameters"),
    ] {
        let discount = ParametricCurve::builder(swap.fixed_leg.discount_curve_id.clone())
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("analytic discount");
        let forward = ForwardCurve::flat(
            swap.float_leg.forward_curve_id.clone(),
            as_of,
            0.045,
            DayCount::Act365F,
        )
        .expect("independent projection");
        let cash = MarketDataTarget::ParametricCurve(discount.id().clone());
        let term = MarketDataTarget::ForwardCurve(forward.id().clone());
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(forward)
            .expect("forward");
        check_registered_swap_risk(&swap, &market, as_of, &[cash, term]);
    }
}
