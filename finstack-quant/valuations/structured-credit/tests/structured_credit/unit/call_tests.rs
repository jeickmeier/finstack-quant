//! Call assumptions and clean-up call economics: a deal call redeems every
//! note on the call date at the call price, a tranche call only prices the
//! named class to its refinancing, `TrancheMetrics` keeps the to-maturity
//! figures next to the `*_to_call` twins, and the clean-up call is exercised
//! only when the liquidation proceeds cover the notes.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{
    DefaultModelSpec, FloatingRateSpec, PrepaymentModelSpec, RecoveryModelSpec,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::capture::{CaptureRequest, CapturedPath, PathRequest};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CallAssumption, DealType, PoolAsset, ReinvestmentCriteria, ReinvestmentPeriod,
    StructuredCredit, Tranche, TrancheCashflows, TrancheMetrics, TrancheStructure, tranche_metrics,
};
use time::Month;

use super::instrument_pool_tests::market_with_curves;

const INDEX: &str = "USD-SOFR-3M";

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn maturity() -> Date {
    d(2032, 1, 1)
}

fn floating(spread_bp: f64) -> FloatingRateSpec {
    let dec = |value: f64| rust_decimal::Decimal::try_from(value).expect("decimal");
    FloatingRateSpec {
        index_id: INDEX.into(),
        forward_curve_id: CurveId::new(INDEX),
        spread_bp: dec(spread_bp),
        gearing: dec(1.0),
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Default::default(),
        reset_frequency: Tenor::quarterly(),
        index_tenor: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: None,
        overnight_basis: None,
        index_day_count: None,
    }
}

/// Quarterly CLO: ten 10M 8% bullet loans, A 60M at SOFR + 150, B 30M at 7%,
/// E 10M, `cpr` prepayments, no defaults, and a reinvestment window to the
/// start of 2027 during which every note is held flat.
fn clo(cpr: f64) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.08,
            maturity(),
            DayCount::Act360,
        ));
    }
    pool.reinvestment_period = Some(ReinvestmentPeriod {
        end: d(2027, 1, 1),
        is_active: true,
        criteria: ReinvestmentCriteria::default(),
        amortizing_tranches: Vec::new(),
        assumptions: None,
    });
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            60.0,
            TrancheSeniority::Senior,
            usd(60_000_000.0),
            RateSpec::Floating(floating(150.0)),
            maturity(),
        )
        .expect("A"),
        Tranche::new(
            "B",
            60.0,
            90.0,
            TrancheSeniority::Mezzanine,
            usd(30_000_000.0),
            RateSpec::Fixed { rate: 0.07 },
            maturity(),
        )
        .expect("B"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(10_000_000.0),
            RateSpec::Fixed { rate: 0.0 },
            maturity(),
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-CALL".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(cpr);
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0);
    deal.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.4, 0);
    deal
}

fn simulate(deal: &StructuredCredit) -> FxHashMap<String, TrancheCashflows> {
    deal.run_simulation(&market_with_curves(close()), close())
        .map(|run| run.tranches)
        .expect("simulation")
}

fn metrics(deal: &StructuredCredit, id: &str) -> TrancheMetrics {
    tranche_metrics(
        deal,
        id,
        &market_with_curves(close()),
        close(),
        Some(99.0),
        &[],
    )
    .expect("tranche metrics")
}

fn last_flow_date(results: &FxHashMap<String, TrancheCashflows>, id: &str) -> Option<Date> {
    results[id].cashflows.last().map(|(date, _)| *date)
}

fn principal_on(results: &FxHashMap<String, TrancheCashflows>, id: &str, date: Date) -> f64 {
    results[id]
        .principal_flows
        .iter()
        .filter(|(flow_date, _)| *flow_date == date)
        .map(|(_, amount)| amount.amount())
        .sum()
}

