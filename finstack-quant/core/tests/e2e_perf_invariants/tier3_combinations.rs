//! Tier 3: Pairwise cross-feature combination tests sharing state and data flow.
//!
//! 17 tests combining FA1–FA8 pairs through public `finstack_quant_core` APIs only.

use std::sync::Arc;

use crate::market_data::hierarchy_json::HierarchyJson;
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
use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, TagFilter, TagPredicate};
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
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::distributions::binomial_pmf_all_into;
use finstack_quant_core::math::integration::{
    GaussHermiteQuadrature, gauss_legendre_integrate_composite,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use finstack_quant_core::math::linalg::{
    cholesky_psd, ledoit_wolf_shrinkage, validate_covariance_matrix,
};
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::random::SobolRng;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::{norm_cdf, standard_normal_inv_cdf};
use finstack_quant_core::math::stats::{
    OhlcParams, OnlineStats, RealizedVarMethod, correlation, covariance, expected_shortfall,
    log_returns, mean, mean_var, ols, quantile, realized_variance, realized_variance_ohlc,
    variance,
};
use finstack_quant_core::math::summation::neumaier_sum;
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
    let index_rate = [
        0.03, 0.032, 0.034, 0.036, 0.038, 0.04, 0.042, 0.044, 0.046, 0.048, 0.05, 0.052, 0.054,
        0.056, 0.058, 0.06, 0.062, 0.064, 0.066, 0.068,
    ];
    for w in sched.get_dates().windows(2) {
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
    // Independently rounded Decimal controls on the unadjusted quarterly grid.
    let expected: [f64; 20] = [
        10000.0, 10616.67, 11244.44, 11755.56, 12000.0, 12638.89, 13288.89, 13800.0, 14000.0,
        14661.11, 15333.33, 15844.44, 16177.78, 16430.56, 16611.11, 16611.11, 16250.0, 16430.56,
        16611.11, 16611.11,
    ];
    for i in 0..n {
        assert_eq!(coupons[i].to_bits(), expected[i].to_bits(), "coupon[{i}]");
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

    // Compact sorted JSON and its SHA-256 in the c1 domain, prepared in Python.
    let clock_bytes = to_canonical_bytes(&clock).expect("vc bytes");
    assert_eq!(
        clock_bytes,
        br#"{"context":{"bus_basis":252,"calendar_id":"gblo+nyse","coupon_period":null,"end_is_termination_date":null,"frequency":null},"day_count":"bus_252","reference_date":"2025-01-31"}"#
    );
    assert_eq!(
        content_hash(&clock).expect("vh0"),
        "sha256:9da29bd25ed00d73df1d13529353e1d290bfb1c73cb55da0071e1d87a39f39a6"
    );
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

    // QuantLib NYSE modified-following, unadjusted 30/360 periods. These
    // are contractual cashflow inputs for core's dated PV and yield routines.
    let payments = [
        (date!(2025 - 07 - 31), 25000.0),
        (date!(2026 - 01 - 30), 25000.0),
        (date!(2026 - 07 - 31), 25000.0),
        (date!(2027 - 01 - 29), 25000.0),
        (date!(2027 - 07 - 30), 25000.0),
        (date!(2028 - 01 - 31), 25000.0),
        (date!(2028 - 07 - 31), 25000.0),
        (date!(2029 - 01 - 31), 25000.0),
        (date!(2029 - 07 - 31), 25000.0),
        (date!(2030 - 01 - 31), 1025000.0),
    ];
    assert_eq!(sched.get_payment_dates().len(), payments.len());
    let mut money_flows = Vec::new();
    let mut xirr_flows = vec![(start, -1_000_000.0)];
    for (i, (date, amount)) in payments.into_iter().enumerate() {
        let w = &sched.get_dates()[i..=i + 1];
        assert_close(
            DayCount::Thirty360
                .year_fraction(w[0], w[1], DayCountContext::default())
                .expect("30/360"),
            0.5,
            1e-14,
            "accrual",
        );
        let pay_d = sched.get_payment_dates()[i];
        assert_eq!(pay_d, date);
        money_flows.push((pay_d, Money::new(amount, Currency::USD).expect("cashflow")));
        xirr_flows.push((pay_d, amount));
    }
    // Decimal bisection on the ACT/365F schedule. Yield tolerance follows the solver.
    assert_close(
        xirr(&xirr_flows).expect("xirr"),
        0.05060583557097959,
        1e-10,
        "effective annual par yield",
    );
    let r_cont = 0.049366984034937875;
    let flat = DiscountCurve::flat("USD-FLAT", start, r_cont, DayCount::Act365F).expect("flat");
    let pv = npv(&flat, start, &money_flows, false).expect("npv");
    assert_close(pv.amount(), 1_000_000.0, 1e-4, "par pv at xirr");
}

#[test]
fn t3_fa1_fa7_volatility_clock_and_bus252_joint_calendar_with_discount_curve() {
    let base = date!(2025 - 01 - 15);
    let expiry = date!(2026 - 07 - 15);
    let disc_bus252 = DiscountCurve::builder("USD-BUS252")
        .base_date(base)
        .day_count(DayCount::Bus252)
        .calendar_id(" GBLO + nyse ")
        .knots([(0.0, 1.0), (2.0, 0.9139311852712282)])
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
    // QuantLib joint NYSE/London settlement calendar, [base, expiry).
    assert_eq!(bdays, 368);
    assert_close(t_vol, 1.4603174603174602, 1e-15, "joint calendar time");

    let df_bus252_on_date = disc_bus252.df_on_date(expiry).expect("df_on_date");
    let df_bus252_at_tvol = disc_bus252.df(t_vol).expect("df_t_vol");
    assert_eq!(df_bus252_on_date.to_bits(), df_bus252_at_tvol.to_bits());
    assert_close(df_bus252_on_date, 0.9363983684659073, 1e-14, "bus252 df");

    let t_rate = DayCount::Act365F
        .year_fraction(base, expiry, DayCountContext::default())
        .expect("tr");
    let df_act365 = disc_act365.df_on_date(expiry).expect("df_act365");
    assert_close(df_act365, 0.9349005972065664, 1e-14, "act365 df");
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

    assert_eq!(
        out.as_slice(),
        &[10.0, -1.0, 40.0, 60.0, -1.0, 40.0, 100.0, 120.0]
    );
    let mut valid: Vec<f64> = out.iter().copied().filter(|&v| v >= 0.0).collect();
    assert_eq!(valid, [10.0, 40.0, 60.0, 40.0, 100.0, 120.0]);
    assert_close(
        neumaier_sum(valid.iter().copied()).expect("s"),
        370.0,
        1e-14,
        "sum",
    );

    let (m, v) = mean_var(&valid).expect("mv");
    assert_close(m.expect("sample"), 61.666666666666664, 1e-13, "sample mean");
    assert_close(
        v.expect("sample"),
        1696.6666666666667,
        1e-12,
        "sample variance",
    );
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

    // Decimal square roots rounded to binary64 before each expression
    // operation. Each row supplies two columns, two outputs and their sum.
    type Case = ([f64; 2], [f64; 2], [f64; 2], f64);
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../math/fixtures/expr_parallel.json"))
            .expect("expression cases");
    assert_eq!(cases.len(), 64);
    let par_out = try_map_ordered(0..cases.len(), |i| -> finstack_quant_core::Result<f64> {
        let (xs, ys, expected, _) = cases[i];
        let values = compiled.eval(&ctx, &[&xs, &ys], 2)?;
        assert_eq!(values, expected);
        neumaier_sum(values)
    })
    .expect("parallel evaluation");
    assert_eq!(par_out.len(), cases.len());
    for (&actual, case) in par_out.iter().zip(cases) {
        assert_eq!(actual.to_bits(), case.3.to_bits());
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
            neumaier_sum(v)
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
    assert_close(r_eur, 0.10, 1e-10, "EUR root");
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
    let usd_pinned: Vec<(time::Date, Money)> = eur_flows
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
    // Decimal present value of the two future USD amounts and the positive
    // quadratic root for the three ACT/365F cashflows, including the outlay.
    assert_close(
        pv_pinned.amount(),
        1248.4549583608396,
        1e-7,
        "pinned fx npv",
    );
    let pinned: Vec<_> = usd_pinned.iter().map(|(d, m)| (*d, m.amount())).collect();
    for ((_, amount), control) in pinned.iter().zip([-1100.0, 660.0, 665.5]) {
        assert_close(*amount, control, 1e-12, "pinned USD amount");
    }
    assert_close(
        xirr(&pinned).expect("pin xirr"),
        0.13366660002665334,
        1e-10,
        "pinned USD yield",
    );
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
    // QuantLib TARGET / Business252 accruals and modified following payments.
    // The supplied amounts include redemption on the final date.
    let payments = [
        (
            date!(2025 - 04 - 15),
            0.25396825396825395,
            10158.730158730159,
        ),
        (
            date!(2025 - 07 - 15),
            0.24603174603174602,
            9841.269841269841,
        ),
        (
            date!(2025 - 10 - 15),
            0.2619047619047619,
            10476.190476190477,
        ),
        (date!(2026 - 01 - 15), 0.25, 10000.0),
        (
            date!(2026 - 04 - 15),
            0.24603174603174602,
            9841.269841269841,
        ),
        (
            date!(2026 - 07 - 15),
            0.25396825396825395,
            10158.730158730159,
        ),
        (
            date!(2026 - 10 - 15),
            0.2619047619047619,
            10476.190476190477,
        ),
        (
            date!(2027 - 01 - 15),
            0.25396825396825395,
            10158.730158730159,
        ),
        (
            date!(2027 - 04 - 15),
            0.24603174603174602,
            9841.269841269841,
        ),
        (
            date!(2027 - 07 - 15),
            0.25793650793650796,
            10317.460317460318,
        ),
        (
            date!(2027 - 10 - 15),
            0.2619047619047619,
            10476.190476190477,
        ),
        (
            date!(2028 - 01 - 17),
            0.2619047619047619,
            10476.190476190477,
        ),
        (
            date!(2028 - 04 - 18),
            0.25396825396825395,
            10158.730158730159,
        ),
        (date!(2028 - 07 - 17), 0.25, 10000.0),
        (
            date!(2028 - 10 - 16),
            0.25793650793650796,
            10317.460317460318,
        ),
        (
            date!(2029 - 01 - 15),
            0.24603174603174602,
            9841.269841269841,
        ),
        (date!(2029 - 04 - 16), 0.25, 10000.0),
        (
            date!(2029 - 07 - 16),
            0.25396825396825395,
            10158.730158730159,
        ),
        (
            date!(2029 - 10 - 15),
            0.25793650793650796,
            10317.460317460318,
        ),
        (date!(2030 - 01 - 15), 0.25, 1010000.0),
    ];
    assert_eq!(payments.len(), sched.get_payment_dates().len());
    let mut flows = Vec::new();
    for (i, (date, expected, amount)) in payments.into_iter().enumerate() {
        let w = &sched.get_dates()[i..=i + 1];
        let yf = DayCount::Bus252
            .year_fraction(w[0], w[1], dc_ctx)
            .expect("bus");
        assert_close(yf, expected, 1e-14, "BUS/252 accrual");
        let pay = sched.get_payment_dates()[i];
        assert_eq!(date, pay);
        flows.push((pay, Money::new(amount, Currency::EUR).expect("m")));
    }

    let curve = DiscountCurve::builder("EUR-BUS252")
        .base_date(base)
        .day_count(DayCount::Bus252)
        .calendar_id("target2")
        .knots([
            (0.0, 1.0),
            (2.0, 0.9323938199059483),
            (6.0, 0.8105842459701871),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");

    let pv_base = npv(&curve, base, &flows, false).expect("pv");
    assert_close(
        pv_base.amount(),
        1_022_425.548_564_778_6,
        1e-6,
        "bus252 npv",
    );
    let horizon = date!(2026 - 01 - 15);
    let cond = curve.condition(horizon).expect("cond");
    let pv_cond = npv(&cond, horizon, &flows, false).expect("pv_cond");
    let pv_rel = npv(&curve, horizon, &flows, false).expect("pv_rel");
    assert_close(
        pv_cond.amount(),
        1_018_266.059_858_217_1,
        1e-7,
        "horizon bus252 npv",
    );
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

    // Independent Svensson factors at the ten ACT/365F dates, including
    // the parallel and triangular zero-rate shifts below.
    assert_close(pv0.amount(), 1_011_873.859_577_153_2, 1e-6, "NSS PV");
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
        .bump([MarketDataTarget::ParametricCurve(CurveId::new("USD-NSS"))
            .into_bump(BumpSpec::parallel_bp(10.0))])
        .expect("bpar");
    let pc_par = bumped_par
        .curve("USD-NSS")
        .and_then(CurveStorage::parametric)
        .expect("pc");
    let pv_par = npv(pc_par.as_ref(), base, &flows, false).expect("pv_par");
    assert_close(
        pv_par.amount(),
        1_003_538.252_721_254_1,
        1e-6,
        "parallel NSS PV",
    );
    let bumped_kr = ctx
        .bump([
            MarketDataTarget::ParametricCurve(CurveId::new("USD-NSS")).into_bump(
                BumpSpec::triangular_key_rate_bucket_bp(Some(2.0), 5.0, Some(10.0), 10.0),
            ),
        ])
        .expect("bkr");
    let pc_kr = bumped_kr
        .curve("USD-NSS")
        .and_then(CurveStorage::parametric)
        .expect("pckr");
    let pv_kr = npv(pc_kr.as_ref(), base, &flows, false).expect("pv_kr");
    assert_close(
        pv_kr.amount(),
        1_011_085.997_490_663_8,
        1e-6,
        "triangular NSS PV",
    );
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
    assert_close(eu_usd, 115.5, 1e-9, "eur/usd shocked");
    assert_close(eu_gbp, 92.4, 1e-9, "eur/gbp triangulated shock");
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
    let hier = HierarchyJson::default()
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
        .targets([MarketDataTarget::HazardCurve(CurveId::new("AAPL-HZD"))])
        .add_node("Equity")
        .targets([MarketDataTarget::VolSurface(CurveId::new("EQ-VOL"))])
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
            .homogeneous(125, 0.4)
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
        let hier = HierarchyJson::default()
            .add_node("Rates")
            .targets([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))])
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
        .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))
            .into_bump(BumpSpec::parallel_bp(5.0))])
        .expect("b1");
    let c2 = build_ctx(true)
        .condition(horizon)
        .expect("c2")
        .bump([MarketDataTarget::DiscountCurve(CurveId::new("USD-OIS"))
            .into_bump(BumpSpec::parallel_bp(5.0))])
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
fn t3_fa6_fa5_ledoit_wolf_plus_cholesky_psd_factor_roundtrip() {
    let t = 40_usize;
    let n = 8_usize;
    // NumPy PCG64, seed 1234. Independent Ledoit–Wolf covariance uses a
    // population covariance and Frobenius norms of centered outer products.
    #[derive(serde::Deserialize)]
    struct Panel {
        panel: Vec<f64>,
        shrinkage: f64,
        covariance: Vec<f64>,
        correlation: Vec<f64>,
    }
    let data: Panel = serde_json::from_str(include_str!("../math/fixtures/shrinkage_8.json"))
        .expect("factor panel");
    let lw = ledoit_wolf_shrinkage(&data.panel, t, n).expect("lw");
    validate_covariance_matrix(&lw.covariance, n).expect("valid");
    assert_close(lw.shrinkage, data.shrinkage, 1e-13, "shrinkage intensity");
    assert_eq!(lw.covariance.len(), data.covariance.len());
    for (&actual, expected) in lw.covariance.iter().zip(data.covariance) {
        assert_close(actual, expected, 1e-16, "shrunk covariance");
    }
    let corr = data.correlation;
    let factor = cholesky_psd(&corr, n, 1e-12).expect("fac");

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
        0.9627129408911995,
        0.8869204367171575,
        0.8105842459701871,
        0.6440364210831414,
    ]
    .into_boxed_slice();
    let interp = Interpolator::new(
        InterpStyle::LogLinear,
        knots,
        dfs,
        ExtrapolationPolicy::Extend,
    )
    .expect("interp");

    // Decimal log-linear factors and semiannual factors with a 125 bp spread.
    // Each inversion targets a quoted discount, independently of the direct call.
    let solver = BrentSolver::new(1e-12, 100).expect("brent");
    for (t, base, target) in [
        (0.5, 0.981179362242806, 0.9751990796737183),
        (1.0, 0.9627129408911995, 0.9510132449964672),
        (1.5, 0.9431782403996666, 0.926045607472268),
        (2.0, 0.9240399244450869, 0.9017334613195171),
        (2.5, 0.905289949868508, 0.8780595987539244),
        (3.0, 0.8869204367171575, 0.8550072628842249),
        (3.5, 0.8671875542922549, 0.8309067967052551),
        (4.0, 0.8478937040879159, 0.8074856577065689),
        (4.5, 0.8290291181804004, 0.7847246986385433),
        (5.0, 0.8105842459701871, 0.7626053114536865),
    ] {
        let quote = interp.interp(t).expect("discount");
        assert_close(quote, base, 1e-14, "base discount");
        assert_close(
            Compounding::SEMI_ANNUAL
                .spread_discount_factor(quote, t, 0.0125)
                .expect("factor"),
            target,
            1e-13,
            "spread discount",
        );
        let solved = solver
            .solve_in_bracket(
                |z| Ok(Compounding::SEMI_ANNUAL.spread_discount_factor(quote, t, z)? - target),
                -0.05,
                0.20,
            )
            .expect("solve");
        assert_close(solved, 0.0125, 1e-11, "z-spread inversion");
    }
}

