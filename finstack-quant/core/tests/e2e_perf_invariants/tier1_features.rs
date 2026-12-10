//! Tier 1: Isolated happy-path feature & tight mathematical/exact invariant tests.
//!
//! 40 cohesive tests (5 per FA across FA1–FA8) using public `finstack_quant_core` APIs only.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{E, LN_2, PI};
use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
use finstack_quant_core::math::solver::{BrentSolver, opposite_signs};
use finstack_quant_core::math::solver_multi::{LevenbergMarquardtSolver, LmTerminationReason};
use finstack_quant_core::math::special_functions::*;
use finstack_quant_core::math::stats::*;
use finstack_quant_core::math::summation::{NeumaierAccumulator, kahan_sum, neumaier_sum};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::math::{Compounding, clamp, round_half_away, z_spread_discount_factor};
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
use strum::IntoEnumIterator;
use time::{Duration, Month};

type Res = Result<(), Box<dyn std::error::Error>>;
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
fn mv(m: &[f64], n: usize, z: &[f64]) -> Vec<f64> {
    (0..n)
        .map(|i| {
            m[i * n..(i + 1) * n]
                .iter()
                .zip(z)
                .map(|(&a, &b)| a * b)
                .sum()
        })
        .collect()
}
fn ref_bb(z: &[f64], ts: &[f64]) -> Vec<f64> {
    fn vis(l: usize, r: usize, o: &mut Vec<usize>) {
        if r - l > 1 {
            let m = (l + r) / 2;
            o.push(m);
            vis(l, m, o);
            vis(m, r, o);
        }
    }
    let (n, mut w) = (z.len(), vec![0.0; z.len() + 1]);
    if n == 0 {
        return w;
    }
    w[n] = z[0] * ts[n].sqrt();
    let mut ord = Vec::with_capacity(n - 1);
    vis(0, n, &mut ord);
    let mut pop = BTreeSet::from([0_usize, n]);
    for (k, i) in ord.into_iter().enumerate() {
        let l = *pop.range(..i).next_back().expect("l");
        let r = *pop.range(i + 1..).next().expect("r");
        let (a, b, sp) = (ts[i] - ts[l], ts[r] - ts[i], ts[r] - ts[l]);
        w[i] = (a.min(b).sqrt() * (a.max(b) / sp).sqrt())
            .mul_add(z[k + 1], (b / sp) * w[l] + (a / sp) * w[r]);
        pop.insert(i);
    }
    w
}
fn chk_dc(dc: DayCount, s: Date, e: Date, c: DayCountContext<'_>, exp: f64) -> Res {
    let yf = dc.year_fraction(s, e, c)?;
    near(yf, exp, 1e-14);
    assert!(dc.signed_year_fraction(e, s, c)?.to_bits() == (-yf).to_bits());
    Ok(())
}
struct CountingCurve {
    id: CurveId,
    base: Date,
    rate: f64,
    scale: f64,
    df_n: AtomicUsize,
    bet_n: AtomicUsize,
}
impl Discounting for CountingCurve {
    fn id(&self) -> &CurveId {
        &self.id
    }
    fn base_date(&self) -> Date {
        self.base
    }
    fn df(&self, t: f64) -> finstack_quant_core::Result<f64> {
        self.df_n.fetch_add(1, Ordering::SeqCst);
        Ok((-self.rate * t).exp())
    }
    fn df_between_dates(&self, f: Date, t: Date) -> finstack_quant_core::Result<f64> {
        self.bet_n.fetch_add(1, Ordering::SeqCst);
        Ok(self.scale * (self.df_on_date(t)? / self.df_on_date(f)?))
    }
    fn instantaneous_forward(&self, _t: f64) -> finstack_quant_core::Result<f64> {
        Ok(self.rate)
    }
}

// =============================================================================
// FA1 — Dates, Calendars, DayCounts, Schedules & Periods (5 tests)
// =============================================================================

