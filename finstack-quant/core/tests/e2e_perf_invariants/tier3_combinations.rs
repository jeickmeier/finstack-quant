//! Tier 3: Pairwise cross-feature combination tests sharing state and data flow.
//!
//! 18 tests combining FA1–FA8 pairs through public `finstack_quant_core` APIs only.

use std::sync::Arc;

use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_core::cashflow::{npv, xirr};
use finstack_quant_core::contract::{LoadLimits, check_json_limits, parse_json_value};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, DayCount, DayCountContext, DayCountContextState, GridMode, PeriodPlan,
    Schedule, ScheduleSpec, StubKind, Tenor, VolatilityClock, build_periods, calendar_by_id_strict,
};
use finstack_quant_core::expr::{BinOp, CompiledExpr, Expr, Function, SimpleContext};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::hierarchy::{
    HierarchyTarget, MarketDataHierarchy, TagFilter, TagPredicate,
};
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, ForwardCurve, HazardCurve,
    NelsonSiegelModel, ParametricCurve,
};
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use finstack_quant_core::math::integration::{
    GaussHermiteQuadrature, gauss_legendre_integrate_composite,
};
use finstack_quant_core::math::interp::{
    ExtrapolationPolicy, InterpStyle, Interpolator, LogLinearStrategy,
};
use finstack_quant_core::math::linalg::{
    cholesky_correlation, ledoit_wolf_shrinkage, validate_covariance_matrix,
};
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::random::{BrownianBridge, Pcg64Rng, SobolRng};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::{norm_cdf, standard_normal_inv_cdf};
use finstack_quant_core::math::stats::{
    OnlineCovariance, OnlineStats, RealizedVarMethod, correlation, covariance, log_returns,
    mean_var, ols, quantile, realized_variance, realized_variance_ohlc, variance,
};
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::math::{Compounding, round_half_away, z_spread_discount_factor};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
use finstack_quant_core::parallel::try_map_ordered;
use finstack_quant_core::types::CurveId;
use time::macros::date;

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol,
        "{label}: actual={actual:.16e}, expected={expected:.16e}, diff={diff:.3e} > tol={tol:.3e}"
    );
}

#[test]
fn t3_fa1_fa2_schedule_daycount_fractions_fed_into_expr_dag() {
    let sched = Schedule::builder(date!(2025 - 01 - 15), date!(2030 - 01 - 15))
        .expect("b")
        .frequency(Tenor::quarterly())
        .stub_rule(StubKind::None)
        .grid(GridMode::Natural)
        .adjust_with(BusinessDayConvention::ModifiedFollowing, "nyse+gblo")
        .fixing_lag_business_days(2)
        .build()
        .expect("sched");

    let n = sched.get_dates().len() - 1;
    assert_eq!(n, 20);
    let mut act360 = Vec::with_capacity(n);
    let mut isma = Vec::with_capacity(n);
    let mut index_rate = Vec::with_capacity(n);
    for (i, w) in sched.get_dates().windows(2).enumerate() {
        act360.push(
            DayCount::Act360
                .year_fraction(w[0], w[1], DayCountContext::default())
                .expect("a360"),
        );
        let isma_ctx = DayCountContext {
            frequency: Some(Tenor::quarterly()),
            coupon_period: Some((w[0], w[1])),
            ..DayCountContext::default()
        };
        isma.push(
            DayCount::ActActIsma
                .year_fraction(w[0], w[1], isma_ctx)
                .expect("isma"),
        );
        index_rate.push(0.03 + 0.002 * i as f64);
    }

    // Floating coupon with floor/cap and 2dp rounding: round(notional * a360 * clamp(r + 0.01, 0.035, 0.065), 2)
    let rate_capped = Expr::call(
        Function::Clamp,
        vec![
            Expr::bin_op(BinOp::Add, Expr::column("r"), Expr::literal(0.01)),
            Expr::literal(0.035),
            Expr::literal(0.065),
        ],
    );
    let coupon_expr = Expr::if_then_else(
        Expr::bin_op(BinOp::Gt, Expr::column("isma"), Expr::literal(0.0)),
        Expr::call(
            Function::Round,
            vec![
                Expr::bin_op(
                    BinOp::Mul,
                    Expr::literal(1_000_000.0),
                    Expr::bin_op(BinOp::Mul, Expr::column("a360"), rate_capped),
                ),
                Expr::literal(2.0),
            ],
        ),
        Expr::literal(0.0),
    );
    let compiled = CompiledExpr::new(coupon_expr).expect("compile");
    let ctx = SimpleContext::new(["a360", "isma", "r"]).expect("ctx");
    let coupons = compiled
        .eval(&ctx, &[&act360, &isma, &index_rate], n)
        .expect("eval");
    assert_eq!(coupons.len(), n);
    for i in 0..n {
        assert!(coupons[i].is_finite() && coupons[i] > 0.0);
        let eff = (index_rate[i] + 0.01).clamp(0.035, 0.065);
        let expected = round_half_away(1_000_000.0 * act360[i] * eff, 2).expect("rnd");
        assert_eq!(coupons[i].to_bits(), expected.to_bits(), "coupon[{i}]");
        assert_close(isma[i], 0.25, 1e-14, "regular quarterly isma");
    }
}