/// A deal call on the reinvestment end redeems every note on the first
/// payment date at or after it: par plus stub accrued, a 1% call premium as
/// interest, the collateral residual to equity, and nothing afterwards.
#[test]
fn deal_call_redeems_every_note_on_the_call_date() {
    let mut deal = clo(0.10);
    deal.call_assumption = Some(CallAssumption::new(d(2027, 1, 1), 101.0));

    let results = simulate(&deal);
    let call_date = last_flow_date(&results, "A").expect("A is redeemed");

    assert!(
        call_date >= d(2027, 1, 1) && call_date < d(2027, 4, 1),
        "call date {call_date}"
    );
    for id in ["A", "B", "E"] {
        assert_eq!(
            last_flow_date(&results, id),
            Some(call_date),
            "{id} ends with the call"
        );
    }
    assert!((results["A"].total_principal.amount() - 60_000_000.0).abs() < 1.0);
    assert!((results["B"].total_principal.amount() - 30_000_000.0).abs() < 1.0);
    // 1% premium on 30M of class B lands in interest on the call date.
    let b_call_interest: f64 = results["B"]
        .interest_flows
        .iter()
        .filter(|(date, _)| *date == call_date)
        .map(|(_, amount)| amount.amount())
        .sum();
    assert!(
        b_call_interest > 300_000.0,
        "premium plus accrued: {b_call_interest}"
    );
    // Held flat through the window, the pool still covers the notes: equity
    // receives the liquidation residual.
    assert!(principal_on(&results, "E", call_date) > 0.0);
}

/// Metrics keep the to-maturity WAL and z-spread of the uncalled deal and add
/// the `*_to_call` twins; the floater's discount margin twin is its z-spread.
#[test]
fn tranche_metrics_report_to_call_twins_next_to_unchanged_to_maturity_figures() {
    let base = clo(0.10);
    let mut called = base.clone();
    called.call_assumption = Some(CallAssumption::new(d(2027, 1, 1), 100.0));

    let a_base = metrics(&base, "A");
    let a_called = metrics(&called, "A");
    let b_called = metrics(&called, "B");

    assert_eq!(a_base.wal_to_call, None);
    assert_eq!(
        a_called.wal, a_base.wal,
        "to-maturity WAL is projected without the call"
    );
    assert_eq!(a_called.z_spread_bp, a_base.z_spread_bp);
    let wal_to_call = a_called.wal_to_call.expect("deal call covers A");
    assert!(
        wal_to_call < a_called.wal,
        "{wal_to_call} < {}",
        a_called.wal
    );
    let z_to_call = a_called.z_spread_to_call_bp.expect("z-spread to call");
    assert_ne!(z_to_call, a_called.z_spread_bp);
    assert_eq!(
        a_called.dm_to_call_bp,
        Some(z_to_call),
        "floater DM to call"
    );
    assert!(b_called.wal_to_call.is_some());
    assert_eq!(
        b_called.dm_to_call_bp, None,
        "fixed-rate class has no discount margin"
    );
}

/// A tranche call prices only the named class to its refinancing: the deal's
/// cashflows are unchanged and the other classes carry no twins.
#[test]
fn tranche_call_truncates_only_the_named_class() {
    let base = clo(0.10);
    let mut refinanced = base.clone();
    refinanced.call_assumption = Some(CallAssumption::for_tranche(d(2027, 1, 1), 100.0, "B"));

    let base_results = simulate(&base);
    let refi_results = simulate(&refinanced);
    for id in ["A", "B", "E"] {
        assert_eq!(
            base_results[id].principal_flows,
            refi_results[id].principal_flows
        );
        assert_eq!(
            base_results[id].interest_flows,
            refi_results[id].interest_flows
        );
    }

    let b = metrics(&refinanced, "B");
    let a = metrics(&refinanced, "A");
    let b_wal_to_call = b.wal_to_call.expect("B is priced to its call");
    assert!(b_wal_to_call < b.wal);
    assert!(
        (b_wal_to_call - 3.0).abs() < 0.1,
        "B is repaid in full three years out: {b_wal_to_call}"
    );
    assert_eq!(b.wal, metrics(&base, "B").wal);
    assert_eq!(a.wal_to_call, None);
    assert_eq!(a.z_spread_to_call_bp, None);
}

