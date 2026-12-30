//! Tier 2: Boundary, corner-case, extreme-domain, and negative/error-handling tests.
//!
//! 40 cohesive tests (5 per FA across FA1–FA8) using public `finstack_quant_core` APIs only.

use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::market_data::hierarchy_json::HierarchyJson;
use finstack_quant_core::canonical::{content_hash, to_canonical_bytes};
use finstack_quant_core::cashflow::{flat_discount_factor, irr, npv, npv_amounts, xirr};
use finstack_quant_core::config::{ConfigExtensions, FinstackConfig, RoundingMode};
use finstack_quant_core::contract::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::*;
use finstack_quant_core::decimal::{f64_to_decimal, parse_decimal};
use finstack_quant_core::expr::{
    BinOp, CompiledExpr, Expr, ExprNode, Function, SimpleContext, UnaryOp,
};
use finstack_quant_core::market_data::bumps::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::{
    HierarchyTarget, MarketDataHierarchy, TagFilter, TagPredicate,
};
use finstack_quant_core::market_data::scalars::*;
use finstack_quant_core::market_data::surfaces::*;
use finstack_quant_core::market_data::term_structures::*;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::distributions::*;
use finstack_quant_core::math::integration::*;
use finstack_quant_core::math::interp::*;
use finstack_quant_core::math::linalg::*;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::random::*;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::solver_multi::{LevenbergMarquardtSolver, LmTerminationReason};
use finstack_quant_core::math::special_functions::*;
use finstack_quant_core::math::stats::*;
use finstack_quant_core::math::summation::{NeumaierAccumulator, kahan_sum, neumaier_sum};
use finstack_quant_core::math::{Compounding, clamp, round_half_away, z_spread_discount_factor};
use finstack_quant_core::money::fx::{
    FxConfig, FxConversionPolicy, FxMatrix, FxProvider, FxQuery, SimpleFxProvider, invert_fx_rate,
};
use finstack_quant_core::money::{FormatOpts, Money};
use finstack_quant_core::parallel::try_map_ordered;
use finstack_quant_core::rating_scales::{RatingLevel, ScorecardScale};
use finstack_quant_core::types::{
    BarrierDirection, BarrierType, Bps, CreditRating, CurveId, PayoutTiming, Rate,
};
use finstack_quant_core::wire::{DecimalWire, SchemaVersion, serde_label, serde_parse};
use finstack_quant_core::{Error, ErrorKind, InputError, NonFiniteKind};
use rust_decimal::Decimal;
use serde::{Serialize, Serializer};
use serde_json::json;
use time::{Duration, Month};

type Res = Result<(), Box<dyn std::error::Error>>;

/// Freshly allocated binomial PMF for `n` trials with success probability `p`.
fn dense_pmf(n: usize, p: f64) -> finstack_quant_core::Result<Vec<f64>> {
    let mut out = Vec::new();
    binomial_pmf_all_into(&mut out, n, p)?;
    Ok(out)
}
fn dt(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("m"), d).expect("d")
}
fn some(v: Option<f64>) -> f64 {
    v.expect("Some")
}
fn usd(n: i64) -> Money {
    Money::from((n, Currency::USD))
}
fn mstr(s: &str, c: Currency) -> Money {
    Money::from_decimal_str(s, c).expect("m")
}
fn fxq(f: Currency, t: Currency, on: Date) -> FxQuery {
    FxQuery::new(f, t, on, FxConversionPolicy::CashflowDate)
}
fn bx(s: &[f64]) -> Box<[f64]> {
    s.to_vec().into_boxed_slice()
}
fn col(n: &str) -> Expr {
    Expr::column(n)
}
fn lit(v: f64) -> Expr {
    Expr::literal(v)
}
fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    Expr::bin_op(op, a, b)
}
fn flat_dc(id: &str, r: f64) -> DiscountCurve {
    DiscountCurve::flat(id, dt(2025, 1, 1), r, DayCount::Act365F).expect("dc")
}
fn flat_hc(id: &str, h: f64) -> HazardCurve {
    HazardCurve::flat(id, dt(2025, 1, 1), h, 0.4, DayCount::Act365F).expect("hc")
}
fn dc_b(id: &str, spec: BumpSpec) -> MarketBump {
    MarketDataTarget::DiscountCurve(CurveId::new(id)).into_bump(spec)
}
fn add_spec(value: f64) -> BumpSpec {
    BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value,
        bump_type: BumpType::Parallel,
    }
}
fn mk_dc(
    id: &str,
    base: Date,
    ks: &[(f64, f64)],
    st: InterpStyle,
    ex: ExtrapolationPolicy,
) -> finstack_quant_core::Result<DiscountCurve> {
    DiscountCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(ks.iter().copied())
        .interp(st)
        .extrapolation(ex)
        .build()
}
fn mk_hc(id: &str, base: Date, ks: &[(f64, f64)]) -> finstack_quant_core::Result<HazardCurve> {
    HazardCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots(ks.iter().copied())
        .build()
}
fn mk_inf(
    id: &str,
    base: Date,
    ks: &[(f64, f64)],
    st: InterpStyle,
    ex: ExtrapolationPolicy,
) -> finstack_quant_core::Result<InflationCurve> {
    InflationCurve::builder(id)
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(ks.iter().copied())
        .interp(st)
        .extrapolation(ex)
        .build()
}
fn mk_px(
    id: &str,
    kind: PriceCurveKind,
    base: Date,
    ks: &[(f64, f64)],
) -> finstack_quant_core::Result<PriceCurve> {
    PriceCurve::builder(id)
        .kind(kind)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(ks.iter().copied())
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
}
fn mk_param(
    id: &str,
    base: Date,
    model: NelsonSiegelModel,
) -> finstack_quant_core::Result<ParametricCurve> {
    ParametricCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .model(model)
        .build()
}
fn mk_vs(
    id: &str,
    ex: &[f64],
    st: &[f64],
    vols: &[f64],
) -> finstack_quant_core::Result<VolSurface> {
    let opts = VolGridOpts {
        secondary_axis: VolSurfaceAxis::Strike,
        quote_type: VolQuoteType::BlackLognormal,
        interpolation_mode: VolInterpolationMode::Vol,
    };
    VolSurface::from_grid(id, ex, st, vols, opts, None)
}
fn mk_ts(
    id: &str,
    pts: Vec<(Date, f64)>,
    ccy: Option<Currency>,
    it: SeriesInterpolation,
    ex: SeriesExtrapolation,
) -> finstack_quant_core::Result<ScalarTimeSeries> {
    ScalarTimeSeries::new(id, pts, ccy, it, ex)
}
fn mk_sched(
    s: Date,
    e: Date,
    f: Tenor,
    sb: StubKind,
    g: GridMode,
) -> finstack_quant_core::Result<Schedule> {
    Schedule::builder(s, e)?
        .frequency(f)
        .stub_rule(sb)
        .grid(g)
        .unadjusted()
        .build()
}
fn dctx_isma(f: Tenor, cp: Option<(Date, Date)>) -> DayCountContext<'static> {
    DayCountContext {
        frequency: Some(f),
        coupon_period: cp,
        ..DayCountContext::default()
    }
}
fn dctx_bus<'a>(cal: &'a dyn HolidayCalendar, basis: Option<u16>) -> DayCountContext<'a> {
    DayCountContext {
        calendar: Some(cal),
        bus_basis: basis,
        ..DayCountContext::default()
    }
}
fn rv_ohlc(
    o: &[f64],
    h: &[f64],
    l: &[f64],
    c: &[f64],
    m: RealizedVarMethod,
    ann: f64,
    prev: Option<f64>,
) -> finstack_quant_core::Result<Option<f64>> {
    realized_variance_ohlc(OhlcParams {
        open: o,
        high: h,
        low: l,
        close: c,
        method: m,
        annualization_factor: ann,
        previous_close: prev,
    })
}
fn nc_opts(max_iter: usize, tol: f64) -> NearestCorrelationOpts {
    NearestCorrelationOpts::new(tol, max_iter, f64::EPSILON, 1000, 1e-10, 10.0)
        .expect("valid controls")
}
fn push_diag(rep: &mut ValidationReport, code: &'static str, sev: Severity) {
    rep.push(Diagnostic::new(code, LoadPhase::Semantic, sev, code));
}
fn mk_hier_fixture() -> finstack_quant_core::Result<MarketDataHierarchy> {
    HierarchyJson::default()
        .add_node("Rates/USD")
        .tag("region", "US")
        .targets([MarketDataTarget::DiscountCurve(CurveId::new("OIS"))])
        .build()
}
fn assert_state_err(v: &serde_json::Value) {
    let bytes = serde_json::to_vec(v).expect("ser");
    assert!(MarketContext::from_state_slice(&bytes, &LoadLimits::default()).is_err());
}
fn is_val<T>(res: finstack_quant_core::Result<T>) {
    match res {
        Err(Error::Validation(_)) => {}
        Err(e) => panic!("expected Validation, got Err({e:?})"),
        Ok(_) => panic!("expected Validation, got Ok"),
    }
}
macro_rules! is_err {
    ($res:expr, $pat:pat) => {
        match $res {
            Err($pat) => {}
            Err(e) => panic!("unexpected Err({e:?})"),
            Ok(_) => panic!("expected error, got Ok"),
        }
    };
}
macro_rules! err_in {
    ($res:expr, $pat:pat) => {
        match $res {
            Err(Error::Input($pat)) => {}
            Err(e) => panic!("expected InputError, got Err({e:?})"),
            Ok(_) => panic!("expected InputError, got Ok"),
        }
    };
}
// A provider with no revision contract. All quote lookup, reciprocal and
// invalid-rate handling stays in the production provider.
struct UnrevisionedFx(SimpleFxProvider);
impl FxProvider for UnrevisionedFx {
    fn rate(
        &self,
        from: Currency,
        to: Currency,
        on: Date,
        policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        self.0.rate(from, to, on, policy)
    }
}

// Invalid external records cannot be built with DiscountCurve. Use only
// these raw inputs so the normal df_between_dates validation runs.
struct BadDfCurve {
    id: CurveId,
    base: Date,
    records: [(f64, f64); 2],
}
impl Discounting for BadDfCurve {
    fn id(&self) -> &CurveId {
        &self.id
    }
    fn base_date(&self) -> Date {
        self.base
    }
    fn df(&self, t: f64) -> finstack_quant_core::Result<f64> {
        self.records
            .iter()
            .find(|(time, _)| t.to_bits() == time.to_bits())
            .map(|(_, df)| *df)
            .ok_or_else(|| Error::Internal(format!("unlisted discount factor at {t}")))
    }
    fn instantaneous_forward(&self, _t: f64) -> finstack_quant_core::Result<f64> {
        Err(Error::Internal("unexpected forward query".into()))
    }
}