#[test]
fn fa1_t1_calendars_warm_uncached_2151_joint_and_bdc_adjust() -> Res {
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
    chk_dc(OneOne, j1, dt(2025, 6, 1), d, 1.0)?;
    chk_dc(Act360, j1, dt(2025, 4, 1), d, 0.25)?;
    chk_dc(Act365F, j1, dt(2026, 1, 1), d, 1.0)?;
    chk_dc(Act365L, dt(2024, 2, 1), dt(2024, 2, 15), lp, 14.0 / 366.0)?;
    chk_dc(Act365L, l4, l5, nlp, 1.0)?;
    chk_dc(Thirty360, f9, f8, d, 1.0)?;
    chk_dc(Thirty360Isda, f9, f8, d, 359.0 / 360.0)?;
    chk_dc(ThirtyE360, dt(2025, 1, 31), f8, d, 28.0 / 360.0)?;
    chk_dc(ThirtyE360Isda, dt(2011, 8, 31), dt(2012, 2, 29), tf, 0.5)?;
    chk_dc(
        ThirtyE360Isda,
        dt(2011, 8, 31),
        dt(2012, 2, 29),
        tt,
        179.0 / 360.0,
    )?;
    chk_dc(Thirty360It, dt(2025, 1, 31), f8, d, 30.0 / 360.0)?;
    chk_dc(Nl365, dt(2024, 1, 1), dt(2028, 1, 1), d, 4.0)?;
    chk_dc(Nl365, dt(2096, 1, 1), dt(2104, 1, 1), d, 8.0)?;
    chk_dc(Nl365, f9, f8, d, 1.0)?;
    chk_dc(Nl365, dt(2024, 1, 1), f9, d, 58.0 / 365.0)?;
    chk_dc(ActAct, l4, l5, d, 184.0 / 366.0 + 181.0 / 365.0)?;
    chk_dc(ActActIsma, dt(2025, 1, 15), a1, ism, 90.0 / 362.0)?;
    chk_dc(ActActAfb, dt(2020, 1, 15), a1, d, 5.0 + 91.0 / 366.0)?;
    chk_dc(
        ActActAfb,
        dt(2020, 2, 28),
        dt(2025, 2, 28),
        d,
        5.0 + 1.0 / 365.0,
    )?;
    chk_dc(ActActAfb, dt(2021, 1, 15), a1, d, 4.0 + 90.0 / 365.0)?;
    chk_dc(ActActAfb, f9, dt(2024, 8, 29), d, 182.0 / 366.0)?;
    chk_dc(ActActAfb, dt(2023, 8, 29), f9, d, 184.0 / 365.0)?;
    chk_dc(Bus252, l5, dt(2025, 7, 8), b2, 4.0 / 252.0)?;
    chk_dc(Bus252, l5, dt(2025, 7, 8), b0, 4.0 / 250.0)?;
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
    assert!(plan.len() == 8 && plan[..5].iter().all(|p| p.is_actual));
    assert!(plan[5..].iter().all(|p| !p.is_actual));
    let w = ltm_window(PeriodId::quarter(2025, 2)?, &plan)?;
    assert!(w.is_complete() && w.required() == 4 && w.slots[0] == PeriodId::quarter(2024, 3)?);
    let fc = FiscalConfig::new(10, 1)?;
    let fp = build_fiscal_periods("FY2024Q1..FY2025Q4", fc, Some("FY2025Q1"))?;
    assert!(fp[0].start == dt(2023, 10, 1) && fp[0].end == dt(2024, 1, 1));
    let fw = ltm_window("FY2025Q2".parse()?, &fp)?;
    assert!(fw.is_complete() && fw.slots[0] == "FY2024Q3".parse()?);
    let dw = ltm_window(
        PeriodId::day(2025, 365)?,
        &build_periods("2024D001..2025D365", None)?,
    )?;
    assert!(dw.is_complete() && dw.slots.len() == 365);
    let wp = build_fiscal_periods("FY2025W52..FY2025W53", fc, None)?;
    assert!((1..=2).contains(&(wp[1].end - wp[1].start).whole_days()));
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
    assert!(yf.to_bits() == (28.0 / 365.0_f64).to_bits());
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
    let xs: Vec<f64> = (0..100).map(|i| (i as f64 - 50.0) * 0.25).collect();
    let ys: Vec<f64> = (0..100).map(|i| i as f64 * 0.125 - 4.0).collect();
    let (oa, ob) = (
        own.eval(&ctx, &[&xs, &ys], 100)?,
        bor.eval(&ctx, &[&xs, &ys], 100)?,
    );
    for i in 0..100 {
        assert!(oa[i].to_bits() == ob[i].to_bits());
        let s = xs[i] + ys[i];
        near(oa[i], (s * s - s / 2.0) + ((-xs[i]) % 3.0), 1e-13);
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
    for s in 0..8 {
        let sh = f64::from(s + 1) * 0.05;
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
    for n in [1_usize, 17, 512] {
        let xs: Vec<f64> = (0..n).map(|i| i as f64 * 0.1 - 5.0).collect();
        let (r1, r2) = (c.eval(&ctx, &[&xs], n)?, c.eval(&ctx, &[&xs], n)?);
        for i in 0..n {
            assert!(r1[i].to_bits() == r2[i].to_bits());
            let (mut lv, mut rv) = (xs[i] + 1.0, xs[i] - 1.0);
            for s in 0..8 {
                let sh = f64::from(s + 1) * 0.05;
                (lv, rv) = (lv * 0.5 + (rv + sh), rv * 0.5 - (lv - sh));
            }
            near(r1[i], lv + rv, 1e-12);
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
    let chk = |s: &str| {
        let m = ms(s, Currency::USD);
        let exp: f64 = m.amount_decimal().to_string().parse().expect("f");
        assert!(m.amount().to_bits() == exp.to_bits(), "{s}");
    };
    chk("0");
    chk("123456.789012");
    chk("9007199254740993");
    chk("9007199254740995");
    chk("90071992547409.97");
    chk("9007199254.740997");
    chk("0.009007199254740995");
    chk("0.0000009007199254740995");
    chk("1.0000000000000001");
    chk("0.1234567890123456789012345678");
    chk("79228162514264337593543950335");
    chk("0.0000000000000000000000000001");
    chk("-987654321.12345678901234567890");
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
    cfg.rounding.mode = Some(Ceil);
    cfg.rounding.ingest_scale.set_scale(USD, 2)?;
    assert!(Money::new_with_config(0.001, USD, &cfg)?.amount_decimal() == Decimal::new(1, 2));
    assert!(Money::new_with_config(0.001, EUR, &cfg)?.amount_decimal() == Decimal::new(1, 3));
    let (p, n) = (ms("2.5", USD), ms("-2.5", USD));
    assert!(p.round(0, Bankers)?.amount_decimal() == Decimal::from(2));
    assert!(p.round(0, MidpointAwayFromZero)?.amount_decimal() == Decimal::from(3));
    assert!(p.round(0, TowardZero)?.amount_decimal() == Decimal::from(2));
    assert!(n.round(0, Floor)?.amount_decimal() == Decimal::from(-3));
    assert!(n.round(0, Ceil)?.amount_decimal() == Decimal::from(-2));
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
    let id = m.rate(fxq(EUR, EUR, d1))?;
    assert!(id.rate == 1.0 && !id.triangulated && m.rate(fxq(EUR, USD, d1))?.rate == 1.10);
    near(m.rate(fxq(USD, EUR, d1))?.rate, 1.0 / 1.10, 1e-14);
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
    near(m.rate(fxq(USD, EUR, d1))?.rate, 1.0 / 1.20, 1e-14);
    // Matrix-level updates and date-pinned quotes must invalidate cached observed triangulations.
    let cr_d1 = m.rate(fxq(EUR, GBP, d1))?;
    assert!(cr_d1.triangulated);
    near(cr_d1.rate, 1.20 / 1.25, 1e-12);
    let cr_d2 = m.rate(fxq(EUR, GBP, d2))?;
    assert!(cr_d2.triangulated);
    near(cr_d2.rate, 1.15 / 1.25, 1e-12);
    let js = serde_json::to_string(&m.get_serializable_state()?)?;
    let rt = FxMatrix::from_state(&serde_json::from_str(&js)?)?;
    assert!(rt.rate(fxq(EUR, USD, d1))?.rate == 1.20);
    let b = m.with_bumped_rate(fxq(EUR, USD, d2), 0.05)?;
    near(b.rate(fxq(EUR, USD, d2))?.rate, 1.15 * 1.05, 1e-14);
    near(b.rate(fxq(USD, EUR, d2))?.rate, 1.0 / (1.15 * 1.05), 1e-14);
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
    assert!((npv(&c, base, &mf, false)?.amount() - (50_000.0 * 0.95 + 880_000.0)).abs() <= 1e-9);
    let (pe, pi) = (
        npv(&c, y1, &mf, false)?.amount(),
        npv(&c, y1, &mf, true)?.amount(),
    );
    let (ae, ai) = (
        npv_amounts(&c, y1, &ff, false)?,
        npv_amounts(&c, y1, &ff, true)?,
    );
    let exp = 1_000_000.0 * (0.88 / 0.95);
    near(pe, exp, 1e-9);
    near(ae, exp, 1e-9);
    near(pi - pe, 50_000.0, 1e-9);
    near(ai - ae, 50_000.0, 1e-9);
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
    let exp_rep = 60_000.0 * 0.95 + 1_000_000.0 * 0.88;
    near(npv(&c, base, &rep_m, false)?.amount(), exp_rep, 1e-9);
    near(npv_amounts(&c, base, &rep_f, false)?, exp_rep, 1e-9);
    for r in [-0.01, 0.0, 0.05] {
        near(
            flat_discount_factor(r, 4.0)?,
            flat_discount_factor(r, 1.5)? * flat_discount_factor(r, 2.5)?,
            1e-15,
        );
    }
    assert!(
        flat_discount_factor(f64::MAX, 0.0)? == 1.0 && flat_discount_factor(0.0, 100.0)? == 1.0
    );
    Ok(())
}

#[test]
fn fa4_t1_custom_discounting_zero_unused_queries_and_override() -> Res {
    let (past, as_of, fut) = (dt(2025, 1, 1), dt(2025, 6, 1), dt(2026, 6, 1));
    let mk = |r, sc| CountingCurve {
        id: CurveId::new("C"),
        base: past,
        rate: r,
        scale: sc,
        df_n: AtomicUsize::new(0),
        bet_n: AtomicUsize::new(0),
    };
    let zc = mk(0.04, 1.0);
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
    let ov = mk(0.05, 0.9);
    let exp = 1_000.0 * 0.9 * (-0.05_f64).exp();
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
    assert!((-100.0 + 60.0 / (1.0 + r) + 60.0 / (1.0 + r).powi(2)).abs() < 1e-9);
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
    near(lp, 1.1_f64.powf(365.0 / 366.0) - 1.0, 1e-12);
    let d0 = dt(2025, 1, 15);
    let mut flows = vec![(d0, -1_000.0)];
    for k in 1..=50_i64 {
        flows.push((
            d0 + Duration::days(k * 91),
            if k == 50 { 1_025.0 } else { 25.0 },
        ));
    }
    let r = xirr(&flows)?;
    let sc: Vec<_> = flows.iter().map(|&(d, a)| (d, a * 1e9)).collect();
    near(r, xirr(&sc)?, 1e-10);
    let gross: f64 = flows.iter().map(|&(_, a)| a.abs()).sum();
    let res: f64 = flows
        .iter()
        .map(|&(d, a)| a / (1.0 + r).powf((d - d0).whole_days() as f64 / 365.0))
        .sum();
    assert!(res.abs() / gross < 1e-8);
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
    near(some(population_std(&b)?), 3.0_f64.sqrt(), 1e-15);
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
    near(some(covariance(&x, &y)?), 10.0 / 3.0, 1e-13);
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
    let xs: Vec<f64> = (0..120)
        .map(|i| 1e8 + (i as f64 * 0.37).sin() * 10.0)
        .collect();
    let ys: Vec<f64> = (0..120)
        .map(|i| -5e7 + 2.5 * (xs[i] - 1e8) + ((i * 7) % 11) as f64)
        .collect();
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
    near(some(l.get_mean()?), some(mean(&xs)?), 1e-8);
    let (lv, se) = (some(l.get_variance()?), some(l.get_stderr()?));
    near(lv, some(variance(&xs)?), 1e-11);
    near(lv, some(r.get_variance()?), 1e-12);
    near(se, some(l.get_std_dev()?) / 120.0_f64.sqrt(), 1e-13);
    near(
        some(l.get_ci_half_width(0.05)?),
        -student_t_inv_cdf(0.025, 119.0)? * se,
        1e-12,
    );
    let (bc, bvy) = (some(covariance(&xs, &ys)?), some(variance(&ys)?));
    near(some(ca.get_covariance()?), bc, 1e-10);
    near(
        some(ca.get_correlation()?),
        some(correlation(&xs, &ys)?),
        1e-12,
    );
    near(some(ca.get_optimal_beta()?), bc / bvy, 1e-12);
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
        empirical_tail_mean(&rs, 0.375)?,
    );
    assert!(es.to_bits() == etm.to_bits());
    near(es, -1.0 / 6.0, 1e-15);
    near(empirical_upper_tail_mean(&rs, 0.5)?, 0.05, 1e-15);
    let nr: Vec<f64> = rs.iter().rev().map(|v| -v).collect();
    near(
        empirical_upper_tail_mean(&rs, 0.375)?,
        -empirical_tail_mean(&nr, 0.375)?,
        1e-15,
    );
    // Unsorted n=10 slice at confidence=0.625 -> exact tail mass 3.75 (whole=3, frac=0.75).
    let raw10 = [
        0.05, -0.30, 0.12, -0.05, 0.20, -0.20, 0.01, -0.10, 0.08, -0.02,
    ];
    let mut srt10 = raw10;
    srt10.sort_by(f64::total_cmp);
    let es10 = expected_shortfall(&raw10, 0.625)?;
    let etm10 = empirical_tail_mean(&srt10, 0.375)?;
    assert!(es10.to_bits() == etm10.to_bits());
    near(es10, -0.17, 1e-15);
    Ok(())
}

#[test]
fn fa5_t1_realized_variance_all_five_methods_and_ols() -> Res {
    use RealizedVarMethod::*;
    let p3 = [100.0, 100.0 * E, 100.0];
    let lr = log_returns(&p3)?;
    near(lr[0], 1.0, 1e-15);
    near(lr[1], -1.0, 1e-15);
    near(some(realized_variance(&p3, Some(1.0))?), 1.0, 1e-15);
    let (o, h, l) = ([100.0], [100.0 * 0.1_f64.exp()], [100.0 * (-0.1_f64).exp()]);
    let r1 = |m| some(realized_variance_ohlc(&o, &h, &l, &o, Some(m), Some(1.0), None).expect("r"));
    near(r1(Parkinson), 0.01 / LN_2, 1e-14);
    near(r1(GarmanKlass), 0.02, 1e-14);
    near(r1(RogersSatchell), 0.02, 1e-14);
    let px = [100.0 * 0.02_f64.exp(), 100.0 * (-0.02_f64).exp()];
    let r2 = |m, a| some(realized_variance_ohlc(&px, &px, &px, &px, m, a, Some(100.0)).expect("r"));
    let yz = r2(Some(YangZhang), Some(1.0));
    near(yz, 0.0018, 1e-14);
    near(r2(None, None), yz * 252.0, 1e-12);
    near(
        r2(Some(CloseToClose), Some(1.0)),
        some(realized_variance(&[100.0, px[0], px[1]], Some(1.0))?),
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
    let mut pk_ref = 0.0;
    let mut gk_ref = 0.0;
    let mut rs_ref = 0.0;
    for i in 0..2 {
        let u = (bh[i] / bo[i]).ln();
        let d = (bl[i] / bo[i]).ln();
        let c = (bc[i] / bo[i]).ln();
        let hl = (bh[i] / bl[i]).ln();
        pk_ref += hl * hl / (4.0 * LN_2);
        gk_ref += 0.5 * hl * hl - (2.0 * LN_2 - 1.0) * c * c;
        rs_ref += u * (u - c) + d * (d - c);
    }
    pk_ref *= 0.5;
    gk_ref *= 0.5;
    rs_ref *= 0.5;
    let ov = [(bo[0] / b_prev).ln(), (bo[1] / bc[0]).ln()];
    let iv = [(bc[0] / bo[0]).ln(), (bc[1] / bo[1]).ln()];
    let vo_ref = 0.5 * (ov[0] - ov[1]).powi(2);
    let vc_ref = 0.5 * (iv[0] - iv[1]).powi(2);
    let k_ref = 0.34 / (1.34 + 3.0);
    let yz_ref = vo_ref + k_ref * vc_ref + (1.0 - k_ref) * rs_ref;
    let pk_g = some(realized_variance_ohlc(
        &bo,
        &bh,
        &bl,
        &bc,
        Some(Parkinson),
        Some(1.0),
        None,
    )?);
    let gk_g = some(realized_variance_ohlc(
        &bo,
        &bh,
        &bl,
        &bc,
        Some(GarmanKlass),
        Some(1.0),
        None,
    )?);
    let rs_g = some(realized_variance_ohlc(
        &bo,
        &bh,
        &bl,
        &bc,
        Some(RogersSatchell),
        Some(1.0),
        None,
    )?);
    let yz_g = some(realized_variance_ohlc(
        &bo,
        &bh,
        &bl,
        &bc,
        Some(YangZhang),
        Some(1.0),
        Some(b_prev),
    )?);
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
    let y: Vec<f64> = (0..6)
        .map(|i| 3.0 + 2.0 * x[2 * i] - 5.0 * x[2 * i + 1])
        .collect();
    let res = ols(&x, 6, 2, &y, true)?;
    near(some(res.intercept), 3.0, 1e-13);
    near(res.coefficients[0], 2.0, 1e-13);
    near(res.coefficients[1], -5.0, 1e-13);
    assert!(
        (res.r_squared - 1.0).abs() < 1e-14
            && res.residual_std_error < 1e-13
            && res.to_table().is_ok()
    );
    let yn: Vec<f64> = y
        .iter()
        .zip([0.1, -0.2, 0.15, -0.05, 0.08, -0.08])
        .map(|(&a, b)| a + b)
        .collect();
    let rn = ols(&x, 6, 2, &yn, true)?;
    near(rn.residuals.iter().sum::<f64>(), 0.0, 1e-12);
    near((0..6).map(|i| x[2 * i] * rn.residuals[i]).sum(), 0.0, 1e-12);
    let orig = ols(&[2.0, 3.0, 4.0], 3, 1, &[1.0, 2.0, 3.0], false)?;
    assert!(orig.intercept.is_none());
    near(orig.coefficients[0], 20.0 / 29.0, 1e-14);
    Ok(())
}

// =============================================================================
// FA6 — QMC, Distributions, Special Fns, Linalg, Solvers, Interp & Quadrature (5 tests)
// =============================================================================

#[test]
fn fa6_t1_sobol_and_brownian_bridge_bit_exact_determinism() -> Res {
    let sc = (1_u64 << 32) as f64;
    let (mut s1, mut u1) = (SobolRng::new(1, None)?, [0.0; 4]);
    let (mut s2, mut u2) = (SobolRng::new(2, Some(0))?, [0.0; 4]);
    s1.fill_u01(&mut u1)?;
    s2.fill_u01(&mut u2)?;
    let w1s = [0_u64, 1 << 31, 1 << 30, 3 << 30];
    let w2s = [0x992b_ca72_u32, 0x7652_bbf5, 0x32c6_c857, 0xa114_a27a];
    for i in 0..4 {
        assert!(u1[i].to_bits() == ((w1s[i] as f64 + 0.5) / sc).to_bits());
        assert!(u2[i].to_bits() == ((f64::from(w2s[i]) + 0.5) / sc).to_bits());
    }
    let d = MAX_SOBOL_DIMENSION;
    let mut rng = SobolRng::new(d, Some(42))?;
    let (mut b, mut pt, mut nm) = (vec![0.0; 8 * d], vec![0.0; d], vec![0.0; 2 * d]);
    rng.fill_u01(&mut b)?;
    rng.reset();
    rng.skip(5)?;
    rng.fill_u01(&mut pt)?;
    assert!(
        pt.iter()
            .zip(&b[5 * d..6 * d])
            .all(|(x, y)| x.to_bits() == y.to_bits())
    );
    rng.reset();
    rng.fill_std_normals(&mut nm)?;
    for i in 0..nm.len() {
        assert!(nm[i].to_bits() == standard_normal_inv_cdf(b[i])?.to_bits());
    }
    for n in [4_usize, 17] {
        let g = TimeGrid::uniform(1.0, n)?;
        let z: Vec<f64> = (0..n)
            .map(|i| ((i * 29 + 7) % 97) as f64 * 0.04 - 1.8)
            .collect();
        let (exp, mut oz, mut on) = (
            ref_bb(&z, g.times()),
            vec![0.0; n + 1],
            vec![f64::NAN; n + 1],
        );
        let bb = BrownianBridge::new(n)?;
        bb.construct_path(&z, &mut oz, g.times())?;
        bb.construct_path(&z, &mut on, g.times())?;
        assert!(oz.iter().zip(&exp).all(|(a, b)| a.to_bits() == b.to_bits()));
        assert!(on.iter().zip(&exp).all(|(a, b)| a.to_bits() == b.to_bits()));
    }
    // Irregular grids for both dyadic (n=4) and non-dyadic (n=17) step counts.
    let irr4 = vec![0.0, 0.05, 0.2, 0.7, 1.0];
    let irr17: Vec<f64> = (0..=17).map(|i| (i * i) as f64 / 289.0).collect();
    for ts in [irr4, irr17] {
        let n = ts.len() - 1;
        let z: Vec<f64> = (0..n)
            .map(|i| ((i * 31 + 11) % 89) as f64 * 0.05 - 2.1)
            .collect();
        let exp = ref_bb(&z, &ts);
        let (mut oz, mut on) = (vec![0.0; n + 1], vec![f64::NAN; n + 1]);
        let bb = BrownianBridge::new(n)?;
        bb.construct_path(&z, &mut oz, &ts)?;
        bb.construct_path(&z, &mut on, &ts)?;
        assert!(oz.iter().zip(&exp).all(|(a, b)| a.to_bits() == b.to_bits()));
        assert!(on.iter().zip(&exp).all(|(a, b)| a.to_bits() == b.to_bits()));
    }
    Ok(())
}

#[test]
fn fa6_t1_binomial_pmf_special_functions_and_distributions() -> Res {
    near(binomial_pmf_all(10, 0.5)?[5], 252.0 / 1024.0, 1e-14);
    for p in [0.001, 0.5, 0.999] {
        let pmf = binomial_pmf_all(2_000, p)?;
        assert!((neumaier_sum(pmf.iter().copied())? - 1.0).abs() <= 8.0 * f64::EPSILON);
        let mu: f64 = pmf.iter().enumerate().map(|(k, &v)| k as f64 * v).sum();
        near(mu, 2_000.0 * p, 1e-10);
    }
    let mut scr = Vec::new();
    binomial_pmf_all_into(&mut scr, 50, 0.3)?;
    assert!(
        scr.iter()
            .zip(&binomial_pmf_all(50, 0.3)?)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
    assert!(erf(0.0)? == 0.0 && ln_gamma(1.0)? == 0.0 && ln_gamma(2.0)? == 0.0);
    for x in [-3.2, 0.0, 1.3] {
        near(erf(-x)?, -erf(x)?, 1e-15);
        near(norm_cdf(x)?, 0.5 * (1.0 + erf(x / 2.0_f64.sqrt())?), 1e-14);
        assert!(norm_cdf_unchecked(x).to_bits() == norm_cdf(x)?.to_bits());
        assert!(norm_pdf_unchecked(x).to_bits() == norm_pdf(x)?.to_bits());
    }
    near(norm_pdf(0.0)?, (2.0 * PI).sqrt().recip(), 1e-15);
    near(norm_cdf_with_params(5.0, 5.0, 2.0)?, 0.5, 1e-15);
    near(
        norm_pdf_with_params(5.0, 5.0, 2.0)?,
        norm_pdf(0.0)? / 2.0,
        1e-15,
    );
    near(log_norm_cdf(0.0)?, -LN_2, 1e-14);
    assert!(
        (log_norm_cdf(-40.0)? - (-800.0 - 40.0_f64.ln() - 0.5 * (2.0 * PI).ln())).abs() <= 1e-3
    );
    near(ln_gamma(0.5)?, 0.5 * PI.ln(), 1e-14);
    near(ln_gamma(6.0)?, 120.0_f64.ln(), 1e-14);
    near(norm_cdf(standard_normal_inv_cdf(1e-8)?)?, 1e-8, 1e-10);
    near(student_t_cdf(1.5, 1.0)?, 0.5 + 1.5_f64.atan() / PI, 1e-13);
    near(student_t_inv_cdf(0.75, 1.0)?, (PI * 0.25).tan(), 1e-8);
    near(
        student_t_inv_cdf(0.025, 999_999.0)?,
        -1.959_966_356_816_479_1,
        1e-8,
    );
    near(
        chi_squared_quantile(0.95, 2.0)?,
        -2.0 * 0.05_f64.ln(),
        1e-10,
    );
    near(chi_squared_quantile(0.95, 1.0)?, 3.841_458_82, 1e-7);
    assert_eq!(poisson_inverse_cdf(10.0, 0.5)?, 10);
    assert_eq!(poisson_inverse_cdf(30.0, 0.25)?, 26);
    assert_eq!(poisson_inverse_cdf(30.0, 0.75)?, 34);
    assert!((0.0..=1.0).contains(&sample_beta(&mut Pcg64Rng::new(7, 1), 2.0, 5.0)?));
    Ok(())
}

#[test]
fn fa6_t1_linalg_cholesky_eigen_factor_nearest_and_shrinkage() -> Res {
    let a = [
        4.0, 1.0, 0.5, 0.2, 1.0, 3.0, 0.4, 0.1, 0.5, 0.4, 2.5, 0.3, 0.2, 0.1, 0.3, 2.0,
    ];
    let (l, (vals, vecs)) = (cholesky_decomposition(&a, 4)?, symmetric_eigen(&a, 4)?);
    for i in 0..4 {
        for j in 0..4 {
            near(
                (0..4).map(|k| l[i * 4 + k] * l[j * 4 + k]).sum(),
                a[i * 4 + j],
                1e-13,
            );
            near(
                (0..4)
                    .map(|k| vecs[i * 4 + k] * vals[k] * vecs[j * 4 + k])
                    .sum(),
                a[i * 4 + j],
                1e-13,
            );
        }
    }
    let (b, mut x) = ([1.0, -2.0, 3.0, 0.5], [0.0; 4]);
    cholesky_solve(&l, &b, &mut x)?;
    for (g, e) in mv(&a, 4, &x).into_iter().zip(b) {
        near(g, e, 1e-12);
    }
    let piv = cholesky_correlation(&a, 4, 1e-12)?;
    let low = CorrelationFactor::from_parts(l, 4)?;
    let z = [0.5, -1.2, 0.3, 0.8];
    for fac in [&piv, &low] {
        let mut out = [0.0; 4];
        fac.apply(&z, &mut out)?;
        assert!(
            out.iter()
                .zip(&mv(fac.factor_matrix(), 4, &z))
                .all(|(u, v)| u.to_bits() == v.to_bits())
        );
    }
    // 5x5 (n % 4 != 0) increasing-diagonal SPD forces pivoted swaps -> genuinely non-triangular dense factor.
    let mut a5 = [0.5_f64; 25];
    for (i, d) in [2.0, 2.5, 3.0, 3.5, 4.0].into_iter().enumerate() {
        a5[i * 5 + i] = d;
    }
    let piv5 = cholesky_correlation(&a5, 5, 1e-12)?;
    let fm5 = piv5.factor_matrix();
    assert!((0..5).any(|r| ((r + 1)..5).any(|c| fm5[r * 5 + c] != 0.0)));
    for i in 0..5 {
        for j in 0..5 {
            near(
                (0..5).map(|k| fm5[i * 5 + k] * fm5[j * 5 + k]).sum(),
                a5[i * 5 + j],
                1e-13,
            );
        }
    }
    // 5x5 block-diagonal (zero-bearing) lower-triangular factor exercises remainder tiling + zero-skipping.
    let blk5 = [
        4.0, 1.0, 0.0, 0.0, 0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.0, 1.0, 0.5, 0.0, 0.0, 1.0,
        4.0, 0.2, 0.0, 0.0, 0.5, 0.2, 3.0,
    ];
    let low5 = CorrelationFactor::from_parts(cholesky_decomposition(&blk5, 5)?, 5)?;
    let z5 = [0.4, -1.1, 0.7, -0.3, 1.5];
    for fac in [&piv5, &low5] {
        let mut out5 = [0.0; 5];
        fac.apply(&z5, &mut out5)?;
        assert!(
            out5.iter()
                .zip(&mv(fac.factor_matrix(), 5, &z5))
                .all(|(u, v)| u.to_bits() == v.to_bits())
        );
    }
    let rd = cholesky_correlation(&[1.0, 1.0, 0.3, 1.0, 1.0, 0.3, 0.3, 0.3, 1.0], 3, 1e-12)?;
    let fm = rd.factor_matrix();
    near((0..3).map(|k| fm[k] * fm[3 + k]).sum(), 1.0, 1e-12);
    let bad = [1.0, -0.55, -0.55, -0.55, 1.0, -0.55, -0.55, -0.55, 1.0];
    let rep = nearest_correlation(&bad, 3, NearestCorrelationOpts::default())?;
    validate_correlation_matrix(&rep, 3)?;
    factor_correlation_matrix(&rep, 3)?;
    near(rep[1], -0.5, 1e-6);
    let lw = ledoit_wolf_shrinkage(&[1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0], 4, 2)?;
    near(lw.shrinkage, 17.0 / 18.0, 1e-14);
    near(lw.covariance[1], -1.0 / 12.0, 1e-13);
    validate_covariance_matrix(&lw.covariance, 2)?;
    Ok(())
}

#[test]
fn fa6_t1_solvers_brent_and_lm_fd_and_analytical_jacobian() -> Res {
    assert!(opposite_signs(-1.0, 1.0) && !opposite_signs(0.0, 1.0));
    let br = BrentSolver::new(1e-12, 100)?;
    assert!(br.get_tolerance() == 1e-12);
    assert!(
        (br.solve(|x| Ok(x * x - 2.0), 1.0, 0.0, 3.0, 0.5, 20)? - 2.0_f64.sqrt()).abs() <= 1e-11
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
    near(an.params[0], 2.0_f64.sqrt(), 1e-9);
    near(fd.params[1], 2.0_f64.sqrt(), 1e-9);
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
    let vs: Vec<f64> = ks.iter().map(|&t| (-0.04 * t).exp()).collect();
    macro_rules! it {
        ($s:ty, $e:expr) => {{
            let m = Interpolator::<$s>::new(bx(&ks), bx(&vs), ExtrapolationPolicy::Flat)?;
            assert!(m.interp(1.0)?.to_bits() == vs[2].to_bits() && m.interp_prime(6.0)? == 0.0);
            if $e {
                near(m.interp(1.5)?, (-0.06_f64).exp(), 1e-12);
            }
            near(
                m.interp_prime(1.5)?,
                (m.interp(1.5 + 1e-6)? - m.interp(1.5 - 1e-6)?) / 2e-6,
                1e-6,
            );
        }};
    }
    it!(LinearStrategy, false);
    it!(LogLinearStrategy, true);
    it!(MonotoneConvexStrategy, true);
    it!(CubicHermiteStrategy, false);
    it!(PiecewiseQuadraticForwardStrategy, true);
    // Pin distinct interior values at x=1.5 for Linear vs LogLinear vs Fritsch-Butland CubicHermite.
    let lin = Interpolator::<LinearStrategy>::new(bx(&ks), bx(&vs), ExtrapolationPolicy::Flat)?;
    let ll = Interpolator::<LogLinearStrategy>::new(bx(&ks), bx(&vs), ExtrapolationPolicy::Flat)?;
    let ch =
        Interpolator::<CubicHermiteStrategy>::new(bx(&ks), bx(&vs), ExtrapolationPolicy::Flat)?;
    let lin_15 = 0.5 * (vs[2] + vs[3]);
    near(lin.interp(1.5)?, lin_15, 1e-14);
    let hs: Vec<f64> = ks.windows(2).map(|w| w[1] - w[0]).collect();
    let ds: Vec<f64> = ks
        .windows(2)
        .zip(vs.windows(2))
        .map(|(x, y)| (y[1] - y[0]) / (x[1] - x[0]))
        .collect();
    let pchip_slope = |i: usize| {
        let (w1, w2) = (2.0 * hs[i] + hs[i - 1], hs[i] + 2.0 * hs[i - 1]);
        (w1 + w2) / (w1 / ds[i - 1] + w2 / ds[i])
    };
    let (m2, m3) = (pchip_slope(2), pchip_slope(3));
    let ch_15 = 0.5 * (vs[2] + vs[3]) + 0.125 * hs[2] * (m2 - m3);
    near(ch.interp(1.5)?, ch_15, 1e-12);
    assert!(
        (ch.interp(1.5)? - lin.interp(1.5)?).abs() > 2e-4
            && (ch.interp(1.5)? - ll.interp(1.5)?).abs() > 4e-5
    );
    // Curved non-flat discount curve separates MonotoneConvex & PQF from LogLinear.
    let vs_c = [
        1.0,
        (-0.02 * 0.5_f64).exp(),
        (-0.03 * 1.0_f64).exp(),
        (-0.05 * 2.0_f64).exp(),
        (-0.06 * 5.0_f64).exp(),
    ];
    let ll_c =
        Interpolator::<LogLinearStrategy>::new(bx(&ks), bx(&vs_c), ExtrapolationPolicy::Flat)?;
    let mc_c =
        Interpolator::<MonotoneConvexStrategy>::new(bx(&ks), bx(&vs_c), ExtrapolationPolicy::Flat)?;
    let pqf_c = Interpolator::<PiecewiseQuadraticForwardStrategy>::new(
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
    near(
        mc_c.interp_prime(3.5)?,
        (mc_c.interp(3.5 + 1e-6)? - mc_c.interp(3.5 - 1e-6)?) / 2e-6,
        1e-6,
    );
    near(
        pqf_c.interp_prime(3.5)?,
        (pqf_c.interp(3.5 + 1e-6)? - pqf_c.interp(3.5 - 1e-6)?) / 2e-6,
        1e-6,
    );
    // Right-tail ExtrapolationPolicy::Extend value & derivative checks at x = 6.0.
    let lin_ext =
        Interpolator::<LinearStrategy>::new(bx(&ks), bx(&vs), ExtrapolationPolicy::Extend)?;
    let ll_ext =
        Interpolator::<LogLinearStrategy>::new(bx(&ks), bx(&vs), ExtrapolationPolicy::Extend)?;
    let right_slope = (vs[4] - vs[3]) / (ks[4] - ks[3]);
    near(lin_ext.interp(6.0)?, vs[4] + right_slope, 1e-14);
    near(lin_ext.interp_prime(6.0)?, right_slope, 1e-14);
    near(ll_ext.interp(6.0)?, (-0.24_f64).exp(), 1e-13);
    near(ll_ext.interp_prime(6.0)?, -0.04 * (-0.24_f64).exp(), 1e-13);
    assert!(LinearStrategy::interpolate_segment((0.0, 1.0), (2.0, 5.0), 0.5)? == 2.0);
    use Compounding::*;
    let ann = Periodic(NonZeroU32::new(1).expect("1"));
    near(Simple.df_from_rate(0.05, 2.0)?, 1.0 / 1.1, 1e-14);
    near(
        Compounding::SEMI_ANNUAL.df_from_rate(0.05, 2.0)?,
        1.025_f64.powi(-4),
        1e-14,
    );
    for c in [
        Continuous,
        ann,
        Compounding::SEMI_ANNUAL,
        Compounding::QUARTERLY,
        Compounding::MONTHLY,
        Simple,
    ] {
        assert!((c.rate_from_df(c.df_from_rate(0.05, 2.0)?, 2.0)? - 0.05).abs() <= 1e-13);
        let z = z_spread_discount_factor(c.df_from_rate(0.03, 5.0)?, 5.0, 0.015, c)?;
        near(z, c.df_from_rate(0.045, 5.0)?, 1e-13);
    }
    let pw = PiecewiseConstantCurve::new(vec![0.0, 1.0, 3.0], vec![0.2, 0.3, 0.1])?;
    assert!(pw.get_value(0.0)? == 0.2 && pw.get_value(10.0)? == 0.1);
    near(pw.integrate(0.0, 4.0, 0.0, 2.0)?, 0.13, 1e-14);
    assert!(round_half_away(-2.5, 0)? == -3.0 && round_half_away(2.675, 2)? == 2.67);
    assert!(clamp(5.0, 0.0, 3.0)? == 3.0);
    let gh = GaussHermiteQuadrature::new(20)?.integrate(|z| Ok((0.5 * z).exp()))?;
    near(gh, 0.125_f64.exp(), 1e-13);
    assert!(gauss_legendre_grid(0.0, 1.0, 8, 2)?.len() == 16);
    near(
        gauss_legendre_integrate_composite(|x| Ok(x.powi(15)), 0.0, 1.0, 8, 1)?,
        1.0 / 16.0,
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
    near(p1, 1.0 / 3.0, 1e-10);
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
        (1.0, (-0.04_f64).exp()),
        (5.0, (-0.22_f64).exp()),
    ];
    for st in [
        Linear,
        LogLinear,
        MonotoneConvex,
        CubicHermite,
        PiecewiseQuadraticForward,
    ] {
        let b = DiscountCurve::builder("D")
            .base_date(base)
            .day_count(DayCount::Act365F);
        let dc = b.knots(ks).interp(st).extrapolation(Extend).build()?;
        assert!(dc.df(1.0)?.to_bits() == ks[1].1.to_bits());
        assert!(
            (dc.zero_rate(2.0, Compounding::Continuous)? + dc.df(2.0)?.ln() / 2.0).abs() <= 1e-14
        );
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
    near(fc.df(2.0)?, (-0.045 * 2.0_f64).exp(), 1e-13);
    let fc_b = fc.apply_bump(BumpSpec::parallel_bp(10.0))?;
    near(fc_b.df(2.0)?, fc.df(2.0)? * (-0.001 * 2.0_f64).exp(), 1e-13);
    assert!(
        (fc.rate_between(1.0, 1.25, 0.25)? - (fc.df(1.0)? / fc.df(1.25)? - 1.0) / 0.25).abs()
            <= 1e-12
    );
    assert!(
        (dc.condition(hor)?.df_on_date(fut)? - dc.df_on_date(fut)? / dc.df_on_date(hor)?).abs()
            <= 1e-12
    );
    assert!(
        (fc.condition(hor)?.df_on_date(fut)? - fc.df_on_date(fut)? / fc.df_on_date(hor)?).abs()
            <= 1e-12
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
    // Closed-form NS & NSS checks at both small-x (t/tau <= 0.5) and large-x (t/tau > 0.5).
    for t in [0.25_f64, 5.0] {
        let x = t / 2.0;
        let e = (-x).exp();
        let f1 = (1.0 - e) / x;
        let ns_z = 0.04 - 0.015 * f1 + 0.01 * (f1 - e);
        let ns_f = 0.04 - 0.015 * e + 0.01 * x * e;
        near(ns.zero_rate(t, Compounding::Continuous)?, ns_z, 1e-13);
        near(ns.df(t)?, (-ns_z * t).exp(), 1e-13);
        near(ns.instantaneous_forward(t)?, ns_f, 1e-13);

        let (x1, x2) = (t / 1.5, t / 5.0);
        let (e1, e2) = ((-x1).exp(), (-x2).exp());
        let (l1, l2) = ((1.0 - e1) / x1, (1.0 - e2) / x2);
        let nss_z = 0.045 - 0.02 * l1 + 0.01 * (l1 - e1) - 0.005 * (l2 - e2);
        let nss_f = 0.045 - 0.02 * e1 + 0.01 * x1 * e1 - 0.005 * x2 * e2;
        near(nss.zero_rate(t, Compounding::Continuous)?, nss_z, 1e-13);
        near(nss.df(t)?, (-nss_z * t).exp(), 1e-13);
        near(nss.instantaneous_forward(t)?, nss_f, 1e-13);
    }
    assert!((nss.forward(1.0, 2.0)? + (nss.df(2.0)? / nss.df(1.0)?).ln()).abs() <= 1e-13);
    let b = MarketBump::ParametricCurve {
        id: CurveId::new("NS"),
        spec: BumpSpec::parallel_bp(10.0),
    };
    let pb = MarketContext::new().insert(ns.clone())?.bump([b])?;
    let p_df = pb
        .curve("NS")
        .and_then(CurveStorage::parametric)
        .expect("p")
        .df(5.0)?;
    near(p_df, ns.df(5.0)? * (-0.001 * 5.0_f64).exp(), 1e-13);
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
    near(hc.sp(4.0)?, (-0.08_f64).exp(), 1e-14);
    near(hc.integrated_hazard(1.5, 6.0)?, 0.12, 1e-14);
    near(hc.sp_between(1.5, 6.0)?, (-0.12_f64).exp(), 1e-14);
    near(hc.default_prob(0.0, 4.0)?, 1.0 - (-0.08_f64).exp(), 1e-14);
    near(
        hc.default_prob(1.5, 6.0)?,
        (-0.02_f64).exp() - (-0.14_f64).exp(),
        1e-14,
    );
    let hc_rt: HazardCurve = serde_json::from_str(&serde_json::to_string(&hc)?)?;
    near(hc_rt.sp(4.0)?, hc.sp(4.0)?, 1e-14);
    near(hc_rt.sp_between(1.5, 6.0)?, hc.sp_between(1.5, 6.0)?, 1e-14);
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
    assert!(
        (hc.condition(d1)?.sp_on_date(d2)? - hc.sp_on_date(d2)? / hc.sp_on_date(d1)?).abs()
            <= 1e-13
    );
    let ib = InflationCurve::builder("CPI")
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
    assert!(bc.validate_shape().is_monotonic);
    assert!(
        bc.apply_bucket_bump(Some(&[7.0]), 0.02)?
            .get_correlation(7.0)?
            .to_bits()
            == (0.40_f64 + 0.02).to_bits()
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
        b.vols()[3].to_bits() == (0.21_f64 * 1.10).to_bits()
            && b.vols()[1].to_bits() == 0.20_f64.to_bits()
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
    );
    near(tl.get_value(dm)?, 105.0, 1e-14);
    assert!(
        tl.apply_bump(BumpSpec::multiplier(1.05))?
            .get_value_exact(d1)?
            .to_bits()
            == (110.0_f64 * 1.05).to_bits()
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
        .num_constituents(125)
        .recovery_rate(0.4)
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
    let add = MarketBump::UnitlessScalar {
        id: CurveId::new("U"),
        spec: asp,
    };
    let mul = MarketBump::UnitlessScalar {
        id: CurveId::new("U"),
        spec: BumpSpec::multiplier(1.1),
    };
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
    let dc_b = |sp| MarketBump::DiscountCurve {
        id: CurveId::new("OIS"),
        spec: sp,
    };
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
    let hb = ctx.bump([MarketBump::HazardCurve {
        id: CurveId::new("CDX-HZD"),
        spec: BumpSpec::parallel_bp(25.0),
    }])?;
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
    let hier = MarketDataHierarchy::builder()
        .add_node("Credit/Fin")
        .tag("sector", "Fin")
        .target(MarketDataTarget::HazardCurve(CurveId::new("JPM")))
        .add_node("Credit/Fin/Sub")
        .tag("tier", "T2")
        .target(MarketDataTarget::HazardCurve(CurveId::new("GS")))
        .add_node("Credit/Tech")
        .tag("sector", "Tech")
        .target(MarketDataTarget::HazardCurve(CurveId::new("AAPL")))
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
        .num_constituents(25)
        .recovery_rate(0.4)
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
    let b1 = MarketBump::DiscountCurve {
        id: CurveId::new("OIS"),
        spec: sc,
    };
    let b2 = MarketBump::UnitlessScalar {
        id: CurveId::new("SPX"),
        spec: BumpSpec::multiplier(1.02),
    };
    let b3 = MarketBump::VolSurface {
        id: CurveId::new("EQ"),
        spec: sv,
    };
    let b4 = MarketBump::HazardCurve {
        id: CurveId::new("JPM"),
        spec: sh,
    };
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
    assert!(CANONICAL_VERSION == "c1");
    let pin1 = "sha256:74915f5f41757ee0504d9b559beabd604bc9a4f92c87a0cbc2119db46fed727d";
    assert!(content_hash(&json!({"b": [3, 2, 1], "a": "value"}))? == pin1);
    let (mut m1, mut m2) = (IndexMap::new(), IndexMap::new());
    m1.insert("z", vec![3, 1, 2]);
    m1.insert("a", vec![9]);
    m2.insert("a", vec![9]);
    m2.insert("z", vec![3, 1, 2]);
    assert!(to_canonical_bytes(&m1)? == to_canonical_bytes(&m2)?);
    assert!(content_hash(&m1)? == content_hash(&m2)?);
    let raw = serde_json::value::RawValue::from_string(r#"{"b":[3,2,1],"a":"value"}"#.into())?;
    assert!(content_hash(&raw)? == pin1);
    let gv: Value =
        serde_json::from_str(include_str!("../data/canonical/market_context_state.json"))?;
    assert!(
        content_hash(&gv)?
            == "sha256:2ca35c29dd198cd3897eee2f2e53090409a9466aba056d2fc1c0d949bc274192"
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