#[test]
fn t3_fa1_fa8_schedule_and_period_plan_canonical_digest_and_contract_limits() {
    let builder = Schedule::builder(date!(2025 - 01 - 31), date!(2027 - 01 - 31))
        .expect("b")
        .frequency(Tenor::semi_annual())
        .stub_rule(StubKind::None)
        .grid(GridMode::EndOfMonth)
        .adjust_with(BusinessDayConvention::ModifiedFollowing, "nyse");
    let spec = builder.to_spec().expect("spec");
    let sched = builder.build().expect("sched");
    let plan = build_periods("2025Q1..2026Q4", Some("2025Q4")).expect("plan");
    let clock = VolatilityClock::new(
        date!(2025 - 01 - 31),
        DayCount::Bus252,
        DayCountContextState::new(Some("nyse+gblo".to_string()), None, Some(252), None, None)
            .expect("st"),
    )
    .expect("vc");

    let lim = LoadLimits::default();
    let spec_bytes = serde_json::to_vec(&spec).expect("ser");
    check_json_limits(&spec_bytes, &lim).expect("lim");
    let _ = parse_json_value(&spec_bytes, &lim).expect("parse");
    let spec_hash = content_hash(&spec).expect("h");
    let spec_rt: ScheduleSpec = serde_json::from_slice(&spec_bytes).expect("de");
    assert_eq!(content_hash(&spec_rt).expect("h2"), spec_hash);
    assert_eq!(Schedule::from_spec(spec_rt).expect("fs"), sched);

    let plan_bytes = to_canonical_bytes(&plan).expect("cb");
    let plan_rt: PeriodPlan = serde_json::from_slice(&plan_bytes).expect("de plan");
    assert_eq!(
        content_hash(&plan_rt).expect("ph"),
        content_hash(&plan).expect("ph0")
    );

    let clock_bytes = to_canonical_bytes(&clock).expect("vc bytes");
    let clock_rt: VolatilityClock = serde_json::from_slice(&clock_bytes).expect("vc de");
    assert_eq!(clock_rt, clock);
    assert_eq!(
        content_hash(&clock_rt).expect("vh"),
        content_hash(&clock).expect("vh0")
    );
}

#[test]
fn t3_fa1_fa4_schedule_dates_into_cashflow_npv_and_xirr() {
    let start = date!(2025 - 01 - 31);
    let end = date!(2030 - 01 - 31);
    let sched = Schedule::builder(start, end)
        .expect("b")
        .frequency(Tenor::semi_annual())
        .stub_rule(StubKind::None)
        .grid(GridMode::EndOfMonth)
        .adjust_with(BusinessDayConvention::ModifiedFollowing, "nyse")
        .build()
        .expect("sched");

    let coupon_rate = 0.05_f64;
    let notional = 1_000_000.0_f64;
    let mut money_flows = Vec::new();
    let mut xirr_flows = vec![(start, -notional)];
    for (i, w) in sched.get_dates().windows(2).enumerate() {
        let yf = DayCount::Thirty360
            .year_fraction(w[0], w[1], DayCountContext::default())
            .expect("30/360");
        let pay_d = sched.get_payment_dates()[i];
        let mut amt = notional * coupon_rate * yf;
        if i + 1 == sched.get_payment_dates().len() {
            amt += notional;
        }
        money_flows.push((pay_d, Money::new(amt, Currency::USD).expect("m")));
        xirr_flows.push((pay_d, amt));
    }

    let y = xirr(&xirr_flows).expect("xirr");
    // Semi-annual 5% par bond has effective annual yield ~ (1.025)^2 - 1 = 0.050625.
    assert_close(
        y,
        1.025_f64.powi(2) - 1.0,
        1e-4,
        "effective annual par yield",
    );
    let r_cont = (1.0 + y).ln();
    let flat = DiscountCurve::flat("USD-FLAT", start, r_cont, DayCount::Act365F).expect("flat");
    let pv = npv(&flat, start, &money_flows, false).expect("npv");
    assert_close(pv.amount(), notional, 1e-4, "par pv at xirr");
}

