//! Tier 1: Isolated happy-path feature & tight mathematical/exact invariant tests.
//!
//! 40 cohesive tests (5 per FA across FA1–FA8) using public `finstack_quant_core` APIs only.

use std::collections::BTreeMap;
use std::f64::consts::{E, LN_2, PI};
use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::market_data::hierarchy_json::HierarchyJson;
use finstack_quant_core::canonical::{CANONICAL_VERSION, content_hash, to_canonical_bytes};
use finstack_quant_core::cashflow::{flat_discount_factor, irr, npv, npv_amounts, xirr};
use finstack_quant_core::config::{ConfigExtensions, FinstackConfig, RoundingMode};
use finstack_quant_core::contract::{
    ContractDescriptor, LoadLimits, check_json_limits, check_json_value_limits, parse_json_value,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::*;
use finstack_quant_core::decimal::{f64_to_decimal, f64_to_decimal_model_value, parse_decimal};
use finstack_quant_core::expr::{BinOp, CompiledExpr, Expr, Function, SimpleContext, UnaryOp};
use finstack_quant_core::market_data::bumps::*;
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext, MarketContextState};
use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, TagFilter, TagPredicate};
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
use finstack_quant_core::math::solver::{BrentSolver, opposite_signs};
use finstack_quant_core::math::solver_multi::{LevenbergMarquardtSolver, LmTerminationReason};
use finstack_quant_core::math::special_functions::*;
use finstack_quant_core::math::stats::*;
use finstack_quant_core::math::summation::{NeumaierAccumulator, kahan_sum, neumaier_sum};
use finstack_quant_core::math::{Compounding, clamp, round_half_away};
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxQuery, SimpleFxProvider};
use finstack_quant_core::money::{FormatOpts, Money};
use finstack_quant_core::parallel::try_map_ordered;
use finstack_quant_core::rating_scales::{RatingLevel, ScorecardScale};
use finstack_quant_core::types::{Bps, CalendarId, CreditRating, CurveId, InstrumentId, Rate};
use finstack_quant_core::wire::*;
use indexmap::IndexMap;
use rust_decimal::Decimal;
use rustc_hash::FxHashMap;
use serde::Deserialize;
use serde_json::{Value, json};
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
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t, "{a:.15e} vs {b:.15e}");
}
fn some(v: Option<f64>) -> f64 {
    v.expect("Some")
}
fn usd(n: i64) -> Money {
    Money::from((n, Currency::USD))
}
fn ms(s: &str, c: Currency) -> Money {
    Money::from_decimal_str(s, c).expect("m")
}
fn fxq(f: Currency, t: Currency, on: Date) -> FxQuery {
    FxQuery::new(f, t, on, FxConversionPolicy::CashflowDate)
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
fn bx(s: &[f64]) -> Box<[f64]> {
    s.to_vec().into_boxed_slice()
}
fn fdc(id: &str, r: f64) -> DiscountCurve {
    DiscountCurve::flat(id, dt(2025, 1, 1), r, DayCount::Act365F).expect("dc")
}
fn fhc(id: &str, h: f64) -> HazardCurve {
    HazardCurve::flat(id, dt(2025, 1, 1), h, 0.4, DayCount::Act365F).expect("hc")
}
fn chk_dc(dc: DayCount, s: Date, e: Date, c: DayCountContext<'_>, exp: f64) -> Res {
    let yf = dc.year_fraction(s, e, c)?;
    near(yf, exp, 1e-14);
    assert!(dc.signed_year_fraction(e, s, c)?.to_bits() == (-yf).to_bits());
    Ok(())
}
struct CountingCurve {
    inner: DiscountCurve,
    df_n: AtomicUsize,
    bet_n: AtomicUsize,
}
impl Discounting for CountingCurve {
    fn id(&self) -> &CurveId {
        Discounting::id(&self.inner)
    }
    fn base_date(&self) -> Date {
        Discounting::base_date(&self.inner)
    }
    fn df(&self, t: f64) -> finstack_quant_core::Result<f64> {
        self.df_n.fetch_add(1, Ordering::SeqCst);
        self.inner.df(t)
    }
    fn df_between_dates(&self, f: Date, t: Date) -> finstack_quant_core::Result<f64> {
        self.bet_n.fetch_add(1, Ordering::SeqCst);
        self.inner.df_between_dates(f, t)
    }
    fn instantaneous_forward(&self, t: f64) -> finstack_quant_core::Result<f64> {
        self.inner.instantaneous_forward(t)
    }
}

// =============================================================================
// FA1 — Dates, Calendars, DayCounts, Schedules & Periods (5 tests)
// =============================================================================

#[test]
fn fa1_t1_calendars_warm_2151_joint_and_bdc_adjust() -> Res {
    use BusinessDayConvention::*;
    let (ny, gb) = (
        calendar_by_id_strict("nyse")?,
        calendar_by_id_strict("gblo")?,
    );
    let ja = calendar_by_id_strict("nyse+gblo")?;
    assert!(
        canonical_calendar_id(" GBLO + nyse + gblo ")? == "gblo+nyse" && ja.metadata().is_none()
    );
    assert!(ja.calendar_id() == calendar_by_id_strict(" GBLO + nyse ")?.calendar_id());
    assert!(!ny.is_business_day(dt(2025, 7, 4))? && gb.is_business_day(dt(2025, 7, 4))?);
    assert!(!ja.is_business_day(dt(2025, 7, 4))? && !ja.is_business_day(dt(2025, 8, 25))?);
    let (s, e) = (dt(2151, 1, 1), dt(2152, 1, 1));
    assert!(
        calendar_by_id_strict("target2")?.is_holiday(s)?
            && calendar_by_id_strict("usny")?.is_holiday(s)?
            && ny.is_holiday(s)?
            && gb.is_holiday(s)?
            && !ja.is_business_day(s)?
    );
    // Concrete post-2150 weekday holidays: 2151-07-04 is Sun -> Mon 2151-07-05 NYSE observed;
    // 2151-12-25 is Sat -> Mon 2151-12-27 GBLO observed; Mon 2151-08-30 GBLO Summer Bank Holiday.
    assert!(
        ny.is_holiday(dt(2151, 7, 5))?
            && !ny.is_business_day(dt(2151, 7, 5))?
            && gb.is_business_day(dt(2151, 7, 5))?
            && !ja.is_business_day(dt(2151, 7, 5))?
    );
    assert!(
        gb.is_holiday(dt(2151, 12, 27))?
            && !gb.is_business_day(dt(2151, 12, 27))?
            && ny.is_business_day(dt(2151, 12, 27))?
            && !ja.is_business_day(dt(2151, 12, 27))?
    );
    assert!(
        gb.is_holiday(dt(2151, 8, 30))?
            && ny.is_business_day(dt(2151, 8, 30))?
            && !ja.is_business_day(dt(2151, 8, 30))?
    );
    let (mut cnt, mut d) = (0_i32, s);
    while d < e {
        let jt = ja.is_business_day(d)?;
        assert!(jt == (ny.is_business_day(d)? && gb.is_business_day(d)?));
        cnt += i32::from(jt);
        d += Duration::days(1);
    }
    assert!(ja.count_business_days(s, e)? == cnt && cnt < 260);
    let (sat, sun, fri, mon) = (
        dt(2025, 5, 31),
        dt(2025, 6, 1),
        dt(2025, 5, 30),
        dt(2025, 6, 2),
    );
    assert!(adjust(sat, Unadjusted, ny)? == sat && adjust(sat, Following, ny)? == mon);
    assert!(adjust(sat, ModifiedFollowing, ny)? == fri && adjust(sat, Preceding, ny)? == fri);
    assert!(adjust(sun, ModifiedPreceding, ny)? == mon && adjust(sat, Nearest, ny)? == fri);
    assert!(
        adjust(sun, Nearest, ny)? == mon && adjust(dt(2025, 1, 1), Nearest, ny)? == dt(2025, 1, 2)
    );
    let fwd = dt(2025, 6, 30).add_business_days(20, ja)?;
    assert!(
        ja.count_business_days(dt(2025, 6, 30), fwd)? == 20
            && fwd.add_business_days(-20, ja)? == dt(2025, 6, 30)
    );
    Ok(())
}

#[test]
fn fa1_t1_daycount_all_14_variants_and_signed_symmetry() -> Res {
    use DayCount::*;
    let (ny, d) = (calendar_by_id_strict("nyse")?, DayCountContext::default());
    let lp = DayCountContext {
        coupon_period: Some((dt(2024, 2, 1), dt(2024, 3, 1))),
        ..d
    };
    let tf = DayCountContext {
        end_is_termination_date: Some(false),
        ..d
    };
    let tt = DayCountContext {
        end_is_termination_date: Some(true),
        ..d
    };
    let cp = Some((dt(2025, 1, 15), dt(2025, 7, 15)));
    let ism = DayCountContext {
        frequency: Some(Tenor::semi_annual()),
        coupon_period: cp,
        ..d
    };
    let b2 = DayCountContext {
        calendar: Some(ny),
        ..d
    };
    let b0 = DayCountContext {
        calendar: Some(ny),
        bus_basis: Some(250),
        ..d
    };
    let (j1, f9, f8) = (dt(2025, 1, 1), dt(2024, 2, 29), dt(2025, 2, 28));
    let (l4, l5, a1) = (dt(2024, 7, 1), dt(2025, 7, 1), dt(2025, 4, 15));
    let nlp = DayCountContext {
        coupon_period: Some((l4, l5)),
        ..d
    };
    // Exact rational year fractions on the stated coupon periods. The two
    // NYSE business-day controls use the four open days across July 4.
    chk_dc(OneOne, j1, dt(2025, 6, 1), d, 1.0)?;
    chk_dc(Act360, j1, dt(2025, 4, 1), d, 0.25)?;
    chk_dc(Act365F, j1, dt(2026, 1, 1), d, 1.0)?;
    chk_dc(
        Act365L,
        dt(2024, 2, 1),
        dt(2024, 2, 15),
        lp,
        0.03825136612021858,
    )?;
    chk_dc(Act365L, l4, l5, nlp, 1.0)?;
    chk_dc(Thirty360, f9, f8, d, 1.0)?;
    chk_dc(Thirty360Isda, f9, f8, d, 0.9972222222222222)?;
    chk_dc(ThirtyE360, dt(2025, 1, 31), f8, d, 0.07777777777777778)?;
    chk_dc(ThirtyE360Isda, dt(2011, 8, 31), dt(2012, 2, 29), tf, 0.5)?;
    chk_dc(
        ThirtyE360Isda,
        dt(2011, 8, 31),
        dt(2012, 2, 29),
        tt,
        0.49722222222222223,
    )?;
    chk_dc(Thirty360It, dt(2025, 1, 31), f8, d, 0.08333333333333333)?;
    chk_dc(Nl365, dt(2024, 1, 1), dt(2028, 1, 1), d, 4.0)?;
    chk_dc(Nl365, dt(2096, 1, 1), dt(2104, 1, 1), d, 8.0)?;
    chk_dc(Nl365, f9, f8, d, 1.0)?;
    chk_dc(Nl365, dt(2024, 1, 1), f9, d, 0.1589041095890411)?;
    chk_dc(ActAct, l4, l5, d, 0.9986226513960625)?;
    chk_dc(ActActIsma, dt(2025, 1, 15), a1, ism, 0.24861878453038674)?;
    chk_dc(ActActAfb, dt(2020, 1, 15), a1, d, 5.248633879781421)?;
    chk_dc(
        ActActAfb,
        dt(2020, 2, 28),
        dt(2025, 2, 28),
        d,
        5.002739726027397,
    )?;
    chk_dc(ActActAfb, dt(2021, 1, 15), a1, d, 4.2465753424657535)?;
    chk_dc(ActActAfb, f9, dt(2024, 8, 29), d, 0.4972677595628415)?;
    chk_dc(ActActAfb, dt(2023, 8, 29), f9, d, 0.5041095890410959)?;
    chk_dc(Bus252, l5, dt(2025, 7, 8), b2, 0.015873015873015872)?;
    chk_dc(Bus252, l5, dt(2025, 7, 8), b0, 0.016)?;
    Ok(())
}

#[test]
fn fa1_t1_schedule_stubs_grids_and_payment_fixing_lags() -> Res {
    use GridMode::{EndOfMonth, Natural, QuarterlyImm};
    use StubKind::{LongBack, LongFront, None as SNone, ShortBack, ShortFront};
    let mk = |s, e, f, sb, g| {
        let b = Schedule::builder(s, e)?.frequency(f).stub_rule(sb);
        b.grid(g).unadjusted().build()
    };
    let (q, s, e) = (Tenor::quarterly(), dt(2025, 1, 10), dt(2025, 12, 15));
    assert!(
        mk(dt(2025, 1, 15), dt(2026, 1, 15), q, SNone, Natural)?
            .get_dates()
            .len()
            == 5
    );
    assert_eq!(
        mk(s, e, q, ShortFront, Natural)?.get_dates(),
        &[
            dt(2025, 1, 10),
            dt(2025, 3, 15),
            dt(2025, 6, 15),
            dt(2025, 9, 15),
            dt(2025, 12, 15),
        ]
    );
    assert_eq!(
        mk(s, e, q, LongFront, Natural)?.get_dates(),
        &[
            dt(2025, 1, 10),
            dt(2025, 6, 15),
            dt(2025, 9, 15),
            dt(2025, 12, 15),
        ]
    );
    assert_eq!(
        mk(s, e, q, ShortBack, Natural)?.get_dates(),
        &[
            dt(2025, 1, 10),
            dt(2025, 4, 10),
            dt(2025, 7, 10),
            dt(2025, 10, 10),
            dt(2025, 12, 15),
        ]
    );
    assert_eq!(
        mk(s, e, q, LongBack, Natural)?.get_dates(),
        &[
            dt(2025, 1, 10),
            dt(2025, 4, 10),
            dt(2025, 7, 10),
            dt(2025, 12, 15),
        ]
    );
    assert_eq!(
        mk(
            dt(2025, 1, 31),
            dt(2025, 6, 30),
            Tenor::monthly(),
            SNone,
            EndOfMonth
        )?
        .get_dates(),
        &[
            dt(2025, 1, 31),
            dt(2025, 2, 28),
            dt(2025, 3, 31),
            dt(2025, 4, 30),
            dt(2025, 5, 31),
            dt(2025, 6, 30),
        ]
    );
    let imm = mk(
        dt(2025, 3, 19),
        dt(2025, 12, 31),
        q,
        ShortBack,
        QuarterlyImm,
    )?;
    assert_eq!(
        imm.get_dates(),
        &[
            dt(2025, 3, 19),
            dt(2025, 6, 18),
            dt(2025, 9, 17),
            dt(2025, 12, 17),
            dt(2025, 12, 31),
        ]
    );
    let (j, mf) = (
        calendar_by_id_strict("nyse+gblo")?,
        BusinessDayConvention::ModifiedFollowing,
    );
    // Monthly EOM schedule hits Saturday 2025-05-31 -> accrual dates stay unadjusted, while
    // ModifiedFollowing rolls the May payment date back to Friday 2025-05-30.
    let eom_adj = Schedule::builder(dt(2025, 1, 31), dt(2025, 6, 30))?
        .frequency(Tenor::monthly())
        .stub_rule(SNone)
        .grid(EndOfMonth)
        .adjust_with(mf, "nyse+gblo")
        .build()?;
    assert_eq!(
        eom_adj.get_dates(),
        &[
            dt(2025, 1, 31),
            dt(2025, 2, 28),
            dt(2025, 3, 31),
            dt(2025, 4, 30),
            dt(2025, 5, 31),
            dt(2025, 6, 30),
        ]
    );
    assert_eq!(
        eom_adj.get_payment_dates(),
        &[
            dt(2025, 2, 28),
            dt(2025, 3, 31),
            dt(2025, 4, 30),
            dt(2025, 5, 30),
            dt(2025, 6, 30),
        ]
    );
    let b = Schedule::builder(dt(2025, 1, 15), dt(2026, 1, 15))?
        .frequency(q)
        .stub_rule(SNone);
    let b = b
        .grid(Natural)
        .adjust_with(mf, "nyse+gblo")
        .payment_lag_days(2);
    let b = b.fixing_lag_business_days(2);
    let (spec, sc) = (b.to_spec()?, b.build()?);
    let rt: ScheduleSpec = serde_json::from_str(&serde_json::to_string(&spec)?)?;
    assert!(Schedule::from_spec(rt)? == sc);
    for (i, w) in sc.get_dates().windows(2).enumerate() {
        assert!(sc.get_payment_dates()[i] == adjust(w[1], mf, j)?.add_business_days(2, j)?);
        assert!(sc.get_fixing_dates()[i] == adjust(w[0], mf, j)?.add_business_days(-2, j)?);
    }
    Ok(())
}

#[test]
fn fa1_t1_periods_gregorian_fiscal_and_ltm_windows() -> Res {
    let plan = build_periods("2024Q1..2025Q4", Some("2025Q1"))?;
    plan.validate_canonical()?;
    assert!(plan.len() == 8 && plan[..5].iter().all(|p| p.is_actual()));
    assert!(plan[5..].iter().all(|p| !p.is_actual()));
    let w = ltm_window(PeriodId::quarter(2025, 2)?, &plan)?;
    assert!(w.is_complete() && w.required() == 4 && w.slots[0] == PeriodId::quarter(2024, 3)?);
    let fc = FiscalConfig::new(10, 1)?;
    let fp = build_fiscal_periods("FY2024Q1..FY2025Q4", fc, Some("FY2025Q1"))?;
    assert!(fp[0].get_start() == dt(2023, 10, 1) && fp[0].get_end() == dt(2024, 1, 1));
    let fw = ltm_window("FY2025Q2".parse()?, &fp)?;
    assert!(fw.is_complete() && fw.slots[0] == "FY2024Q3".parse()?);
    let dw = ltm_window(
        PeriodId::day(2025, 365)?,
        &build_periods("2024D001..2025D365", None)?,
    )?;
    assert!(dw.is_complete() && dw.slots.len() == 365);
    let wp = build_fiscal_periods("FY2025W52..FY2025W53", fc, None)?;
    assert!((1..=2).contains(&(wp[1].get_end() - wp[1].get_start()).whole_days()));
    Ok(())
}

#[test]
fn fa1_t1_tenor_date_extensions_and_volatility_clock() -> Res {
    let t2 = calendar_by_id_strict("target2")?;
    for s in ["1D", "2W", "3m", " 5Y "] {
        let t = Tenor::parse(s)?;
        assert!(Tenor::from_str(&t.to_string())? == t);
    }
    assert!(Tenor::from_payments_per_year(4)? == Tenor::quarterly());
    assert!(Tenor::quarterly().payments_per_year()? == 4.0);
    let (m1, mf) = (
        Tenor::parse("1M")?,
        BusinessDayConvention::ModifiedFollowing,
    );
    assert!(m1.add_to_date(dt(2025, 1, 31), Some(t2), mf)? == dt(2025, 2, 28));
    let def = DayCountContext::default();
    let yf = m1.to_years_with_context(dt(2025, 1, 31), Some(t2), mf, DayCount::Act365F, def)?;
    assert!(yf.to_bits() == 0.07671232876712329_f64.to_bits());
    assert!(dt(2024, 1, 31).add_months(1)? == dt(2024, 2, 29));
    assert!(dt(2024, 2, 10).end_of_month() == dt(2024, 2, 29));
    assert!(dt(2025, 1, 15).months_until(dt(2026, 4, 15))? == 15);
    let imm = dt(2025, 3, 19);
    assert!(date_from_epoch_days(days_since_epoch(imm))? == imm && is_imm_date(imm));
    assert!(third_wednesday(Month::March, 2025)? == imm && next_imm(imm)? == dt(2025, 6, 18));
    assert!(is_cds_date(dt(2025, 3, 20)) && next_cds_date(dt(2025, 3, 20))? == dt(2025, 6, 20));
    let rd = dt(2025, 1, 15);
    let st =
        DayCountContextState::new(Some(" usny + TARGET2 ".into()), None, Some(252), None, None)?;
    let vc = VolatilityClock::new(rd, DayCount::Bus252, st)?;
    let exp_t = DayCount::Bus252.year_fraction(rd, dt(2025, 7, 15), vc.get_context().to_ctx()?)?;
    // QuantLib US settlement + TARGET joint calendar, 121 open days.
    near(exp_t, 0.4801587301587302, 1e-15);
    assert!(vc.get_context().get_calendar_id() == Some("target2+usny"));
    assert!(
        vc.expiry_time(rd)?.to_bits() == 0
            && vc.expiry_time(dt(2025, 7, 15))?.to_bits() == exp_t.to_bits()
    );
    assert!(serde_json::from_str::<VolatilityClock>(&serde_json::to_string(&vc)?)? == vc);
    Ok(())
}

// =============================================================================
// FA2 — Expression DAG Evaluation (5 tests)
// =============================================================================

// Independent rational arithmetic and an affine matrix product for the two
// expression trees below. The diamond stores 512 controls for all prefix sizes.
#[derive(serde::Deserialize)]
struct ExpressionRows {
    arithmetic: [Vec<f64>; 3],
    diamond: [Vec<f64>; 2],
}

fn expression_rows() -> ExpressionRows {
    serde_json::from_str(include_str!("../math/fixtures/expressions.json"))
        .expect("expression reference")
}

#[test]
fn fa2_t1_arithmetic_unary_cse_and_signed_zero_literals() -> Res {
    use BinOp::*;
    let sxy = bin(Add, col("x"), col("y"));
    let lhs = bin(
        Sub,
        bin(Mul, sxy.clone(), sxy.clone()),
        bin(Div, sxy, lit(2.0)),
    );
    let expr = bin(
        Add,
        lhs,
        bin(Mod, Expr::unary_op(UnaryOp::Neg, col("x")), lit(3.0)),
    );
    let (own, bor) = (
        CompiledExpr::new(expr.clone())?,
        CompiledExpr::try_from(&expr)?,
    );
    let ctx = SimpleContext::new(["x", "y"])?;
    let [xs, ys, values] = expression_rows().arithmetic;
    let (oa, ob) = (
        own.eval(&ctx, &[&xs, &ys], 100)?,
        bor.eval(&ctx, &[&xs, &ys], 100)?,
    );
    for i in 0..100 {
        assert!(oa[i].to_bits() == ob[i].to_bits());
        near(oa[i], values[i], 1e-13);
    }
    let ec = SimpleContext::new(Vec::<&str>::new())?;
    assert!(CompiledExpr::new(lit(42.0))?.eval(&ec, &[], 4)? == [42.0; 4]);
    let n0 = CompiledExpr::new(Expr::unary_op(UnaryOp::Neg, lit(0.0)))?.eval(&ec, &[], 2)?;
    let a0 = CompiledExpr::new(bin(Add, lit(0.0), lit(-0.0)))?.eval(&ec, &[], 2)?;
    assert!(n0[0].to_bits() == (-0.0_f64).to_bits() && a0[0].to_bits() == 0);
    Ok(())
}

#[test]
fn fa2_t1_comparisons_and_if_then_else_waterfall() -> Res {
    use BinOp::*;
    let (ctx, xs, ys) = (
        SimpleContext::new(["x", "y"])?,
        [-2.0, 0.0, 5.0, 5.0],
        [1.0, 0.0, 3.0, 5.0],
    );
    let chk = |op, exp: [f64; 4]| {
        let c = CompiledExpr::new(bin(op, col("x"), col("y"))).expect("c");
        assert!(c.eval(&ctx, &[&xs, &ys], 4).expect("e") == exp);
    };
    chk(Eq, [0.0, 1.0, 0.0, 1.0]);
    chk(Ne, [1.0, 0.0, 1.0, 0.0]);
    chk(Lt, [1.0, 0.0, 0.0, 0.0]);
    chk(Le, [1.0, 1.0, 0.0, 1.0]);
    chk(Gt, [0.0, 0.0, 1.0, 0.0]);
    chk(Ge, [0.0, 1.0, 1.0, 1.0]);
    let hi = bin(
        Add,
        lit(1.0),
        bin(Mul, bin(Sub, col("x"), lit(10.0)), lit(0.2)),
    );
    let mid = Expr::if_then_else(
        bin(Le, col("x"), lit(10.0)),
        bin(Mul, col("x"), lit(0.1)),
        hi,
    );
    let tax = Expr::if_then_else(bin(Le, col("x"), lit(0.0)), lit(0.0), mid);
    let out = CompiledExpr::new(tax)?.eval(&ctx, &[&[-5.0, 0.0, 5.0, 10.0, 20.0], &[0.0; 5]], 5)?;
    for (g, e) in out.into_iter().zip([0.0, 0.0, 0.5, 1.0, 3.0]) {
        near(g, e, 1e-14);
    }
    Ok(())
}

#[test]
fn fa2_t1_all_twelve_scalar_functions_exact_semantics() -> Res {
    use Function::*;
    let ctx = SimpleContext::new(["x", "y"])?;
    let e1 = |f, xs: &[f64]| {
        let c = CompiledExpr::new(Expr::call(f, vec![col("x")])).expect("c");
        c.eval(&ctx, &[xs, &vec![0.0; xs.len()]], xs.len())
            .expect("e")
    };
    let sg = e1(Sign, &[-5.0, -0.0, 0.0, 7.0]);
    assert!(e1(Abs, &[-3.5, 0.0, 2.25]) == [3.5, 0.0, 2.25]);
    assert!(sg == [-1.0, 0.0, 0.0, 1.0] && sg[1].to_bits() == 0);
    assert!(e1(Floor, &[-1.2, 2.8]) == [-2.0, 2.0] && e1(Ceil, &[-1.2, 2.1]) == [-1.0, 3.0]);
    near(e1(Ln, &[E])[0], 1.0, 1e-15);
    near(e1(Exp, &[1.0])[0], E, 1e-15);
    near(e1(Log10, &[1000.0])[0], 3.0, 1e-15);
    assert!(e1(Sqrt, &[0.0, 9.0]) == [0.0, 3.0] && e1(Round, &[2.5, -2.5]) == [3.0, -3.0]);
    assert!(e1(IsMissing, &[f64::NAN, 0.0]) == [1.0, 0.0]);
    let p = CompiledExpr::new(Expr::call(Pow, vec![col("x"), col("y")]))?;
    assert!(p.eval(&ctx, &[&[2.0, 9.0], &[3.0, 0.5]], 2)? == [8.0, 3.0]);
    let r1 = CompiledExpr::new(Expr::call(Round, vec![col("x"), lit(1.0)]))?;
    near(r1.eval(&ctx, &[&[1.25], &[0.0]], 1)?[0], 1.3, 1e-15);
    let rm = CompiledExpr::new(Expr::call(Round, vec![col("x"), lit(-1.0)]))?;
    assert!(rm.eval(&ctx, &[&[125.0], &[0.0]], 1)? == [130.0]);
    let cl = CompiledExpr::new(Expr::call(Clamp, vec![col("x"), lit(0.0), lit(10.0)]))?;
    assert!(cl.eval(&ctx, &[&[-5.0, 4.0, 12.0], &[0.0; 3]], 3)? == [0.0, 4.0, 10.0]);
    Ok(())
}

#[test]
fn fa2_t1_three_valued_kleene_logic_and_nan_propagation() -> Res {
    use BinOp::*;
    let ctx = SimpleContext::new(["a", "b"])?;
    let a = [0.0, f64::NAN, 1.0, 1.0, f64::NAN, 0.0, f64::NAN];
    let b = [f64::NAN, 0.0, f64::NAN, f64::NAN, 1.0, f64::NAN, f64::NAN];
    let ao = CompiledExpr::new(bin(And, col("a"), col("b")))?.eval(&ctx, &[&a, &b], 7)?;
    let oo = CompiledExpr::new(bin(Or, col("a"), col("b")))?.eval(&ctx, &[&a, &b], 7)?;
    assert!(ao[0] == 0.0 && ao[1] == 0.0 && ao[2].is_nan() && ao[6].is_nan());
    assert!(oo[3] == 1.0 && oo[4] == 1.0 && oo[5].is_nan() && oo[6].is_nan());
    let no = CompiledExpr::new(Expr::unary_op(UnaryOp::Not, col("a")))?;
    let nv = no.eval(&ctx, &[&[f64::NAN, 0.0, -5.0], &[0.0; 3]], 3)?;
    assert!(nv[0].is_nan() && nv[1] == 1.0 && nv[2] == 0.0);
    let ite = CompiledExpr::new(Expr::if_then_else(col("a"), lit(10.0), col("b")))?;
    let iv = ite.eval(&ctx, &[&[f64::NAN, 1.0], &[20.0, f64::NAN]], 2)?;
    assert!(iv[0].is_nan() && iv[1] == 10.0);
    let dv = CompiledExpr::new(bin(Div, col("a"), col("b")))?;
    assert!(dv.eval(&ctx, &[&[f64::NAN], &[0.0]], 1)?[0].is_nan());
    Ok(())
}

#[test]
fn fa2_t1_diamond_dag_reuse_across_row_counts() -> Res {
    use BinOp::*;
    let (mut l, mut r) = (bin(Add, col("x"), lit(1.0)), bin(Sub, col("x"), lit(1.0)));
    for sh in [
        0.05,
        0.1,
        0.15000000000000002,
        0.2,
        0.25,
        0.30000000000000004,
        0.35000000000000003,
        0.4,
    ] {
        let nl = bin(
            Add,
            bin(Mul, l.clone(), lit(0.5)),
            bin(Add, r.clone(), lit(sh)),
        );
        let nr = bin(Sub, bin(Mul, r, lit(0.5)), bin(Sub, l, lit(sh)));
        (l, r) = (nl, nr);
    }
    let (c, ctx) = (
        CompiledExpr::new(bin(Add, l, r))?,
        SimpleContext::new(["x"])?,
    );
    let [xs, values] = expression_rows().diamond;
    for n in [1_usize, 17, 512] {
        let (r1, r2) = (c.eval(&ctx, &[&xs[..n]], n)?, c.eval(&ctx, &[&xs[..n]], n)?);
        for i in 0..n {
            assert_eq!(r1[i].to_bits(), r2[i].to_bits());
            near(r1[i], values[i], 1e-12);
        }
    }
    Ok(())
}

// =============================================================================
// FA3 — Money, Decimal, Currency & FX Matrix (5 tests)
// =============================================================================

#[test]
fn fa3_t1_decimal_parse_and_f64_boundary_exactness() -> Res {
    assert!(parse_decimal("1234.56")? == Decimal::new(123_456, 2));
    assert!(parse_decimal("1.2345e3")? == Decimal::new(12_345, 1));
    assert!(parse_decimal(" 2000e-31 ")? == Decimal::new(2, 28));
    let e27 = Decimal::from_str("1000000000000000000000000000")?;
    assert!(parse_decimal("100000000000000000000000000000e-2")? == e27);
    let nz = parse_decimal("-0.000")?;
    assert!(nz.is_zero() && nz.is_sign_positive() && f64_to_decimal(-0.0)?.is_sign_positive());
    assert!(f64_to_decimal(0.1)?.to_string() == "0.1");
    assert!(f64_to_decimal(0.1 + 0.2)?.to_string() == "0.30000000000000004");
    assert!(f64_to_decimal_model_value(1e-30)? == Decimal::ZERO);
    assert!(f64_to_decimal_model_value(5e-29)? == Decimal::ZERO);
    assert!(f64_to_decimal_model_value(6e-29)? == Decimal::new(1, 28));
    assert!(f64_to_decimal_model_value(1.5e-28)? == Decimal::new(2, 28));
    Ok(())
}

#[test]
fn fa3_t1_money_amount_single_rounding_across_scales() -> Res {
    // Correctly rounded binary64 representations of the supplied exact decimals.
    for (s, expected) in [
        ("0", 0.0_f64),
        ("123456.789012", 123456.789012_f64),
        ("9007199254740993", 9007199254740992.0_f64),
        ("9007199254740995", 9007199254740996.0_f64),
        ("90071992547409.97", 90071992547409.97_f64),
        ("9007199254.740997", 9007199254.740997_f64),
        ("0.009007199254740995", 0.009007199254740994_f64),
        ("0.0000009007199254740995", 9.007199254740995e-07_f64),
        ("1.0000000000000001", 1.0_f64),
        ("0.1234567890123456789012345678", 0.12345678901234568_f64),
        ("79228162514264337593543950335", 7.922816251426434e+28_f64),
        ("0.0000000000000000000000000001", 1e-28_f64),
        ("-987654321.12345678901234567890", -987654321.1234568_f64),
    ] {
        assert_eq!(
            ms(s, Currency::USD).amount().to_bits(),
            expected.to_bits(),
            "{s}"
        );
    }
    Ok(())
}

#[test]
fn fa3_t1_money_checked_arithmetic_rounding_formatting_and_config() -> Res {
    use Currency::{BHD, EUR, JPY, USD};
    use RoundingMode::*;
    let (m1, m2) = (ms("100.10", USD), ms("49.90", USD));
    assert!(m1.checked_add(m2)?.amount_decimal() == Decimal::new(15_000, 2));
    assert!(m1.checked_sub(m2)?.amount_decimal() == Decimal::new(5_020, 2));
    assert!(m1.checked_mul(Decimal::new(25, 1))?.amount_decimal() == Decimal::new(250_250, 3));
    let third = usd(1)
        .checked_div(Decimal::from(3))?
        .amount_decimal()
        .to_string();
    assert!(third == "0.3333333333333333333333333333" && usd(3).ratio(usd(4))? == 0.75);
    near(usd(110).proportional_change(usd(100))?, 0.1, 1e-15);
    let cv = ms("100.00", EUR).convert_at_rate(USD, Decimal::new(10_825, 4))?;
    assert!(cv.currency() == USD && cv.amount_decimal() == Decimal::new(108_250_000, 6));
    assert!(m1.checked_neg().abs() == m1 && m1.checked_cmp(m2)? == std::cmp::Ordering::Greater);
    let mut cfg = FinstackConfig::default();
    cfg = cfg.with_rounding_mode(Some(Ceil)).expect("valid mode");
    cfg = cfg.with_ingest_scale(USD, 2)?;
    assert!(Money::new_with_config(0.001, USD, &cfg)?.amount_decimal() == Decimal::new(1, 2));
    assert!(Money::new_with_config(0.001, EUR, &cfg)?.amount_decimal() == Decimal::new(1, 3));
    let (p, n) = (ms("2.5", USD), ms("-2.5", USD));
    assert!(p.round_to_scale(0, Bankers)?.amount_decimal() == Decimal::from(2));
    assert!(p.round_to_scale(0, MidpointAwayFromZero)?.amount_decimal() == Decimal::from(3));
    assert!(p.round_to_scale(0, TowardZero)?.amount_decimal() == Decimal::from(2));
    assert!(n.round_to_scale(0, Floor)?.amount_decimal() == Decimal::from(-3));
    assert!(n.round_to_scale(0, Ceil)?.amount_decimal() == Decimal::from(-2));
    let opts = FormatOpts::new(Some(2), Some(true), Some(","), Some(Bankers))?;
    let bare = FormatOpts::new(Some(2), Some(false), Some(","), Some(Bankers))?;
    assert!(Money::new(1_234_567.895, USD)?.format_with(opts) == "USD 1,234,567.90");
    assert!(ms("-1234567.89", USD).format_with(bare) == "-1,234,567.89");
    assert!(Money::from((1500_i64, JPY)).to_string() == "JPY 1500");
    assert!(
        ms("1.25", BHD).to_string() == "BHD 1.250" && ms("-0.001", USD).to_string() == "USD 0.00"
    );
    Ok(())
}

#[test]
fn fa3_t1_currency_parsing_ordering_and_metadata() -> Res {
    use Currency::*;
    assert!(Currency::from_str("USD")? == USD && Currency::from_str("eur")? == EUR);
    assert!(Currency::try_from("GbP")? == GBP && Currency::from_str("jpy")? == JPY);
    assert!(Currency::from_str("XCG")? == XCG && Currency::from_str("ZWG")? == ZWG);
    assert!(
        (
            USD.decimals(),
            JPY.decimals(),
            BHD.decimals(),
            KWD.decimals()
        ) == (2, 0, 3, 3)
    );
    assert!(Currency::try_from(840_u16)? == USD && EUR.numeric() == 978);
    let all: Vec<Currency> = Currency::iter().collect();
    assert!(all.len() >= 150);
    for &c in &all {
        assert_eq!(Currency::from_str(c.code())?, c);
        assert_eq!(Currency::from_str(&c.code().to_ascii_lowercase())?, c);
    }
    for w in all.windows(2) {
        assert!(w[0] < w[1] && w[0].code() < w[1].code());
    }
    let map = BTreeMap::from([(USD, 1), (JPY, 2), (AUD, 3)]);
    assert!(serde_json::to_string(&map)? == r#"{"AUD":3,"JPY":2,"USD":1}"#);
    Ok(())
}

#[test]
fn fa3_t1_fx_matrix_routing_precedence_revisions_state_and_bump() -> Res {
    use Currency::*;
    let prov = Arc::new(SimpleFxProvider::new());
    prov.set_quotes(&[(EUR, USD, 1.10), (GBP, USD, 1.25)])?;
    let m = FxMatrix::new(Arc::clone(&prov) as Arc<_>, Some(USD));
    let (d1, d2) = (dt(2025, 3, 15), dt(2025, 3, 16));
    // Decimal reciprocal and cross controls for spot, date-pinned and
    // shocked quotations. Tolerance allows the binary64 triangulation step.
    let id = m.rate(fxq(EUR, EUR, d1))?;
    assert!(id.rate == 1.0 && !id.triangulated && m.rate(fxq(EUR, USD, d1))?.rate == 1.10);
    near(m.rate(fxq(USD, EUR, d1))?.rate, 0.9090909090909091, 1e-14);
    for _ in 0..2 {
        let cr = m.rate(fxq(EUR, GBP, d1))?;
        assert!(cr.triangulated);
        near(cr.rate, 0.88, 1e-14);
    }
    prov.set_quotes(&[(EUR, USD, 1.25)])?;
    near(m.rate(fxq(EUR, GBP, d1))?.rate, 1.0, 1e-14);
    m.set_quotes(&[(EUR, USD, 1.15)])?;
    m.set_quote_on(EUR, USD, d1, FxConversionPolicy::CashflowDate, 1.20)?;
    let pe = FxQuery::new(EUR, USD, d1, FxConversionPolicy::PeriodEnd);
    assert!(m.rate(fxq(EUR, USD, d1))?.rate == 1.20 && m.rate(pe)?.rate == 1.15);
    assert!(m.rate(fxq(EUR, USD, d2))?.rate == 1.15);
    near(m.rate(fxq(USD, EUR, d1))?.rate, 0.8333333333333334, 1e-14);
    // Matrix-level updates and date-pinned quotes must invalidate cached observed triangulations.
    let cr_d1 = m.rate(fxq(EUR, GBP, d1))?;
    assert!(cr_d1.triangulated);
    near(cr_d1.rate, 0.96, 1e-12);
    let cr_d2 = m.rate(fxq(EUR, GBP, d2))?;
    assert!(cr_d2.triangulated);
    near(cr_d2.rate, 0.92, 1e-12);
    let js = serde_json::to_string(&m.get_serializable_state()?)?;
    let rt = FxMatrix::from_state(&serde_json::from_str(&js)?)?;
    assert!(rt.rate(fxq(EUR, USD, d1))?.rate == 1.20);
    let b = m.with_bumped_rate(fxq(EUR, USD, d2), 0.05)?;
    near(b.rate(fxq(EUR, USD, d2))?.rate, 1.2075, 1e-14);
    near(b.rate(fxq(USD, EUR, d2))?.rate, 0.8281573498964804, 1e-14);
    assert!(m.rate(fxq(EUR, USD, d2))?.rate == 1.15);
    Ok(())
}

// =============================================================================
// FA4 — Cashflow Discounting & IRR/XIRR (5 tests)
// =============================================================================

#[test]
fn fa4_t1_cashflow_npv_valuation_date_and_flat_df() -> Res {
    let (base, y1, y2) = (dt(2025, 1, 1), dt(2026, 1, 1), dt(2027, 1, 1));
    let b = DiscountCurve::builder("OIS")
        .base_date(base)
        .day_count(DayCount::Act365F);
    let ks = [(0.0, 1.0), (1.0, 0.95), (2.0, 0.88)];
    let c = b
        .knots(ks)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()?;
    let mf = [(y1, usd(50_000)), (y2, usd(1_000_000))];
    let ff = [(y1, 50_000.0), (y2, 1_000_000.0)];
    assert!((npv(&c, base, &mf, false)?.amount() - 927_500.0).abs() <= 1e-9);
    let (pe, pi) = (
        npv(&c, y1, &mf, false)?.amount(),
        npv(&c, y1, &mf, true)?.amount(),
    );
    let (ae, ai) = (
        npv_amounts(&c, y1, &ff, false)?,
        npv_amounts(&c, y1, &ff, true)?,
    );
    // Exact rational PVs for the quoted discount factors, rounded to binary64.
    near(pe, 926_315.789_473_684_2, 1e-9);
    near(ae, 926_315.789_473_684_2, 1e-9);
    near(pi, 976_315.789_473_684_2, 1e-9);
    near(ai, 976_315.789_473_684_2, 1e-9);
    // Repeated-date flows exercise hit -> miss -> re-hit date discount lookup transitions.
    let rep_m = [
        (y1, usd(20_000)),
        (y1, usd(30_000)),
        (y2, usd(1_000_000)),
        (y1, usd(10_000)),
    ];
    let rep_f = [
        (y1, 20_000.0),
        (y1, 30_000.0),
        (y2, 1_000_000.0),
        (y1, 10_000.0),
    ];
    let exp_rep = 937_000.0;
    near(npv(&c, base, &rep_m, false)?.amount(), exp_rep, 1e-9);
    near(npv_amounts(&c, base, &rep_f, false)?, exp_rep, 1e-9);
    for (r, df) in [
        (-0.01, 1.0408107741923882),
        (0.0, 1.0),
        (0.05, 0.8187307530779818),
    ] {
        near(flat_discount_factor(r, 4.0)?, df, 1e-15);
    }
    assert!(
        flat_discount_factor(f64::MAX, 0.0)? == 1.0 && flat_discount_factor(0.0, 100.0)? == 1.0
    );
    Ok(())
}

#[test]
fn fa4_t1_custom_discounting_zero_unused_queries_and_dispatch() -> Res {
    let (past, as_of, fut) = (dt(2025, 1, 1), dt(2025, 6, 1), dt(2026, 6, 1));
    let mk = |r| CountingCurve {
        inner: DiscountCurve::flat("C", past, r, DayCount::Act365F).expect("flat curve"),
        df_n: AtomicUsize::new(0),
        bet_n: AtomicUsize::new(0),
    };
    let zc = mk(0.04);
    let sm = [
        (past, usd(100)),
        (as_of, usd(25)),
        (fut, Money::zero(Currency::USD)),
    ];
    let sf = [(past, 100.0), (as_of, 25.0), (fut, 0.0)];
    assert!(npv(&zc, as_of, &sm, false)? == Money::zero(Currency::USD));
    assert!(npv(&zc, as_of, &sm, true)? == usd(25));
    assert!(
        npv_amounts(&zc, as_of, &sf, false)? == 0.0 && npv_amounts(&zc, as_of, &sf, true)? == 25.0
    );
    assert!(zc.bet_n.load(Ordering::SeqCst) == 0 && zc.df_n.load(Ordering::SeqCst) == 0);
    let ov = mk(0.05);
    // Decimal present value at 5% continuous over exactly 365 days.
    let exp = 951.229424500714;
    near(
        npv(&ov, as_of, &[(fut, usd(1_000))], false)?.amount(),
        exp,
        1e-9,
    );
    near(
        npv_amounts(&ov, as_of, &[(fut, 1_000.0)], false)?,
        exp,
        1e-12,
    );
    assert!(ov.bet_n.load(Ordering::SeqCst) >= 2);
    Ok(())
}

#[test]
fn fa4_t1_irr_investment_borrowing_and_zero_period_preservation() -> Res {
    near(irr(&[-100.0, 110.0])?, 0.10, 1e-10);
    near(irr(&[100.0, -110.0])?, 0.10, 1e-10);
    near(irr(&[-100.0, 0.0, 121.0])?, 0.10, 1e-10);
    let r = irr(&[-100.0, 60.0, 60.0])?;
    near(irr(&[0.0, 0.0, -100.0, 60.0, 60.0])?, r, 1e-12);
    near(r, 0.1306623862918075, 1e-12);
    Ok(())
}

#[test]
fn fa4_t1_xirr_standard_leap_year_and_multi_flow_schedule() -> Res {
    near(
        xirr(&[(dt(2025, 1, 1), -100.0), (dt(2026, 1, 1), 110.0)])?,
        0.10,
        1e-10,
    );
    let lp = xirr(&[(dt(2024, 1, 1), -100.0), (dt(2025, 1, 1), 110.0)])?;
    near(lp, 0.09971358593414124, 1e-12);
    let d0 = dt(2025, 1, 15);
    // Independent ACT/365F roots from Decimal bisection, with both scales supplied.
    for (initial, coupon, final_flow) in [(-1_000.0, 25.0, 1_025.0), (-1e12, 25e9, 1_025e9)] {
        let mut flows = vec![(d0, initial)];
        for k in 1..50_i64 {
            flows.push((d0 + Duration::days(k * 91), coupon));
        }
        flows.push((d0 + Duration::days(4550), final_flow));
        near(xirr(&flows)?, 0.10411244801335683, 1e-10);
    }
    Ok(())
}

#[test]
fn fa4_t1_xirr_unsorted_and_same_date_netting_bit_exactness() -> Res {
    let (early, d0, d1) = (dt(2024, 6, 1), dt(2025, 1, 1), dt(2026, 1, 1));
    let r0 = xirr(&[(d0, -1e16), (d0, -1.0), (d0, 1e16), (d1, 1.1)])?;
    near(r0, 0.10, 1e-8);
    assert!(xirr(&[(d1, 1.1), (d0, 1e16), (d0, -1.0), (d0, -1e16)])?.to_bits() == r0.to_bits());
    assert!(xirr(&[(d0, -1.0), (d1, 1.1), (d0, -1e16), (d0, 1e16)])?.to_bits() == r0.to_bits());
    assert!(xirr(&[(d0, 1e16), (d0, -1e16), (d1, 1.1), (d0, -1.0)])?.to_bits() == r0.to_bits());
    let c = xirr(&[(early, -50.0), (early, 50.0), (d0, -100.0), (d1, 110.0)])?;
    assert!(c.to_bits() == xirr(&[(d0, -100.0), (d1, 110.0)])?.to_bits());
    Ok(())
}

// =============================================================================
// FA5 — Math Statistics, Summation & Quantiles (5 tests)
// =============================================================================

#[test]
fn fa5_t1_compensated_summation_cancellation_and_streaming() -> Res {
    let vals = [1e16, 1.0, -1e16];
    let ns = neumaier_sum(vals)?;
    near(ns, 1.0, 1e-15);
    let mut acc = NeumaierAccumulator::new();
    for v in vals {
        acc.add(v)?;
    }
    assert!(acc.get_total()?.to_bits() == ns.to_bits());
    assert!(acc.get_total()?.to_bits() == ns.to_bits());
    acc.add(2.5)?;
    near(acc.get_total()?, 3.5, 1e-15);
    let tens = vec![0.1_f64; 10_000];
    near(kahan_sum(tens.iter().copied())?, 1_000.0, 1e-12);
    near(neumaier_sum(tens)?, 1_000.0, 1e-12);
    Ok(())
}

#[test]
fn fa5_t1_batch_moments_cov_corr_shift_and_high_corr() -> Res {
    let (b, sh) = ([0.0, 0.0, 0.0, 4.0], [1e9, 1e9, 1e9, 1e9 + 4.0]);
    assert!(mean(&b)? == Some(1.0) && variance(&b)? == Some(4.0));
    assert!(population_variance(&b)? == Some(3.0) && std_dev(&b)? == Some(2.0));
    assert!(mean_var(&b)? == (Some(1.0), Some(4.0)));
    near(some(population_std(&b)?), 1.7320508075688772, 1e-15);
    near(some(skewness(&b)?), 2.0, 1e-14);
    near(some(excess_kurtosis(&b)?), 4.0, 1e-14);
    near(some(variance(&sh)?), 4.0, 1e-12);
    near(some(skewness(&sh)?), 2.0, 1e-12);
    near(some(excess_kurtosis(&sh)?), 4.0, 1e-12);
    let sym = [1.0, 2.0, 3.0, 4.0, 5.0];
    near(some(skewness(&sym)?), 0.0, 1e-14);
    near(some(excess_kurtosis(&sym)?), -1.2, 1e-14);
    let (x, y) = (
        [1e9, 1e9 + 1.0, 1e9 + 2.0, 1e9 + 3.0],
        [10.0, 12.0, 14.0, 16.0],
    );
    let nx: Vec<f64> = x.iter().map(|v| -v).collect();
    near(some(covariance(&x, &y)?), 3.3333333333333335, 1e-13);
    assert!(correlation(&x, &x)? == Some(1.0) && correlation(&x, &nx)? == Some(-1.0));
    let (u, v) = (
        [0.0, 1.0, 2.0, 3.0, 4.0],
        [0.0, 1.0 + 1e-7, 2.0, 3.0 - 1e-7, 4.0],
    );
    let r = some(correlation(&u, &v)?);
    near(r, 0.999_999_999_999_999_2, 4.0 * f64::EPSILON);
    near(r, some(exact::pearson(&u, &v)?), 1e-15);
    Ok(())
}

#[test]
fn fa5_t1_online_stats_and_covariance_merge_parity() -> Res {
    // Large-offset observations and independent 65-digit centered moments
    // of the exact binary64 values. The 119-df Student critical value uses
    // bisection of the trigonometric integral for the 97.5th percentile.
    let rows: Vec<(f64, f64)> =
        serde_json::from_str(include_str!("../math/fixtures/online_pairs.json"))?;
    assert_eq!(rows.len(), 120);
    let (xs, ys): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    let (mut sc, mut cc) = (Vec::new(), Vec::new());
    for rg in [0..23, 23..79, 79..120] {
        let (mut s, mut c) = (OnlineStats::new(), OnlineCovariance::new());
        for i in rg {
            s.update(xs[i])?;
            c.update(xs[i], ys[i])?;
        }
        sc.push(s);
        cc.push(c);
    }
    let (mut l, mut rt, mut r, mut ca) = (sc[0], sc[1], sc[0], cc[0]);
    l.merge(&sc[1])?;
    l.merge(&sc[2])?;
    rt.merge(&sc[2])?;
    r.merge(&rt)?;
    ca.merge(&cc[1])?;
    ca.merge(&cc[2])?;
    assert!(l.get_count() == 120);
    near(some(l.get_mean()?), 100_000_000.002_240_15, 1e-8);
    near(some(mean(&xs)?), 100_000_000.002_240_15, 1e-8);
    let lv = some(l.get_variance()?);
    near(lv, 49.94935270038209, 1e-11);
    near(some(variance(&xs)?), 49.94935270038209, 1e-11);
    near(lv, some(r.get_variance()?), 1e-12);
    near(some(l.get_std_dev()?), 7.067485599587883, 1e-13);
    near(some(l.get_stderr()?), 0.6451702146228679, 1e-13);
    near(some(l.get_ci_half_width(0.05)?), 1.2775014622684382, 1e-12);
    near(some(covariance(&xs, &ys)?), 124.97020926542277, 1e-10);
    near(some(variance(&ys)?), 322.82718578726076, 1e-10);
    near(some(ca.get_covariance()?), 124.97020926542277, 1e-10);
    near(some(ca.get_correlation()?), 0.9841391633422569, 1e-12);
    near(some(correlation(&xs, &ys)?), 0.9841391633422569, 1e-12);
    near(some(ca.get_optimal_beta()?), 0.38711178849657546, 1e-12);
    Ok(())
}

#[test]
fn fa5_t1_quantiles_median_and_tail_means_exact_r7() -> Res {
    let (raw, sorted) = ([4.0, 1.0, 3.0, 2.0], [1.0, 2.0, 3.0, 4.0]);
    for (p, exp) in [
        (0.0, 1.0),
        (0.25, 1.75),
        (0.5, 2.5),
        (0.75, 3.25),
        (1.0, 4.0),
    ] {
        let mut c = raw;
        let (q1, q2) = (
            some(quantile(&mut c, p)?),
            some(quantile_sorted(&sorted, p)?),
        );
        assert!(q1.to_bits() == q2.to_bits() && q1 == exp);
    }
    assert!(
        median(&raw)? == Some(2.5) && quantile_ratio(&[0.0, f64::from_bits(1)], 0.75, 0.25)? == 3.0
    );
    let (ret, rs) = ([0.1, -0.2, 0.0, -0.1], [-0.2, -0.1, 0.0, 0.1]);
    let (es, etm) = (
        expected_shortfall(&ret, 0.625)?,
        quantile_and_tail_mean_sorted(&rs, 0.375)?.1,
    );
    assert!(es.to_bits() == etm.to_bits());
    near(es, -0.16666666666666666, 1e-15);
    near(empirical_upper_tail_mean(&rs, 0.5)?, 0.05, 1e-15);
    near(
        empirical_upper_tail_mean(&rs, 0.375)?,
        0.06666666666666667,
        1e-15,
    );
    near(
        quantile_and_tail_mean_sorted(&[-0.1, 0.0, 0.1, 0.2], 0.375)?.1,
        -0.06666666666666667,
        1e-15,
    );
    // Unsorted n=10 slice at confidence=0.625 -> exact tail mass 3.75 (whole=3, frac=0.75).
    let raw10 = [
        0.05, -0.30, 0.12, -0.05, 0.20, -0.20, 0.01, -0.10, 0.08, -0.02,
    ];
    let mut srt10 = raw10;
    srt10.sort_by(f64::total_cmp);
    let es10 = expected_shortfall(&raw10, 0.625)?;
    let (_, etm10) = quantile_and_tail_mean_sorted(&srt10, 0.375)?;
    assert!(es10.to_bits() == etm10.to_bits());
    near(es10, -0.17, 1e-15);
    Ok(())
}

#[test]
fn fa5_t1_realized_variance_all_five_methods_and_ols() -> Res {
    use RealizedVarMethod::*;
    let p3 = [100.0, 271.8281828459045, 100.0];
    let lr = log_returns(&p3)?;
    near(lr[0], 1.0, 1e-15);
    near(lr[1], -1.0, 1e-15);
    near(some(realized_variance(&p3, 1.0)?), 1.0, 1e-15);
    let (o, h, l) = ([100.0], [110.51709180756477], [90.48374180359595]);
    let r1 = |m| {
        some(
            realized_variance_ohlc(OhlcParams {
                open: &o,
                high: &h,
                low: &l,
                close: &o,
                method: m,
                annualization_factor: 1.0,
                previous_close: None,
            })
            .expect("r"),
        )
    };
    near(r1(Parkinson), 0.014426950408889635, 1e-14);
    near(r1(GarmanKlass), 0.02, 1e-14);
    near(r1(RogersSatchell), 0.02, 1e-14);
    let px = [102.02013400267558, 98.01986733067552];
    let r2 = |m, a| {
        some(
            realized_variance_ohlc(OhlcParams {
                open: &px,
                high: &px,
                low: &px,
                close: &px,
                method: m,
                annualization_factor: a,
                previous_close: Some(100.0),
            })
            .expect("r"),
        )
    };
    let yz = r2(YangZhang, 1.0);
    near(yz, 0.0018, 1e-14);
    near(r2(YangZhang, 252.0), 0.4536, 1e-12);
    near(
        r2(CloseToClose, 1.0),
        some(realized_variance(&[100.0, px[0], px[1]], 1.0)?),
        1e-15,
    );
    // Non-degenerate multi-bar OHLC with distinct open, high, low, close, and overnight gap.
    let (bo, bh, bl, bc) = (
        [100.0_f64, 105.0],
        [112.0_f64, 110.0],
        [97.0_f64, 98.0],
        [108.0_f64, 101.0],
    );
    let b_prev = 99.0_f64;
    // NumPy observations with prior close 99. Unit annualization, sample
    // variance for the Yang-Zhang overnight and intraday components.
    let (pk_ref, gk_ref, rs_ref, yz_ref) = (
        0.00613473338685872,
        0.007069166364341647,
        0.0067223595688252515,
        0.0074514239889102,
    );
    let pk_g = some(realized_variance_ohlc(OhlcParams {
        open: &bo,
        high: &bh,
        low: &bl,
        close: &bc,
        method: Parkinson,
        annualization_factor: 1.0,
        previous_close: None,
    })?);
    let gk_g = some(realized_variance_ohlc(OhlcParams {
        open: &bo,
        high: &bh,
        low: &bl,
        close: &bc,
        method: GarmanKlass,
        annualization_factor: 1.0,
        previous_close: None,
    })?);
    let rs_g = some(realized_variance_ohlc(OhlcParams {
        open: &bo,
        high: &bh,
        low: &bl,
        close: &bc,
        method: RogersSatchell,
        annualization_factor: 1.0,
        previous_close: None,
    })?);
    let yz_g = some(realized_variance_ohlc(OhlcParams {
        open: &bo,
        high: &bh,
        low: &bl,
        close: &bc,
        method: YangZhang,
        annualization_factor: 1.0,
        previous_close: Some(b_prev),
    })?);
    near(pk_g, pk_ref, 1e-13);
    near(gk_g, gk_ref, 1e-13);
    near(rs_g, rs_ref, 1e-13);
    near(yz_g, yz_ref, 1e-13);
    assert!(
        (pk_g - gk_g).abs() > 1e-4
            && (gk_g - rs_g).abs() > 1e-4
            && (rs_g - yz_g).abs() > 1e-4
            && (gk_g - yz_g).abs() > 1e-4
    );
    let x = [1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, -1.0, -1.0, 2.0, 3.0, 2.0];
    let y = [5.0, -2.0, 0.0, 12.0, -9.0, -1.0];
    let res = ols(&x, 6, 2, &y, true)?;
    near(some(res.intercept), 3.0, 1e-13);
    near(res.coefficients[0], 2.0, 1e-13);
    near(res.coefficients[1], -5.0, 1e-13);
    assert!(
        (res.r_squared - 1.0).abs() < 1e-14
            && res.residual_std_error < 1e-13
            && res.to_table().is_ok()
    );
    let yn = [5.1, -2.2, 0.15, 11.95, -8.92, -1.08];
    let rn = ols(&x, 6, 2, &yn, true)?;
    // Independent least-squares coefficients via NumPy SVD.
    near(some(rn.intercept), 3.0224611398963783, 1e-12);
    near(rn.coefficients[0], 1.9819430051813456, 1e-12);
    near(rn.coefficients[1], -5.005284974093264, 1e-12);
    let orig = ols(&[2.0, 3.0, 4.0], 3, 1, &[1.0, 2.0, 3.0], false)?;
    assert!(orig.intercept.is_none());
    near(orig.coefficients[0], 0.6896551724137931, 1e-14);
    Ok(())
}

// =============================================================================
// FA6 — QMC, Distributions, Special Fns, Linalg, Solvers, Interp & Quadrature (5 tests)
// =============================================================================

#[test]
fn fa6_t1_sobol_bit_exact_determinism() -> Res {
    let (mut s1, mut z1) = (SobolRng::new(1, None)?, [0.0; 4]);
    let (mut s2, mut z2) = (SobolRng::new(2, Some(0))?, [0.0; 4]);
    s1.fill_std_normals(&mut z1)?;
    s2.fill_std_normals(&mut z2)?;
    // Independent centered-bin probabilities from the Sobol words and
    // Python NormalDist quantiles. Retain bit parity with the inverse CDF.
    for (draws, controls) in [
        (
            z1,
            [
                (1.1641532182693481e-10, -6.3379577545537895),
                (0.5000000001164153, 2.9180993729166224e-10),
                (0.2500000001164153, -0.6744897498297383),
                (0.7500000001164153, 0.674489750562425),
            ],
        ),
        (
            z2,
            [
                (0.5983244447270408, 0.24901250228563002),
                (0.462199923931621, -0.09489296066670574),
                (0.1983456815360114, -0.8475450945754129),
                (0.6292211102554575, 0.3297911439247982),
            ],
        ),
    ] {
        for (actual, (p, expected)) in draws.into_iter().zip(controls) {
            near(actual, expected, 1e-14);
            assert_eq!(actual.to_bits(), standard_normal_inv_cdf(p)?.to_bits());
        }
    }
    let d = MAX_SOBOL_DIMENSION;
    let (mut whole, mut split) = (vec![0.0; 8 * d], vec![f64::NAN; 8 * d]);
    SobolRng::new(d, Some(42))?.fill_std_normals(&mut whole)?;
    let mut rng = SobolRng::new(d, Some(42))?;
    let (head, tail) = split.split_at_mut(5 * d);
    rng.fill_std_normals(head)?;
    rng.fill_std_normals(&mut [])?;
    rng.fill_std_normals(tail)?;
    assert!(
        whole
            .iter()
            .zip(&split)
            .all(|(x, y)| x.to_bits() == y.to_bits())
    );
    Ok(())
}

#[test]
fn fa6_t1_binomial_pmf_special_functions_and_distributions() -> Res {
    near(dense_pmf(10, 0.5)?[5], 0.24609375, 1e-14);
    // Decimal reference at all 2001 outcomes, including both extreme tails.
    let panel: Vec<(usize, f64, Vec<f64>)> =
        serde_json::from_str(include_str!("../math/fixtures/binomial_pmf.json"))?;
    let mut checked = 0;
    for (n, p, reference) in panel {
        if n == 2000 {
            let pmf = dense_pmf(n, p)?;
            assert_eq!(pmf.len(), reference.len());
            for (&actual, expected) in pmf.iter().zip(reference) {
                near(actual, expected, 1e-13);
            }
            near(neumaier_sum(pmf)?, 1.0, 8.0 * f64::EPSILON);
            checked += 1;
        }
    }
    assert_eq!(checked, 3);
    let mut scr = Vec::new();
    binomial_pmf_all_into(&mut scr, 50, 0.3)?;
    assert!(
        scr.iter()
            .zip(&dense_pmf(50, 0.3)?)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
    assert!(erf(0.0)? == 0.0 && ln_gamma(1.0)? == 0.0 && ln_gamma(2.0)? == 0.0);
    for (x, probability) in [
        (-3.2, 0.0006871379379158485),
        (0.0, 0.5),
        (1.3, 0.9031995154143897),
    ] {
        near(erf(-x)?, -erf(x)?, 1e-15);
        near(norm_cdf(x)?, probability, 1e-14);
    }
    near(norm_pdf(0.0)?, 0.3989422804014327, 1e-15);
    near(norm_cdf_with_params(5.0, 5.0, 2.0)?, 0.5, 1e-15);
    near(
        norm_pdf_with_params(5.0, 5.0, 2.0)?,
        0.19947114020071635,
        1e-15,
    );
    near(log_norm_cdf(0.0)?, -LN_2, 1e-14);
    assert!((log_norm_cdf(-40.0)? - (-804.6084420137538)).abs() <= 1e-3);
    near(ln_gamma(0.5)?, 0.5723649429247004, 1e-14);
    near(ln_gamma(6.0)?, 4.787491742782047, 1e-14);
    near(norm_cdf(standard_normal_inv_cdf(1e-8)?)?, 1e-8, 1e-10);
    near(student_t_cdf(1.5, 1.0)?, 0.8128329581890013, 1e-13);
    near(student_t_inv_cdf(0.75, 1.0)?, 1.0, 1e-8);
    near(
        student_t_inv_cdf(0.025, 999_999.0)?,
        -1.959_966_356_816_479_1,
        1e-8,
    );
    near(chi_squared_quantile(0.95, 2.0)?, 5.991464547107982, 1e-10);
    near(chi_squared_quantile(0.95, 1.0)?, 3.841_458_82, 1e-7);
    assert_eq!(poisson_quantile(10.0, 0.5)?, 10);
    assert_eq!(poisson_quantile(30.0, 0.25)?, 26);
    assert_eq!(poisson_quantile(30.0, 0.75)?, 34);
    assert!((0.0..=1.0).contains(&sample_beta(&mut Pcg64Rng::new(7, 1), 2.0, 5.0)?));
    Ok(())
}

#[test]
fn fa6_t1_linalg_cholesky_eigen_factor_nearest_and_shrinkage() -> Res {
    let a = [
        4.0, 1.0, 0.5, 0.2, 1.0, 3.0, 0.4, 0.1, 0.5, 0.4, 2.5, 0.3, 0.2, 0.1, 0.3, 2.0,
    ];
    let (l, (vals, vecs)) = (
        cholesky_decomposition(&a, 4)?,
        symmetric_eigen(&a, 4, f64::EPSILON, 1000)?,
    );
    // NumPy LAPACK cholesky, solve and eigh. Eigenvectors are defined
    // up to column sign and eigenpairs can be returned in any order.
    let expected = [
        2.0,
        0.0,
        0.0,
        0.0,
        0.5,
        1.6583123951777,
        0.0,
        0.0,
        0.25,
        0.16583123951777,
        1.5524174696260025,
        0.0,
        0.1,
        0.030151134457776365,
        0.1739222891282243,
        1.3995863483312871,
    ];
    assert_eq!(l.len(), expected.len());
    for (&actual, value) in l.iter().zip(expected) {
        near(actual, value, 1e-13);
    }
    assert_eq!(vals.len(), 4);
    assert_eq!(vecs.len(), 16);
    for (value, vector) in [
        (
            1.852098886857253,
            [
                -0.02433010341502251,
                0.10234837563930854,
                -0.45407234129360113,
                0.8847322560774851,
            ],
        ),
        (
            2.349546797639251,
            [
                -0.3068483510221366,
                0.7858956757439156,
                -0.43074394604533495,
                -0.320424295688238,
            ],
        ),
        (
            2.4730879388378484,
            [
                -0.5010015389956682,
                0.3356750919038409,
                0.729834560767323,
                0.3219646013289179,
            ],
        ),
        (
            4.825266376665647,
            [
                -0.8088569672487108,
                -0.5091316426292491,
                -0.27498995568385753,
                -0.10447919065465074,
            ],
        ),
    ] {
        let k = vals
            .iter()
            .position(|&actual| (actual - value).abs() < 1e-13)
            .expect("eigenvalue");
        let column = [vecs[k], vecs[4 + k], vecs[8 + k], vecs[12 + k]];
        assert!(
            column
                .iter()
                .zip(vector)
                .all(|(&x, y)| (x - y).abs() < 1e-13)
                || column
                    .iter()
                    .zip(vector)
                    .all(|(&x, y)| (x + y).abs() < 1e-13)
        );
    }
    let (b, mut x) = ([1.0, -2.0, 3.0, 0.5], [0.0; 4]);
    cholesky_solve(&l, &b, &mut x)?;
    for (g, e) in x.into_iter().zip([
        0.3234037308704787,
        -0.9473241297235259,
        1.2780937011952882,
        0.07331177821983524,
    ]) {
        near(g, e, 1e-12);
    }
    let piv = cholesky_psd(&a, 4, 1e-12)?;
    let z = [0.5, -1.2, 0.3, 0.8];
    let mut out = [0.0; 4];
    piv.apply(&z, &mut out)?;
    for (&actual, value) in piv.get_factor().iter().zip(expected) {
        near(actual, value, 1e-13);
    }
    for (actual, control) in out.into_iter().zip([
        1.0,
        -1.7399748742132397,
        0.39172775346647676,
        1.1856644040541655,
    ]) {
        near(actual, control, 1e-13);
    }
    let mut replay = [0.0; 4];
    piv.apply(&z, &mut replay)?;
    assert_eq!(replay.map(f64::to_bits), out.map(f64::to_bits));
    // 5x5 (n % 4 != 0) increasing-diagonal SPD forces pivoted swaps -> genuinely non-triangular dense factor.
    let mut a5 = [0.5_f64; 25];
    for (i, d) in [2.0, 2.5, 3.0, 3.5, 4.0].into_iter().enumerate() {
        a5[i * 5 + i] = d;
    }
    let piv5 = cholesky_psd(&a5, 5, 1e-12)?;
    let fm5 = piv5.get_factor();
    assert!((0..5).any(|r| ((r + 1)..5).any(|c| fm5[r * 5 + c] != 0.0)));
    // Reverse-diagonal pivot order, then restore the original row and
    // column order of the independent LAPACK factor.
    let expected5 = [
        1.3357274401301502,
        0.21693890751782585,
        0.22491753579147603,
        0.23596995186213474,
        0.25,
        0.0,
        1.5268366919587937,
        0.22491753579147603,
        0.23596995186213474,
        0.25,
        0.0,
        0.0,
        1.6975918772832832,
        0.23596995186213474,
        0.25,
        0.0,
        0.0,
        0.0,
        1.8540496217739157,
        0.25,
        0.0,
        0.0,
        0.0,
        0.0,
        2.0,
    ];
    assert_eq!(fm5.len(), expected5.len());
    for (&actual, value) in fm5.iter().zip(expected5) {
        near(actual, value, 1e-13);
    }
    let z5 = [0.4, -1.1, 0.7, -0.3, 1.5];
    let mut out5 = [0.0; 5];
    piv5.apply(&z5, &mut out5)?;
    for (actual, control) in out5.into_iter().zip([
        0.7573094672778444,
        -1.2178690716592804,
        1.4925233285396577,
        -0.18121488653217466,
        3.0,
    ]) {
        near(actual, control, 1e-13);
    }
    let mut replay5 = [0.0; 5];
    piv5.apply(&z5, &mut replay5)?;
    assert_eq!(replay5.map(f64::to_bits), out5.map(f64::to_bits));
    let rd = cholesky_psd(&[1.0, 1.0, 0.3, 1.0, 1.0, 0.3, 0.3, 0.3, 1.0], 3, 1e-12)?;
    let fm = rd.get_factor();
    assert_eq!(fm.len(), 9);
    for (&actual, value) in
        fm.iter()
            .zip([1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.3, 0.0, 0.9539392014169457])
    {
        near(actual, value, 1e-12);
    }
    let bad = [1.0, -0.55, -0.55, -0.55, 1.0, -0.55, -0.55, -0.55, 1.0];
    let rep = nearest_correlation(
        &bad,
        3,
        NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 10.0)
            .expect("valid controls"),
    )?;
    validate_correlation_matrix(&rep, 3, 1e-10)?;
    factor_correlation_matrix(&rep, 3, 1e-10)?;
    near(rep[1], -0.5, 1e-6);
    let lw = ledoit_wolf_shrinkage(&[1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0], 4, 2)?;
    near(lw.shrinkage, 0.9444444444444444, 1e-14);
    near(lw.covariance[1], -0.08333333333333333, 1e-13);
    validate_covariance_matrix(&lw.covariance, 2)?;
    Ok(())
}

#[test]
fn fa6_t1_solvers_brent_and_lm_fd_and_analytical_jacobian() -> Res {
    assert!(opposite_signs(-1.0, 1.0) && !opposite_signs(0.0, 1.0));
    let br = BrentSolver::new(1e-12, 100)?;
    assert!(
        (br.solve(|x| Ok(x * x - 2.0), 1.0, 0.0, 3.0, 0.5, 20)? - std::f64::consts::SQRT_2).abs()
            <= 1e-11
    );
    let cub = |x: f64| Ok(x * x * x - 2.0 * x - 5.0);
    let (r1, r2) = (
        br.solve_in_bracket(cub, 2.0, 3.0)?,
        br.solve_in_bracket(cub, 3.0, 2.0)?,
    );
    near(r1, 2.094_551_481_542_326_5, 1e-11);
    near(r1, r2, 1e-12);
    let lm = LevenbergMarquardtSolver::new(1e-10, 1e-12, 100)?;
    let rf = |p: &[f64], r: &mut [f64]| {
        r[0] = p[0] * p[0] + p[1] * p[1] - 4.0;
        r[1] = p[0] - p[1];
        Ok(())
    };
    let jf = |p: &[f64], j: &mut [f64]| {
        j.copy_from_slice(&[2.0 * p[0], 2.0 * p[1], 1.0, -1.0]);
        Ok(())
    };
    let fd = lm.solve_least_squares(rf, &[2.5, 0.5], 2)?;
    let an = lm.solve_least_squares_with_jacobian(rf, jf, &[2.5, 0.5], 2)?;
    assert!(fd.stats.termination_reason == LmTerminationReason::ConvergedResidualNorm);
    assert!(an.stats.residual_evals < fd.stats.residual_evals);
    // A supplied Jacobian leaves one residual at the start and one per trial step.
    assert_eq!(an.stats.residual_evals, 1 + an.stats.iterations);
    near(an.params[0], std::f64::consts::SQRT_2, 1e-9);
    near(fd.params[1], std::f64::consts::SQRT_2, 1e-9);
    let ov_f = |p: &[f64], r: &mut [f64]| {
        for (i, s) in r.iter_mut().enumerate() {
            *s = p[0] - (i + 1) as f64;
        }
        Ok(())
    };
    let over = lm.solve_least_squares(ov_f, &[0.0], 5)?;
    assert!(over.stats.termination_reason == LmTerminationReason::StepTooSmall);
    near(over.params[0], 3.0, 1e-8);
    let lmt = LevenbergMarquardtSolver::new(1e-14, 1e-14, 100)?;
    let ir = |p: &[f64], r: &mut [f64]| {
        r[0] = (p[0] - 1.0) + 100.0 * (p[1] - 2.0);
        r[1] = 1e-7 * (p[0] - 1.0);
        Ok(())
    };
    let ij = |_: &[f64], j: &mut [f64]| {
        j.copy_from_slice(&[1.0, 100.0, 1e-7, 0.0]);
        Ok(())
    };
    let ill = lmt.solve_least_squares_with_jacobian(ir, ij, &[0.0, 0.0], 2)?;
    near(ill.params[0], 1.0, 1e-6);
    near(ill.params[1], 2.0, 1e-6);
    Ok(())
}

#[test]
fn fa6_t1_interpolators_compounding_piecewise_rounding_quadrature() -> Res {
    let ks: [f64; 5] = [0.0, 0.5, 1.0, 2.0, 5.0];
    // Decimal exponentials and independent polynomial coefficients from a NumPy
    // solve for Fritsch–Butland Hermite slopes and the natural log-discount spline.
    let vs = [
        1.0,
        0.9801986733067553,
        0.9607894391523232,
        0.9231163463866358,
        0.8187307530779818,
    ];
    macro_rules! it {
        ($s:expr, $value:expr, $slope:expr) => {{
            let m = Interpolator::new($s, bx(&ks), bx(&vs), ExtrapolationPolicy::Flat)?;
            assert!(m.interp(1.0)?.to_bits() == vs[2].to_bits() && m.interp_prime(6.0)? == 0.0);
            near(m.interp(1.5)?, $value, 1e-12);
            near(m.interp_prime(1.5)?, $slope, 1e-13);
        }};
    }
    it!(
        InterpStyle::Linear,
        0.9419528927694795,
        -0.03767309276568742
    );
    it!(
        InterpStyle::LogLinear,
        0.9417645335842487,
        -0.03767058134336995
    );
    it!(
        InterpStyle::MonotoneConvex,
        0.9417645335842487,
        -0.03767058134336995
    );
    it!(
        InterpStyle::CubicHermite,
        0.941717532013457,
        -0.03782989620698472
    );
    it!(
        InterpStyle::PiecewiseQuadraticForward,
        0.9417645335842487,
        -0.03767058134336995
    );
    let lin = Interpolator::new(
        InterpStyle::Linear,
        bx(&ks),
        bx(&vs),
        ExtrapolationPolicy::Flat,
    )?;
    let ll = Interpolator::new(
        InterpStyle::LogLinear,
        bx(&ks),
        bx(&vs),
        ExtrapolationPolicy::Flat,
    )?;
    let ch = Interpolator::new(
        InterpStyle::CubicHermite,
        bx(&ks),
        bx(&vs),
        ExtrapolationPolicy::Flat,
    )?;
    near(lin.interp(1.5)?, 0.9419528927694795, 1e-14);
    assert!(
        (ch.interp(1.5)? - lin.interp(1.5)?).abs() > 2e-4
            && (ch.interp(1.5)? - ll.interp(1.5)?).abs() > 4e-5
    );
    // Curved non-flat discount curve separates MonotoneConvex & PQF from LogLinear.
    let vs_c = [
        1.0,
        0.9900498337491681,
        0.9704455335485082,
        0.9048374180359595,
        0.7408182206817179,
    ];
    let ll_c = Interpolator::new(
        InterpStyle::LogLinear,
        bx(&ks),
        bx(&vs_c),
        ExtrapolationPolicy::Flat,
    )?;
    let mc_c = Interpolator::new(
        InterpStyle::MonotoneConvex,
        bx(&ks),
        bx(&vs_c),
        ExtrapolationPolicy::Flat,
    )?;
    let pqf_c = Interpolator::new(
        InterpStyle::PiecewiseQuadraticForward,
        bx(&ks),
        bx(&vs_c),
        ExtrapolationPolicy::Flat,
    )?;
    for (i, &t) in ks.iter().enumerate() {
        assert!(mc_c.interp(t)?.to_bits() == vs_c[i].to_bits());
        assert!(pqf_c.interp(t)?.to_bits() == vs_c[i].to_bits());
    }
    let (d_ll_c, d_mc_c, d_pqf_c) = (ll_c.interp(3.5)?, mc_c.interp(3.5)?, pqf_c.interp(3.5)?);
    assert!((d_mc_c - d_ll_c).abs() > 1e-4 && (d_pqf_c - d_ll_c).abs() > 1e-4);
    assert!(mc_c.interp_prime(3.5)? < 0.0 && pqf_c.interp_prime(3.5)? < 0.0);
    // Hagan–West reference uses the integrated forward polynomial at the midpoint.
    near(d_ll_c, 0.8187307530779818, 1e-13);
    near(d_mc_c, 0.8175802221131523, 1e-13);
    near(d_pqf_c, 0.8143985629587566, 1e-13);
    near(mc_c.interp_prime(3.5)?, -0.05424985432146646, 1e-13);
    near(pqf_c.interp_prime(3.5)?, -0.053333080133913635, 1e-13);
    // Right-tail ExtrapolationPolicy::Extend value & derivative checks at x = 6.0.
    let lin_ext = Interpolator::new(
        InterpStyle::Linear,
        bx(&ks),
        bx(&vs),
        ExtrapolationPolicy::Extend,
    )?;
    let ll_ext = Interpolator::new(
        InterpStyle::LogLinear,
        bx(&ks),
        bx(&vs),
        ExtrapolationPolicy::Extend,
    )?;
    near(lin_ext.interp(6.0)?, 0.7839355553084305, 1e-14);
    near(lin_ext.interp_prime(6.0)?, -0.03479519776955131, 1e-14);
    near(ll_ext.interp(6.0)?, 0.7866278610665535, 1e-13);
    near(ll_ext.interp_prime(6.0)?, -0.03146511444266214, 1e-13);
    assert!(Interpolator::linear_segment((0.0, 1.0), (2.0, 5.0), 0.5)? == 2.0);
    use Compounding::*;
    let ann = Periodic(NonZeroU32::new(1).expect("1"));
    // Independent two-year factors at 5%, five-year factors at 3% and 4.5%.
    for (c, df, base, spread) in [
        (
            Continuous,
            0.9048374180359595,
            0.8607079764250578,
            0.7985162187593771,
        ),
        (
            ann,
            0.9070294784580498,
            0.8626087843841639,
            0.8024510465006838,
        ),
        (
            Compounding::SEMI_ANNUAL,
            0.9059506447997552,
            0.8616672317221843,
            0.8005101321504569,
        ),
        (
            Compounding::QUARTERLY,
            0.9053984463275286,
            0.8611898522972491,
            0.7995199548870487,
        ),
        (
            Compounding::MONTHLY,
            0.905025423358517,
            0.8608691057829896,
            0.7988523236810794,
        ),
        (
            Simple,
            0.9090909090909091,
            0.8695652173913044,
            0.8163265306122448,
        ),
    ] {
        near(c.df_from_rate(0.05, 2.0)?, df, 1e-14);
        near(c.rate_from_df(df, 2.0)?, 0.05, 1e-13);
        near(c.df_from_rate(0.03, 5.0)?, base, 1e-13);
        near(c.spread_discount_factor(base, 5.0, 0.015)?, spread, 1e-13);
    }
    let pw = PiecewiseConstantCurve::new(vec![0.0, 1.0, 3.0], vec![0.2, 0.3, 0.1])?;
    assert!(pw.get_value(0.0)? == 0.2 && pw.get_value(10.0)? == 0.1);
    near(pw.integrate(0.0, 4.0, 0.0, 2.0)?, 0.13, 1e-14);
    assert!(round_half_away(-2.5, 0)? == -3.0 && round_half_away(2.675, 2)? == 2.67);
    assert!(clamp(5.0, 0.0, 3.0)? == 3.0);
    let gh = GaussHermiteQuadrature::new(20)?.integrate(|z| Ok((0.5 * z).exp()))?;
    near(gh, 1.1331484530668263, 1e-13);
    assert!(gauss_legendre_grid(0.0, 1.0, 8, 2)?.len() == 16);
    near(
        gauss_legendre_integrate_composite(|x| Ok(x.powi(15)), 0.0, 1.0, 8, 1)?,
        0.0625,
        1e-13,
    );
    near(
        gauss_legendre_integrate_adaptive(|x| Ok(x.sin()), 0.0, PI, 8, 1e-11, 10, 1_000)?,
        2.0,
        1e-10,
    );
    near(
        adaptive_simpson(|x| Ok(x.sin()), 0.0, PI, 1e-10, 12, 1_000)?,
        2.0,
        1e-9,
    );
    let (p1, p2) =
        adaptive_simpson_pair(|x| Ok((x * x, x * x * x)), 0.0, 1.0, [1e-10; 2], 10, 500)?;
    near(p1, 0.3333333333333333, 1e-10);
    near(p2, 0.25, 1e-10);
    Ok(())
}

// =============================================================================
// FA7 — Market Data Context, Term Structures, Surfaces, Scalars & Hierarchy (5 tests)
// =============================================================================

#[test]
fn fa7_t1_discount_forward_and_parametric_curves() -> Res {
    use ExtrapolationPolicy::Extend;
    use InterpStyle::*;
    let (base, hor, fut) = (dt(2025, 1, 15), dt(2025, 7, 15), dt(2027, 1, 15));
    let ks = [
        (0.0, 1.0),
        (1.0, 0.9607894391523232),
        (5.0, 0.8025187979624785),
    ];
    // Two-year zero rates from independent polynomial interpolation of the knots.
    for (st, zero) in [
        (Linear, 0.04102723474195671),
        (LogLinear, 0.0425),
        (MonotoneConvex, 0.0411875),
        (CubicHermite, 0.04093252024678126),
        (PiecewiseQuadraticForward, 0.0411875),
    ] {
        let b = DiscountCurve::builder("D")
            .base_date(base)
            .day_count(DayCount::Act365F);
        let dc = b.knots(ks).interp(st).extrapolation(Extend).build()?;
        assert!(dc.df(1.0)?.to_bits() == ks[1].1.to_bits());
        near(dc.zero_rate(2.0, Compounding::Continuous)?, zero, 1e-14);
    }
    let zr = [(0.5, 0.04), (2.0, 0.045), (5.0, 0.05)];
    let dc = DiscountCurve::from_zero_rates(
        "OIS",
        base,
        &zr,
        Compounding::Continuous,
        DayCount::Act365F,
        LogLinear,
        Extend,
    )?;
    let fc = ForwardCurve::from_discount_curve("SOFR3M", &dc, Some(Tenor::quarterly()));
    near(fc.df(2.0)?, dc.df(2.0)?, 1e-13);
    near(fc.df(2.0)?, 0.9139311852712282, 1e-13);
    let fc_b = fc.apply_bump(BumpSpec::parallel_bp(10.0))?;
    near(fc_b.df(2.0)?, 0.9121051495450904, 1e-13);
    near(
        fc.rate_between(1.0, 1.25, 0.25)?,
        0.04693995062578864,
        1e-12,
    );
    near(
        dc.condition(hor)?.df_on_date(fut)?,
        0.9322405622858392,
        1e-12,
    );
    near(
        fc.condition(hor)?.df_on_date(fut)?,
        0.9322405622858392,
        1e-12,
    );
    let m1 = NelsonSiegelModel::ns(0.04, -0.015, 0.01, 2.0)?;
    let m2 = NelsonSiegelModel::nss(0.045, -0.02, 0.01, -0.005, 1.5, 5.0)?;
    let ns = ParametricCurve::builder("NS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .model(m1)
        .build()?;
    let nss = ParametricCurve::builder("NSS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .model(m2)
        .build()?;
    assert!(ns.df(0.0)? == 1.0 && (ns.instantaneous_forward(0.0)? - 0.025).abs() <= 1e-14);
    // Independent Decimal NS and Svensson controls on either side of the
    // short-tenor branch. Columns are zero, discount and instantaneous forward.
    for (t, nz, nd, nf, sz, sd, sf) in [
        (
            0.25,
            0.02647490707753787,
            0.9934031287574688,
            0.027865667589461813,
            0.027203175817105674,
            0.9932222791102457,
            0.02924336102088023,
        ),
        (
            5.0,
            0.03734332001100881,
            0.8296788340063925,
            0.040820849986238986,
            0.040429076458283655,
            0.8169761454439513,
            0.04363625603877282,
        ),
    ] {
        near(ns.zero_rate(t, Compounding::Continuous)?, nz, 1e-13);
        near(ns.df(t)?, nd, 1e-13);
        near(ns.instantaneous_forward(t)?, nf, 1e-13);
        near(nss.zero_rate(t, Compounding::Continuous)?, sz, 1e-13);
        near(nss.df(t)?, sd, 1e-13);
        near(nss.instantaneous_forward(t)?, sf, 1e-13);
    }
    near(nss.forward(1.0, 2.0)?, 0.040014207733166336, 1e-13);
    let b = MarketDataTarget::ParametricCurve(CurveId::new("NS"))
        .into_bump(BumpSpec::parallel_bp(10.0));
    let pb = MarketContext::new().insert(ns)?.bump([b])?;
    let p_df = pb
        .curve("NS")
        .and_then(CurveStorage::parametric)
        .expect("p")
        .df(5.0)?;
    near(p_df, 0.8255407935583946, 1e-13);
    Ok(())
}

#[test]
fn fa7_t1_hazard_inflation_price_and_base_correlation_curves() -> Res {
    let (base, d1, d2) = (dt(2025, 1, 1), dt(2026, 1, 1), dt(2029, 1, 1));
    let hb = HazardCurve::builder("H")
        .base_date(base)
        .day_count(DayCount::Act365F);
    let hc = hb
        .recovery_rate(0.4)
        .knots([(1.0, 0.01), (3.0, 0.02), (5.0, 0.03)])
        .build()?;
    near(hc.integrated_hazard(0.0, 4.0)?, 0.08, 1e-14);
    near(hc.sp(4.0)?, 0.9231163463866358, 1e-14);
    near(hc.integrated_hazard(1.5, 6.0)?, 0.12, 1e-14);
    near(hc.default_prob(0.0, 4.0)?, 0.07688365361336424, 1e-14);
    near(hc.default_prob(1.5, 6.0)?, 0.1108404379079494, 1e-14);
    let hc_rt: HazardCurve = serde_json::from_str(&serde_json::to_string(&hc)?)?;
    near(hc_rt.sp(4.0)?, hc.sp(4.0)?, 1e-14);
    near(
        hc_rt.default_prob(0.0, 4.0)?,
        hc.default_prob(0.0, 4.0)?,
        1e-14,
    );
    let sps = [(1.0, hc.sp(1.0)?), (3.0, hc.sp(3.0)?), (5.0, hc.sp(5.0)?)];
    near(
        HazardCurve::from_survival_probs("RT", base, &sps, 0.4, DayCount::Act365F)?.sp(3.0)?,
        hc.sp(3.0)?,
        1e-13,
    );
    assert!(
        (hc.with_parallel_hazard_rate_bump_bp(25.0)?
            .hazard_rate(2.0)?
            - 0.0225)
            .abs()
            <= 1e-14
    );
    assert!(
        (hc.with_tenor_hazard_rate_bumps_bp(&[(3.0, 10.0)])?
            .hazard_rate(2.0)?
            - 0.021)
            .abs()
            <= 1e-14
    );
    assert!((hc.condition(d1)?.sp_on_date(d2)? - 0.9323171879467645).abs() <= 1e-13);
    let ib = InflationCurve::builder("CPI")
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
        .day_count(DayCount::Act365F);
    let inf = ib
        .knots([(0.0, 300.0), (1.0, 306.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()?;
    near(inf.inflation_rate(0.0, 1.0)?, 0.02, 1e-12);
    assert!(
        (inf.apply_bump(BumpSpec::inflation_shift_pct(1.0))?
            .cpi(1.0)?
            - 309.0)
            .abs()
            <= 1e-10
    );
    let pb = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .base_date(base)
        .day_count(DayCount::Act365F);
    let px = pb
        .knots([(0.0, -5.0), (1.0, 75.0)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()?;
    near(px.price(0.5)?, 35.0, 1e-13);
    near(px.bump_parallel_pct(5.0)?.price(1.0)?, 78.75, 1e-13);
    let bc = BaseCorrelationCurve::builder("BC")
        .knots([(3.0, 0.2), (7.0, 0.4), (10.0, 0.5)])
        .build()?;
    near(bc.get_correlation(5.0)?, 0.3, 1e-14);
    assert!(bc.get_shape_report().is_monotonic);
    assert!(
        bc.apply_bucket_bump(Some(&[7.0]), 0.02)?
            .get_correlation(7.0)?
            .to_bits()
            == 0.42000000000000004_f64.to_bits()
    );
    Ok(())
}

#[test]
fn fa7_t1_vol_surface_and_scalar_time_series_operations() -> Res {
    let opts = VolGridOpts {
        secondary_axis: VolSurfaceAxis::Strike,
        quote_type: VolQuoteType::BlackLognormal,
        interpolation_mode: VolInterpolationMode::Vol,
    };
    let mut vs = VolSurface::from_grid(
        "EQ",
        &[0.5, 1.0],
        &[90.0, 100.0],
        &[0.22, 0.20, 0.24, 0.21],
        opts,
        None,
    )?;
    assert!(vs.grid_shape() == (2, 2));
    vs.require_secondary_axis(VolSurfaceAxis::Strike)?;
    vs.require_quote_type(VolQuoteType::BlackLognormal)?;
    let b = vs.apply_bucket_bump(Some(&[1.0]), Some(&[100.0]), BumpSpec::multiplier(1.10))?;
    assert!(
        b.vols()[3].to_bits() == 0.231_f64.to_bits() && b.vols()[1].to_bits() == 0.20_f64.to_bits()
    );
    assert!(
        vs.bump_point_absolute_in_place(0.5, 100.0, 0.015)?
            .to_bits()
            == 0.20_f64.to_bits()
    );
    assert!(
        VolSurface::flat(
            "F",
            0.18,
            VolSurfaceAxis::Strike,
            VolQuoteType::BlackLognormal
        )?
        .is_flat()
    );
    let (d0, d1, dm) = (dt(2025, 1, 1), dt(2025, 1, 11), dt(2025, 1, 6));
    let pts = vec![(d0, 100.0), (d1, 110.0)];
    let tl = ScalarTimeSeries::new(
        "L",
        pts.clone(),
        Some(Currency::USD),
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Flat,
    )?;
    let ts = ScalarTimeSeries::new(
        "S",
        pts,
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )?;
    assert!(
        tl.get_value_exact(d0)? == 100.0
            && tl.get_value(dt(2025, 2, 1))? == 110.0
            && ts.get_value(dm)? == 100.0
            && ts.get_value(dt(2025, 1, 10))? == 100.0
            && ts.get_value(d1)? == 110.0
    );
    near(tl.get_value(dm)?, 105.0, 1e-14);
    assert!(
        tl.apply_bump(BumpSpec::multiplier(1.05))?
            .get_value_exact(d1)?
            .to_bits()
            == 115.5_f64.to_bits()
    );
    Ok(())
}

#[test]
fn fa7_t1_market_context_bump_immutability_and_ordered_composition() -> Res {
    let hc = Arc::new(fhc("CDX-HZD", 0.02));
    let bc = Arc::new(
        BaseCorrelationCurve::builder("CDX-BC")
            .knots([(3.0, 0.25), (7.0, 0.45)])
            .build()?,
    );
    let idx = CreditIndexData::builder()
        .homogeneous(125, 0.4)
        .index_credit_curve(Arc::clone(&hc))
        .base_correlation_curve(Arc::clone(&bc))
        .build()?;
    let ctx = MarketContext::new()
        .insert(fdc("OIS", 0.04))?
        .insert((*hc).clone())?
        .insert((*bc).clone())?
        .insert_credit_index("CDX", idx)?
        .insert_price("U", MarketScalar::unitless(100.0)?);
    let before = serde_json::to_value(MarketContextState::try_from(&ctx)?)?;
    let asp = BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value: 10.0,
        bump_type: BumpType::Parallel,
    };
    let add = MarketDataTarget::UnitlessScalar(CurveId::new("U")).into_bump(asp);
    let mul =
        MarketDataTarget::UnitlessScalar(CurveId::new("U")).into_bump(BumpSpec::multiplier(1.1));
    near(
        some(
            ctx.bump([add.clone(), mul.clone()])?
                .get_price("U")?
                .get_unitless(),
        ),
        121.0,
        1e-12,
    );
    near(
        some(ctx.bump([mul, add])?.get_price("U")?.get_unitless()),
        120.0,
        1e-12,
    );
    let g = [1.0, 5.0, 10.0];
    let dc_b = |sp| MarketDataTarget::DiscountCurve(CurveId::new("OIS")).into_bump(sp);
    let krs: Vec<_> = (0..3)
        .map(|i| {
            dc_b(BumpSpec::triangular_key_rate_bucket_bp(
                g[..i].last().copied(),
                g[i],
                g.get(i + 1).copied(),
                1.0,
            ))
        })
        .collect();
    let (sum, par) = (
        ctx.bump(krs)?,
        ctx.bump([dc_b(BumpSpec::parallel_bp(1.0))])?,
    );
    assert!((sum.get_discount("OIS")?.df(3.0)? - par.get_discount("OIS")?.df(3.0)?).abs() <= 1e-13);
    near(par.get_discount("OIS")?.df(3.0)?, 0.8866544004935711, 1e-13);
    let hb = ctx.bump([MarketDataTarget::HazardCurve(CurveId::new("CDX-HZD"))
        .into_bump(BumpSpec::parallel_bp(25.0))])?;
    near(hb.get_hazard("CDX-HZD")?.hazard_rate(3.0)?, 0.0225, 1e-14);
    assert!(Arc::ptr_eq(
        &hb.get_hazard("CDX-HZD")?,
        hb.get_credit_index("CDX")?.index_credit_curve()
    ));
    assert!(before == serde_json::to_value(MarketContextState::try_from(&ctx)?)?);
    Ok(())
}

#[test]
fn fa7_t1_scratch_bump_lifo_hierarchy_and_context_state_serde() -> Res {
    let vs = VolSurface::flat(
        "EQ",
        0.20,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )?;
    let hier = HierarchyJson::default()
        .add_node("Credit/Fin")
        .tag("sector", "Fin")
        .targets([MarketDataTarget::HazardCurve(CurveId::new("JPM"))])
        .add_node("Credit/Fin/Sub")
        .tag("tier", "T2")
        .targets([MarketDataTarget::HazardCurve(CurveId::new("GS"))])
        .add_node("Credit/Tech")
        .tag("sector", "Tech")
        .targets([MarketDataTarget::HazardCurve(CurveId::new("AAPL"))])
        .build()?;
    let flt_eq = TagFilter {
        predicates: vec![TagPredicate::Equals {
            key: "sector".into(),
            value: "Fin".into(),
        }],
    };
    let fin = hier.resolve_matches(&HierarchyTarget::new(vec!["Credit".into()], Some(flt_eq))?)?;
    assert_eq!(fin.len(), 2);
    assert_eq!(fin[0].target.id().as_str(), "JPM");
    assert_eq!(fin[1].target.id().as_str(), "GS");
    assert!(
        fin.iter()
            .all(|m| m.matched_depth == 2 && m.matched_path == ["Credit", "Fin"])
    );
    let flt_in = TagFilter {
        predicates: vec![TagPredicate::In {
            key: "sector".into(),
            values: vec!["Tech".into(), "Energy".into()],
        }],
    };
    let tech = hier.resolve_matches(&HierarchyTarget::new(vec!["Credit".into()], Some(flt_in))?)?;
    assert_eq!(tech.len(), 1);
    assert_eq!(tech[0].target.id().as_str(), "AAPL");
    assert_eq!(tech[0].matched_depth, 2);
    assert_eq!(tech[0].matched_path, ["Credit", "Tech"]);
    let flt_ex = TagFilter {
        predicates: vec![TagPredicate::Exists { key: "tier".into() }],
    };
    let sub = hier.resolve_matches(&HierarchyTarget::new(vec!["Credit".into()], Some(flt_ex))?)?;
    assert_eq!(sub.len(), 1);
    assert_eq!(sub[0].target.id().as_str(), "GS");
    assert_eq!(sub[0].matched_depth, 3);
    assert_eq!(sub[0].matched_path, ["Credit", "Fin", "Sub"]);

    let jpm_hc = Arc::new(fhc("JPM", 0.015));
    let cdx_bc = Arc::new(
        BaseCorrelationCurve::builder("FIN-BC")
            .knots([(3.0, 0.25), (7.0, 0.45)])
            .build()?,
    );
    let fin_idx = CreditIndexData::builder()
        .homogeneous(25, 0.4)
        .index_credit_curve(Arc::clone(&jpm_hc))
        .base_correlation_curve(Arc::clone(&cdx_bc))
        .build()?;
    let mut ctx = MarketContext::new()
        .insert(fdc("OIS", 0.04))?
        .insert((*jpm_hc).clone())?
        .insert(fhc("GS", 0.018))?
        .insert(fhc("AAPL", 0.008))?
        .insert((*cdx_bc).clone())?
        .insert_credit_index("CDX-FIN", fin_idx)?
        .insert_price("SPX", MarketScalar::unitless(5_000.0)?)
        .insert_surface(vs);
    ctx.set_hierarchy(hier);
    let snap0 = serde_json::to_value(MarketContextState::try_from(&ctx)?)?;
    let orig_jpm_sp4 = ctx.get_hazard("JPM")?.sp(4.0)?;
    let (sc, sh, sv) = (
        BumpSpec::parallel_bp(5.0),
        BumpSpec::parallel_bp(15.0),
        BumpSpec::multiplier(1.05),
    );
    let b1 = MarketDataTarget::DiscountCurve(CurveId::new("OIS")).into_bump(sc);
    let b2 =
        MarketDataTarget::UnitlessScalar(CurveId::new("SPX")).into_bump(BumpSpec::multiplier(1.02));
    let b3 = MarketDataTarget::VolSurface(CurveId::new("EQ")).into_bump(sv);
    let b4 = MarketDataTarget::HazardCurve(CurveId::new("JPM")).into_bump(sh);
    let ref_b = ctx.bump([b1, b2, b3, b4])?;
    let mut scr = ctx.clone();
    let t1 = scr.apply_curve_bump_in_place(&CurveId::new("OIS"), sc)?;
    let t2 = scr.apply_price_bump_fraction_in_place("SPX", 0.02)?;
    let t3 = scr.apply_surface_bump_in_place("EQ", sv)?;
    let t4 = scr.apply_curve_bump_in_place(&CurveId::new("JPM"), sh)?;
    assert!(
        scr.get_discount("OIS")?.df(5.0)?.to_bits()
            == ref_b.get_discount("OIS")?.df(5.0)?.to_bits()
    );
    assert_eq!(scr.get_price("SPX")?, ref_b.get_price("SPX")?);
    assert!(
        scr.get_surface("EQ")?.vols()[0].to_bits() == ref_b.get_surface("EQ")?.vols()[0].to_bits()
    );
    assert!(
        scr.get_hazard("JPM")?.sp(4.0)?.to_bits() == ref_b.get_hazard("JPM")?.sp(4.0)?.to_bits()
    );
    assert!(Arc::ptr_eq(
        &scr.get_hazard("JPM")?,
        scr.get_credit_index("CDX-FIN")?.index_credit_curve()
    ));
    scr.revert_scratch_bump(t4)?;
    scr.revert_scratch_bump(t3)?;
    scr.revert_scratch_bump(t2)?;
    scr.revert_scratch_bump(t1)?;
    assert!(snap0 == serde_json::to_value(MarketContextState::try_from(&scr)?)?);
    assert!(Arc::ptr_eq(
        &scr.get_hazard("JPM")?,
        scr.get_credit_index("CDX-FIN")?.index_credit_curve()
    ));
    assert!(
        scr.get_credit_index("CDX-FIN")?
            .index_credit_curve()
            .sp(4.0)?
            .to_bits()
            == orig_jpm_sp4.to_bits()
    );
    let (ld, rep) =
        MarketContext::from_state_slice(&serde_json::to_vec(&ctx)?, &LoadLimits::default())?;
    assert!(!rep.has_errors() && ld.hierarchy().is_some());
    assert!(
        ld.get_discount("OIS")?.df(5.0)?.to_bits() == ctx.get_discount("OIS")?.df(5.0)?.to_bits()
    );
    Ok(())
}

// =============================================================================
// FA8 — Types, Wire Codecs, Canonical Digests, Contracts & Parallel (5 tests)
// =============================================================================

#[test]
fn fa8_t1_typed_ids_rate_bps_and_credit_rating_ladder() -> Res {
    use CreditRating::*;
    let (a, b, eur) = (
        CurveId::new("USD-OIS"),
        CurveId::from(String::from("USD-OIS")),
        CurveId::from("EUR-OIS"),
    );
    let mut map: FxHashMap<CurveId, f64> = FxHashMap::default();
    map.insert(a.clone(), 0.0425);
    assert!(a == b && a == "USD-OIS" && eur < a && map.get("USD-OIS") == Some(&0.0425));
    assert!(serde_json::to_string(&InstrumentId::new("B1"))? == r#""B1""#);
    assert!(serde_json::from_str::<CalendarId>(r#""nyse""#)? == CalendarId::new("nyse"));
    near(Rate::from_str(" 500 bp ")?.as_decimal(), 0.05, 1e-15);
    near(Rate::from_str("-12.5%")?.as_decimal(), -0.125, 1e-15);
    near(Rate::from_str("1e310bp")?.as_decimal(), 1e306, 1e292);
    assert!(Rate::from_str("-0.0%")?.as_decimal().to_bits() == 0);
    let r = Rate::from_decimal(0.00625)?;
    assert!(
        r.as_bp_decimal()? == Decimal::new(625, 1)
            && serde_json::from_str::<Rate>(&serde_json::to_string(&r)?)? == r
    );
    let bps = Bps::try_new(250.0)?;
    assert!(
        bps == Bps::new(250)
            && Bps::new(100).checked_div(4)? == Bps::new(25)
            && bps.to_string() == "250bp"
    );
    let l1 = [
        AAA, AAPlus, AA, AAMinus, APlus, A, AMinus, BBBPlus, BBB, BBBMinus, BBPlus,
    ];
    let l2 = [
        BB, BBMinus, BPlus, B, BMinus, CCCPlus, CCC, CCCMinus, CC, C, D,
    ];
    for (i, &rt) in l1.iter().chain(&l2).enumerate() {
        assert!(rt.ladder_position() == Some(i as u8) && rt.is_investment_grade() == (i <= 9));
        if rt != D {
            assert!(CreditRating::from_name(rt.to_moodys_string()?)? == rt);
        }
    }
    assert!(NR.ladder_position().is_none() && AAA.notches_to(D)? == 21);
    assert!(
        CreditRating::from_name("Baa3")? == BBBMinus && CreditRating::from_name("Not Rated")? == NR
    );
    Ok(())
}

#[test]
fn fa8_t1_wire_codecs_and_enum_display_fromstr_roundtrips() -> Res {
    use BusinessDayConvention as B;
    use DayCount as D;
    use PeriodKind as P;
    use RoundingMode as R;
    fn rw<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq>(vs: &[T]) -> Res {
        for v in vs {
            assert!(serde_parse::<T>(&serde_label(v)?)? == *v);
        }
        Ok(())
    }
    for dc in [
        D::OneOne,
        D::Act360,
        D::Act365F,
        D::Act365L,
        D::Thirty360,
        D::Thirty360Isda,
        D::ThirtyE360,
    ] {
        let l = serde_label(&dc)?;
        assert!(l == dc.to_string() && D::from_str(&l)? == dc && serde_parse::<D>(&l)? == dc);
    }
    for dc in [
        D::ThirtyE360Isda,
        D::Thirty360It,
        D::Nl365,
        D::ActAct,
        D::ActActIsma,
        D::ActActAfb,
        D::Bus252,
    ] {
        let l = serde_label(&dc)?;
        assert!(l == dc.to_string() && D::from_str(&l)? == dc && serde_parse::<D>(&l)? == dc);
    }
    rw(&[
        B::Unadjusted,
        B::Following,
        B::ModifiedFollowing,
        B::Preceding,
        B::ModifiedPreceding,
        B::Nearest,
    ])?;
    rw(&[
        StubKind::None,
        StubKind::ShortFront,
        StubKind::ShortBack,
        StubKind::LongFront,
        StubKind::LongBack,
    ])?;
    rw(&[
        GridMode::Natural,
        GridMode::EndOfMonth,
        GridMode::QuarterlyImm,
    ])?;
    rw(&[
        P::Daily,
        P::Weekly,
        P::Monthly,
        P::Quarterly,
        P::SemiAnnual,
        P::Annual,
    ])?;
    rw(&[
        R::Bankers,
        R::MidpointAwayFromZero,
        R::TowardZero,
        R::Floor,
        R::Ceil,
    ])?;
    assert!(
        serde_json::to_string(&serde_json::from_str::<DecimalWire>(r#""1.50""#)?)? == r#""1.5""#
    );
    assert!(serde_json::to_string(&serde_json::from_str::<DecimalWire>(r#""-0""#)?)? == r#""0""#);
    assert!(
        serde_json::to_string(&serde_json::from_str::<DecimalWire>(r#""1e-28""#)?)?
            == r#""0.0000000000000000000000000001""#
    );
    assert!(
        serde_json::from_str::<SchemaVersion>("1")? == SchemaVersion::CURRENT
            && serde_tag(&R::Bankers)? == "bankers"
    );
    let mut base = json!({"a": 1, "nested": {"x": 10}});
    merge_json(&mut base, &json!({"nested": {"y": 20}, "b": 2}));
    assert!(base == json!({"a": 1, "b": 2, "nested": {"x": 10, "y": 20}}));
    Ok(())
}

#[test]
fn fa8_t1_canonical_bytes_and_content_hash_determinism_and_pins() -> Res {
    assert!(CANONICAL_VERSION == "c2");
    let pin1 = "sha256:592b4a40fbac33f6fb20768943454fde8df73f342eed06f63681766499f668ef";
    assert!(content_hash(&json!({"b": [3, 2, 1], "a": "value"}))? == pin1);
    let (mut m1, mut m2) = (IndexMap::new(), IndexMap::new());
    m1.insert("z", vec![3, 1, 2]);
    m1.insert("a", vec![9]);
    m2.insert("a", vec![9]);
    m2.insert("z", vec![3, 1, 2]);
    assert!(to_canonical_bytes(&m1)? == to_canonical_bytes(&m2)?);
    assert!(content_hash(&m1)? == content_hash(&m2)?);
    let raw = serde_json::value::RawValue::from_string(r#"{"b":[3,2,1],"a":"value"}"#.into())?;
    assert!(content_hash(&raw).is_err());
    let gv: Value =
        serde_json::from_str(include_str!("../data/canonical/market_context_state.json"))?;
    assert!(
        content_hash(&gv)?
            == "sha256:c88c17a1fb54f90b6259d6d7970fe48261aaa741041c1277580b6da54ab04aa1"
    );
    Ok(())
}

#[test]
fn fa8_t1_contract_limits_descriptor_config_and_scorecard() -> Res {
    let payload = br#"{"k": "[{escaped\\\"}]", "arr": [{"a": 1}]}"#;
    let lim3 = LoadLimits::default().with_max_depth(3);
    check_json_limits(payload, &lim3)?;
    check_json_value_limits(&parse_json_value(payload, &lim3)?, &lim3)?;
    #[derive(Deserialize)]
    struct DocS {
        schema: String,
        value: i32,
    }
    #[derive(Deserialize)]
    struct DocV {
        schema_version: u32,
        value: i32,
    }
    let (desc, def) = (
        ContractDescriptor::new("finstack_quant.test"),
        LoadLimits::default(),
    );
    let d1: DocS = desc.decode(br#"{"schema":"finstack_quant.test/1","value":7}"#, &def)?;
    let d2: DocV = desc.decode_versioned(br#"{"schema_version":1,"value":9}"#, &def)?;
    assert!(d1.schema == "finstack_quant.test/1" && d1.value == 7);
    assert!(d2.schema_version == 1 && d2.value == 9);
    let mut exts = ConfigExtensions::default();
    exts.insert("core.test_domain.v1", json!({"flag": true}))?;
    assert!(exts.get("core.test_domain.v1") == Some(&json!({"flag": true})));
    let lvls = vec![
        RatingLevel::new("Prime", 92.0, 80.0)?,
        RatingLevel::new("Core", 65.0, 50.0)?,
        RatingLevel::new("Watch", 25.0, 0.0)?,
    ];
    let sc = ScorecardScale::new("Internal", lvls, Some("test".into()))?;
    assert!(sc.classify(100.0)?.get_name() == "Prime" && sc.classify(80.0)?.get_name() == "Prime");
    assert!(sc.classify(50.0)?.get_name() == "Core" && sc.classify(0.0)?.get_name() == "Watch");
    Ok(())
}

#[test]
fn fa8_t1_parallel_try_map_ordered_matches_serial_order() -> Res {
    let calc = |i: usize| -> Result<u64, usize> {
        Ok((i as u64).wrapping_mul(6364136223846793005).wrapping_add(1))
    };
    let ser: Vec<u64> = (0..1_000_usize).map(|i| calc(i).expect("ok")).collect();
    let v: Vec<usize> = (0..1_000_usize).collect();
    assert!(try_map_ordered(0..1_000_usize, calc).expect("r") == ser);
    assert!(try_map_ordered(v.as_slice(), |&i| calc(i)).expect("s") == ser);
    assert!(try_map_ordered(v, calc).expect("v") == ser);
    Ok(())
}