#[test]
fn t3_fa6_fa6_gauss_hermite_binomial_mass_and_empirical_tail() {
    // NumPy 20-point probabilists' Hermite rule for 50 trials, marginal
    // probability .04 and correlation .25. Node, normal argument and CDF
    // are independently quoted. Scenario returns are 1000 midpoint quantiles.
    #[derive(serde::Deserialize)]
    struct Reference {
        nodes: Vec<(f64, f64, f64)>,
        mass: Vec<f64>,
        scenario_returns: Vec<f64>,
    }
    let data: Reference = serde_json::from_str(include_str!(
        "../math/fixtures/conditional_probabilities.json"
    ))
    .expect("reference");
    assert_close(
        standard_normal_inv_cdf(0.04).expect("threshold"),
        -1.75068607125217,
        1e-13,
        "threshold",
    );
    let gh = GaussHermiteQuadrature::new(20).expect("gh");
    assert_eq!(data.nodes.len(), 20);
    let mut rows = Vec::new();
    for &(_, argument, probability) in &data.nodes {
        let p = norm_cdf(argument).expect("cdf");
        assert_close(p, probability, 1e-14, "conditional probability");
        let mut masses = Vec::new();
        binomial_pmf_all_into(&mut masses, 50, p).expect("binomial");
        assert_eq!(masses.len(), 51);
        rows.push(masses);
    }
    assert_eq!(data.mass.len(), 51);
    // A probability can be representable before weighting and too small
    // afterwards. Decimal binomial tails and Hermite weights place exactly
    // four products below half the least positive binary64 subnormal.

    for (k, expected) in data.mass.iter().enumerate() {
        let mut points = data.nodes.iter().zip(&rows);
        let value = gh.integrate(|z| {
            let (&(node, _, _), row) = points.next().expect("quadrature node");
            assert_close(z, node, 1e-13, "node");
            Ok(row[k])
        });
        match k {
            32 | 33 | 39 | 46 => {
                let error = value.expect_err("weighted binomial tail underflow");
                assert!(
                    matches!(error,finstack_quant_core::Error::Input(finstack_quant_core::InputError::SolverConvergenceFailed{ref reason,..}) if reason.contains("underflowed to zero"))
                );
            }
            _ => {
                assert!(points.next().is_none());
                assert_close(
                    value.expect("integral"),
                    *expected,
                    1e-13,
                    "integrated probability",
                );
            }
        }
    }
    let mut samples = rows.into_iter();
    let mass = gh
        .integrate(|_| neumaier_sum(samples.next().expect("conditional masses")))
        .expect("mass");
    assert_close(mass, 1.0, 1e-13, "mass");
    assert_eq!(data.scenario_returns.len(), 1000);
    assert_close(
        mean(&data.scenario_returns).expect("mean").expect("sample"),
        -0.03996,
        1e-14,
        "empirical mean",
    );
    assert_close(
        expected_shortfall(&data.scenario_returns, 0.95).expect("tail"),
        -0.2252,
        1e-14,
        "empirical tail",
    );
}