#[test]
fn t3_fa1_fa7_volatility_clock_and_bus252_joint_calendar_with_discount_curve() {
    let base = date!(2025 - 01 - 15);
    let expiry = date!(2026 - 07 - 15);
    let disc_bus252 = DiscountCurve::builder("USD-BUS252")
        .base_date(base)
        .day_count(DayCount::Bus252)
        .calendar_id(" GBLO + nyse ")
        .knots([(0.0, 1.0), (2.0, (-0.045 * 2.0_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("dc_bus252");
    let disc_act365 = DiscountCurve::flat("USD-OIS", base, 0.045, DayCount::Act365F).expect("dc");
    let vc = VolatilityClock::new(
        base,
        DayCount::Bus252,
        DayCountContextState::new(Some("nyse+gblo".to_string()), None, Some(252), None, None)
            .expect("st"),
    )
    .expect("vc");

    assert_eq!(
        disc_bus252.calendar_id(),
        vc.get_context().get_calendar_id()
    );
    assert_eq!(disc_bus252.calendar_id(), Some("gblo+nyse"));

    let t_vol = vc.expiry_time(expiry).expect("tv");
    let joint = calendar_by_id_strict("nyse+gblo").expect("j");
    let bdays = joint.count_business_days(base, expiry).expect("bd");
    assert_eq!(t_vol.to_bits(), (f64::from(bdays) / 252.0).to_bits());

    let df_bus252_on_date = disc_bus252.df_on_date(expiry).expect("df_on_date");
    let df_bus252_at_tvol = disc_bus252.df(t_vol).expect("df_t_vol");
    assert_eq!(df_bus252_on_date.to_bits(), df_bus252_at_tvol.to_bits());
    assert_close(
        df_bus252_on_date,
        (-0.045 * t_vol).exp(),
        1e-14,
        "bus252 df",
    );

    let t_rate = DayCount::Act365F
        .year_fraction(base, expiry, DayCountContext::default())
        .expect("tr");
    let df_act365 = disc_act365.df_on_date(expiry).expect("df_act365");
    assert_close(df_act365, (-0.045 * t_rate).exp(), 1e-14, "act365 df");
    assert!(
        (t_vol - t_rate).abs() > 1e-3 && (df_bus252_on_date - df_act365).abs() > 1e-4,
        "Bus252 joint-calendar curve must diverge from Act365F at the same rate"
    );
}

#[test]
fn t3_fa2_fa5_expr_dag_output_with_missing_values_into_stats_and_summation() {
    let raw_x = [10.0, f64::NAN, 20.0, 30.0, f64::NAN, 40.0, 50.0, 60.0];
    let raw_w = [1.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 2.0];
    let expr = Expr::if_then_else(
        Expr::call(Function::IsMissing, vec![Expr::column("x")]),
        Expr::literal(-1.0),
        Expr::bin_op(BinOp::Mul, Expr::column("x"), Expr::column("w")),
    );
    let compiled = CompiledExpr::new(expr).expect("c");
    let ctx = SimpleContext::new(["x", "w"]).expect("ctx");
    let out = compiled
        .eval(&ctx, &[&raw_x, &raw_w], raw_x.len())
        .expect("eval");

    let mut valid: Vec<f64> = out.iter().copied().filter(|&v| v >= 0.0).collect();
    assert_eq!(valid, [10.0, 40.0, 60.0, 40.0, 100.0, 120.0]);
    assert_close(
        neumaier_sum(valid.iter().copied()).expect("s"),
        370.0,
        1e-14,
        "sum",
    );

    let (m, v) = mean_var(&valid).expect("mv");
    let mut online = OnlineStats::new();
    for &x in &valid {
        online.update(x).expect("u");
    }
    assert_close(
        m.expect("m"),
        online.get_mean().expect("om").expect("s"),
        1e-13,
        "mean",
    );
    assert_close(
        v.expect("v"),
        online.get_variance().expect("ov").expect("s"),
        1e-12,
        "var",
    );
    let q50 = quantile(&mut valid, 0.5).expect("q50").expect("s");
    assert_close(q50, 50.0, 1e-14, "median");
}

#[test]
fn t3_fa2_fa8_expr_ast_serde_contract_limits_and_parallel_batch_eval() {
    let ast = Expr::bin_op(
        BinOp::Add,
        Expr::call(Function::Sqrt, vec![Expr::column("x")]),
        Expr::bin_op(BinOp::Mul, Expr::column("y"), Expr::literal(2.5)),
    );
    let bytes = to_canonical_bytes(&ast).expect("bytes");
    let lim = LoadLimits::default();
    check_json_limits(&bytes, &lim).expect("lim");
    let _ = parse_json_value(&bytes, &lim).expect("parse");
    let rt: Expr = serde_json::from_slice(&bytes).expect("de");
    assert_eq!(
        content_hash(&ast).expect("h1"),
        content_hash(&rt).expect("h2")
    );

    let compiled = CompiledExpr::try_from(&rt).expect("compile");
    let ctx = SimpleContext::new(["x", "y"]).expect("ctx");

    let par_out = try_map_ordered(0..64_usize, |i| -> finstack_quant_core::Result<f64> {
        let xs = [f64::from(i as u32 + 1), f64::from(i as u32 + 4)];
        let ys = [0.5 * i as f64, -0.25 * i as f64];
        let v = compiled.eval(&ctx, &[&xs, &ys], 2)?;
        Ok(v[0] + v[1])
    })
    .expect("par");
    for (i, &got) in par_out.iter().enumerate() {
        let exp = (f64::from(i as u32 + 1).sqrt() + 2.5 * 0.5 * i as f64)
            + (f64::from(i as u32 + 4).sqrt() + 2.5 * (-0.25 * i as f64));
        assert_eq!(got.to_bits(), exp.to_bits());
    }

    // Multi-failure lowest-index error determinism in parallel eval:
    // index 11 fails at row 1 (after deterministic spin), index 37 fails immediately at row 2.
    for _ in 0..10 {
        let err = try_map_ordered(0..64_usize, |i| -> finstack_quant_core::Result<f64> {
            let xs = if i == 11 {
                let mut acc = 0_u64;
                for k in 0..10_000_u64 {
                    acc = acc.wrapping_add(std::hint::black_box(k));
                }
                std::hint::black_box(acc);
                [4.0, -1.0, 4.0]
            } else if i == 37 {
                [4.0, 4.0, -1.0]
            } else {
                [4.0, 4.0, 4.0]
            };
            let ys = [1.0, 1.0, 1.0];
            let v = compiled.eval(&ctx, &[&xs, &ys], 3)?;
            Ok(v[0] + v[1] + v[2])
        })
        .unwrap_err();
        assert!(matches!(
            err,
            finstack_quant_core::Error::ExpressionEvaluation { row: 1, .. }
        ));
    }
}

#[test]
fn t3_fa3_fa4_fx_converted_cashflow_npv_and_xirr() {
    let base = date!(2025 - 01 - 15);
    let d1 = date!(2026 - 01 - 15);
    let d2 = date!(2027 - 01 - 15);
    let prov = Arc::new(SimpleFxProvider::new());
    prov.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("q");
    let fx = Arc::new(FxMatrix::new(prov, Some(Currency::USD)));
    let usd_curve = DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act365F).expect("c");
    let ctx = MarketContext::new()
        .insert(usd_curve.clone())
        .expect("i")
        .insert_fx(Arc::clone(&fx));

    let eur_flows = [
        (base, Money::from((-1_000_i64, Currency::EUR))),
        (d1, Money::from((550_i64, Currency::EUR))),
        (d2, Money::from((605_i64, Currency::EUR))),
    ];
    let usd_const: Vec<(time::Date, f64)> = eur_flows
        .iter()
        .map(|&(d, m)| {
            (
                d,
                ctx.convert_money(m, Currency::USD, d, FxConversionPolicy::CashflowDate)
                    .expect("conv")
                    .amount
                    .amount(),
            )
        })
        .collect();
    let eur_raw: Vec<(time::Date, f64)> = eur_flows.iter().map(|&(d, m)| (d, m.amount())).collect();
    let r_eur = xirr(&eur_raw).expect("eur xirr");
    let r_usd = xirr(&usd_const).expect("usd xirr");
    assert_close(r_usd, r_eur, 1e-10, "constant FX invariance");

    // Date-pinned fixing perturbation on d1 shifts both NPV and XIRR deterministically.
    fx.set_quote_on(
        Currency::EUR,
        Currency::USD,
        d1,
        FxConversionPolicy::CashflowDate,
        1.20,
    )
    .expect("pin");
    let usd_pinned: Vec<(time::Date, Money)> = eur_flows[1..]
        .iter()
        .map(|&(d, m)| {
            (
                d,
                ctx.convert_money(m, Currency::USD, d, FxConversionPolicy::CashflowDate)
                    .expect("conv")
                    .amount,
            )
        })
        .collect();
    let pv_pinned = npv(&usd_curve, base, &usd_pinned, false).expect("pv");
    let expected_pv = (550.0 * 1.20) * usd_curve.df_on_date(d1).expect("d1")
        + (605.0 * 1.10) * usd_curve.df_on_date(d2).expect("d2");
    assert_close(pv_pinned.amount(), expected_pv, 1e-7, "pinned fx npv");
    let r_pinned = xirr(&[
        (base, -1_000.0 * 1.10),
        (d1, 550.0 * 1.20),
        (d2, 605.0 * 1.10),
    ])
    .expect("pin xirr");
    assert!(r_pinned > r_usd + 0.02);
}

#[test]
fn t3_fa1_fa4_schedule_daycount_bus252_curve_npv() {
    let base = date!(2025 - 01 - 15);
    let end = date!(2030 - 01 - 15);
    let target2 = calendar_by_id_strict("target2").expect("t2");
    let sched = Schedule::builder(base, end)
        .expect("b")
        .frequency(Tenor::quarterly())
        .stub_rule(StubKind::None)
        .grid(GridMode::Natural)
        .adjust_with(BusinessDayConvention::ModifiedFollowing, "target2")
        .build()
        .expect("s");

    let dc_ctx = DayCountContext {
        calendar: Some(target2),
        ..DayCountContext::default()
    };
    let mut flows = Vec::new();
    for (i, w) in sched.get_dates().windows(2).enumerate() {
        let yf = DayCount::Bus252
            .year_fraction(w[0], w[1], dc_ctx)
            .expect("bus");
        let pay = sched.get_payment_dates()[i];
        let mut amt = 1_000_000.0 * 0.04 * yf;
        if i + 1 == sched.get_payment_dates().len() {
            amt += 1_000_000.0;
        }
        flows.push((pay, Money::new(amt, Currency::EUR).expect("m")));
    }

    let rate = 0.035_f64;
    let curve = DiscountCurve::builder("EUR-BUS252")
        .base_date(base)
        .day_count(DayCount::Bus252)
        .calendar_id("target2")
        .knots([
            (0.0, 1.0),
            (2.0, (-rate * 2.0).exp()),
            (6.0, (-rate * 6.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");

    let pv_base = npv(&curve, base, &flows, false).expect("pv");
    let expected: f64 = flows
        .iter()
        .map(|&(d, m)| {
            let t = f64::from(target2.count_business_days(base, d).expect("bd")) / 252.0;
            m.amount() * (-rate * t).exp()
        })
        .sum();
    assert_close(pv_base.amount(), expected, 1e-6, "bus252 npv");

    let horizon = date!(2026 - 01 - 15);
    let cond = curve.condition(horizon).expect("cond");
    let pv_cond = npv(&cond, horizon, &flows, false).expect("pv_cond");
    let pv_rel = npv(&curve, horizon, &flows, false).expect("pv_rel");
    assert_close(
        pv_cond.amount(),
        pv_rel.amount(),
        1e-7,
        "conditioned bus252 npv",
    );
}

#[test]
fn t3_fa4_fa7_parametric_curve_as_discounting_in_npv_and_context_bump() {
    let base = date!(2025 - 01 - 01);
    let nss = ParametricCurve::builder("USD-NSS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .model(NelsonSiegelModel::nss(0.045, -0.015, 0.01, -0.005, 1.5, 5.0).expect("nss"))
        .build()
        .expect("pc");
    let ctx = MarketContext::new().insert(nss.clone()).expect("ins");

    let flows: Vec<(time::Date, Money)> = (1..=10_i32)
        .map(|yr| {
            let d = time::Date::from_calendar_date(2025 + yr, time::Month::January, 1).expect("d");
            let amt = if yr == 10 { 1_045_000_i64 } else { 45_000 };
            (d, Money::from((amt, Currency::USD)))
        })
        .collect();
    let pv0 = npv(&nss, base, &flows, false).expect("pv0");

    // Sample NSS zero rates into a LogLinear DiscountCurve at exact cashflow times.
    let zero_pts: Vec<(f64, f64)> = flows
        .iter()
        .map(|&(d, _)| {
            let t = DayCount::Act365F
                .year_fraction(base, d, DayCountContext::default())
                .expect("t");
            (t, nss.zero_rate(t, Compounding::Continuous).expect("z"))
        })
        .collect();
    let sampled = DiscountCurve::from_zero_rates(
        "SAMPLED",
        base,
        &zero_pts,
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("sampled");
    assert_close(
        pv0.amount(),
        npv(&sampled, base, &flows, false).expect("spv").amount(),
        1e-6,
        "nss vs sampled",
    );

    let bumped_par = ctx
        .bump([MarketBump::ParametricCurve {
            id: CurveId::new("USD-NSS"),
            spec: BumpSpec::parallel_bp(10.0),
        }])
        .expect("bpar");
    let pc_par = bumped_par
        .curve("USD-NSS")
        .and_then(CurveStorage::parametric)
        .expect("pc");
    let pv_par = npv(pc_par.as_ref(), base, &flows, false).expect("pv_par");
    assert!(
        pv_par.amount() < pv0.amount() - 5_000.0,
        "positive rate bump lowers bond PV"
    );

    let bumped_kr = ctx
        .bump([MarketBump::ParametricCurve {
            id: CurveId::new("USD-NSS"),
            spec: BumpSpec::triangular_key_rate_bp(2.0, 5.0, 10.0, 10.0),
        }])
        .expect("bkr");
    let pc_kr = bumped_kr
        .curve("USD-NSS")
        .and_then(CurveStorage::parametric)
        .expect("pckr");
    let pv_kr = npv(pc_kr.as_ref(), base, &flows, false).expect("pv_kr");
    assert!(pv_kr.amount() < pv0.amount() && pv_kr.amount() > pv_par.amount());
}

#[test]
fn t3_fa3_fa7_multi_currency_context_fx_shock_and_copy_isolation() {
    let as_of = date!(2025 - 03 - 15);
    let prov = Arc::new(SimpleFxProvider::new());
    prov.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.10),
        (Currency::GBP, Currency::USD, 1.25),
    ])
    .expect("q");
    let ctx = MarketContext::new()
        .insert_fx(Arc::new(FxMatrix::new(
            Arc::clone(&prov) as Arc<_>,
            Some(Currency::USD),
        )))
        .insert_price(
            "SPOT-EUR",
            MarketScalar::price(Money::from((100_i64, Currency::EUR))),
        );

    let copied = ctx.copy().expect("copy");
    prov.set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
        .expect("mutate");
    assert_close(
        copied
            .convert_money(
                Money::from((100_i64, Currency::EUR)),
                Currency::USD,
                as_of,
                FxConversionPolicy::CashflowDate,
            )
            .expect("c")
            .amount
            .amount(),
        110.0,
        1e-9,
        "copy isolated from live provider",
    );

    let shocked = copied
        .bump([MarketBump::FxPct {
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 5.0,
            as_of,
            policy: FxConversionPolicy::CashflowDate,
        }])
        .expect("shock");
    let eu_usd = shocked
        .convert_money(
            Money::from((100_i64, Currency::EUR)),
            Currency::USD,
            as_of,
            FxConversionPolicy::CashflowDate,
        )
        .expect("eu")
        .amount
        .amount();
    let eu_gbp = shocked
        .convert_money(
            Money::from((100_i64, Currency::EUR)),
            Currency::GBP,
            as_of,
            FxConversionPolicy::CashflowDate,
        )
        .expect("eg")
        .amount
        .amount();
    let gb_usd = shocked
        .convert_money(
            Money::from((100_i64, Currency::GBP)),
            Currency::USD,
            as_of,
            FxConversionPolicy::CashflowDate,
        )
        .expect("gu")
        .amount
        .amount();
    assert_close(eu_usd, 110.0 * 1.05, 1e-9, "eur/usd shocked");
    assert_close(
        eu_gbp,
        (100.0 * 1.10 * 1.05) / 1.25,
        1e-9,
        "eur/gbp triangulated shock",
    );
    assert_close(gb_usd, 125.0, 1e-9, "gbp/usd untouched");
}

#[test]
fn t3_fa7_fa7_hierarchy_tag_resolution_driving_market_context_bumps() {
    let base = date!(2025 - 01 - 01);
    let vs = VolSurface::flat(
        "EQ-VOL",
        0.22,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )
    .expect("vs");
    let hier = MarketDataHierarchy::builder()
        .add_node("Rates")
        .targets([
            MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS")),
            MarketDataTarget::DiscountCurve(CurveId::new("EUR-OIS")),
        ])
        .add_node("Credit/Financials")
        .tag("sector", "Financials")
        .targets([
            MarketDataTarget::HazardCurve(CurveId::new("JPM-HZD")),
            MarketDataTarget::HazardCurve(CurveId::new("GS-HZD")),
        ])
        .add_node("Credit/Tech")
        .tag("sector", "Tech")
        .target(MarketDataTarget::HazardCurve(CurveId::new("AAPL-HZD")))
        .add_node("Equity")
        .target(MarketDataTarget::VolSurface(CurveId::new("EQ-VOL")))
        .build()
        .expect("hier");

    let mut ctx = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act365F).expect("d"))
        .expect("i")
        .insert(DiscountCurve::flat("EUR-OIS", base, 0.03, DayCount::Act365F).expect("d"))
        .expect("i")
        .insert(HazardCurve::flat("JPM-HZD", base, 0.015, 0.4, DayCount::Act365F).expect("h"))
        .expect("i")
        .insert(HazardCurve::flat("GS-HZD", base, 0.018, 0.4, DayCount::Act365F).expect("h"))
        .expect("i")
        .insert(HazardCurve::flat("AAPL-HZD", base, 0.006, 0.4, DayCount::Act365F).expect("h"))
        .expect("i")
        .insert_surface(vs);
    ctx.set_hierarchy(hier);

    let selector = HierarchyTarget::new(
        vec!["Credit".to_string()],
        Some(TagFilter {
            predicates: vec![TagPredicate::Equals {
                key: "sector".to_string(),
                value: "Financials".to_string(),
            }],
        }),
    )
    .expect("sel");
    let matches = ctx
        .hierarchy()
        .expect("h")
        .resolve_matches(&selector)
        .expect("res");
    assert_eq!(matches.len(), 2);
    let bumps: Vec<MarketBump> = matches
        .into_iter()
        .map(|m| m.target.into_bump(BumpSpec::parallel_bp(15.0)))
        .collect();
    let shocked = ctx.bump(bumps).expect("bump");

    assert_close(
        shocked
            .get_hazard("JPM-HZD")
            .expect("h")
            .hazard_rate(1.0)
            .expect("r"),
        0.0165,
        1e-14,
        "jpm",
    );
    assert_close(
        shocked
            .get_hazard("GS-HZD")
            .expect("h")
            .hazard_rate(1.0)
            .expect("r"),
        0.0195,
        1e-14,
        "gs",
    );
    assert_eq!(
        shocked
            .get_hazard("AAPL-HZD")
            .expect("h")
            .sp(5.0)
            .expect("s")
            .to_bits(),
        ctx.get_hazard("AAPL-HZD")
            .expect("h")
            .sp(5.0)
            .expect("s")
            .to_bits()
    );
    assert_eq!(
        shocked
            .get_discount("USD-OIS")
            .expect("d")
            .df(5.0)
            .expect("d")
            .to_bits(),
        ctx.get_discount("USD-OIS")
            .expect("d")
            .df(5.0)
            .expect("d")
            .to_bits()
    );
    assert_eq!(
        shocked.get_surface("EQ-VOL").expect("v").vols()[0].to_bits(),
        ctx.get_surface("EQ-VOL").expect("v").vols()[0].to_bits()
    );
}

#[test]
fn t3_fa7_fa8_market_context_condition_bump_and_canonical_digest() {
    let base = date!(2025 - 01 - 01);
    let horizon = date!(2025 - 04 - 01);
    let build_ctx = |reverse: bool| -> MarketContext {
        let dc = DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act365F).expect("dc");
        let fc = ForwardCurve::from_discount_curve("USD-SOFR3M", &dc, Some(Tenor::quarterly()));
        let hc =
            Arc::new(HazardCurve::flat("CDX-HZD", base, 0.02, 0.4, DayCount::Act365F).expect("hc"));
        let bc = Arc::new(
            BaseCorrelationCurve::builder("CDX-BC")
                .knots([(3.0, 0.25), (7.0, 0.45)])
                .build()
                .expect("bc"),
        );
        let idx = CreditIndexData::builder()
            .num_constituents(125)
            .recovery_rate(0.4)
            .index_credit_curve(Arc::clone(&hc))
            .base_correlation_curve(Arc::clone(&bc))
            .build()
            .expect("idx");
        let vs = VolSurface::from_grid(
            "EQ-VOL",
            &[0.5, 1.0],
            &[90.0, 100.0],
            &[0.2, 0.21, 0.22, 0.23],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("vs");
        let ts = ScalarTimeSeries::new(
            "SPX-CLOSE",
            vec![(base, 5_000.0), (horizon, 5_100.0)],
            Some(Currency::USD),
            SeriesInterpolation::Linear,
            SeriesExtrapolation::Flat,
        )
        .expect("ts");
        let prov = Arc::new(SimpleFxProvider::new());
        prov.set_quotes(&[(Currency::EUR, Currency::USD, 1.08)])
            .expect("q");
        let fx = Arc::new(FxMatrix::new(prov, Some(Currency::USD)));
        let hier = MarketDataHierarchy::builder()
            .add_node("Rates")
            .target(MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS")))
            .build()
            .expect("h");

        let mut c = MarketContext::new();
        if reverse {
            c = c
                .insert((*bc).clone())
                .expect("bc")
                .insert((*hc).clone())
                .expect("hc")
                .insert(fc)
                .expect("fc")
                .insert(dc)
                .expect("dc");
        } else {
            c = c
                .insert(dc)
                .expect("dc")
                .insert(fc)
                .expect("fc")
                .insert((*hc).clone())
                .expect("hc")
                .insert((*bc).clone())
                .expect("bc");
        }
        c = c
            .insert_credit_index("CDX-IG", idx)
            .expect("idx")
            .insert_surface(vs)
            .insert_series(ts)
            .insert_price("SPX", MarketScalar::unitless(5_100.0).expect("p"))
            .insert_fx(fx);
        c.set_hierarchy(hier);
        c
    };

    let c1 = build_ctx(false)
        .condition(horizon)
        .expect("c1")
        .bump([MarketBump::DiscountCurve {
            id: CurveId::new("USD-OIS"),
            spec: BumpSpec::parallel_bp(5.0),
        }])
        .expect("b1");
    let c2 = build_ctx(true)
        .condition(horizon)
        .expect("c2")
        .bump([MarketBump::DiscountCurve {
            id: CurveId::new("USD-OIS"),
            spec: BumpSpec::parallel_bp(5.0),
        }])
        .expect("b2");

    let b1 = to_canonical_bytes(&c1).expect("b1");
    let b2 = to_canonical_bytes(&c2).expect("b2");
    assert_eq!(b1, b2);
    let h1 = content_hash(&c1).expect("h1");
    assert_eq!(h1, content_hash(&c2).expect("h2"));
    let (loaded, rep) = MarketContext::from_state_slice(&b1, &LoadLimits::default()).expect("load");
    assert!(!rep.has_errors());
    assert_eq!(content_hash(&loaded).expect("hl"), h1);
}

#[test]
fn t3_fa6_fa5_sobol_plus_brownian_bridge_variance_and_covariance_structure() {
    let steps = 16_usize;
    let paths = 2_048_usize;
    let grid = TimeGrid::uniform(1.0, steps).expect("grid");
    let bb = BrownianBridge::new(steps).expect("bb");
    let mut sobol = SobolRng::new(steps, Some(77)).expect("sobol");
    let mut z_all = vec![0.0; paths * steps];
    sobol.fill_std_normals(&mut z_all).expect("fill");

    let mut w_path = vec![0.0; steps + 1];
    let mut st1 = OnlineStats::new();
    let mut oc = OnlineCovariance::new();
    for p in 0..paths {
        let z = &z_all[p * steps..(p + 1) * steps];
        bb.construct_path(z, &mut w_path, grid.times()).expect("bb");
        let w_mid = w_path[steps / 2];
        let w_end = w_path[steps];
        st1.update(w_end).expect("u");
        oc.update(w_mid, w_end).expect("oc");
    }
    assert_close(st1.get_mean().expect("m").expect("s"), 0.0, 0.01, "E[W1]");
    assert_close(
        st1.get_variance().expect("v").expect("s"),
        1.0,
        0.02,
        "Var(W1)",
    );
    assert_close(
        oc.get_variance_x().expect("vx").expect("s"),
        0.5,
        0.015,
        "Var(W0.5)",
    );
    assert_close(
        oc.get_covariance().expect("c").expect("s"),
        0.5,
        0.015,
        "Cov",
    );
    assert_close(
        oc.get_correlation().expect("r").expect("s"),
        0.5_f64.sqrt(),
        0.015,
        "Corr",
    );
}

#[test]
fn t3_fa6_fa5_ledoit_wolf_plus_cholesky_correlation_factor_roundtrip() {
    let t = 40_usize;
    let n = 8_usize;
    let mut rng = Pcg64Rng::new(1234, 5);
    let mut panel = vec![0.0; t * n];
    for row in 0..t {
        let market = rng.normal(0.0, 0.015).expect("m");
        for col in 0..n {
            let idio = rng.normal(0.0, 0.01).expect("i");
            panel[row * n + col] = (0.5 + 0.1 * col as f64) * market + idio;
        }
    }
    let lw = ledoit_wolf_shrinkage(&panel, t, n).expect("lw");
    validate_covariance_matrix(&lw.covariance, n).expect("valid");
    let mut corr = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..n {
            corr[i * n + j] = if i == j {
                1.0
            } else {
                lw.covariance[i * n + j]
                    / (lw.covariance[i * n + i] * lw.covariance[j * n + j]).sqrt()
            };
        }
    }
    let factor = cholesky_correlation(&corr, n, 1e-12).expect("fac");

    let n_paths = 4_096_usize;
    let mut sobol = SobolRng::new(n, Some(101)).expect("s");
    let mut zs = vec![0.0; n_paths * n];
    sobol.fill_std_normals(&mut zs).expect("z");
    let mut cols: Vec<Vec<f64>> = (0..n).map(|_| Vec::with_capacity(n_paths)).collect();
    let mut out = vec![0.0; n];
    for p in 0..n_paths {
        factor
            .apply(&zs[p * n..(p + 1) * n], &mut out)
            .expect("apply");
        for j in 0..n {
            cols[j].push(out[j]);
        }
    }
    for i in 0..n {
        for j in 0..n {
            let emp = covariance(&cols[i], &cols[j]).expect("cov").expect("s");
            assert_close(emp, corr[i * n + j], 0.03, &format!("cov({i},{j})"));
        }
    }
}

#[test]
fn t3_fa6_fa6_brent_solver_plus_compounding_and_z_spread_inversion() {
    let knots = vec![0.0, 1.0, 3.0, 5.0, 10.0].into_boxed_slice();
    let dfs = vec![
        1.0,
        (-0.038_f64).exp(),
        (-0.12_f64).exp(),
        (-0.21_f64).exp(),
        (-0.44_f64).exp(),
    ]
    .into_boxed_slice();
    let interp = Interpolator::<LogLinearStrategy>::new(knots, dfs, ExtrapolationPolicy::Extend)
        .expect("interp");

    let price_at = |z: f64| -> finstack_quant_core::Result<f64> {
        let mut total = 0.0;
        for step in 1..=10 {
            let t = 0.5 * f64::from(step);
            let cf = if step == 10 { 102.5 } else { 2.5 };
            let df = z_spread_discount_factor(interp.interp(t)?, t, z, Compounding::SEMI_ANNUAL)?;
            total += cf * df;
        }
        Ok(total)
    };
    let true_z = 0.0125;
    let target = price_at(true_z).expect("target");
    let solver = BrentSolver::new(1e-12, 100).expect("brent");
    let solved = solver
        .solve_in_bracket(|z| Ok(price_at(z)? - target), -0.05, 0.20)
        .expect("solve");
    assert_close(solved, true_z, 1e-11, "z-spread inversion");
}

#[test]
fn t3_fa6_fa6_gauss_hermite_plus_binomial_credit_loss_expected_shortfall() {
    let n = 50_usize;
    let pd = 0.04_f64;
    let rho = 0.25_f64;
    let c = standard_normal_inv_cdf(pd).expect("c");
    let denom = (1.0 - rho).sqrt();
    let sqrt_rho = rho.sqrt();
    let gh = GaussHermiteQuadrature::new(20).expect("gh");

    let mut uncond_pmf = vec![0.0; n + 1];
    let mut scratch = Vec::new();
    for (&pt, &wt) in gh.get_points().iter().zip(gh.get_weights()) {
        let z = 2.0_f64.sqrt() * pt;
        let cond_p = norm_cdf((c - sqrt_rho * z) / denom).expect("cp");
        binomial_pmf_all_into(&mut scratch, n, cond_p).expect("bin");
        let w = wt / std::f64::consts::PI.sqrt();
        for k in 0..=n {
            uncond_pmf[k] += w * scratch[k];
        }
    }
    let total = neumaier_sum(uncond_pmf.iter().copied()).expect("sum");
    assert_close(total, 1.0, 1e-10, "integrated pmf sum");
    let expected_loss: f64 = uncond_pmf
        .iter()
        .enumerate()
        .map(|(k, &pk)| (k as f64 / n as f64) * pk)
        .sum();
    assert_close(expected_loss, pd, 1e-6, "unconditional EL == PD");

    // Tranche [3%, 7%] expected loss fraction.
    let tranche_el: f64 = uncond_pmf
        .iter()
        .enumerate()
        .map(|(k, &pk)| {
            let loss = k as f64 / n as f64;
            ((loss - 0.03).clamp(0.0, 0.04) / 0.04) * pk
        })
        .sum();
    assert_close(tranche_el, 0.282_526, 1e-3, "tranche [3%,7%] EL");

    // Discrete 95% upper-tail Expected Shortfall on the unconditional loss PMF.
    let alpha = 0.05_f64;
    let mut rem = alpha;
    let mut tail_loss = 0.0;
    for k in (0..=n).rev() {
        if rem <= 0.0 {
            break;
        }
        let w = uncond_pmf[k].min(rem);
        tail_loss += (k as f64 / n as f64) * w;
        rem -= w;
    }
    assert_close(rem, 0.0, 1e-12, "95% tail mass exhausted");
    let es_95 = tail_loss / alpha;
    assert!(
        es_95 > expected_loss && es_95 < 1.0,
        "95% tail ES={es_95} must strictly exceed EL={expected_loss}"
    );
}

#[test]
fn t3_fa6_fa6_piecewise_vol_plus_gauss_legendre_exact_parity() {
    let pw =
        PiecewiseConstantCurve::new(vec![0.0, 0.5, 1.5, 3.0], vec![0.008, 0.012, 0.015, 0.010])
            .expect("pw");
    let kappa = 0.07;
    let anchor = 5.0;
    let analytic = pw.integrate(kappa, anchor, 0.25, 4.5).expect("int");

    let segs = [
        (0.25, 0.5, 0.008),
        (0.5, 1.5, 0.012),
        (1.5, 3.0, 0.015),
        (3.0, 4.5, 0.010),
    ];
    let mut parts = Vec::with_capacity(segs.len());
    for (a, b, sig) in segs {
        let v = gauss_legendre_integrate_composite(
            |u| Ok(sig * sig * (-2.0 * kappa * (anchor - u)).exp()),
            a,
            b,
            16,
            2,
        )
        .expect("gl");
        parts.push(v);
    }
    let numeric = neumaier_sum(parts).expect("sum");
    assert_close(analytic, numeric, 1e-13, "piecewise vs GL");
}

#[test]
fn t3_fa5_fa5_ols_plus_realized_variance_ohlc_volatility_beta() {
    let mut rng = Pcg64Rng::new(2025, 9);
    let n = 60_usize;
    let mut m_close = vec![100.0];
    let mut s_close = vec![50.0];
    let (mut o, mut h, mut l, mut c) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());

    for _ in 0..n {
        let rm = rng.normal(0.0005, 0.012).expect("rm");
        let eps = rng.normal(0.0, 0.004).expect("eps");
        let rs = 1.5 * rm + eps;
        let prev_s = *s_close.last().expect("prev");
        let open_s = prev_s * (0.2 * rs).exp();
        let close_s = prev_s * rs.exp();
        let hi_s = open_s.max(close_s) * 1.005;
        let lo_s = open_s.min(close_s) * 0.995;
        o.push(open_s);
        h.push(hi_s);
        l.push(lo_s);
        c.push(close_s);
        m_close.push(*m_close.last().expect("m") * rm.exp());
        s_close.push(close_s);
    }

    let yz = realized_variance_ohlc(
        &o,
        &h,
        &l,
        &c,
        Some(RealizedVarMethod::YangZhang),
        Some(252.0),
        Some(50.0),
    )
    .expect("yz")
    .expect("s");
    let gk = realized_variance_ohlc(
        &o,
        &h,
        &l,
        &c,
        Some(RealizedVarMethod::GarmanKlass),
        Some(252.0),
        None,
    )
    .expect("gk")
    .expect("s");
    let c2c = realized_variance_ohlc(
        &o,
        &h,
        &l,
        &c,
        Some(RealizedVarMethod::CloseToClose),
        Some(252.0),
        Some(50.0),
    )
    .expect("c2c")
    .expect("s");
    let rv_close = realized_variance(&s_close, Some(252.0))
        .expect("rv")
        .expect("s");
    assert_close(c2c, rv_close, 1e-13, "c2c ohlc vs realized_variance");

    // Independent analytical Garman-Klass & Yang-Zhang verification on the 60-bar OHLC path.
    let ln2 = std::f64::consts::LN_2;
    let mut gk_sum = 0.0;
    let mut rs_sum = 0.0;
    let mut ov_rets = Vec::with_capacity(n);
    let mut in_rets = Vec::with_capacity(n);
    let mut prev_c = 50.0_f64;
    for i in 0..n {
        let u = (h[i] / o[i]).ln();
        let d = (l[i] / o[i]).ln();
        let cl = (c[i] / o[i]).ln();
        let hl = (h[i] / l[i]).ln();
        gk_sum += 0.5 * hl * hl - (2.0 * ln2 - 1.0) * cl * cl;
        rs_sum += u * (u - cl) + d * (d - cl);
        ov_rets.push((o[i] / prev_c).ln());
        in_rets.push(cl);
        prev_c = c[i];
    }
    let gk_ref = 252.0 * (gk_sum / n as f64);
    let rs_ref = rs_sum / n as f64;
    let vo_ref = variance(&ov_rets).expect("vo").expect("s");
    let vc_ref = variance(&in_rets).expect("vc").expect("s");
    let k_ref = 0.34 / (1.34 + (n as f64 + 1.0) / (n as f64 - 1.0));
    let yz_ref = 252.0 * (vo_ref + k_ref * vc_ref + (1.0 - k_ref) * rs_ref);
    assert_close(gk, gk_ref, 1e-12, "garman-klass exact");
    assert_close(yz, yz_ref, 1e-12, "yang-zhang exact");

    let x_ret = log_returns(&m_close).expect("xm");
    let y_ret = log_returns(&s_close).expect("ys");
    let fit = ols(&x_ret, n, 1, &y_ret, true).expect("ols");
    let var_x = variance(&x_ret).expect("vx").expect("s");
    let var_y = variance(&y_ret).expect("vy").expect("s");
    let var_resid = variance(&fit.residuals).expect("vr").expect("s");
    let mean_y = y_ret.iter().sum::<f64>() / n as f64;
    assert_close(
        fit.r_squared * var_y + var_resid,
        var_y,
        1e-13,
        "ols variance decomposition",
    );
    assert_close(
        c2c / 252.0,
        ((n - 1) as f64 / n as f64) * var_y + mean_y * mean_y,
        1e-13,
        "c2c second moment vs sample variance",
    );
    let beta_expected = covariance(&x_ret, &y_ret).expect("cov").expect("s") / var_x;
    let r2_expected = correlation(&x_ret, &y_ret)
        .expect("cor")
        .expect("s")
        .powi(2);
    assert_close(fit.coefficients[0], beta_expected, 1e-12, "beta");
    assert_close(fit.r_squared, r2_expected, 1e-12, "r2");
    assert!((fit.coefficients[0] - 1.5).abs() < 0.25);
}