/// The clean-up call is optional: with the collateral realizable at par the
/// proceeds cover the notes and the deal is called (equity takes the
/// residual, including the reserve); realizable at half of par they do not,
/// the call is skipped and the notes keep amortizing.
#[test]
fn cleanup_call_needs_liquidation_proceeds_to_cover_the_notes() {
    let cleanup = |liquidation: Option<f64>, reserve: f64| {
        let mut deal = clo(0.30);
        deal.pool.reinvestment_period = None;
        deal.cleanup_call_decimal = Some(0.30);
        deal.liquidation_price_pct = liquidation;
        deal.pool.reserve_account = usd(reserve);
        deal
    };

    let at_par = simulate(&cleanup(None, 0.0));
    let with_reserve = simulate(&cleanup(None, 5_000_000.0));
    let at_half = simulate(&cleanup(Some(50.0), 0.0));

    let call_date = last_flow_date(&at_par, "B").expect("B redeemed");
    assert!(call_date < maturity());
    assert_eq!(last_flow_date(&at_par, "E"), Some(call_date));
    let residual = principal_on(&at_par, "E", call_date);
    assert!(residual > 0.0, "equity takes the liquidation residual");
    assert!(
        (principal_on(&with_reserve, "E", call_date) - residual - 5_000_000.0).abs() < 1.0,
        "the reserve is part of the proceeds"
    );

    let half_last = last_flow_date(&at_half, "B").expect("B still amortizes");
    assert!(
        half_last > call_date,
        "call skipped: {half_last} vs {call_date}"
    );
    assert_eq!(principal_on(&at_half, "E", call_date), 0.0);
}

/// Exercise the same cashflow discounting loop on ordinary payments,
/// redemption and any later recovery settlements. No matching by amount or
/// date is sufficient, since a tranche can pay several times on the same day.
fn captured(deal: &StructuredCredit) -> CapturedPath {
    let market = market_with_curves(close());
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    let mut result = deal
        .price_stochastic(&market, close(), Some(2), Some(true), Some(&request))
        .expect("stochastic call");
    let capture = result.capture.take().expect("capture requested");
    assert!(capture.error.is_none(), "{:?}", capture.error);
    let plain = deal
        .price_stochastic(&market, close(), Some(2), Some(true), None)
        .expect("plain call");
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        serde_json::to_value(plain).unwrap()
    );
    let mut data = capture.paths.expect("waterfalls");
    assert_eq!(data.as_of, Some(close()));
    let curve = market.get_discount("USD-OIS").expect("discount curve");
    for path in &data.paths {
        let mut pv = 0.0;
        for flow in &path.cashflows {
            let date = flow.payment_date.expect("dated payment");
            let df = curve.df_between_dates(close(), date).expect("discount");
            assert_eq!(flow.discount_factor, Some(df));
            pv += flow.amount.amount() * df;
        }
        assert!((pv - path.pv).abs() < 1e-6);
    }
    data.paths.remove(0)
}

#[test]
fn capture_cleanup_records_the_evaluated_choice_and_only_exercised_redemptions() {
    for (price, accepted) in [(None, true), (Some(50.0), false)] {
        let mut deal = clo(0.30);
        deal.pool.reinvestment_period = None;
        deal.cleanup_call_decimal = Some(0.30);
        deal.liquidation_price_pct = price;
        let path = captured(&deal);
        let call = path
            .events
            .iter()
            .find(|event| event.kind.starts_with("cleanup_call_"))
            .expect("first decision");
        let claims = path
            .events
            .iter()
            .find(|event| event.step == call.step && event.kind == "call_claims")
            .expect("claims at call")
            .value
            .expect("claim amount");
        assert_eq!(
            call.kind,
            if accepted {
                "cleanup_call_accepted"
            } else {
                "cleanup_call_declined"
            }
        );
        assert_eq!(call.value.expect("proceeds") + 0.01 >= claims, accepted);
        assert_eq!(call.step + 1 == path.times.len(), accepted);
        let on_date = |kind: &str| {
            path.cashflows.iter().any(|flow| {
                flow.payment_date == path.dates[call.step] && flow.component.starts_with(kind)
            })
        };
        assert_eq!(on_date("redemption::"), accepted);
        assert!(on_date("payment::"));
        assert_eq!(path.simulation_times.len(), (path.times.len() - 1) * 3);
    }
}