// =============================================================================
// FA1 — Dates, Calendars, DayCounts, Schedules & Periods (5 tests)
// =============================================================================

#[test]
fn fa1_t2_calendar_coverage_long_closure_and_exhaustion() -> Res {
    use InputError::{CalendarNotFound, InvalidDate};
    let jp = calendar_by_id_strict("jpto")?;
    let hk = calendar_by_id_strict("hkhk")?;
    let jt = calendar_by_id_strict("nyse+jpto")?;
    let t2 = calendar_by_id_strict("target2")?;
    let us = calendar_by_id_strict("usny")?;

    assert!(jp.is_holiday(dt(2150, 12, 31)).is_ok() && hk.is_holiday(dt(2150, 12, 31)).is_ok());
    is_val(jp.is_holiday(dt(2151, 1, 1)));
    is_val(hk.is_holiday(dt(2151, 1, 1)));
    is_val(jt.is_holiday(dt(2151, 1, 1)));
    assert!(t2.is_holiday(dt(1999, 1, 4)).is_ok() && us.is_holiday(dt(1971, 1, 1)).is_ok());
    is_val(t2.is_holiday(dt(1999, 1, 3)));
    is_val(us.is_holiday(dt(1970, 12, 31)));

    for bad in ["", "nonexistent_cal", "nyse+bogus"] {
        let e = calendar_by_id_strict(bad).err().expect("err");
        assert!(
            e.kind() == ErrorKind::NotFound && matches!(e, Error::Input(CalendarNotFound { .. }))
        );
    }
    for m in ["+", "+nyse", "nyse+", "nyse++gblo"] {
        assert!(matches!(
            calendar_by_id_strict(m).err(),
            Some(Error::Validation(_))
        ));
    }
    is_val(t2.count_business_days(dt(2025, 1, 10), dt(2025, 1, 5)));

    // TARGET2 closes for Good Friday, the weekend and Easter Monday.
    // Full-range exhaustion and the 130-day closure are exercised with
    // Calendar::new in the calendar unit suite.
    let good_friday = dt(2025, 4, 18);
    let tuesday = dt(2025, 4, 22);
    assert_eq!(
        adjust(good_friday, BusinessDayConvention::Following, t2)?,
        tuesday
    );
    assert_eq!(good_friday.add_business_days(1, t2)?, tuesday);
    assert_eq!(good_friday.add_business_days(0, t2)?, good_friday);
    is_val(dt(2025, 1, 2).add_business_days(i32::MIN, t2));
    // `HolidayCalendar` is an open trait: a caller's calendar with no
    // business day must exhaust the search instead of looping or panicking.
    use InputError::AdjustmentFailed;
    let closed = crate::support::AllClosedCalendar;
    let md = dt(9999, 12, 1);
    err_in!(
        adjust(md, BusinessDayConvention::Following, &closed),
        AdjustmentFailed { .. }
    );
    err_in!(md.add_business_days(1, &closed), AdjustmentFailed { .. });
    assert!(md.add_business_days(0, &closed)? == md);
    let feb = create_date(2025, Month::February, 29);
    err_in!(
        feb,
        InvalidDate {
            year: 2025,
            month: 2,
            day: 29
        }
    );
    assert!(create_date(2024, Month::February, 30).is_err());
    is_val(date_from_epoch_days(i32::MAX));
    is_val(date_from_epoch_days(i32::MIN));
    Ok(())
}

#[test]
fn fa1_t2_daycount_missing_invalid_context_and_equal_date_validation() -> Res {
    use DayCount::*;
    use InputError::*;
    assert!("not_a_daycount".parse::<DayCount>().is_err());
    let (d0, d1, def) = (dt(2025, 1, 1), dt(2025, 6, 1), DayCountContext::default());
    let ny = calendar_by_id_strict("nyse")?;
    err_in!(Act365F.year_fraction(d1, d0, def), InvalidDateRange);
    err_in!(Bus252.year_fraction(d0, d0, def), MissingCalendarForBus252);
    is_val(Bus252.year_fraction(d0, d0, dctx_bus(ny, Some(0))));
    err_in!(
        ActActIsma.year_fraction(d0, d1, def),
        MissingFrequencyForActActIsma
    );
    let wk = dctx_isma(Tenor::weekly(), Some((d0, d1)));
    err_in!(
        ActActIsma.year_fraction(d0, d1, wk),
        ActActIsmaUnsupportedFrequency { .. }
    );
    let nc = dctx_isma(Tenor::semi_annual(), None);
    err_in!(
        ActActIsma.year_fraction(d0, d1, nc),
        MissingCouponPeriodForActActIsma
    );
    let off = dctx_isma(Tenor::semi_annual(), Some((d0, dt(2025, 6, 15))));
    is_val(ActActIsma.year_fraction(d0, d0, off));
    is_val(Act365L.year_fraction(d0, d1, def));
    is_val(ThirtyE360Isda.year_fraction(d0, d0, def));
    Ok(())
}

#[test]
fn fa1_t2_schedule_invalid_specs_stubs_grids_and_shape_violations() -> Res {
    use GridMode::{EndOfMonth, Natural, QuarterlyImm};
    use InputError::{InvalidDateRange, NonIntegerScheduleTenor};
    let (d0, d1) = (dt(2025, 1, 15), dt(2025, 8, 1));
    err_in!(Schedule::builder(d0, d0), InvalidDateRange);
    err_in!(Schedule::builder(d1, d0), InvalidDateRange);
    is_val(Schedule::builder(d0, d1)?.build());
    let (q, m, sn) = (Tenor::quarterly(), Tenor::monthly(), StubKind::None);
    err_in!(mk_sched(d0, d1, q, sn, Natural), NonIntegerScheduleTenor);
    is_val(mk_sched(d0, dt(2025, 6, 30), m, sn, EndOfMonth));
    is_val(mk_sched(
        dt(2025, 3, 20),
        dt(2025, 12, 20),
        q,
        sn,
        QuarterlyImm,
    ));
    let b = Schedule::builder(d0, dt(2025, 4, 15))?
        .frequency(m)
        .stub_rule(sn)
        .grid(Natural);
    is_val(b.clone().unadjusted().payment_lag_days(2).build());
    let bf = b.adjust_with(BusinessDayConvention::Following, "nyse");
    is_val(bf.fixing_lag_business_days(-1).build());
    is_val(Schedule::new(vec![d0], vec![], vec![]));
    is_val(Schedule::new(vec![d0, d0], vec![d0], vec![]));
    is_val(Schedule::new(vec![d0, d1], vec![d1, d1], vec![]));
    is_val(Schedule::new(vec![d0, d1], vec![d1], vec![d0, d1]));
    Ok(())
}

#[test]
fn fa1_t2_periods_and_ltm_boundary_and_error_cases() -> Res {
    for bad in ["Quarterly", " quarterly", "Q"] {
        is_val(PeriodKind::from_str(bad));
    }
    let fy: PeriodId = "FY2025Q1".parse()?;
    is_val(fy.bounds());
    let fcal = PeriodCalendar::Fiscal(FiscalConfig::new(10, 1)?);
    is_val(PeriodId::quarter(2025, 1)?.shift(1, fcal));
    is_val(build_periods("2025Q1..2025Q4", Some("2025M06")));
    is_val(build_periods("2025Q4..2025Q1", None));
    is_val(build_periods("2025D001..2400D001", None));

    is_val(PeriodPlan::new(PeriodCalendar::Gregorian, vec![])?.validate_canonical());
    let q1 = Period::new(
        PeriodId::quarter(2025, 1)?,
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        true,
    )?;
    let q3 = Period::new(
        PeriodId::quarter(2025, 3)?,
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        true,
    )?;
    is_val(PeriodPlan::new(PeriodCalendar::Gregorian, vec![q1, q3])?.validate_canonical());

    let wk = build_periods("2025W01..2025W10", None)?;
    is_val(ltm_window(PeriodId::week(2025, 5)?, &wk));
    let qp = build_periods("2025Q1..2025Q4", None)?;
    is_val(ltm_window(PeriodId::quarter(2024, 4)?, &qp));
    let p = ltm_window(PeriodId::quarter(2025, 2)?, &qp)?;
    assert!(!p.is_complete() && p.slots.len() == 2 && p.missing == 2 && p.required() == 4);
    Ok(())
}

#[test]
fn fa1_t2_tenor_and_volatility_clock_rejections() -> Res {
    use InputError::{InvalidDateRange, InvalidTenor, MissingCalendarForBus252};
    err_in!(Tenor::new(0, TenorUnit::Months), InvalidTenor { .. });
    for bad in [
        "",
        "XYZ",
        "0M",
        "-1Y",
        "ON",
        "3MM",
        "178956971Y",
        "2147483648M",
    ] {
        err_in!(Tenor::parse(bad), InvalidTenor { .. });
    }
    err_in!(Tenor::weekly().payments_per_year(), InvalidTenor { .. });
    err_in!(Tenor::from_payments_per_year(5), InvalidTenor { .. });
    is_val(Tenor::monthly().add_to_date(dt(2025, 1, 15), None, BusinessDayConvention::Following));

    let (rd, def) = (dt(2025, 1, 15), DayCountContextState::default());
    is_val(VolatilityClock::new(rd, DayCount::OneOne, def.clone()));
    err_in!(
        VolatilityClock::new(rd, DayCount::Bus252, def.clone()),
        MissingCalendarForBus252
    );
    let vc = VolatilityClock::new(rd, DayCount::Act365F, def)?;
    err_in!(vc.expiry_time(dt(2025, 1, 14)), InvalidDateRange);
    Ok(())
}

// =============================================================================
// FA2 — Expression DAG Evaluation (5 tests)
// =============================================================================

#[test]
fn fa2_t2_compile_rejects_nonfinite_statements_fns_and_bad_arities() {
    use Function::*;
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        is_val(CompiledExpr::new(lit(bad)));
    }
    is_val(CompiledExpr::new(Expr::cs_ref("debt", "total")));
    is_val(CompiledExpr::new(Expr {
        node: ExprNode::MoneyLiteral(usd(10)),
    }));
    for f in [Lag, RollingMean, CumSum, Ttm, Sum, Coalesce] {
        is_val(CompiledExpr::new(Expr::call(f, vec![col("x")])));
    }
    is_val(CompiledExpr::new(Expr::call(Abs, vec![])));
    is_val(CompiledExpr::new(Expr::call(Pow, vec![col("x")])));
    is_val(CompiledExpr::new(Expr::call(
        Clamp,
        vec![col("x"), lit(0.0)],
    )));
    is_val(CompiledExpr::new(Expr::call(
        Round,
        vec![col("x"), col("d")],
    )));
    is_val(CompiledExpr::new(Expr::call(
        Round,
        vec![col("x"), lit(1.5)],
    )));
}