#[test]
fn t3_fa6_fa6_piecewise_vol_and_gauss_legendre() {
    let pw =
        PiecewiseConstantCurve::new(vec![0.0, 0.5, 1.5, 3.0], vec![0.008, 0.012, 0.015, 0.010])
            .expect("pw");
    let kappa = 0.07;
    let anchor = 5.0;
    let analytic = pw.integrate(kappa, anchor, 0.25, 4.5).expect("int");

    // Analytic exponential antiderivative on each of the four intervals.
    assert_close(
        analytic,
        0.00044691972778461854,
        1e-13,
        "piecewise integral",
    );
    let quad = gauss_legendre_integrate_composite(|x| Ok(x.exp()), 0.0, 1.0, 16, 2).expect("gl");
    assert_close(quad, 1.7182818284590453, 1e-13, "exponential integral");
}

#[test]
fn t3_fa5_fa5_ols_plus_realized_variance_ohlc_volatility_beta() {
    // Sixty observations from a seeded NumPy PCG64 factor panel (seed 2025).
    // The opening close is included in each close series. Reference statistics
    // use NumPy log differences, sample variances and an SVD least-squares fit.
    let [m_close, s_close, o, h, l]: [Vec<f64>; 5] =
        serde_json::from_str(include_str!("../math/fixtures/ohlc.json"))
            .expect("OHLC observations");
    let n = 60;
    let c = &s_close[1..];

    let yz = realized_variance_ohlc(OhlcParams {
        open: &o,
        high: &h,
        low: &l,
        close: c,
        method: RealizedVarMethod::YangZhang,
        annualization_factor: 252.0,
        previous_close: Some(50.0),
    })
    .expect("yz")
    .expect("s");
    let gk = realized_variance_ohlc(OhlcParams {
        open: &o,
        high: &h,
        low: &l,
        close: c,
        method: RealizedVarMethod::GarmanKlass,
        annualization_factor: 252.0,
        previous_close: None,
    })
    .expect("gk")
    .expect("s");
    let c2c = realized_variance_ohlc(OhlcParams {
        open: &o,
        high: &h,
        low: &l,
        close: c,
        method: RealizedVarMethod::CloseToClose,
        annualization_factor: 252.0,
        previous_close: Some(50.0),
    })
    .expect("c2c")
    .expect("s");
    let rv_close = realized_variance(&s_close, 252.0).expect("rv").expect("s");
    assert_close(c2c, rv_close, 1e-13, "c2c ohlc vs realized_variance");

    assert_close(c2c, 0.1141091645132707, 1e-13, "close variance");
    assert_close(gk, 0.05391198313199863, 1e-12, "Garman-Klass");
    assert_close(yz, 0.05434319993448211, 1e-12, "Yang-Zhang");

    let x_ret = log_returns(&m_close).expect("xm");
    let y_ret = log_returns(&s_close).expect("ys");
    let fit = ols(&x_ret, n, 1, &y_ret, true).expect("ols");
    let var_x = variance(&x_ret).expect("vx").expect("s");
    let var_y = variance(&y_ret).expect("vy").expect("s");
    let var_resid = variance(&fit.residuals).expect("vr").expect("s");
    assert_close(var_x, 0.00018858529911883326, 1e-13, "market variance");
    assert_close(var_y, 0.00046014471868586695, 1e-13, "asset variance");
    assert_close(var_resid, 2.0115710297115724e-5, 1e-13, "residual variance");
    assert_close(
        covariance(&x_ret, &y_ret)
            .expect("covariance")
            .expect("observed"),
        0.0002880677041390725,
        1e-13,
        "covariance",
    );
    assert_close(
        correlation(&x_ret, &y_ret)
            .expect("correlation")
            .expect("observed"),
        0.9778977187474035,
        1e-12,
        "correlation",
    );
    assert_close(fit.coefficients[0], 1.5275194062584507, 1e-12, "beta");
    assert_close(
        fit.intercept.expect("alpha"),
        0.00013042116609772369,
        1e-12,
        "intercept",
    );
    assert_close(fit.r_squared, 0.9562839483313759, 1e-12, "r2");
    assert!((fit.coefficients[0] - 1.5).abs() < 0.25);
}