#[test]
fn capture_lagged_recoveries_keep_the_actual_payment_date_and_final_emitting_period() {
    let mut deal = clo(0.0);
    deal.pool.reinvestment_period = None;
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.2);
    deal.credit_model.recovery_spec = RecoveryModelSpec::with_lag(0.40, 12);
    let path = captured(&deal);
    let last = path.times.len() - 1;
    let release = path
        .cashflows
        .iter()
        .find(|flow| {
            flow.component.starts_with("recovery_release::") && flow.payment_date > path.dates[last]
        })
        .expect("lagged release");
    assert_eq!(release.step, last);
    assert_eq!(release.time, path.times[last]);
    assert!(release.payment_time.expect("release time") > release.time);
    assert!(release.amount.amount() > 0.0);
}

#[test]
fn capture_scheduled_deal_call_keeps_the_redemption_separate_from_coupons() {
    let mut deal = clo(0.1);
    deal.call_assumption = Some(CallAssumption::new(d(2027, 1, 1), 101.0));
    let path = captured(&deal);
    let call = path
        .events
        .iter()
        .find(|event| event.kind == "deal_call")
        .expect("scheduled");
    assert_eq!(call.step + 1, path.times.len());
    for source in ["payment::B", "redemption::B"] {
        assert!(
            path.cashflows
                .iter()
                .any(|flow| { flow.step == call.step && flow.component == source })
        );
    }
}

#[test]
fn capture_states_alone_retains_the_evolved_monthly_driver_used_for_quarterly_shocks() {
    use finstack_quant_models::credit::pool::{PoolGranularity, StochasticDefaultSpec};

    let mut deal = clo(0.10);
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity = Some(PoolGranularity::ConditionalFraction);
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.01, 0.3));
    let full = captured(&deal);
    let request = CaptureRequest {
        paths: Some(PathRequest {
            events: false,
            cashflows: false,
            ..PathRequest::all()
        }),
        tree: None,
    };
    let result = deal
        .price_stochastic(
            &market_with_curves(close()),
            close(),
            Some(2),
            Some(true),
            Some(&request),
        )
        .expect("states only");
    let data = result.capture.unwrap().paths.unwrap();
    assert_eq!(data.simulation_factors[0].name, "systematic_z");
    let path = &data.paths[0];
    assert!(path.events.is_empty() && path.cashflows.is_empty());
    assert_eq!(path.simulation_states, full.simulation_states);
    assert_eq!(path.simulation_times.len(), path.simulation_states.len());
    assert!(path.simulation_states.iter().any(|z| z.abs() > 0.0));
    for (i, &time) in path.simulation_times.iter().enumerate() {
        assert_eq!(time, (i + 1) as f64 / 12.0);
    }
    for (z, anti) in path
        .simulation_states
        .iter()
        .zip(&data.paths[1].simulation_states)
    {
        assert_eq!(*z, -*anti);
    }
    let phi = (-data.parameters["factor_kappa"] / 12.0).exp();
    let scale = (3.0 + 4.0 * phi + 2.0 * phi * phi).sqrt();
    let shocks: Vec<_> = full
        .events
        .iter()
        .filter(|e| e.kind == "systematic_z")
        .collect();
    assert_eq!(shocks.len() * 3, path.simulation_states.len());
    for (shock, months) in shocks.iter().zip(path.simulation_states.chunks_exact(3)) {
        assert!((shock.value.unwrap() - months.iter().sum::<f64>() / scale).abs() < 1e-12);
    }
}