#[test]
fn fa2_t2_compile_depth_and_occurrence_limits() -> Res {
    let mut e = col("x");
    for _ in 0..511 {
        e = Expr::unary_op(UnaryOp::Neg, e);
    }
    assert!(
        CompiledExpr::new(e.clone())?.eval(&SimpleContext::new(["x"])?, &[&[3.0]], 1)? == [-3.0]
    );
    is_val(CompiledExpr::new(Expr::unary_op(UnaryOp::Neg, e)));
    fn bal(n: usize) -> Expr {
        if n <= 1 {
            return lit(1.0);
        }
        let (l, r) = ((n - 1) / 2, (n - 1) - (n - 1) / 2);
        if l == 0 {
            Expr::unary_op(UnaryOp::Neg, bal(r))
        } else {
            bin(BinOp::Add, bal(l), bal(r))
        }
    }
    assert!(CompiledExpr::new(bal(100_000)).is_ok());
    is_val(CompiledExpr::new(bal(100_001)));
    Ok(())
}

#[test]
fn fa2_t2_eval_preflight_zero_rows_and_unused_infinities() -> Res {
    is_val(SimpleContext::new(["x", "x"]));
    let ctx = SimpleContext::new(["x"])?;
    let c = CompiledExpr::new(col("x"))?;
    assert!(c.eval(&ctx, &[&[]], 0)?.is_empty());
    is_val(c.eval(&ctx, &[], 0));
    is_val(c.eval(&ctx, &[&[1.0]], 0));
    let err = CompiledExpr::new(col("missing"))?
        .eval(&ctx, &[&[]], 0)
        .unwrap_err();
    assert!(
        err.kind() == ErrorKind::NotFound
            && matches!(err, Error::Input(InputError::NotFound { .. }))
    );

    let ctx2 = SimpleContext::new(["used", "unused"])?;
    let cu = CompiledExpr::new(col("used"))?;
    is_val(cu.eval(&ctx2, &[&[f64::INFINITY], &[1.0]], 1));
    is_val(cu.eval(&ctx2, &[&[1.0], &[f64::NEG_INFINITY]], 1));
    Ok(())
}

#[test]
fn fa2_t2_runtime_domain_and_overflow_errors_report_exact_row() -> Res {
    use BinOp::{Add, Div, Mod, Mul};
    use Function::*;
    let ctx = SimpleContext::new(["x", "y"])?;
    let r2 = |ast: Expr, xs: &[f64; 4], ys: &[f64; 4]| {
        let e = CompiledExpr::new(ast)
            .expect("c")
            .eval(&ctx, &[xs, ys], 4)
            .unwrap_err();
        assert!(
            e.kind() == ErrorKind::Computation
                && matches!(e, Error::ExpressionEvaluation { row: 2, .. })
        );
    };
    let z4 = [0.0; 4];
    r2(
        bin(Div, col("x"), col("y")),
        &[1.0, f64::NAN, 1.0, 2.0],
        &[2.0, 0.0, -0.0, 1.0],
    );
    r2(
        bin(Mod, col("x"), col("y")),
        &[1.0, 2.0, 3.0, 4.0],
        &[1.0, 1.0, 0.0, 1.0],
    );
    r2(
        bin(Add, col("x"), col("y")),
        &[1.0, 2.0, f64::MAX, 1.0],
        &[1.0, 2.0, f64::MAX, 1.0],
    );
    r2(
        bin(Mul, col("x"), col("y")),
        &[1.0, 2.0, f64::MAX, 1.0],
        &[1.0, 2.0, 2.0, 1.0],
    );
    r2(
        bin(Div, col("x"), col("y")),
        &[1.0, 2.0, f64::MAX, 1.0],
        &[1.0, 2.0, 0.5, 1.0],
    );
    r2(
        Expr::call(Exp, vec![col("x")]),
        &[0.0, 1.0, 1_000.0, 0.0],
        &z4,
    );
    r2(
        Expr::call(Sqrt, vec![col("x")]),
        &[0.0, f64::NAN, -1.0, 4.0],
        &z4,
    );
    r2(Expr::call(Ln, vec![col("x")]), &[1.0, 2.0, 0.0, 3.0], &z4);
    r2(
        Expr::call(Log10, vec![col("x")]),
        &[1.0, 10.0, -1.0, 100.0],
        &z4,
    );
    r2(
        Expr::call(Pow, vec![col("x"), col("y")]),
        &[2.0, 3.0, -2.0, 4.0],
        &[2.0, 2.0, 0.5, 2.0],
    );
    let bcl = Expr::call(Clamp, vec![col("x"), lit(10.0), lit(2.0)]);
    r2(bcl.clone(), &[f64::NAN, f64::NAN, 5.0, f64::NAN], &z4);
    assert!(CompiledExpr::new(bcl)?.eval(&ctx, &[&[f64::NAN], &[0.0]], 1)?[0].is_nan());
    Ok(())
}

#[test]
fn fa2_t2_eager_error_propagation_in_unselected_branches() -> Res {
    let ctx = SimpleContext::new(["x"])?;
    let div0 = bin(BinOp::Div, lit(1.0), lit(0.0));
    let asts = [
        Expr::if_then_else(lit(1.0), lit(42.0), div0.clone()),
        Expr::if_then_else(
            lit(0.0),
            Expr::call(Function::Sqrt, vec![lit(-1.0)]),
            lit(42.0),
        ),
        bin(
            BinOp::And,
            lit(0.0),
            Expr::call(Function::Ln, vec![lit(-1.0)]),
        ),
        bin(BinOp::Or, lit(1.0), div0),
    ];
    for ast in asts {
        let r = CompiledExpr::new(ast)?.eval(&ctx, &[&[1.0]], 1);
        is_err!(r, Error::ExpressionEvaluation { row: 0, .. });
    }
    Ok(())
}

// =============================================================================
// FA3 — Money, Decimal, Currency & FX Matrix (5 tests)
// =============================================================================

#[test]
fn fa3_t2_decimal_boundary_and_malformed_rejections() {
    use InputError::{ConversionOverflow, NonFiniteValue};
    assert!(
        parse_decimal("79228162514264337593543950335").is_ok() && parse_decimal("1e-28").is_ok()
    );
    let bad1 = [
        "79228162514264337593543950336",
        "1e29",
        "1e-29",
        "0.10000000000000000000000000001",
    ];
    let bad2 = [
        "",
        "1_000",
        "1,000",
        "NaN",
        "inf",
        "1e",
        "0e99999999999999999999",
    ];
    for bad in bad1.into_iter().chain(bad2) {
        is_val(parse_decimal(bad));
    }
    err_in!(
        f64_to_decimal(f64::NAN),
        NonFiniteValue {
            kind: NonFiniteKind::NaN
        }
    );
    err_in!(
        f64_to_decimal(f64::INFINITY),
        NonFiniteValue {
            kind: NonFiniteKind::PosInfinity
        }
    );
    err_in!(
        f64_to_decimal(f64::NEG_INFINITY),
        NonFiniteValue {
            kind: NonFiniteKind::NegInfinity
        }
    );
    err_in!(f64_to_decimal(1e-29), ConversionOverflow);
    err_in!(f64_to_decimal(1e100), ConversionOverflow);
}

#[test]
fn fa3_t2_money_overflow_underflow_mismatch_and_config_errors() -> Res {
    use Currency::{EUR, USD};
    use InputError::{ConversionOverflow, DecimalUnderflow, InvalidFxRate, NonFiniteValue};
    err_in!(
        mstr("10000000000000000000000000000", USD).checked_add(mstr("0.01", USD)),
        ConversionOverflow
    );
    let tiny = mstr("0.0000000000000000000000000005", USD);
    err_in!(tiny.checked_mul(Decimal::new(1, 1)), DecimalUnderflow);
    assert!(tiny.checked_mul(Decimal::ZERO)? == Money::zero(USD));

    let m = usd(100);
    is_val(m.checked_div(Decimal::ZERO));
    is_val(m.checked_div_f64(0.0));
    is_val(m.checked_div_f64(-0.0));
    err_in!(m.checked_mul_f64(f64::NAN), NonFiniteValue { .. });
    let eur = Money::from((100_i64, EUR));
    for result in [m.checked_add(eur), m.checked_sub(eur)] {
        assert!(matches!(
            result,
            Err(Error::CurrencyMismatch {
                expected: USD,
                actual: EUR
            })
        ));
    }
    is_val(m.round_to_scale(29, RoundingMode::Bankers));
    is_val(FormatOpts::new(Some(29), None, None, None));
    is_val(FormatOpts::new(None, None, Some(", "), None));

    assert!(eur.convert_at_rate(EUR, Decimal::ONE)? == eur);
    is_val(eur.convert_at_rate(EUR, Decimal::new(101, 2)));
    for bad in [0.0, -1.0, f64::NAN] {
        err_in!(eur.convert_at_rate_f64(USD, bad), InvalidFxRate { .. });
    }
    is_val(FinstackConfig::default().with_ingest_scale(USD, 2));
    Ok(())
}

#[test]
fn fa3_t2_currency_negative_and_ambiguous_numeric_codes() {
    for bad in [
        "XXX", "XAU", "XDR", " USD ", "USD\n", "", "é€x", "XXXX", "Z",
    ] {
        let e = Currency::from_str(bad).unwrap_err();
        assert!(e.kind() == ErrorKind::Validation && matches!(e, Error::Validation(_)));
    }
    assert!(serde_json::from_str::<Currency>("not json").is_err());
    assert!(serde_json::from_str::<Currency>("\"ZZZZZ\"").is_err());
    let amb = Currency::try_from(532_u16).unwrap_err();
    assert!(
        matches!(amb, Error::Validation(_))
            && amb.to_string().contains("ANG")
            && amb.to_string().contains("XCG")
    );
    is_val(Currency::try_from(0_u16));
    is_val(Currency::try_from(999_u16));
}

