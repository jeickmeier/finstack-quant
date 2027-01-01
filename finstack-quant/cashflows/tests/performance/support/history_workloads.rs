//! Fixed-economic history/piece fixtures and independent reference tables for CCM-I2.

use finstack_quant_cashflows::builder::{
    CashFlowBuilder, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding,
    FloatingRateSpec, OvernightIndexConstraintApplication, OvernightObservationSchedule,
    OvernightRateConstraints, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{ScalarTimeSeries, SeriesInterpolation};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;
use std::collections::BTreeMap;
use time::Month;

pub(super) const COUPONS: usize = 64;
pub(super) const TERM_AMOUNT_BOUND: f64 = 1e-7;
pub(super) const OVERNIGHT_AMOUNT_BOUND: f64 = 1e-5;
pub(super) const TERM_RATE_BOUND: f64 = 1e-11;
pub(super) const RATE_BOUND: f64 = 1e-10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leg {
    Term,
    Overnight,
}

impl Leg {
    pub(super) fn group(self) -> &'static str {
        match self {
            Self::Term => "ccm_build_term_history",
            Self::Overnight => "ccm_build_overnight_history",
        }
    }

    pub(super) fn index(self) -> &'static str {
        match self {
            Self::Term => "CCM-TERM",
            Self::Overnight => "CCM-ON",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Case {
    pub(super) leg: Leg,
    pub(super) pieces: usize,
    pub(super) extra_history: usize,
}

impl Case {
    pub(super) fn suffix(self) -> String {
        format!("mixed_p{}_extra{}", self.pieces, self.extra_history)
    }
}

pub(super) fn cases(leg: Leg) -> [Case; 6] {
    [
        (16, 0),
        (16, 250),
        (16, 2_500),
        (16, 10_000),
        (1, 2_500),
        (64, 2_500),
    ]
    .map(|(pieces, extra_history)| Case {
        leg,
        pieces,
        extra_history,
    })
}

pub(super) fn issue() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).unwrap()
}

pub(super) fn curve_base() -> Date {
    Date::from_calendar_date(2024, Month::December, 1).unwrap()
}

pub(super) fn mixed_cutoff() -> Date {
    Date::from_calendar_date(2025, Month::July, 16).unwrap()
}

pub(super) struct Fixture {
    pub(super) case: Case,
    pub(super) as_of: Date,
    pub(super) builder: CashFlowBuilder,
    pub(super) market: MarketContext,
    pub(super) required_history: Vec<(Date, f64)>,
    pub(super) history: Vec<(Date, f64)>,
}