#[test]
fn fa3_t2_fx_matrix_invalid_rates_atomicity_and_zero_capacity() -> Res {
    use Currency::*;
    use InputError::{InvalidFxRate, NonFiniteValue};
    let prov = Arc::new(SimpleFxProvider::new());
    let zcfg = FxConfig {
        pivot_currency: None,
        cache_capacity: 0,
    };
    is_val(FxMatrix::with_config(Arc::clone(&prov) as Arc<_>, zcfg));

    let m = FxMatrix::new(prov, Some(USD));
    let d = dt(2025, 1, 15);
    m.set_quotes(&[(EUR, USD, 1.10)])?;
    let bads: &[&[(Currency, Currency, f64)]] = &[
        &[(GBP, USD, 1.25), (USD, USD, 1.0)],
        &[(GBP, USD, 1.25), (GBP, USD, 1.26)],
        &[(GBP, USD, 1.25), (AUD, USD, 0.0)],
        &[(GBP, USD, 1.25), (AUD, USD, -1.0)],
        &[(GBP, USD, 1.25), (AUD, USD, f64::NAN)],
    ];
    for batch in bads {
        assert!(m.set_quotes(batch).is_err() && m.rate(fxq(GBP, USD, d)).is_err());
    }
    assert!(m.rate(fxq(EUR, USD, d))?.rate == 1.10);
    m.set_quotes(&[(CHF, USD, 1e-320)])?;
    err_in!(m.rate(fxq(USD, CHF, d)), InvalidFxRate { .. });
    is_val(invert_fx_rate(0.0));
    is_val(invert_fx_rate(1e-320));
    err_in!(invert_fx_rate(f64::NAN), NonFiniteValue { .. });
    Ok(())
}

#[test]
fn fa3_t2_fx_matrix_triangulation_unrevisioned_lru_and_bumps() -> Res {
    use Currency::*;
    use InputError::{FxTriangulationFailed, InvalidFxRate};
    let d = dt(2025, 3, 1);
    let prov = Arc::new(SimpleFxProvider::new());
    prov.set_quotes(&[(EUR, USD, 1.10)])?;
    let m = FxMatrix::new(prov, Some(USD));
    let err = m.rate(fxq(EUR, JPY, d)).unwrap_err();
    assert!(err.kind() == ErrorKind::NotFound);
    assert!(matches!(
        err,
        Error::Input(FxTriangulationFailed {
            from: EUR,
            to: JPY,
            pivot: USD,
            ..
        })
    ));

    let quotes = SimpleFxProvider::new();
    quotes.set_quotes(&[(EUR, USD, 1.10), (USD, JPY, 150.0), (GBP, EUR, 1e-320)])?;
    let unrev = FxMatrix::new(Arc::new(UnrevisionedFx(quotes)), Some(USD));
    assert!(unrev.rate(fxq(EUR, USD, d))?.rate == 1.10);
    is_val(unrev.rate(fxq(EUR, JPY, d)));
    is_val(unrev.get_serializable_state());
    err_in!(unrev.rate(fxq(EUR, GBP, d)), InvalidFxRate { .. });

    let p2 = Arc::new(SimpleFxProvider::new());
    p2.set_quotes(&[(AUD, USD, 0.65), (CAD, USD, 0.72)])?;
    let cfg = FxConfig {
        pivot_currency: None,
        cache_capacity: 2,
    };
    let lru = FxMatrix::with_config(p2, cfg)?;
    lru.set_quote_on(EUR, USD, d, FxConversionPolicy::CashflowDate, 1.23)?;
    lru.set_quotes(&[(GBP, USD, 1.30)])?;
    for k in 0..10_i64 {
        let day = d + Duration::days(k);
        lru.rate(fxq(AUD, USD, day))?;
        lru.rate(fxq(CAD, USD, day))?;
    }
    assert!(lru.rate(fxq(EUR, USD, d))?.rate == 1.23 && lru.rate(fxq(GBP, USD, d))?.rate == 1.30);
    assert!(lru.with_bumped_rate(fxq(USD, USD, d), 0.05).is_err());
    for bad in [-1.0, -1.5, f64::NAN, 1e-30] {
        assert!(lru.with_bumped_rate(fxq(EUR, USD, d), bad).is_err());
    }
    Ok(())
}

// =============================================================================
// FA4 — Cashflow Discounting & IRR/XIRR (5 tests)
// =============================================================================

#[test]
fn fa4_t2_npv_empty_mismatch_nonfinite_and_signed_zero() -> Res {
    use Currency::{EUR, USD};
    let (base, as_of) = (dt(2025, 1, 1), dt(2025, 6, 1));
    let (past, fut) = (dt(2025, 2, 1), dt(2026, 6, 1));
    let c = flat_dc("USD-OIS", 0.04);
    err_in!(npv(&c, as_of, &[], false), InputError::TooFewPoints);
    assert!(npv_amounts(&c, as_of, &[], false)? == 0.0);
    let mixed = [(fut, usd(100)), (past, Money::from((50_i64, EUR)))];
    assert!(matches!(
        npv(&c, as_of, &mixed, false),
        Err(Error::CurrencyMismatch {
            expected: USD,
            actual: EUR
        })
    ));
    for bad in [f64::NAN, f64::INFINITY] {
        is_val(npv_amounts(&c, as_of, &[(past, bad), (fut, 100.0)], false));
    }
    assert!(npv(&c, as_of, &[(past, usd(-100)), (as_of, usd(-50))], false)? == Money::zero(USD));
    assert!(npv_amounts(&c, as_of, &[(past, -100.0), (fut, -0.0)], false)?.to_bits() == 0);
    let r1 = irr(&[-100.0, 100.0])?;
    let r2 = xirr(&[(base, -100.0), (dt(2026, 1, 1), 100.0)])?;
    assert!(r1.abs() < 1e-12 && (r1 != 0.0 || r1.is_sign_positive()));
    assert!(r2.abs() < 1e-12 && (r2 != 0.0 || r2.is_sign_positive()));
    Ok(())
}

#[test]
fn fa4_t2_npv_invalid_curve_df_underflow_and_flat_df_bounds() -> Res {
    let (base, fut) = (dt(2025, 1, 1), dt(2026, 1, 1));
    for bad_df in [0.0, -0.5, f64::NAN] {
        let c = BadDfCurve {
            id: CurveId::new("BAD"),
            base,
            records: [(0.0, 1.0), (1.0, bad_df)],
        };
        is_val(npv(&c, base, &[(fut, usd(100))], false));
        is_val(npv_amounts(&c, base, &[(fut, 100.0)], false));
    }
    let half = mk_dc(
        "HALF",
        base,
        &[(0.0, 1.0), (1.0, 0.5)],
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Error,
    )?;
    assert_eq!(half.df_between_dates(base, fut)?, 0.5);
    is_val(npv_amounts(&half, base, &[(fut, f64::from_bits(1))], false));
    let bad_f = [
        (f64::NAN, 1.0),
        (0.05, f64::INFINITY),
        (0.05, -1.0),
        (-1.0, 800.0),
        (8.0, 100.0),
    ];
    for (r, t) in bad_f {
        is_val(flat_discount_factor(r, t));
    }
    let sub = flat_discount_factor(1.0, 740.0)?;
    assert!(sub > 0.0 && sub < f64::MIN_POSITIVE);
    Ok(())
}

#[test]
fn fa4_t2_irr_underdetermined_same_sign_and_multi_sign_changes() {
    for few in [&[][..], &[0.0, 0.0], &[-100.0], &[-100.0, 0.0]] {
        err_in!(irr(few), InputError::TooFewPoints);
    }
    for bad in [
        &[100.0, 200.0, 300.0][..],
        &[-100.0, -50.0],
        &[-100.0, 100.0, -100.0],
        &[-1.0, 2.2, -1.21],
    ] {
        is_val(irr(bad));
    }
}

#[test]
fn fa4_t2_xirr_single_surviving_date_cancellation_and_overflow() {
    let (d0, d1) = (dt(2025, 1, 1), dt(2026, 1, 1));
    err_in!(xirr(&[]), InputError::TooFewPoints);
    err_in!(xirr(&[(d0, -100.0), (d0, 110.0)]), InputError::TooFewPoints);
    err_in!(
        xirr(&[(d0, -100.0), (d1, 50.0), (d1, -50.0)]),
        InputError::TooFewPoints
    );
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        is_val(xirr(&[(d0, bad), (d1, 100.0)]));
    }
    is_err!(
        xirr(&[(d0, f64::MAX), (d0, f64::MAX), (d1, -1.0)]),
        Error::Internal(_)
    );
}

#[test]
fn fa4_t2_irr_xirr_distressed_and_extreme_rates() -> Res {
    let (d0, d1) = (dt(2025, 1, 1), dt(2026, 1, 1));
    assert!((irr(&[-100.0, 1.0])? + 0.99).abs() < 1e-9);
    // One-period cashflow ratios give the quoted simple rates below.
    // Absolute tolerances preserve the 1e-8 relative gross-return budget.
    assert!((irr(&[-100.0, 0.0001])? - (-0.999_999)).abs() < 1e-14);
    assert!((irr(&[-100.0, 600.0])? - 5.0).abs() < 1e-9);
    assert!((xirr(&[(d0, -100.0), (d1, 1e100)])? - 1e98).abs() < 1e90);
    is_val(irr(&[-1.0, 1e-100]));
    is_val(irr(&[-1e-100, 1e300]));
    Ok(())
}

// =============================================================================
// FA5 — Math Statistics, Summation & Quantiles (5 tests)
// =============================================================================

#[test]
fn fa5_t2_summation_nonfinite_overflow_and_accumulator_atomicity() -> Res {
    assert!(
        kahan_sum(std::iter::empty())?.to_bits() == 0
            && neumaier_sum(std::iter::empty())?.to_bits() == 0
    );
    assert!(NeumaierAccumulator::new().get_total()?.to_bits() == 0);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        err_in!(kahan_sum([1.0, bad]), InputError::NonFiniteValue { .. });
        err_in!(neumaier_sum([1.0, bad]), InputError::NonFiniteValue { .. });
    }
    let mut acc = NeumaierAccumulator::new();
    acc.add(42.0)?;
    err_in!(acc.add(f64::NAN), InputError::NonFiniteValue { .. });
    assert!(acc.get_total()? == 42.0);
    let mut ov = NeumaierAccumulator::new();
    ov.add(f64::MAX)?;
    is_err!(ov.add(f64::MAX), Error::Internal(_));
    assert!(ov.get_total()? == f64::MAX);
    Ok(())
}

#[test]
fn fa5_t2_moments_empty_singleton_constant_cancellation_and_scales() -> Res {
    use InputError::{DimensionMismatch, NonFiniteValue};
    assert!(
        mean(&[])?.is_none() && variance(&[])?.is_none() && population_variance(&[])?.is_none()
    );
    assert!(std_dev(&[])?.is_none() && population_std(&[])?.is_none() && skewness(&[])?.is_none());
    assert!(excess_kurtosis(&[])?.is_none() && mean_var(&[])? == (None, None));
    assert!(mean(&[7.5])? == Some(7.5) && population_variance(&[7.5])? == Some(0.0));
    assert!(variance(&[7.5])?.is_none() && skewness(&[1.0, 2.0])?.is_none());
    assert!(skewness(&[1.0, 2.0, 4.0])?.is_some() && excess_kurtosis(&[1.0, 2.0, 4.0])?.is_none());
    assert!(variance(&[5.0; 6])? == Some(0.0) && skewness(&[5.0; 6])?.is_none());
    assert!(covariance(&[5.0; 4], &[1.0, 2.0, 3.0, 4.0])? == Some(0.0));
    assert!(correlation(&[5.0; 4], &[1.0, 2.0, 3.0, 4.0])?.is_none());
    err_in!(mean(&[f64::NAN]), NonFiniteValue { .. });
    err_in!(covariance(&[], &[1.0]), DimensionMismatch);
    err_in!(correlation(&[1.0, 2.0], &[1.0]), DimensionMismatch);

    let mx = [f64::NAN, f64::INFINITY, -2.0, 5.0, f64::NEG_INFINITY];
    assert!(
        finite_min(&mx) == Some(-2.0) && finite_max(&mx) == Some(5.0) && finite_count(&mx) == 2
    );
    assert!(
        finite_min(&[f64::NAN]).is_none()
            && finite_max(&[f64::INFINITY]).is_none()
            && finite_count(&[f64::NAN]) == 0
    );
    // Offline Decimal correlation and sample standard deviation, rounded to
    // binary64. Check relative error even at the subnormal correlation.
    let rho = some(correlation(&[1e308, 0.0, 1.0], &[0.0, 1.0, -1.0])?);
    let expected_rho = -8.660_254_037_844_386e-309;
    assert!(((rho - expected_rho) / expected_rho).abs() < 1e-14);
    let sd = some(std_dev(&[1e200, 3e200])?);
    assert!(((sd - 1.414_213_562_373_095e200) / sd).abs() < 1e-14);
    is_err!(variance(&[1e200, 3e200]), Error::Internal(_));
    Ok(())
}

#[test]
fn fa5_t2_online_stats_atomicity_and_ci_validation() -> Res {
    let empty = OnlineStats::new();
    assert!(
        empty.get_count() == 0
            && empty.get_mean()?.is_none()
            && empty.get_ci_half_width(0.05)?.is_none()
    );
    for bad in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
        is_val(empty.get_ci_half_width(bad));
    }
    let mut st = OnlineStats::new();
    st.update(3.0)?;
    st.update(3.0)?;
    assert!(st.get_stderr()? == Some(0.0) && st.get_ci_half_width(0.05)? == Some(0.0));
    let before = st;
    err_in!(st.update(f64::NAN), InputError::NonFiniteValue { .. });
    assert!(st == before);
    st.merge(&empty)?;
    assert!(st == before);
    let mut fe = OnlineStats::new();
    fe.merge(&st)?;
    assert!(fe == st);

    let mut oc = OnlineCovariance::new();
    oc.update(1.0, 2.0)?;
    let ob = oc;
    err_in!(
        oc.update(1.0, f64::INFINITY),
        InputError::NonFiniteValue { .. }
    );
    assert!(oc == ob);
    Ok(())
}

#[test]
fn fa5_t2_quantiles_and_tail_means_boundaries_and_errors() -> Res {
    assert!(
        quantile(&mut [], 0.5)?.is_none()
            && quantile_sorted(&[], 0.5)?.is_none()
            && median(&[])?.is_none()
    );
    is_val(expected_shortfall(&[], 0.95));
    is_val(quantile_and_tail_mean_sorted(&[], 0.1));
    is_val(empirical_upper_tail_mean(&[], 0.1));
    is_val(quantile_ratio(&[], 0.5, 0.5));
    for p in [-0.1, 1.1, f64::NAN] {
        is_val(quantile(&mut [1.0, 2.0], p));
    }
    for c in [0.0, 1.0, -0.1, f64::NAN] {
        is_val(expected_shortfall(&[1.0, 2.0], c));
    }
    is_val(quantile_and_tail_mean_sorted(&[1.0, 2.0], 0.0));
    assert!(quantile_and_tail_mean_sorted(&[1.0, 3.0], 1.0)?.1 == 2.0);
    is_val(quantile_sorted(&[2.0, 1.0], 0.5));
    is_val(quantile_and_tail_mean_sorted(&[2.0, 1.0], 0.5));
    let mut u = [3.0, f64::NAN, 1.0];
    err_in!(quantile(&mut u, 0.5), InputError::NonFiniteValue { .. });
    assert!(u[0] == 3.0 && u[2] == 1.0);
    assert!(expected_shortfall(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.8)? == 1.0);
    assert!(quantile_and_tail_mean_sorted(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.05)?.1 == 1.0);
    Ok(())
}

#[test]
fn fa5_t2_realized_variance_ohlc_and_ols_rejections_and_shift() -> Res {
    use RealizedVarMethod::*;
    let p = [100.0, 101.0];
    is_val(rv_ohlc(&p, &p, &p, &p, YangZhang, 252.0, None));
    is_val(rv_ohlc(&p, &p, &p, &p, CloseToClose, 252.0, None));
    for m in [Parkinson, GarmanKlass, RogersSatchell] {
        is_val(rv_ohlc(&p, &p, &p, &p, m, 252.0, Some(100.0)));
    }
    is_val(rv_ohlc(
        &[100.0],
        &[99.0],
        &[98.0],
        &[99.0],
        Parkinson,
        252.0,
        None,
    ));
    is_val(rv_ohlc(
        &[0.0],
        &[1.0],
        &[0.0],
        &[1.0],
        Parkinson,
        252.0,
        None,
    ));
    let (a, h, l) = (&[100.0], &[101.0], &[99.0]);
    is_val(rv_ohlc(a, h, l, a, Parkinson, 0.0, None));
    assert!(rv_ohlc(&[], &[], &[], &[], Parkinson, 252.0, None)?.is_none());
    assert!(rv_ohlc(a, h, l, a, YangZhang, 252.0, Some(100.0))?.is_none());
    assert!(rv_ohlc(a, h, l, a, Parkinson, 252.0, None)?.is_some());

    let col2 = [1.0, 2.0, 2.0, 4.0, 3.0, 6.0, 4.0, 8.0, 5.0, 10.0];
    is_val(ols(&col2, 5, 2, &[1.0, 3.0, 2.0, 5.0, 4.0], true));
    is_val(ols(&[1.0, 2.0, 3.0, 4.0, 5.0], 5, 1, &[5.0; 5], true));
    is_val(ols(&[1.0, 2.0], 2, 1, &[1.0, 2.0], true));
    is_val(ols(&[1.0], 1, 1, &[1.0], false));
    is_val(ols(&[], 3, 0, &[1.0, 2.0, 3.0], true));
    is_val(ols(
        &[1.0, f64::NAN, 3.0, 4.0],
        4,
        1,
        &[1.0, 2.0, 3.0, 4.0],
        true,
    ));
    let x = [1e16, 1e16 + 2.0, 1e16 + 4.0, 1e16 + 6.0];
    let y = [-4e15, -4e15 + 1.0, -4e15 + 2.0, -4e15 + 3.0];
    let res = ols(&x, 4, 1, &y, true)?;
    assert!(
        (res.coefficients[0] - 0.5).abs() <= f64::EPSILON
            && (res.r_squared - 1.0).abs() <= f64::EPSILON
    );
    Ok(())
}

// =============================================================================
// FA6 — QMC, Distributions, Special Fns, Linalg, Solvers, Interp & Quadrature (5 tests)
// =============================================================================

#[test]
fn fa6_t2_sobol_invalid_domains_and_immutability() -> Res {
    is_val(SobolRng::new(0, None));
    is_val(SobolRng::new(MAX_SOBOL_DIMENSION + 1, None));
    let mut s = SobolRng::new(3, None)?;
    let mut buf = [99.0; 5];
    is_val(s.fill_std_normals(&mut buf));
    assert!(buf == [99.0; 5]);
    let mut one = [0.0; 3];
    s.fill_std_normals(&mut one)?;
    s.fill_std_normals(&mut [])?;
    Ok(())
}

#[test]
fn fa6_t2_binomial_pmf_and_special_functions_edge_domains() -> Res {
    assert!(dense_pmf(0, 0.3)? == [1.0] && dense_pmf(3, 0.0)? == [1.0, 0.0, 0.0, 0.0]);
    assert!(dense_pmf(3, 1.0)? == [0.0, 0.0, 0.0, 1.0]);
    for p in [1e-12, 1.0 - 1e-12] {
        assert!((neumaier_sum(dense_pmf(1_000, p)?)? - 1.0).abs() <= 8.0 * f64::EPSILON);
    }
    assert!(dense_pmf(1, f64::from_bits(1))?[1].to_bits() == 1);
    assert!(dense_pmf(1_000, 2.0_f64.powi(-276))?[4].to_bits() == 39);
    let mut scr = vec![1.25, 2.5];
    let bad_b = [
        (10, -0.01),
        (10, 1.01),
        (10, f64::NAN),
        (10, f64::INFINITY),
        (1_000_001, 0.5),
    ];
    for (n, p) in bad_b {
        is_val(binomial_pmf_all_into(&mut scr, n, p));
        assert!(scr == [1.25, 2.5]);
    }
    is_val(erf(f64::NAN));
    is_val(norm_cdf(f64::NAN));
    is_val(norm_pdf(f64::NAN));
    is_val(log_norm_cdf(f64::NAN));
    is_val(student_t_cdf(f64::NAN, 5.0));
    assert!(erf(f64::INFINITY)? == 1.0 && erf(f64::NEG_INFINITY)? == -1.0);
    assert!(norm_cdf(f64::INFINITY)? == 1.0 && norm_cdf(f64::NEG_INFINITY)? == 0.0);
    assert!(norm_pdf(f64::INFINITY)? == 0.0 && student_t_cdf(f64::INFINITY, 5.0)? == 1.0);
    assert!(
        log_norm_cdf(f64::NEG_INFINITY)? == f64::NEG_INFINITY
            && log_norm_cdf(f64::INFINITY)? == 0.0
    );
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        is_val(ln_gamma(bad));
    }
    assert!(
        standard_normal_inv_cdf(0.0)? == f64::NEG_INFINITY
            && standard_normal_inv_cdf(1.0)? == f64::INFINITY
    );
    assert!(
        student_t_inv_cdf(0.0, 5.0)? == f64::NEG_INFINITY
            && student_t_inv_cdf(1.0, 5.0)? == f64::INFINITY
    );
    assert!(
        chi_squared_quantile(0.0, 5.0)? == 0.0 && chi_squared_quantile(1.0, 5.0)? == f64::INFINITY
    );
    is_val(standard_normal_inv_cdf(-0.1));
    is_val(chi_squared_quantile(0.5, 1e9));
    is_val(chi_squared_quantile(0.5, 0.0));
    assert!(poisson_quantile(0.0, 0.5)? == 0 && poisson_quantile(10.0, 0.0)? == 0);
    assert!(poisson_quantile(10.0, 1.0_f64.next_down())? == 45);
    is_val(poisson_quantile(10.0, 1.0));
    is_val(poisson_quantile(-1.0, 0.5));
    let mut r1 = Pcg64Rng::new(9, 2);
    let mut r2 = r1.clone();
    is_val(sample_beta(&mut r1, 0.0, 2.0));
    assert!(r1.uniform().to_bits() == r2.uniform().to_bits());
    Ok(())
}