pub(super) fn fixture(case: Case, as_of: Date) -> Fixture {
    assert!([1, 16, 64].contains(&case.pieces));
    // The full dated input series is kept separate from the price references.
    let inputs = match case.leg {
        Leg::Term => include_str!("../data/fixings_term.json"),
        Leg::Overnight => include_str!("../data/fixings_overnight.json"),
    };
    let mut required_history: Vec<(Date, f64)> = serde_json::from_str(inputs).unwrap();
    let mut date = required_history[0].0;
    required_history.retain(|(date, _)| *date < as_of);
    let mut history = Vec::with_capacity(required_history.len() + case.extra_history);
    let calendar = finstack_quant_core::dates::calendar_by_id_strict("weekends_only").unwrap();
    // Extra observations stress history size only and precede every reset.
    const STALE_RATES: [f64; 17] = [
        0.0200, 0.0201, 0.0202, 0.0203, 0.0204, 0.0205, 0.0206, 0.0207, 0.0208, 0.0209, 0.0210,
        0.0211, 0.0212, 0.0213, 0.0214, 0.0215, 0.0216,
    ];
    for rate in STALE_RATES.into_iter().cycle().take(case.extra_history) {
        date = date.add_business_days(-1, calendar).unwrap();
        history.push((date, rate));
    }
    history.reverse();
    history.extend(required_history.iter().copied());
    let forward = ForwardCurve::from_zero_rates(
        case.leg.index(),
        curve_base(),
        &[(0.0, 0.03), (40.0, 0.05)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();
    let mut market = MarketContext::new()
        .insert(forward)
        .expect("insert market curve");
    if !history.is_empty() {
        let series = ScalarTimeSeries::new(
            format!("FIXING:{}", case.leg.index()),
            history.clone(),
            Some(Currency::USD),
            SeriesInterpolation::Linear,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap();
        market = market.insert_series(series);
    }
    let spec = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: case.leg.index().into(),
            forward_curve_id: Some(case.leg.index().into()),
            spread_bp: dec!(200),
            gearing: dec!(1),
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: (case.leg != Leg::Term)
                .then_some(OvernightIndexConstraintApplication::Daily),
            reset_lag_days: if case.leg == Leg::Term { 2 } else { 0 },
            fixing_calendar_id: Some("weekends_only".into()),
            compounding: if case.leg == Leg::Term {
                FloatingLegCompounding::Simple
            } else {
                FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
            },
            overnight_basis: if case.leg == Leg::Term {
                None
            } else {
                Some(DayCount::Act360)
            },
            index_day_count: (case.leg == Leg::Term).then_some(DayCount::Act360),
        },
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    };
    let mut builder = CashFlowSchedule::builder();
    let _ = builder
        .principal(
            Money::new(1_000_000.0, Currency::USD).unwrap(),
            issue(),
            issue(),
            issue().add_months(192).unwrap(),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization");
    for piece in 0..case.pieces {
        let start = issue()
            .add_months(192 * piece as i32 / case.pieces as i32)
            .unwrap();
        let end = issue()
            .add_months(192 * (piece as i32 + 1) / case.pieces as i32)
            .unwrap();
        let _ = builder
            .add_floating_window(start, end, spec.clone())
            .expect("valid add floating window");
    }
    Fixture {
        case,
        as_of,
        builder,
        market,
        required_history,
        history,
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct CouponReference {
    pub(super) start: Date,
    pub(super) end: Date,
    pub(super) payment: Date,
    pub(super) reset: Date,
    pub(super) accrual_factor: f64,
    pub(super) index_rate: f64,
    pub(super) all_in_rate: f64,
    pub(super) amount: f64,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Reference {
    pub(super) coupons: Vec<CouponReference>,
    pub(super) raw_fixings: BTreeMap<Date, f64>,
}

fn close(actual: f64, expected: f64, bound: f64) {
    assert!(actual.is_finite() && expected.is_finite());
    assert!(
        (actual - expected).abs() <= bound,
        "actual {actual}, expected {expected}, bound {bound}"
    );
}

pub(super) fn check(fixture: &Fixture, schedule: &CashFlowSchedule) -> Reference {
    check_at(fixture, schedule, fixture.as_of)
}

// These unregistered indices publish on their value dates. The matrix uses
// the pre-publication phase, including after a frozen-forward roll.
pub(super) fn check_at(fixture: &Fixture, schedule: &CashFlowSchedule, as_of: Date) -> Reference {
    schedule.validate().unwrap();
    assert_eq!(schedule.get_flows().len(), COUPONS + 2);
    assert_eq!(schedule.coupons().count(), COUPONS);
    assert_eq!(schedule.get_meta().issue_date, Some(issue()));
    assert_eq!(
        schedule.get_meta().maturity,
        Some(time::macros::date!(2041 - 01 - 15))
    );
    assert_eq!(
        fixture.history.len(),
        fixture.required_history.len() + fixture.case.extra_history
    );
    // Offline Decimal references. ACT/360 log-linear factors imply 5% continuous.
    // Each cutoff has its own dated fixings and signed coupon amounts. The tighter
    // term bounds reflect a single deposit versus a quarter of compounded observations.
    let source = match (fixture.case.leg, fixture.as_of) {
        (Leg::Term, d) if d == curve_base() => include_str!("../data/term_fresh.json"),
        (Leg::Term, d) if d == mixed_cutoff() => include_str!("../data/term_mixed.json"),
        (Leg::Term, d) if d == time::macros::date!(2041 - 01 - 16) => {
            include_str!("../data/term_historical.json")
        }
        (Leg::Overnight, d) if d == curve_base() => include_str!("../data/overnight_fresh.json"),
        (Leg::Overnight, d) if d == mixed_cutoff() => include_str!("../data/overnight_mixed.json"),
        (Leg::Overnight, d) if d == time::macros::date!(2041 - 01 - 16) => {
            include_str!("../data/overnight_historical.json")
        }
        _ => panic!("no independent reference for cutoff {}", fixture.as_of),
    };
    let reference: Reference = serde_json::from_str(source).unwrap();
    assert_eq!(reference.coupons.len(), COUPONS);
    let meta = schedule.get_meta();
    assert_eq!(meta.coupon_calculations.len(), COUPONS);
    let coupons_per_window = COUPONS / fixture.case.pieces;
    for (window, records) in meta
        .coupon_calculations
        .chunks(coupons_per_window)
        .zip(reference.coupons.chunks(coupons_per_window))
    {
        // Grid provenance changes when the same economics are split into more windows.
        for parent in window {
            assert_eq!(parent.anchor, records[0].start);
        }
    }
    let index_id = fixture.case.leg.index();
    if fixture.case.leg == Leg::Overnight {
        assert_eq!(meta.overnight_coupons.len(), COUPONS);
    } else {
        assert!(meta.overnight_coupons.is_empty());
    }
    let verify_origin =
        |date: Date,
         published: bool,
         model: Option<&finstack_quant_cashflows::fixings::ProjectedFixing>| {
            assert_eq!(published, date < fixture.as_of);
            assert_eq!(model.is_some(), (fixture.as_of..as_of).contains(&date));
            if let Some(model) = model {
                assert_eq!(model.as_of(), fixture.as_of);
                assert_eq!(model.source(), index_id);
                assert_eq!(model.index_id(), index_id);
                assert_eq!(model.date(), date);
                close(model.value(), reference.raw_fixings[&date], 1e-11);
            }
        };
    for (quarter, (flow, expected)) in schedule.coupons().zip(&reference.coupons).enumerate() {
        assert_eq!(flow.get_kind(), CFKind::Floating);
        assert_eq!(flow.get_amount().currency(), Currency::USD);
        let accrual = flow
            .get_accrual()
            .as_ref()
            .expect("explicit floating accrual");
        assert_eq!(
            (accrual.get_start(), accrual.get_end()),
            (expected.start, expected.end)
        );
        assert_eq!(accrual.get_day_count(), DayCount::Act360);
        assert_eq!(
            accrual.get_context().get_calendar_id(),
            Some("weekends_only")
        );
        assert_eq!(
            accrual.get_context().get_end_is_termination_date(),
            Some(quarter + 1 == COUPONS)
        );
        assert_eq!(flow.get_date(), expected.payment);
        close(flow.get_accrual_factor(), expected.accrual_factor, 1e-12);
        let parent = &meta.coupon_calculations[quarter];
        let rate_bound = match fixture.case.leg {
            Leg::Term => {
                assert_eq!(flow.get_reset_date(), Some(expected.reset));
                let term = parent
                    .term
                    .as_ref()
                    .expect("one contractual term observation");
                assert_eq!(term.fixing_date, expected.reset);
                assert_eq!(term.as_of, as_of);
                assert_eq!(
                    term.source.as_deref(),
                    (expected.reset >= as_of).then_some(index_id)
                );
                verify_origin(term.fixing_date, term.published, term.model.as_ref());
                close(term.raw_rate, reference.raw_fixings[&expected.reset], 1e-11);
                close(
                    accrual.get_projected_index_rate().unwrap(),
                    expected.index_rate,
                    TERM_RATE_BOUND,
                );
                TERM_RATE_BOUND
            }
            Leg::Overnight => {
                // The settlement has no single fixing or reset. Replay the
                // retained observations through the production accumulator.
                assert!(parent.term.is_none());
                assert_eq!(flow.get_reset_date(), None);
                assert_eq!(accrual.get_projected_index_rate(), None);
                let overnight = &meta.overnight_coupons[quarter];
                assert_eq!(&overnight.accrual, accrual);
                let grid = OvernightObservationSchedule::compile(
                    expected.start,
                    expected.end,
                    FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                    finstack_quant_core::dates::calendar_by_id_strict("weekends_only").unwrap(),
                )
                .unwrap();
                let mut state = grid
                    .accumulator(
                        360.,
                        OvernightRateConstraints::unbounded(
                            OvernightIndexConstraintApplication::Daily,
                        ),
                    )
                    .unwrap();
                let mut rows = overnight.observations.iter();
                let replay = grid
                    .advance(&mut state, expected.end, |slice| {
                        let row = rows.next().expect("one retained observation per fixing");
                        assert_eq!(row.observation_date, slice.observation_date);
                        verify_origin(row.observation_date, row.published, row.model.as_ref());
                        close(
                            row.raw_rate,
                            reference.raw_fixings[&row.observation_date],
                            1e-11,
                        );
                        Ok(row.raw_rate)
                    })
                    .unwrap();
                assert!(rows.next().is_none());
                close(
                    replay.get_raw_rate().unwrap(),
                    expected.index_rate,
                    RATE_BOUND,
                );
                RATE_BOUND
            }
        };
        close(flow.get_rate().unwrap(), expected.all_in_rate, rate_bound);
        let amount_bound = if fixture.case.leg == Leg::Term {
            TERM_AMOUNT_BOUND
        } else {
            OVERNIGHT_AMOUNT_BOUND
        };
        close(flow.get_amount().amount(), expected.amount, amount_bound);
    }
    let principal: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Notional)
        .collect();
    assert_eq!(principal.len(), 2);
    assert_eq!(principal[0].get_date(), issue());
    close(principal[0].get_amount().amount(), -1_000_000.0, 0.0);
    assert_eq!(principal[1].get_date(), time::macros::date!(2041 - 01 - 15));
    close(principal[1].get_amount().amount(), 1_000_000.0, 0.0);
    // Published rows and previously frozen model rows stay with the
    // coupon. Only forward projections enter the next roll batch.
    let mut projected = reference.raw_fixings.range(as_of..);
    for actual in &meta.projected_fixings {
        let (date, raw) = projected.next().expect("unexpected projected observation");
        assert_eq!(actual.date(), *date);
        assert_eq!(actual.index_id(), index_id);
        assert_eq!(actual.source(), index_id);
        assert_eq!(actual.as_of(), as_of);
        close(actual.value(), *raw, 1e-11);
    }
    assert!(projected.next().is_none());
    if !fixture.history.is_empty() {
        let series = fixture
            .market
            .get_series(format!("FIXING:{index_id}"))
            .unwrap();
        assert_eq!(series.observations(), fixture.history);
        assert_eq!(series.currency(), Some(Currency::USD));
        assert_eq!(series.interpolation(), SeriesInterpolation::Linear);
    }
    reference
}