#[test]
fn fa6_t2_linalg_error_variants_and_empty_matrices() -> Res {
    use CholeskyError as Ce;
    use CorrelationError as Re;
    assert!(
        cholesky_decomposition(&[], 0)?.is_empty()
            && cholesky_psd(&[], 0, 1e-12)?.get_factor().is_empty()
    );
    assert!(
        factor_correlation_matrix(&[], 0, 1e-10).is_ok()
            && validate_correlation_matrix(&[], 0, 1e-10).is_ok()
    );
    assert!(
        validate_covariance_matrix(&[], 0).is_ok()
            && symmetric_eigen(&[], 0, f64::EPSILON, 1000)?.0.is_empty()
    );
    assert!(
        nearest_correlation(
            &[],
            0,
            NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 10.0)
                .expect("valid controls")
        )?
        .is_empty()
    );
    cholesky_solve(&[], &[], &mut [])?;

    assert!(matches!(
        cholesky_decomposition(&[1.0, 0.0, 0.0], 2),
        Err(Ce::DimensionMismatch { .. })
    ));
    assert!(matches!(
        cholesky_decomposition(&[f64::NAN, 0.0, 0.0, 1.0], 2),
        Err(Ce::NonFiniteInput { .. })
    ));
    assert!(matches!(
        cholesky_decomposition(&[1.0, 0.5, 0.0, 1.0], 2),
        Err(Ce::NotSymmetric { .. })
    ));
    assert!(matches!(
        cholesky_decomposition(&[1.0, 2.0, 2.0, 1.0], 2),
        Err(Ce::NotPositiveDefinite { .. })
    ));
    assert!(matches!(
        cholesky_decomposition(&[1.0, 1.0, 1.0, 1.0], 2),
        Err(Ce::Singular { .. })
    ));
    assert!(matches!(
        cholesky_psd(&[1.0], 1, -0.1),
        Err(Ce::InvalidPivotTolerance { .. })
    ));
    assert!(matches!(
        cholesky_psd(&[1.0, 1.5, 1.5, 1.0], 2, 1e-12),
        Err(Ce::NotPositiveDefinite { .. })
    ));
    let f = cholesky_psd(&[1.0, 0.0, 0.0, 1.0], 2, 0.0)?;
    let mut out = [9.0, 8.0];
    assert!(matches!(
        f.apply(&[f64::NAN, 1.0], &mut out),
        Err(Ce::NonFiniteInput { .. })
    ));
    assert!(out == [9.0, 8.0]);

    let opts = NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 10.0)
        .expect("valid controls");
    assert!(matches!(
        NearestCorrelationOpts::new(1e-8, 0, f64::EPSILON, 1000, 1e-10, 10.0),
        Err(Re::InvalidOptions { .. })
    ));
    assert_eq!(nearest_correlation(&[0.5], 1, opts)?, [1.0]);
    let sym = nearest_correlation(&[1.0, 0.3, 0.0, 1.0], 2, opts)?;
    assert!((sym[1] - 0.15).abs() < 1e-15);
    assert_eq!(sym[1], sym[2]);
    assert!(matches!(
        nearest_correlation(&[1.0, f64::NAN, f64::NAN, 1.0], 2, opts),
        Err(Re::OutOfBounds { .. })
    ));
    let nc3 = [1.0, -0.55, -0.55, -0.55, 1.0, -0.55, -0.55, -0.55, 1.0];
    assert!(matches!(
        nearest_correlation(&nc3, 3, nc_opts(1, 1e-15)),
        Err(Re::DidNotConverge { .. })
    ));
    is_val(ledoit_wolf_shrinkage(&[1.0, 2.0], 1, 2));
    is_val(ledoit_wolf_shrinkage(&[1.0, f64::NAN], 2, 1));
    Ok(())
}

#[test]
fn fa6_t2_solvers_invalid_brackets_error_propagation_and_poisoning() -> Res {
    is_val(BrentSolver::new(0.0, 10));
    is_val(BrentSolver::new(1e-6, 0));
    let b = BrentSolver::new(1e-10, 50)?;
    let nr = b.solve_in_bracket(|x| Ok(x * x + 1.0), -1.0, 1.0);
    err_in!(nr, InputError::SolverConvergenceFailed { .. });
    assert!(b.solve_in_bracket(|x| Ok(x - 2.0), 2.0, 2.0)? == 2.0);
    is_val(b.solve_in_bracket(Ok, f64::NAN, 1.0));
    let calls = AtomicUsize::new(0);
    let boom = |_: f64| {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(Error::Internal("boom".into()))
    };
    let err = b.solve_in_bracket(boom, -1.0, 1.0).unwrap_err();
    assert!(
        matches!(err, Error::Internal(ref m) if m == "boom") && calls.load(Ordering::SeqCst) == 1
    );
    is_val(b.solve(Ok, 5.0, 0.0, 1.0, 0.5, 5));

    is_val(LevenbergMarquardtSolver::new(0.0, 1e-8, 10));
    is_val(LevenbergMarquardtSolver::new(1e-8, 1e-8, 0));
    let lm = LevenbergMarquardtSolver::new(1e-10, 1e-12, 20)?;
    is_val(lm.solve_least_squares(|_, _| Ok(()), &[], 1));
    is_val(lm.solve_least_squares(
        |p, r| {
            r[0] = p[0];
            Ok(())
        },
        &[1.0],
        2,
    ));
    let lm1 = LevenbergMarquardtSolver::new(1e-12, 1e-15, 1)?;
    let sol = lm1.solve_least_squares(
        |p, r| {
            r[0] = p[0].powi(3) - 10.0;
            Ok(())
        },
        &[100.0],
        1,
    )?;
    assert!(sol.stats.termination_reason == LmTerminationReason::MaxIterations);
    Ok(())
}

#[test]
fn fa6_t2_interpolators_compounding_piecewise_rounding_quadrature_errors() -> Res {
    use ExtrapolationPolicy::Flat;
    use InputError::{
        DimensionMismatch, NonMonotonicKnots, NonPositiveValue, SolverConvergenceFailed,
        TooFewPoints,
    };
    assert!(matches!(
        Interpolator::new(InterpStyle::Linear, bx(&[0.0]), bx(&[1.0]), Flat),
        Err(Error::Input(TooFewPoints))
    ));
    assert!(matches!(
        Interpolator::new(
            InterpStyle::Linear,
            bx(&[0.0, 1.0, 1.0]),
            bx(&[1.0, 2.0, 3.0]),
            Flat
        ),
        Err(Error::Input(NonMonotonicKnots))
    ));
    assert!(matches!(
        Interpolator::new(InterpStyle::Linear, bx(&[0.0, 1.0]), bx(&[1.0]), Flat),
        Err(Error::Input(DimensionMismatch))
    ));
    for v in [0.0, -0.1] {
        let (k, y) = (bx(&[0.0, 1.0]), bx(&[1.0, v]));
        assert!(matches!(
            Interpolator::new(InterpStyle::LogLinear, k.clone(), y.clone(), Flat),
            Err(Error::Input(NonPositiveValue))
        ));
        assert!(matches!(
            Interpolator::new(InterpStyle::MonotoneConvex, k.clone(), y.clone(), Flat),
            Err(Error::Input(NonPositiveValue))
        ));
        assert!(matches!(
            Interpolator::new(InterpStyle::PiecewiseQuadraticForward, k, y, Flat),
            Err(Error::Input(NonPositiveValue))
        ));
    }
    let st = Interpolator::new(
        InterpStyle::Linear,
        bx(&[1.0, 2.0]),
        bx(&[10.0, 20.0]),
        ExtrapolationPolicy::Error,
    )?;
    assert!(st.interp(1.0)? == 10.0 && st.interp(2.0)? == 20.0);
    is_val(st.interp(0.99));
    is_val(st.interp_prime(2.01));
    is_val(st.interp(f64::NAN));
    is_val(InterpStyle::from_str("Linear"));
    is_val(ExtrapolationPolicy::from_str("flat_zero"));

    is_val(Compounding::Continuous.df_from_rate(0.05, -0.1));
    is_val(Compounding::SEMI_ANNUAL.df_from_rate(-2.0, 0.0));
    is_val(Compounding::Simple.df_from_rate(-1.0, 1.0));
    is_val(Compounding::Continuous.rate_from_df(0.0, 1.0));
    is_val(Compounding::Continuous.rate_from_df(0.95, 0.0));
    is_val(z_spread_discount_factor(0.99, 0.0, 0.01, NonZeroU32::MIN));
    assert!(Compounding::from_str("annual").is_err());
    assert!(
        Compounding::from_str("periodic(1)")?
            == Compounding::Periodic(NonZeroU32::new(1).expect("1"))
    );

    is_val(PiecewiseConstantCurve::new(vec![], vec![]));
    is_val(PiecewiseConstantCurve::new(vec![0.5], vec![0.1]));
    is_val(PiecewiseConstantCurve::new(vec![0.0], vec![-0.1]));
    let pw = PiecewiseConstantCurve::constant(0.0)?;
    assert!(pw.integrate(0.1, 2.0, 0.5, 1.5)? == 0.0);
    is_val(pw.get_value(-0.1));
    is_val(pw.integrate(0.1, 1.0, 0.5, 2.0));
    is_val(round_half_away(f64::NAN, 2));
    assert!(round_half_away(-0.001, 1)?.is_sign_negative() && round_half_away(1.5, -400)? == 0.0);
    is_val(clamp(1.0, 5.0, 2.0));

    is_val(GaussHermiteQuadrature::new(6));
    is_val(gauss_legendre_grid(0.0, 1.0, 3, 1));
    is_val(gauss_legendre_grid(1.0, 1.0, 4, 1));
    is_val(gauss_legendre_integrate_composite(Ok, 0.0, 1.0, 4, 0));
    assert!(matches!(
        adaptive_simpson(Ok, 0.0, 1.0, 1e-6, 4, 4),
        Err(Error::Input(SolverConvergenceFailed { .. }))
    ));
    let gla = gauss_legendre_integrate_adaptive(Ok, 0.0, 1.0, 4, 1e-6, 4, 10);
    assert!(matches!(
        gla,
        Err(Error::Input(SolverConvergenceFailed { .. }))
    ));
    Ok(())
}

// =============================================================================
// FA7 — Market Data Context, Term Structures, Surfaces, Scalars & Hierarchy (5 tests)
// =============================================================================

#[test]
fn fa7_t2_curve_builders_extrapolation_and_pre_base_queries() -> Res {
    use ExtrapolationPolicy::{Error as ExErr, Flat};
    use InterpStyle::{Linear, LogLinear, MonotoneConvex};
    let (base, before) = (dt(2025, 1, 15), dt(2025, 1, 14));
    assert!(
        DiscountCurve::builder("D")
            .base_date(base)
            .knots([(1.0, 0.95)])
            .build()
            .is_err()
    );
    assert!(mk_dc("D", base, &[(0.0, 0.99), (1.0, 0.95)], LogLinear, Flat).is_err());
    let non_m = mk_dc("D", base, &[(1.0, 0.95), (0.5, 0.98)], LogLinear, Flat);
    err_in!(non_m, InputError::NonMonotonicKnots);
    err_in!(
        mk_dc("D", base, &[(1.0, 0.0)], LogLinear, Flat),
        InputError::NonPositiveValue
    );
    let b2 = DiscountCurve::builder("D")
        .base_date(base)
        .day_count(DayCount::Bus252);
    assert!(
        b2.knots([(1.0, 0.95)])
            .interp(LogLinear)
            .extrapolation(Flat)
            .build()
            .is_err()
    );

    let h0 = HazardCurve::builder("H")
        .base_date(base)
        .day_count(DayCount::Act365F);
    assert!(h0.knots([(1.0, 0.01)]).build().is_err());
    err_in!(mk_hc("H", base, &[(1.0, -0.01)]), InputError::NegativeValue);
    assert!(mk_hc("H", base, &[(0.0, 0.01), (1.0, 0.02)]).is_err());
    assert!(mk_inf("I", base, &[(1.0, 306.0), (2.0, 312.0)], Linear, Flat).is_err());
    assert!(
        mk_inf(
            "I",
            base,
            &[(0.0, 300.0), (1.0, 306.0)],
            MonotoneConvex,
            Flat
        )
        .is_err()
    );
    assert!(
        mk_px(
            "V",
            PriceCurveKind::VolIndex,
            base,
            &[(0.0, -1.0), (1.0, 20.0)]
        )
        .is_err()
    );
    assert!(NelsonSiegelModel::ns(0.03, 0.0, 0.0, 0.0).is_err());
    let pc = mk_param("NS", base, NelsonSiegelModel::ns(0.03, 0.0, 0.0, 1.5)?)?;
    assert!(pc.df(-0.1).is_err());

    let dc = mk_dc("D", base, &[(0.0, 1.0), (2.0, 0.92)], LogLinear, ExErr)?;
    assert!(dc.df(3.0).is_err());
    let inf = mk_inf("I", base, &[(0.0, 300.0), (2.0, 312.0)], Linear, ExErr)?;
    assert!(inf.cpi(3.0).is_err() && inf.cpi(-0.1).is_err() && inf.cpi_on_date(before).is_err());
    let hc = HazardCurve::flat("H", base, 0.02, 0.4, DayCount::Act365F)?;
    assert!(hc.sp(-0.1).is_err() && hc.sp_on_date(before).is_err());
    let ctx = MarketContext::new().insert(dc)?;
    assert!(ctx.condition(before).is_err() && ctx.get_discount("D")?.df(2.0)? == 0.92);
    Ok(())
}

#[test]
fn fa7_t2_context_lookup_type_mismatches_and_replace_kind_rejection() -> Res {
    use InputError::{MissingCurve, NotFound, WrongCurveType};
    let ctx = MarketContext::new()
        .insert(flat_dc("OIS", 0.04))?
        .insert(flat_hc("HZD", 0.02))?
        .insert_price("U", MarketScalar::unitless(1.0)?);
    err_in!(ctx.get_discount("OIS-TYPO"), MissingCurve { .. });
    err_in!(ctx.get_discount("HZD"), WrongCurveType { .. });
    is_val(ctx.clone().insert(flat_hc("OIS", 0.02)));
    is_val(ctx.bump([dc_b("HZD", BumpSpec::parallel_bp(1.0))]));
    let pb = MarketDataTarget::PriceScalar(CurveId::new("U")).into_bump(BumpSpec::multiplier(1.1));
    is_val(ctx.bump([pb]));
    err_in!(
        ctx.bump([dc_b("MISSING", BumpSpec::parallel_bp(1.0))]),
        NotFound { .. }
    );
    Ok(())
}

#[test]
fn fa7_t2_bump_unsupported_modes_negative_bounds_and_atomicity() -> Res {
    use InputError::UnsupportedBump;
    let base = dt(2025, 1, 1);
    let (dc, hc) = (flat_dc("D", 0.04), flat_hc("H", 0.01));
    let pc = mk_param("P", base, NelsonSiegelModel::ns(0.04, -0.01, 0.0, 2.0)?)?;
    let vs = mk_vs("V", &[1.0], &[100.0], &[0.20])?;
    let fvs = VolSurface::flat(
        "FV",
        0.2,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )?;
    let bc = BaseCorrelationCurve::builder("BC")
        .knots([(3.0, 0.2), (7.0, 0.4)])
        .build()?;

    let m11 = BumpSpec::multiplier(1.1);
    err_in!(dc.apply_bump(m11), UnsupportedBump { .. });
    err_in!(hc.apply_bump(m11), UnsupportedBump { .. });
    err_in!(
        hc.apply_bump(BumpSpec::parallel_bp(-200.0)),
        UnsupportedBump { .. }
    );
    err_in!(pc.apply_bump(m11), UnsupportedBump { .. });
    err_in!(
        vs.apply_bump(BumpSpec::parallel_bp(1.0)),
        UnsupportedBump { .. }
    );
    is_val(vs.apply_bump(add_spec(-0.5)));
    assert!(fvs.apply_bucket_bump(Some(&[1.0]), None, m11).is_err());
    assert!(bc.apply_bucket_bump(Some(&[7.0]), 0.9).is_err());
    assert!(bc.get_correlation(-1.0).is_err() && bc.get_correlation(101.0).is_err());

    let ctx = MarketContext::new().insert(dc)?;
    let df0 = ctx.get_discount("D")?.df(1.0)?.to_bits();
    let bad = [
        dc_b("D", BumpSpec::parallel_bp(10.0)),
        dc_b("D", BumpSpec::parallel_bp(f64::NAN)),
    ];
    assert!(ctx.bump(bad).is_err() && ctx.get_discount("D")?.df(1.0)?.to_bits() == df0);
    Ok(())
}

#[test]
fn fa7_t2_scratch_bump_safety_lifo_and_series_fixing_immutability() -> Res {
    use InputError::{NonMonotonicKnots, NotFound, UnsupportedBump};
    use SeriesExtrapolation::{Error as ExErr, Flat};
    use SeriesInterpolation::{Linear, Step};
    let mk = || -> finstack_quant_core::Result<MarketContext> {
        let c = MarketContext::new().insert(flat_dc("D", 0.04))?;
        Ok(c.insert_price("SPX", MarketScalar::unitless(100.0)?))
    };
    let mut ctx = mk()?;
    let id = CurveId::new("D");
    let t1 = ctx.apply_curve_bump_in_place(&id, BumpSpec::parallel_bp(1.0))?;
    let _t2 = ctx.apply_price_bump_fraction_in_place("SPX", 0.05)?;
    let mut cloned = ctx.clone();
    is_val(ctx.revert_scratch_bump(t1));
    let t3 = ctx.apply_curve_bump_in_place(&id, BumpSpec::parallel_bp(2.0))?;
    is_val(cloned.revert_scratch_bump(t3));
    let mut fresh = mk()?;
    let a = fresh.apply_curve_bump_in_place(&id, BumpSpec::parallel_bp(1.0))?;
    let b = fresh.apply_price_bump_fraction_in_place("SPX", 0.05)?;
    fresh.revert_scratch_bump(b)?;
    fresh.revert_scratch_bump(a)?;
    let tok = fresh.apply_price_bump_fraction_in_place("SPX", 0.05)?;
    fresh.insert_price_mut("OTHER", MarketScalar::unitless(2.0)?);
    is_val(fresh.revert_scratch_bump(tok));
    assert!(
        fresh
            .apply_price_bump_fraction_in_place("SPX", -1.0)
            .is_err()
    );

    let (d0, d1) = (dt(2025, 1, 1), dt(2025, 1, 5));
    err_in!(
        mk_ts("S", vec![(d1, 1.0), (d0, 2.0)], None, Linear, Flat),
        NonMonotonicKnots
    );
    err_in!(
        mk_ts("S", vec![(d0, 1.0), (d0, 2.0)], None, Linear, Flat),
        NonMonotonicKnots
    );
    is_val(mk_ts("  ", vec![(d0, 1.0)], None, Linear, Flat));
    is_val(mk_ts("S", vec![(d0, f64::NAN)], None, Linear, Flat));
    let empty = mk_ts("E", vec![], None, Step, Flat)?;
    assert!(empty.is_empty() && empty.first_date().is_none());
    err_in!(empty.get_value(d0), NotFound { .. });
    let strict = mk_ts("T", vec![(d0, 10.0), (d1, 20.0)], None, Linear, ExErr)?;
    err_in!(strict.get_value(dt(2024, 12, 31)), NotFound { .. });
    err_in!(strict.get_value_exact(dt(2025, 1, 3)), NotFound { .. });
    let fix = mk_ts("FIXING:USD-SOFR", vec![(d0, 0.045)], None, Step, Flat)?;
    err_in!(
        fix.apply_bump(BumpSpec::multiplier(1.0)),
        UnsupportedBump { .. }
    );
    let fctx = MarketContext::new().insert_series(fix);
    let sb = MarketDataTarget::Series(CurveId::new("FIXING:USD-SOFR")).into_bump(add_spec(0.0));
    is_val(fctx.bump([sb]));
    Ok(())
}

#[test]
fn fa7_t2_hierarchy_and_context_state_contract_validation_failures() -> Res {
    is_val(HierarchyJson::default().add_node("Rates//USD").build());
    let dup = MarketDataTarget::DiscountCurve(CurveId::new("OIS"));
    let hb = HierarchyJson::default()
        .add_node("A")
        .targets([dup.clone()])
        .add_node("B")
        .targets([dup]);
    is_val(hb.build());

    let h = mk_hier_fixture()?;
    is_val(HierarchyTarget::new(vec![], None));
    is_val(h.resolve_matches(&HierarchyTarget::new(vec!["Missing".into()], None)?));
    let fil = TagFilter {
        predicates: vec![TagPredicate::In {
            key: "region".into(),
            values: vec![],
        }],
    };
    is_val(h.resolve_matches(&HierarchyTarget::new(vec!["Rates".into()], Some(fil))?));

    let valid: serde_json::Value =
        serde_json::from_str(include_str!("../data/canonical/market_context_state.json"))?;
    let mut no_ver = valid.clone();
    no_ver.as_object_mut().expect("o").remove("schema_version");
    assert_state_err(&no_ver);
    let mut bad_ver = valid.clone();
    bad_ver["schema_version"] = json!(2);
    assert_state_err(&bad_ver);
    let mut no_h = valid.clone();
    no_h.as_object_mut().expect("o").remove("hierarchy");
    assert_state_err(&no_h);
    let mut dang = valid;
    dang["credit_indices"] = json!([{"id":"CDX","composition":{"mode":"homogeneous","num_constituents":125,"recovery_rate":0.4},"index_credit_curve_id":"M1","base_correlation_curve_id":"M2"}]);
    assert_state_err(&dang);
    Ok(())
}

// =============================================================================
// FA8 — Types, Wire Codecs, Canonical Digests, Contracts & Parallel (5 tests)
// =============================================================================

#[test]
fn fa8_t2_rate_bps_and_credit_rating_rejections() -> Res {
    use InputError::{ConversionOverflow, InvalidRating, NonFiniteValue};
    err_in!(
        Rate::from_decimal(f64::NAN),
        NonFiniteValue {
            kind: NonFiniteKind::NaN
        }
    );
    is_val(Rate::from_percent(f64::from_bits(1)));
    is_val(Rate::from_str("1e-400%"));
    err_in!(
        Rate::from_decimal(f64::MAX)?.as_percent(),
        NonFiniteValue { .. }
    );
    err_in!(
        Rate::from_str("1e400"),
        NonFiniteValue {
            kind: NonFiniteKind::PosInfinity
        }
    );
    err_in!(Rate::ZERO.checked_mul(f64::NAN), NonFiniteValue { .. });
    is_val(Rate::from_decimal(0.05)?.checked_div(0.0));
    for bad in ["", "5%%", "NaN", "1_000bp"] {
        is_val(Rate::from_str(bad));
    }
    is_val(Bps::try_new(12.5));
    err_in!(Bps::try_new(f64::from(i32::MAX) + 1.0), ConversionOverflow);
    is_val(Bps::new(3).checked_div(2));
    err_in!(Bps::new(i32::MIN).checked_neg(), ConversionOverflow);
    err_in!(Bps::new(i32::MIN).checked_abs(), ConversionOverflow);
    err_in!(Bps::new(i32::MIN).checked_div(-1), ConversionOverflow);

    assert!(CreditRating::NR.partial_cmp(&CreditRating::AAA).is_none());
    assert!(CreditRating::NR.partial_cmp(&CreditRating::NR) == Some(std::cmp::Ordering::Equal));
    err_in!(
        CreditRating::NR.notches_to(CreditRating::AAA),
        InvalidRating { .. }
    );
    err_in!(
        CreditRating::AAA.notches_to(CreditRating::NR),
        InvalidRating { .. }
    );
    err_in!(CreditRating::D.to_moodys_string(), InvalidRating { .. });
    for bad in ["Baa", "Ba", "Caa", "BBB *", "AAA+", "", "junk"] {
        err_in!(CreditRating::from_name(bad), InvalidRating { .. });
    }
    Ok(())
}

#[test]
fn fa8_t2_wire_codec_strict_rejections() {
    for bad in ["1.5", "null", r#""1e-29""#, r#""1_000""#, r#""NaN""#] {
        assert!(serde_json::from_str::<DecimalWire>(bad).is_err());
    }
    for bad in ["0", "2", r#""1""#] {
        assert!(serde_json::from_str::<SchemaVersion>(bad).is_err());
    }
    for bad in ["Bankers", " bankers ", "invalid"] {
        is_val(serde_parse::<RoundingMode>(bad));
    }
    is_err!(serde_label(&123_i32), Error::Internal(_));
    is_val(serde_parse::<BarrierType>("KnockIn"));
    is_val(serde_parse::<BarrierDirection>("UP"));
    is_val(serde_parse::<PayoutTiming>(" at_expiry "));
}

#[test]
fn fa8_t2_canonical_rejects_nonfinite_floats_and_preserves_single_pass() -> Res {
    #[derive(Serialize)]
    struct Wrap {
        v: f64,
    }
    let cases = [
        (f64::NAN, NonFiniteKind::NaN),
        (f64::INFINITY, NonFiniteKind::PosInfinity),
        (f64::NEG_INFINITY, NonFiniteKind::NegInfinity),
    ];
    for (v, k) in cases {
        let w = Wrap { v };
        assert!(
            matches!(to_canonical_bytes(&w), Err(Error::Input(InputError::NonFiniteValue { kind })) if kind == k)
        );
        assert!(
            matches!(content_hash(&w), Err(Error::Input(InputError::NonFiniteValue { kind })) if kind == k)
        );
    }
    struct CountSer {
        calls: AtomicUsize,
    }
    impl Serialize for CountSer {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            json!({"b": 2, "a": 1}).serialize(s)
        }
    }
    let (c1, c2) = (
        CountSer {
            calls: AtomicUsize::new(0),
        },
        CountSer {
            calls: AtomicUsize::new(0),
        },
    );
    let _ = to_canonical_bytes(&c1)?;
    let _ = content_hash(&c2)?;
    assert!(c1.calls.load(Ordering::SeqCst) == 1 && c2.calls.load(Ordering::SeqCst) == 1);
    Ok(())
}

#[test]
fn fa8_t2_contract_limits_descriptor_and_config_scale_rejections() -> Res {
    let def = LoadLimits::default();
    let exact = br#"{"a":1}"#;
    let lb = def.with_max_bytes(exact.len());
    check_json_limits(exact, &lb)?;
    assert!(matches!(
        check_json_limits(br#"{"a":12}"#, &lb),
        Err(ContractError::LimitExceeded { what: "bytes", .. })
    ));

    let d96 = format!("{}{}", "[".repeat(96), "]".repeat(96));
    let d97 = format!("{}{}", "[".repeat(97), "]".repeat(97));
    check_json_limits(d96.as_bytes(), &def)?;
    assert!(matches!(
        check_json_limits(d97.as_bytes(), &def),
        Err(ContractError::LimitExceeded {
            what: "JSON depth",
            found: 97,
            limit: 96
        })
    ));
    match parse_json_value(br#"{"a/b":{"c~d":1,"c~d":2}}"#, &def).unwrap_err() {
        ContractError::Report(rep) => {
            assert!(
                rep.get_diagnostics()[0].code == "contract/parse-error"
                    && rep.get_diagnostics()[0].phase == LoadPhase::Parse
            );
            assert!(rep.get_diagnostics()[0].pointer.as_deref() == Some("/a~1b/c~0d"));
        }
        other => panic!("expected Report, got {other:?}"),
    }
    assert!(parse_json_value(br#"{} {}"#, &def).is_err());

    let mut rep = ValidationReport::new(&def.with_max_diagnostics(2));
    push_diag(&mut rep, "w1", Severity::Warning);
    push_diag(&mut rep, "w2", Severity::Warning);
    push_diag(&mut rep, "e1", Severity::Error);
    assert!(rep.truncated() && rep.has_errors() && rep.get_diagnostics().len() == 2);
    let mut r0 = ValidationReport::new(&def.with_max_diagnostics(0));
    push_diag(&mut r0, "w", Severity::Warning);
    assert!(r0.truncated() && r0.get_diagnostics().is_empty() && !r0.has_errors());

    let desc = ContractDescriptor::new("finstack_quant.test");
    assert!(matches!(
        desc.resolve(None),
        Err(ContractError::MissingVersion { .. })
    ));
    assert!(matches!(
        desc.resolve(Some(2)),
        Err(ContractError::UnsupportedVersion { found: 2, .. })
    ));
    assert!(matches!(
        desc.parse_schema("other/1"),
        Err(ContractError::MalformedSchema { .. })
    ));

    let mut exts = ConfigExtensions::default();
    for bad in ["single.v1", "Upper.case.v1", "a.b.v", "a.b.v1a"] {
        is_val(exts.insert(bad, json!(1)));
    }
    assert!(exts.is_empty());
    is_val(RatingLevel::new("NR", 50.0, 40.0));
    is_val(ScorecardScale::new(
        "Bad",
        vec![RatingLevel::new("A", 80.0, 10.0)?],
        None,
    ));
    let lvls = vec![
        RatingLevel::new("A", 90.0, 50.0)?,
        RatingLevel::new("B", 25.0, 0.0)?,
    ];
    let sc = ScorecardScale::new("Ok", lvls, None)?;
    is_val(sc.classify(100.1));
    is_val(sc.classify(f64::NAN));
    Ok(())
}

#[test]
fn fa8_t2_parallel_try_map_ordered_lowest_index_failure_determinism() {
    assert!(
        try_map_ordered(0..0_usize, Ok::<usize, usize>)
            .expect("e")
            .is_empty()
    );
    for _ in 0..25 {
        let err = try_map_ordered(0..512_usize, |i| -> Result<usize, usize> {
            if i == 7 {
                let mut acc = 1_u64;
                for k in 1..2_000_u64 {
                    acc = acc.wrapping_mul(k | 1);
                }
                std::hint::black_box(acc);
                return Err(7);
            }
            if i % 13 == 7 {
                return Err(i);
            }
            Ok(i)
        })
        .unwrap_err();
        assert!(err == 7);
    }
}
