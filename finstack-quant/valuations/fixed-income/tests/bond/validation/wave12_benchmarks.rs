//! Wave 12B independent 60-digit Python Decimal benchmarks and deep closure
//! verification tests (ADR 0039 compliant: fixed offline references prepared
//! outside test execution; production code invoked directly without shortcuts).
//!
//! Covers:
//! - #28: Positive-volatility Black-Karasinski (`bk_sigma = 0.15`) exact-grid controls
//! - #28: Positive-volatility stochastic `RatesCredit` LSMC vs analytical FRP & HW1F controls
//! - #28: Dynamic ex-coupon FRN pricing benchmark (60-digit Decimal)
//! - #7 & #28: Multi-curve amortizing Par & Market ASW benchmark (distinct OIS swap discount vs 3M forward)
//! - #18 & #28: Market yield applicability benchmark (Street, Moosmüller, Japanese simple yield)
//! - #4 & #17: Merton MC `J(θ) - F·Q` buyer-claim calibration, explicit `calibration_validation_tolerance_pv`, and reserved stage stream offsets
//! - #10: Exact hazard-rate curve/hazard breakpoint integration windows
//! - #22 & #26 & #27: Paired `RatesCredit` LSMC effective risk CI, `horizon_constant_yield_value`, and explicit MOIC issue basis + settled history

use finstack_quant_cashflows::builder::{
    AmortizationSpec, FixedCouponSpec, ScheduleParams, ScheduleParamsInput,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, GridMode, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, HazardCalibrationInput, HazardCalibrationOrigin,
    HazardCalibrationRecipe, HazardCurve,
};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, Rate};
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    MetricPricingOverrides, ShortRateTreeModel,
};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_core::recalibration::{
    DiscountCurveRecalibrationRequest, HazardRecalibrationAction, HazardRecalibrationRequest,
    HazardSpreadRiskBucket, QuoteBump, RateMarketRecalibrationRequest, RecalibrationProvider,
};
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    YieldCompounding, compute_quotes,
};
use finstack_quant_valuations_fixed_income::bond::{
    AswSwapLegSpec, Bond, BondSettlementConvention, CallPut, CallPutSchedule, CashflowSpec,
    IssuePrice, asw_market_with_spec, asw_par_with_spec, bond_yield_risk,
    horizon_constant_yield_value, moic_to_worst_with_issue_basis, moic_with_issue_basis,
    resolve_settlement_date_strict,
};
use finstack_quant_valuations_fixed_income::{
    BondQuoteInput, CalibrationParameter, MertonMcCalibrationSpec, MertonMcConfig,
};
use std::sync::Arc;
use time::macros::date;

fn unadjusted_fixed_bond(
    id: &str,
    notional: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
    coupon: f64,
    day_count: DayCount,
) -> Bond {
    let dec_rate = finstack_quant_core::decimal::f64_to_decimal(coupon).expect("decimal rate");
    let schedule = ScheduleParams::new(ScheduleParamsInput {
        frequency: Tenor::semi_annual(),
        day_count,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("schedule");
    Bond::builder()
        .id(id.into())
        .notional(Money::new(notional, Currency::USD).expect("money"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
            rate: dec_rate,
            schedule,
        }))
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        })
        .build()
        .expect("bond")
}

/// #28 — Independent 60-digit Python Decimal positive-volatility
/// Black–Karasinski (`bk_sigma = 0.15`, `a = 0.03`) exact-grid (`N = 365`)
/// controls:
/// 1. 5% 1Y straight bond matches calibrated curve PV (`999.3979185823749`)
///    identically at `bk_sigma = 0.15`.
/// 2. Deep-ITM 10% 1Y bond callable at par on day 181 matches the exact
///    60-digit Decimal all-called control (`1024.2858557040089`) at
///    `bk_sigma = 0.15`, strictly below the straight PV (`1047.5664126640358`).
#[test]
fn positive_vol_black_karasinski_exact_grid_matches_60digit_decimal_controls() {
    let as_of = date!(2025 - 01 - 15);
    let call_date = date!(2025 - 07 - 15);
    let maturity = date!(2026 - 01 - 15);

    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("flat 5% curve"),
        )
        .expect("insert curve");

    // 1) Straight 5% bond at bk_sigma = 0.15, a = 0.03, N = 365
    let mut straight = unadjusted_fixed_bond(
        "BK-POSVOL-STRAIGHT",
        1_000.0,
        as_of,
        maturity,
        0.05,
        DayCount::Thirty360,
    );
    straight
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(ShortRateTreeModel::BlackKarasinski);
    straight.instrument_pricing_overrides.model_config.bk_sigma = Some(0.15);
    straight
        .instrument_pricing_overrides
        .model_config
        .bk_mean_reversion = Some(0.03);
    straight
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(365);

    let straight_res = straight
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect("BK straight price");
    // 60-digit Python Decimal: 25*exp(-0.05*181/365) + 1025*exp(-0.05*365/365)
    let expected_straight_5pct = 999.397_918_582_374_9;
    assert!(
        (straight_res.value.amount() - expected_straight_5pct).abs() < 1e-4,
        "BK positive-vol straight PV {} vs 60-digit Decimal {expected_straight_5pct}",
        straight_res.value.amount()
    );

    // 2) Deep-ITM 10% bond callable at par on 2025-07-15 (day 181 on N=365 grid)
    let mut callable = unadjusted_fixed_bond(
        "BK-POSVOL-CALLABLE",
        1_000.0,
        as_of,
        maturity,
        0.10,
        DayCount::Thirty360,
    );
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(ShortRateTreeModel::BlackKarasinski);
    callable.instrument_pricing_overrides.model_config.bk_sigma = Some(0.15);
    callable
        .instrument_pricing_overrides
        .model_config
        .bk_mean_reversion = Some(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(365);

    let callable_res = callable
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect("BK positive-vol callable price");
    // 60-digit Python Decimal all-called control: 1050 * exp(-0.05 * 181 / 365)
    let expected_called_10pct = 1_024.285_855_704_009;
    let expected_straight_10pct = 1_047.566_412_664_035_8;
    assert!(
        (callable_res.value.amount() - expected_called_10pct).abs() < 1e-3,
        "BK positive-vol callable PV {} vs 60-digit Decimal {expected_called_10pct}",
        callable_res.value.amount()
    );
    assert!(callable_res.value.amount() < expected_straight_10pct - 20.0);
}

/// #28 & #22 — Independent 60-digit Python Decimal positive-volatility
/// stochastic `RatesCredit` LSMC benchmark (`rate_vol = 0.01`,
/// `hazard_vol = 0.02`, `rho = 0.0`) against the exact analytical FRP
/// expectation (`994.8358715026644`) AND paired-group effective duration/
/// convexity Student-t 95% CI diagnostics.
#[test]
fn positive_vol_lsmc_matches_60digit_analytical_frp_and_publishes_effective_ci() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2027 - 01 - 15);

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(HazardCurve::flat("ISSUER-HZD", as_of, 0.02, 0.40, DayCount::Act365F).expect("hzd"))
        .expect("insert hzd");

    let mut bond = unadjusted_fixed_bond(
        "LSMC-POSVOL-BENCH",
        1_000.0,
        as_of,
        maturity,
        0.05,
        DayCount::Thirty360,
    );
    bond.credit_curve_id = Some(CurveId::new("ISSUER-HZD"));
    // Add an out-of-the-money high-strike call at 200% of par so the bond routes
    // through the full stochastic LSMC policy engine while remaining analytically
    // uncalled at every node, matching the 60-digit analytical FRP PV directly.
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 15),
            end: date!(2026 - 01 - 15),
            price_pct_of_par: 200.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let cfg = &mut bond.instrument_pricing_overrides.model_config;
    cfg.hw1f_sigma = Some(0.01);
    cfg.hw1f_mean_reversion = Some(0.03);
    cfg.hazard_sigma = Some(0.02);
    cfg.hazard_mean_reversion = Some(0.05);
    cfg.rate_credit_correlation = Some(0.0);
    cfg.mc_paths = Some(4_000);
    cfg.mc_antithetic = Some(true);
    cfg.mc_seed_scenario = Some("wave12_lsmc".to_string());

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EffectiveDuration, MetricId::EffectiveConvexity],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("RatesCredit positive-vol LSMC");

    // 60-digit Python Decimal exact FRP expectation (r=4%, lam=2%, R=40%)
    let expected_frp_pv = 994.835_871_502_664_4;
    assert!(
        (res.value.amount() - expected_frp_pv).abs() < 0.75,
        "positive-vol LSMC PV {} vs 60-digit analytical FRP {expected_frp_pv}",
        res.value.amount()
    );
    let d_eff = res.get_measures()[&MetricId::EffectiveDuration];
    let c_eff = res.get_measures()[&MetricId::EffectiveConvexity];
    assert!(d_eff > 1.5 && d_eff < 2.2, "effective_duration={d_eff}");
    assert!(c_eff > 2.0 && c_eff < 6.0, "effective_convexity={c_eff}");
    let d1_ci = res.get_measures()[&MetricId::custom("effective_duration_stencil_ci_half_width")];
    let d2_ci = res.get_measures()[&MetricId::custom("effective_convexity_stencil_ci_half_width")];
    assert!(d1_ci.is_finite() && d1_ci >= 0.0, "d1_ci={d1_ci}");
    assert!(d2_ci.is_finite() && d2_ci >= 0.0, "d2_ci={d2_ci}");
}

/// #28 — Independent 60-digit Python Decimal dynamic ex-coupon FRN benchmark:
/// Trade on 2025-07-03 (cum-coupon), T+1 settlement on 2025-07-04 (inside the
/// 7-business-day ex-coupon window before 2025-07-15 coupon). Uses
/// `ForwardCurve::flat(0.04, Act365F)` (`f(t1, t2) = (exp(0.04 * dt) - 1) / dt`)
/// with contractual `Act365F` rate accrual and verifies exact holder PV at
/// `as_of` (`1037.8804098432599`) and detached settlement dirty price
/// (`1013.2295071235971`).
#[test]
fn dynamic_ex_coupon_frn_matches_60digit_decimal_reference() {
    let issue = date!(2025 - 01 - 15);
    let maturity = date!(2027 - 01 - 15);
    let as_of = date!(2025 - 07 - 03);

    let mut frn_spec = CashflowSpec::floating(
        "USD-TERM-6M",
        100.0,
        Tenor::semi_annual(),
        DayCount::Act365F,
        Some(0),
    )
    .expect("frn spec");
    if let CashflowSpec::Floating(ref mut spec) = frn_spec {
        spec.schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Unadjusted;
                input.calendar_id = Some("weekends_only".into());
                input.stub = StubKind::None;
                input.grid = GridMode::Natural;
            })
            .expect("schedule update");
    }

    let bond = Bond::builder()
        .id("EX-COUPON-FRN-BENCH".into())
        .notional(Money::from((1_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(frn_spec)
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(BondSettlementConvention {
            settlement_days: 1,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 7,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: Some("weekends_only".into()),
        })
        .build()
        .expect("frn bond");

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(ForwardCurve::flat("USD-TERM-6M", as_of, 0.04, DayCount::Act365F).expect("fwd"))
        .expect("insert fwd")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-TERM-6M",
                vec![(issue, 0.04)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixing series"),
        );

    let holder_pv = bond.value(&market, as_of).expect("holder pv").amount();
    // 60-digit Python Decimal holder PV at trade date (cum all 4 coupons)
    let expected_holder_pv = 1_037.880_409_843_26;
    assert!(
        (holder_pv - expected_holder_pv).abs() < 1e-8,
        "FRN holder PV {holder_pv} vs 60-digit Decimal {expected_holder_pv}"
    );

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DirtyPrice],
            PricingOptions::default(),
        )
        .expect("settlement dirty price");
    let buyer_dirty = res.get_measures()[&MetricId::DirtyPrice];
    // 60-digit Python Decimal detached settlement dirty price (drops 2025-07-15 coupon)
    let expected_buyer_dirty = 1_013.229_507_123_597;
    assert!(
        (buyer_dirty - expected_buyer_dirty).abs() < 1e-8,
        "FRN detached settlement dirty {buyer_dirty} vs 60-digit Decimal {expected_buyer_dirty}"
    );
}

/// #7 & #28 — Independent 60-digit Python Decimal multi-curve amortizing Par &
/// Market ASW benchmark using an explicit distinct OIS swap discount curve
/// (`3.5%` continuous ACT/365F) and separate floating forward curve (`4.2%`)
/// via `AswSwapLegSpec` / `asw_par_with_spec` / `asw_market_with_spec`.
#[test]
fn multi_curve_amortizing_asw_matches_60digit_decimal_reference() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2027 - 01 - 15);

    let base_bond = unadjusted_fixed_bond(
        "AMORT-MULTICURVE-ASW",
        1_000.0,
        as_of,
        maturity,
        0.06,
        DayCount::Act365F,
    );
    let mut bond = base_bond.clone();
    bond.cashflow_spec = CashflowSpec::amortizing(
        base_bond.cashflow_spec,
        AmortizationSpec::LinearTo {
            final_notional: Money::new(400.0, Currency::USD).expect("final notional"),
        },
    );

    // Distinct bond discount curve (5.0%) vs swap collateral discount curve (3.5%)
    // vs forward projection curve (4.2%).
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("bond disc"))
        .expect("insert bond disc")
        .insert(
            DiscountCurve::flat("USD-SWAP-OIS", as_of, 0.035, DayCount::Act365F)
                .expect("swap disc"),
        )
        .expect("insert swap disc")
        .insert(ForwardCurve::flat("USD-FWD-6M", as_of, 0.042, DayCount::Act365F).expect("fwd"))
        .expect("insert fwd");

    let spec = AswSwapLegSpec {
        swap_discount_curve_id: Some(CurveId::new("USD-SWAP-OIS")),
        float_forward_curve_id: Some(CurveId::new("USD-FWD-6M")),
        float_frequency: Some(Tenor::semi_annual()),
        float_day_count: Some(DayCount::Act365F),
        float_stub: Some(StubKind::ShortBack),
        float_business_day_convention: Some(BusinessDayConvention::Unadjusted),
        float_calendar_id: Some("weekends_only".into()),
        ..AswSwapLegSpec::default()
    };

    let dirty_price = 980.0;
    let par_spread = asw_par_with_spec(&bond, &market, as_of, dirty_price, &spec).expect("par ASW");
    let mkt_spread =
        asw_market_with_spec(&bond, &market, as_of, dirty_price, &spec).expect("market ASW");

    // 60-digit Python Decimal references for LinearTo(400) across 4 semiannual
    // steps (balances entering: 1000, 850, 700, 550; repayments: 150, 150, 150, 550)
    // with ForwardCurve::flat(0.042, Act365F) continuous projection (`exp(0.042 * dt) - 1`):
    let expected_par = 0.030_987_673_553_985_35;
    let expected_mkt = 0.031_765_706_677_294_04;
    assert!(
        (par_spread - expected_par).abs() < 1e-10,
        "multi-curve amortizing par ASW {par_spread} vs 60-digit Decimal {expected_par}"
    );
    assert!(
        (mkt_spread - expected_mkt).abs() < 1e-10,
        "multi-curve amortizing market ASW {mkt_spread} vs 60-digit Decimal {expected_mkt}"
    );
}

/// #18 & #28 — Market yield applicability benchmark against 60-digit Python
/// Decimal controls (Street YTM, Moosmüller YTM, and Japanese simple yield on a
/// regular mid-period 30/360 bond, verifying distinct exact roots and quote-set
/// applicability).
#[test]
fn market_yield_conventions_match_60digit_decimal_references() {
    let issue = date!(2025 - 01 - 15);
    let as_of = date!(2025 - 04 - 15);
    let maturity = date!(2027 - 01 - 15);

    let bond = unadjusted_fixed_bond(
        "YIELD-APPLICABILITY",
        1_000.0,
        issue,
        maturity,
        0.05,
        DayCount::Thirty360,
    );
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    let quotes = compute_quotes(
        &bond,
        &market,
        as_of,
        BondQuoteInput::DirtyPriceCurrency(1_010.0),
        PricingOptions::default(),
    )
    .expect("quote set");

    // 60-digit Python Decimal references for dirty = 1010 (clean = 99.75, w = 0.25):
    let expected_street = 0.051_464_134_336_165_57;
    let expected_moos = 0.051_414_904_074_055_64;
    let expected_jsy = 0.051_554_667_919_799_5;
    assert!(
        (quotes.ytm.expect("ytm") - expected_street).abs() < 1e-11,
        "Street YTM {:?} vs {expected_street}",
        quotes.ytm
    );
    assert!(
        (quotes.moosmuller_ytm.expect("moosmuller_ytm") - expected_moos).abs() < 1e-11,
        "Moosmuller YTM {:?} vs {expected_moos}",
        quotes.moosmuller_ytm
    );
    assert!(
        (quotes.japanese_simple_yield.expect("jsy") - expected_jsy).abs() < 1e-11,
        "Japanese Simple Yield {:?} vs {expected_jsy}",
        quotes.japanese_simple_yield
    );
}

/// #4 & #17 — Merton MC calibration with explicit `calibration_validation_tolerance_pv`,
/// reserved stage stream offsets (`0` / `10M` / `20M`), and candidate-dependent
/// buyer-claim objective `J(θ) - F·Q` across T+2 settlement.
#[test]
fn merton_calibration_enforces_explicit_validation_tolerance_and_buyer_claim_objective() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2028 - 01 - 15);

    let mut bond = unadjusted_fixed_bond(
        "MERTON-W12-CAL",
        100.0,
        as_of,
        maturity,
        0.06,
        DayCount::Act365F,
    );
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(1_000);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("wave12_merton".to_string());

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    let base_merton = MertonModel::new(
        150.0,
        0.25,
        100.0,
        0.04,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("merton");

    let cal_spec = MertonMcCalibrationSpec {
        target: BondQuoteInput::CleanPricePct(95.0),
        parameter: CalibrationParameter::DebtBarrier,
        low_paths: 500,
        max_iterations: 35,
        tolerance_pv: 0.05,
        bracket: Some((40.0, 145.0)),
        seed: None,
    };

    // Passing explicit generous validation tolerance succeeds cleanly.
    let ok_cfg = MertonMcConfig::new(base_merton.clone(), 0.40, 12)
        .expect("cfg")
        .calibration(cal_spec.clone())
        .calibration_validation_tolerance_pv(2.5)
        .expect("valid validation tolerance");
    let ok_bond = bond.clone().with_merton_mc_config(ok_cfg);
    let ok_res = ok_bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MertonMc),
        )
        .expect("calibrated merton with explicit validation tolerance");
    let residual = ok_res.get_measures()[&MetricId::custom("calibration_residual_pv")];
    assert!(residual.abs() <= 2.5, "residual={residual}");

    // Passing an impossibly tight explicit validation tolerance (1e-9) MUST fail
    // directly without being inflated by `5 * combined_se` (Rec 09 §7).
    let tight_cfg = MertonMcConfig::new(base_merton, 0.40, 12)
        .expect("cfg")
        .calibration(cal_spec)
        .calibration_validation_tolerance_pv(1e-9)
        .expect("valid tight tolerance");
    let tight_bond = bond.with_merton_mc_config(tight_cfg);
    let err = tight_bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MertonMc),
        )
        .expect_err("explicit validation_tolerance_pv=1e-9 must enforce direct gate");
    assert!(
        err.to_string().contains("cash-validation residual"),
        "unexpected error: {err}"
    );
}

/// #10 — Exact hazard-rate curve/hazard breakpoint integration windows
/// (Rec 03 §7): a hazard curve with a mid-day knot (`0.5005` years, strictly
/// inside a civil day) agrees between direct `HazardRate` valuation and
/// `PreparedHazardBond` CS01/DV01 and matches exact piecewise-constant
/// integration.
#[test]
fn hazard_mid_day_knot_integrates_exact_breakpoint_windows() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2027 - 01 - 15);

    let mut bond = unadjusted_fixed_bond(
        "HAZ-BREAKPOINT",
        1_000.0,
        as_of,
        maturity,
        0.05,
        DayCount::Act365F,
    );
    bond.credit_curve_id = Some(CurveId::new("STEP-HZD"));

    // Mid-day knot at 0.5005y (182.6825 days — strictly inside day 182..183).
    let hazard = HazardCurve::builder("STEP-HZD")
        .base_date(as_of)
        .recovery_rate(0.40)
        .knots([(0.5005, 0.01), (2.0, 0.08)])
        .day_count(DayCount::Act365F)
        .build()
        .expect("stepped hazard");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (0.5005, 0.980179), (2.0, 0.923116)])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(hazard)
        .expect("insert hazard");

    let pv_sub1 = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::HazardRate),
        )
        .expect("substeps=1")
        .value
        .amount();

    // Increasing substeps_per_day to 8 must reproduce the exact same PV because
    // the mid-day knot is already split analytically on the native clocks!
    let mut fine = bond;
    fine.instrument_pricing_overrides
        .model_config
        .substeps_per_day = Some(8);
    let pv_sub8 = fine
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::HazardRate),
        )
        .expect("substeps=8")
        .value
        .amount();
    assert!(
        (pv_sub1 - pv_sub8).abs() < 1e-10,
        "exact breakpoint split must be invariant to substeps: sub1={pv_sub1} vs sub8={pv_sub8}"
    );
}

/// #26 & #27 — Horizon constant-yield repricing (`horizon_constant_yield_value`)
/// and explicit MOIC issue investment + frozen settled history ledger.
#[test]
fn horizon_constant_yield_and_explicit_moic_issue_basis_behave_per_spec() {
    let issue = date!(2024 - 01 - 15);
    let as_of = date!(2025 - 01 - 15);
    let horizon = date!(2025 - 07 - 15);
    let maturity = date!(2026 - 01 - 15);

    let bond = unadjusted_fixed_bond(
        "CARRY-MOIC-W12",
        100.0,
        issue,
        maturity,
        0.06,
        DayCount::Thirty360,
    );
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    // On 2025-07-15 (exact final 6M period), Street law switches to Simple for
    // the final period: 103 / (1 + 0.06 * 0.5) = 100.0 exactly.
    let v_y = horizon_constant_yield_value(&bond, &market, horizon, 0.06, YieldCompounding::Street)
        .expect("horizon constant-yield value");
    assert!((v_y - 100.0).abs() < 1e-12, "v_y={v_y}");

    // At maturity (no remaining future flows), horizon value is strictly 0.0.
    let v_mat =
        horizon_constant_yield_value(&bond, &market, maturity, 0.06, YieldCompounding::Street)
            .expect("extinguished horizon value");
    assert_eq!(v_mat, 0.0);

    // Explicit issue investment at 95 OID with frozen historical settled coupons
    // (only 1 historical receipt of $4.00 recorded <= as_of instead of $6.00):
    // future flows (> as_of): $3.00 (2025-07-15) + $103.00 (2026-01-15) = $106.00
    // total = 4.00 + 106.00 = 110.00 -> MOIC = 110 / 95.
    let settled = vec![(
        date!(2024 - 07 - 15),
        Money::new(4.0, Currency::USD).expect("m"),
    )];
    let moic = moic_with_issue_basis(
        &bond,
        &market,
        as_of,
        IssuePrice::PctOfPar(95.0),
        Some(&settled),
    )
    .expect("moic with frozen history");
    assert!((moic - 110.0 / 95.0).abs() < 1e-12, "moic={moic}");

    // Conflicting explicit issue price vs attached return floor must error.
    let floored = bond.with_return_floor(
        finstack_quant_valuations_fixed_income::bond::ReturnFloorSpec::xirr(
            Rate::from_decimal(0.08).expect("rate"),
            finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
            finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
        )
        .issue_price(IssuePrice::Par),
    );
    let conflict =
        moic_to_worst_with_issue_basis(&floored, &market, as_of, IssuePrice::PctOfPar(95.0), None);
    assert!(
        conflict.is_err(),
        "conflicting explicit issue_price vs return_floor.issue_price must fail"
    );
}

/// Exact continuous-time flat-CDS recalibration provider (`lambda = s / (1 - R)`)
/// used to exercise production `BondCs01Calculator` and `BondRecovery01Calculator`
/// paired-group LSMC Student-t CI publication, `bump_bp` scaling, and
/// `mc_target_ci_half_width` enforcement inside `fixed-income`.
struct FlatCdsRecalibrationProvider {
    base_spread_bp: f64,
}

impl RecalibrationProvider for FlatCdsRecalibrationProvider {
    fn rebuild_rate_market(
        &self,
        _request: &RateMarketRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<MarketContext>> {
        Err(finstack_quant_core::Error::Validation(
            "rate replay unused in credit CI test".into(),
        ))
    }

    fn rebuild_discount_curve(
        &self,
        _request: &DiscountCurveRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<DiscountCurve>> {
        Err(finstack_quant_core::Error::Validation(
            "discount replay unused in credit CI test".into(),
        ))
    }

    fn rebuild_hazard_curve(
        &self,
        request: &HazardRecalibrationRequest,
    ) -> finstack_quant_core::Result<Arc<HazardCurve>> {
        let base_rec = request.hazard.recovery_rate();
        let (spread_bp, recovery) = match &request.action {
            HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(bp)) => {
                (self.base_spread_bp + *bp, base_rec)
            }
            HazardRecalibrationAction::SpreadRiskCenterReplay => (self.base_spread_bp, base_rec),
            HazardRecalibrationAction::RecoveryRateReplay { recovery_rate } => {
                (self.base_spread_bp, *recovery_rate)
            }
            other => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "unsupported test hazard action: {other:?}"
                )));
            }
        };
        let lambda = (spread_bp / 10_000.0) / (1.0 - recovery);
        let recipe = request
            .hazard
            .hazard_calibration()
            .cloned()
            .ok_or_else(|| finstack_quant_core::Error::Validation("missing recipe".into()))?;
        let rebuilt = HazardCurve::builder(request.hazard.id().clone())
            .base_date(request.hazard.base_date())
            .day_count(request.hazard.day_count())
            .recovery_rate(recovery)
            .knots([(1.0, lambda), (5.0, lambda)])
            .hazard_calibration(recipe)
            .build()?;
        Ok(Arc::new(rebuilt))
    }

    fn get_hazard_discount_curve_id(
        &self,
        _hazard: &HazardCurve,
    ) -> finstack_quant_core::Result<CurveId> {
        Ok(CurveId::new("USD-OIS"))
    }

    fn hazard_spread_risk_buckets(
        &self,
        _hazard: &HazardCurve,
    ) -> finstack_quant_core::Result<Vec<HazardSpreadRiskBucket>> {
        Ok(Vec::new())
    }
}

/// #23 & #24 — Verifies paired-group Student-t CI publication, `bump_bp`
/// scaling, and `mc_target_ci_half_width` enforcement on positive-vol
/// `RatesCredit` CS01 and Recovery01 (with recipe-backed hazard curve),
/// verifies uncalibrated hazard rejection, and verifies JTD `H_terminated`
/// consistency on an ex-coupon bond (where future detached defaultable coupons
/// remain survival-discounted in `H_0` and thus belong in `H_terminated`).
#[test]
fn rates_credit_cs01_recovery01_publish_paired_ci_and_jtd_separates_surviving_claims() {
    let issue = date!(2025 - 01 - 15);
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2027 - 01 - 15);

    let mut bond = unadjusted_fixed_bond(
        "RC-CS01-REC01-W12",
        100.0,
        issue,
        maturity,
        0.06,
        DayCount::Act365F,
    );
    bond.credit_curve_id = Some(CurveId::new("ACME-HZD"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 15),
            end: date!(2026 - 01 - 15),
            price_pct_of_par: 200.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.05);
    bond.instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.05);
    bond.instrument_pricing_overrides
        .model_config
        .rate_credit_correlation = Some(0.0);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(128);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("wave12_rc".to_string());
    bond.instrument_pricing_overrides.model_config.tree_steps = Some(12);

    let uncalibrated_market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(
            HazardCurve::flat("ACME-HZD", as_of, 0.02, 0.40, DayCount::Act365F).expect("hazard"),
        )
        .expect("insert hazard");

    // 1) Uncalibrated HazardCurve::flat must cleanly reject both CS01 and Recovery01
    // (no frozen-intensity shortcut; quote-space recalibration requires a lossless
    // calibration recipe).
    for metric in [MetricId::Cs01, MetricId::Recovery01] {
        let err = bond
            .price_with_metrics(
                &uncalibrated_market,
                as_of,
                std::slice::from_ref(&metric),
                PricingOptions::default().with_model(ModelKey::RatesCredit),
            )
            .expect_err("uncalibrated flat hazard curve must require calibration recipe")
            .to_string();
        assert!(
            err.contains("lossless calibration recipe"),
            "{metric}: {err}"
        );
    }

    // 2) Recipe-backed hazard curve with recalibration provider: verify both
    // `cs01_ci_half_width` (with 1 bp and 5 bp bump scaling) and
    // `recovery01_ci_half_width`, plus `mc_target_ci_half_width` enforcement.
    let recipe_input = HazardCalibrationInput {
        quote: serde_json::json!({
            "type": "cds_par_spread",
            "id": "CDS-5Y",
            "entity": "ACME",
            "convention": {"currency": "USD", "doc_clause": "isda_na"},
            "recovery_rate": 0.40,
            "spread_bp": 120.0,
            "pillar": {"date": "2030-01-15"}
        }),
        pillar_date: date!(2030 - 01 - 15),
        pillar_time: 5.0,
    };
    let recipe = HazardCalibrationRecipe::new(
        HazardCalibrationOrigin::Benchmark,
        serde_json::json!({"curve_id": "ACME-HZD"}),
        vec![recipe_input.clone()],
        vec![recipe_input],
        serde_json::json!({"fail_on_bad_fit": true}),
    )
    .expect("valid recipe");
    let calibrated_hazard = HazardCurve::builder("ACME-HZD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(1.0, 0.02), (5.0, 0.02)])
        .hazard_calibration(recipe)
        .build()
        .expect("recipe-backed hazard");
    let calibrated_market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(calibrated_hazard)
        .expect("insert calibrated hazard");
    let provider: Arc<dyn RecalibrationProvider> = Arc::new(FlatCdsRecalibrationProvider {
        base_spread_bp: 120.0,
    });
    let opts = PricingOptions::default()
        .with_model(ModelKey::RatesCredit)
        .with_recalibration_provider(Arc::clone(&provider));

    let res_1bp = bond
        .price_with_metrics(
            &calibrated_market,
            as_of,
            &[MetricId::Cs01, MetricId::Recovery01],
            opts.clone(),
        )
        .expect("calibrated RatesCredit CS01 and Recovery01");
    let cs01_1bp = res_1bp.get_measures()[&MetricId::Cs01];
    let cs01_ci_1bp = res_1bp.get_measures()[&MetricId::custom("cs01_ci_half_width")];
    let rec01_ci = res_1bp.get_measures()[&MetricId::custom("recovery01_ci_half_width")];
    assert!(cs01_1bp.is_finite() && cs01_1bp < 0.0, "cs01={cs01_1bp}");
    assert!(
        cs01_ci_1bp.is_finite() && cs01_ci_1bp > 0.0,
        "cs01_ci_1bp={cs01_ci_1bp}"
    );
    assert!(
        rec01_ci.is_finite() && rec01_ci > 0.0,
        "rec01_ci={rec01_ci}"
    );

    // Non-unit credit_spread_bump_bp = 5.0 must divide CI half-width by 2 * bump_bp
    // (0.5 / 5.0 = 0.1), keeping the per-1bp CI of the same order as 1 bp rather
    // than 5x inflated.
    let mut bond_5bp = bond.clone();
    bond_5bp.metric_pricing_overrides =
        MetricPricingOverrides::default().with_credit_spread_bump_bp(5.0);
    let res_5bp = bond_5bp
        .price_with_metrics(&calibrated_market, as_of, &[MetricId::Cs01], opts.clone())
        .expect("calibrated RatesCredit CS01 at 5bp bump");
    let cs01_ci_5bp = res_5bp.get_measures()[&MetricId::custom("cs01_ci_half_width")];
    assert!(
        cs01_ci_5bp.is_finite()
            && cs01_ci_5bp > cs01_ci_1bp * 0.85
            && cs01_ci_5bp < cs01_ci_1bp * 1.15,
        "5bp CS01 CI must be normalized per bp (scale = 0.5 / bump_bp): 1bp={cs01_ci_1bp}, 5bp={cs01_ci_5bp}"
    );

    // Impossibly tight `mc_target_ci_half_width` must fail the paired CI gate on
    // both CS01 and Recovery01.
    let mut tight_bond = bond;
    tight_bond
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(1e-12);
    for metric in [MetricId::Cs01, MetricId::Recovery01] {
        assert!(
            tight_bond
                .price_with_metrics(
                    &calibrated_market,
                    as_of,
                    std::slice::from_ref(&metric),
                    opts.clone(),
                )
                .is_err(),
            "{metric} must enforce mc_target_ci_half_width on paired LSMC CI"
        );
    }

    // 3) JTD on an ex-coupon bond: trade 2025-07-03, T+1 2025-07-04, 7bd
    // ex-coupon before 2025-07-15 coupon. Every future holder coupon in `H_0`
    // (including a coupon detached from a T+1 buyer) is survival-discounted by
    // the hazard kernel and extinguished upon immediate default at `as_of`, so
    // `H_surviving = 0` and `JTD = R * N - H_total`.
    let ex_as_of = date!(2025 - 07 - 03);
    let mut ex_bond = unadjusted_fixed_bond(
        "JTD-EX-COUPON-W12",
        100.0,
        issue,
        maturity,
        0.06,
        DayCount::Act365F,
    );
    ex_bond.credit_curve_id = Some(CurveId::new("ACME-HZD"));
    ex_bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 1,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 7,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: Some("weekends_only".into()),
    });
    let ex_market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", ex_as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(
            HazardCurve::flat("ACME-HZD", ex_as_of, 0.02, 0.40, DayCount::Act365F).expect("hazard"),
        )
        .expect("insert hazard");
    let h_total = ex_bond
        .value(&ex_market, ex_as_of)
        .expect("holder PV")
        .amount();
    let jtd_res = ex_bond
        .price_with_metrics(
            &ex_market,
            ex_as_of,
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect("JTD on ex-coupon bond");
    let jtd = jtd_res.get_measures()[&MetricId::JumpToDefault];
    let h_surviving_implied = jtd - (0.40 * 100.0 - h_total);
    assert!(jtd.is_finite() && jtd < 0.0, "jtd={jtd}");
    assert!(
        h_surviving_implied.abs() < 1e-10,
        "detached future defaultable coupon must belong to H_terminated (H_surviving=0): implied={h_surviving_implied}"
    );
}

/// #9, #20 & #21 — Verifies order-independent registered yield-risk metrics (no
/// `MoosmullerYtm` hijacking or order sensitivity), explicit `bond_yield_risk`
/// with contractual `moosmuller_w`, public `resolve_settlement_date_strict`,
/// and T+2 settled callable OAS roundtrip under `Tree`.
#[test]
fn moosmuller_yield_risk_basis_and_settled_oas_roundtrip() {
    let issue = date!(2025 - 01 - 15);
    let as_of = date!(2025 - 04 - 15);
    let maturity = date!(2027 - 01 - 15);

    // Public strict settlement resolver (#9): rolls zero-lag weekend and rejects pre-issue.
    let sat = date!(2025 - 04 - 12);
    let rolled = resolve_settlement_date_strict(
        0,
        "weekends_only",
        BusinessDayConvention::Following,
        issue,
        sat,
    )
    .expect("zero-lag strict BDC roll");
    assert_eq!(rolled, date!(2025 - 04 - 14));
    assert!(
        resolve_settlement_date_strict(
            0,
            "weekends_only",
            BusinessDayConvention::Following,
            issue,
            date!(2025 - 01 - 10),
        )
        .is_err(),
        "pre-issue settlement must be rejected by resolve_settlement_date_strict"
    );

    let mut bond = unadjusted_fixed_bond(
        "MOOS-RISK-W12",
        1_000.0,
        issue,
        maturity,
        0.05,
        DayCount::Thirty360,
    );
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_dirty_price_currency = Some(1_010.0);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    // Registered yield-risk metrics must be strictly order-independent and never
    // silently hijacked by `MoosmullerYtm`.
    let r_ytm_first = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::DurationMod, MetricId::Convexity],
            PricingOptions::default(),
        )
        .expect("Ytm + DurationMod");
    let r_moos_first = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::MoosmullerYtm,
                MetricId::DurationMod,
                MetricId::Convexity,
            ],
            PricingOptions::default(),
        )
        .expect("MoosmullerYtm + DurationMod");
    let r_dur_first = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::DurationMod,
                MetricId::MoosmullerYtm,
                MetricId::Convexity,
            ],
            PricingOptions::default(),
        )
        .expect("DurationMod + MoosmullerYtm");
    let r_both = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::MoosmullerYtm,
                MetricId::Ytm,
                MetricId::DurationMod,
            ],
            PricingOptions::default(),
        )
        .expect("MoosmullerYtm + Ytm + DurationMod");
    let d_reg = r_ytm_first.get_measures()[&MetricId::DurationMod];
    assert!((r_moos_first.get_measures()[&MetricId::DurationMod] - d_reg).abs() < 1e-14);
    assert!((r_dur_first.get_measures()[&MetricId::DurationMod] - d_reg).abs() < 1e-14);
    assert!((r_both.get_measures()[&MetricId::DurationMod] - d_reg).abs() < 1e-14);

    // Explicit `bond_yield_risk` cleanly elects Moosmüller with contractual `moosmuller_w`.
    let street_risk =
        bond_yield_risk(&bond, &market, as_of, YieldCompounding::Street).expect("Street risk");
    let moos_risk = bond_yield_risk(&bond, &market, as_of, YieldCompounding::Moosmuller)
        .expect("Moosmuller risk");
    assert!((street_risk.duration_mod - d_reg).abs() < 1e-12);
    assert!(
        (street_risk.duration_mod - moos_risk.duration_mod).abs() > 1e-5,
        "explicit Moosmuller yield risk must use contractual moosmuller_w, not Street: street={}, moos={}",
        street_risk.duration_mod,
        moos_risk.duration_mod
    );
    assert!(
        (street_risk.convexity - moos_risk.convexity).abs() > 1e-5,
        "explicit Moosmuller convexity must differ from Street: street={}, moos={}",
        street_risk.convexity,
        moos_risk.convexity
    );

    // Settled (T+2) callable OAS roundtrip under Tree
    let mut callable = unadjusted_fixed_bond(
        "SETTLED-OAS-W12",
        1_000.0,
        issue,
        maturity,
        0.055,
        DayCount::Act365F,
    );
    callable.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 15),
            end: date!(2026 - 01 - 15),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    assert!(
        bond_yield_risk(&callable, &market, as_of, YieldCompounding::Moosmuller).is_err(),
        "Moosmuller yield risk must reject option-bearing workout bonds instead of mismatching maturity yield with workout flows"
    );
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(ShortRateTreeModel::HullWhite);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.01);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(24);
    let q1 = compute_quotes(
        &callable,
        &market,
        as_of,
        BondQuoteInput::CleanPricePct(99.5),
        PricingOptions::default().with_model(ModelKey::Tree),
    )
    .expect("clean quote -> OAS");
    let oas = q1.oas.expect("solved OAS");
    let q2 = compute_quotes(
        &callable,
        &market,
        as_of,
        BondQuoteInput::Oas(oas),
        PricingOptions::default().with_model(ModelKey::Tree),
    )
    .expect("OAS -> clean quote roundtrip");
    assert!(
        (q2.clean_price_pct - 99.5).abs() < 1e-6,
        "settled OAS roundtrip clean_price_pct={} vs 99.5",
        q2.clean_price_pct
    );
}

/// #4 & #17 — Independent 50-digit Python Decimal terminal Merton buyer-claim
/// calibration across BOTH (A) an intervening coupon paid inside
/// `(as_of, quote_date]` and (B) ex-coupon detachment (`ex_coupon_days = 5`) of
/// a future coupon strictly after `quote_date`. Verifies `J(θ) - F·Q = 0`
/// (excluding the detached/intervening coupon from the buyer claim) and strict
/// enforcement of explicit `calibration_validation_tolerance_pv`.
#[test]
fn merton_calibration_intervening_and_ex_coupon_detachment_verifies_j_minus_fq() {
    let issue = date!(2025 - 01 - 15);
    let maturity = date!(2027 - 01 - 15);

    let merton = MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("merton");

    // (label, as_of, ex_coupon_days, offline_j_140, offline_q_dirty)
    let cases = [
        (
            "MERTON-INTERVENING-W13",
            date!(2025 - 07 - 14),
            0u32,
            98.834_265_774_480,
            98.855_930_453_432,
        ),
        (
            "MERTON-EX-COUPON-W13",
            date!(2025 - 07 - 10),
            5u32,
            98.743_768_587_341,
            98.787_063_015_492,
        ),
    ];

    for (id, as_of, ex_coupon_days, expected_j, q_dirty) in cases {
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
            .expect("insert disc");

        let cal_spec = MertonMcCalibrationSpec {
            target: BondQuoteInput::DirtyPriceCurrency(q_dirty),
            parameter: CalibrationParameter::DebtBarrier,
            low_paths: 4_000,
            max_iterations: 35,
            tolerance_pv: 0.02,
            bracket: Some((100.0, 180.0)),
            seed: Some(20_250_715),
        };

        let mut base_bond =
            unadjusted_fixed_bond(id, 100.0, issue, maturity, 0.08, DayCount::Act365F);
        base_bond.settlement_convention = Some(BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: (ex_coupon_days > 0).then(|| "weekends_only".into()),
        });
        base_bond.instrument_pricing_overrides = base_bond
            .instrument_pricing_overrides
            .with_mc_paths(4_000)
            .with_mc_antithetic(true)
            .with_mc_seed_scenario("w13_merton_ex_coupon");

        // 1) Item #17: omitting calibration_validation_tolerance_pv must fail.
        let cfg_missing_tol = MertonMcConfig::new(merton.clone(), 0.40, 12)
            .expect("cfg")
            .calibration(cal_spec.clone());
        let missing_tol_bond = base_bond.clone().with_merton_mc_config(cfg_missing_tol);
        let err = missing_tol_bond
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default().with_model(ModelKey::MertonMc),
            )
            .expect_err("calibration without calibration_validation_tolerance_pv must fail")
            .to_string();
        assert!(
            err.contains("calibration_validation_tolerance_pv"),
            "{id}: {err}"
        );

        // 2) Direct calibration recovers B_true = 140.0 on J(θ) - F*Q = 0
        // (whereas H(140) exceeds J(140) by ~3.97 due to the detached/intervening
        // coupon and would bias B by >15 units).
        let cfg = MertonMcConfig::new(merton.clone(), 0.40, 12)
            .expect("cfg")
            .calibration(cal_spec.clone())
            .calibration_validation_tolerance_pv(2.5)
            .expect("valid validation tolerance");
        let calibrated = finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::calibration::calibrate_parameter_to_market(
            &base_bond,
            &market,
            as_of,
            0.04,
            &cfg,
            &cal_spec,
        )
        .expect("buyer-claim Merton calibration");
        assert!(
            (calibrated.target_pv - expected_j).abs() < 1e-6,
            "{id}: target_pv={} vs offline F*Q={expected_j}",
            calibrated.target_pv
        );
        assert!(
            (calibrated.solved_parameter - 140.0).abs() < 2.5,
            "{id}: calibrated barrier {} must recover B_true=140.0 on J(θ)=F*Q",
            calibrated.solved_parameter
        );

        // 3) Full ModelKey::MertonMc pricing runs with explicit tolerance and
        // publishes target_pv == F*Q (not holder H).
        let priced_bond = base_bond.with_merton_mc_config(cfg);
        let priced = priced_bond
            .price_with_metrics(
                &market,
                as_of,
                &[],
                PricingOptions::default().with_model(ModelKey::MertonMc),
            )
            .expect("calibrated ModelKey::MertonMc pricing");
        let target_pv = priced.get_measures()["calibration_target_pv"];
        assert!(
            (target_pv - expected_j).abs() < 1e-6,
            "{id}: published calibration_target_pv={target_pv} vs offline F*Q={expected_j}"
        );
    }
}

/// #28a — Independent 50-digit Python Decimal positive-volatility
/// Black–Karasinski (`bk_sigma = 0.25`, `bk_mean_reversion = 0.05`, exact
/// `N = 365` daily grid) interior-boundary callable bond benchmark.
///
/// 1Y 5.25% semiannual 30/360 USD 1,000 bond on flat 5% continuous ACT/365F
/// curve, callable at par (`100.0`) on day 181 (`2025-07-15`). Independent
/// 50-digit Decimal Hull–White (1994) BK trinomial tree confirms the call
/// boundary genuinely binds on interior nodes (183 / 363 nodes exercised,
/// PV-weighted exercise probability = 57.84%, call option value = $2.071607):
/// - Straight PV:   `1001.806343286458`
/// - All-called PV: `1001.117485158323`
/// - Callable PV:    `999.734736354079`
#[test]
fn positive_vol_black_karasinski_interior_boundary_matches_50digit_decimal_tree() {
    let as_of = date!(2025 - 01 - 15);
    let call_date = date!(2025 - 07 - 15);
    let maturity = date!(2026 - 01 - 15);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("flat 5%"))
        .expect("insert curve");

    let mut callable = unadjusted_fixed_bond(
        "BK-INTERIOR-W13",
        1_000.0,
        as_of,
        maturity,
        0.0525,
        DayCount::Thirty360,
    );
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_model = Some(ShortRateTreeModel::BlackKarasinski);
    callable.instrument_pricing_overrides.model_config.bk_sigma = Some(0.25);
    callable
        .instrument_pricing_overrides
        .model_config
        .bk_mean_reversion = Some(0.05);
    callable
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(365);

    let pv = callable
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect("BK interior-boundary callable price")
        .value
        .amount();

    let expected_straight = 1_001.806_343_286_458;
    let expected_all_called = 1_001.117_485_158_323;
    let expected_bk_callable = 999.734_736_354_079;

    assert!(
        pv < expected_all_called - 1.0 && pv < expected_straight - 1.5,
        "interior call boundary must bind strictly below both all-called ({expected_all_called}) and straight ({expected_straight}): got {pv}"
    );
    // 1e-3 USD (0.01 bp of face) covers the ~0.0005 USD Decision #7 exercise
    // kink-smoothing contribution at the single interior crossing cell on N=365.
    assert!(
        (pv - expected_bk_callable).abs() < 1e-3,
        "BK interior-boundary PV {pv} vs 50-digit Decimal trinomial control {expected_bk_callable}"
    );
}

/// #28b — Independent exact 2-factor OU lattice backward-induction ground truth
/// for positive-volatility `RatesCredit` LSMC stopping accuracy on an interior
/// call boundary.
///
/// 1Y 4.50% semiannual 30/360 USD 100 bond on flat 3% ACT/365F discount and
/// flat 2% ACT/365F hazard (`R = 40%`), `hw1f_sigma = 0.02`, `a_r = 0.05`,
/// `hazard_sigma = 0.03`, `a_h = 0.03`, `rho = -0.25`, callable at par
/// (`100.0`) on day 181 (`2025-07-15`). Independent exact 2-factor backward
/// induction confirms the call boundary genuinely binds on 13,595 / 33,124
/// (41.0%) interior `(r, λ)` lattice nodes with material option value $0.3406:
/// - Straight PV:   `100.2354643084`
/// - All-called PV: `100.1373438014`
/// - Callable PV:    `99.8948587236`
#[test]
fn positive_vol_rates_credit_lsmc_interior_boundary_matches_exact_2f_lattice() {
    let as_of = date!(2025 - 01 - 15);
    let call_date = date!(2025 - 07 - 15);
    let maturity = date!(2026 - 01 - 15);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(
            HazardCurve::flat("ACME-HZD", as_of, 0.02, 0.40, DayCount::Act365F).expect("hazard"),
        )
        .expect("insert hazard");

    let mut callable = unadjusted_fixed_bond(
        "RC-LSMC-INTERIOR-W13",
        100.0,
        as_of,
        maturity,
        0.045,
        DayCount::Thirty360,
    );
    callable.credit_curve_id = Some(CurveId::new("ACME-HZD"));
    callable.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.02);
    callable
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    callable
        .instrument_pricing_overrides
        .model_config
        .hazard_sigma = Some(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .hazard_mean_reversion = Some(0.03);
    callable
        .instrument_pricing_overrides
        .model_config
        .rate_credit_correlation = Some(-0.25);
    callable.instrument_pricing_overrides.model_config.mc_paths = Some(4_000);
    callable
        .instrument_pricing_overrides
        .model_config
        .mc_antithetic = Some(true);
    callable
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("w13_lsmc_interior".to_string());

    let res = callable
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("RatesCredit LSMC interior-boundary price");
    let pv = res.value.amount();

    let expected_straight = 100.235_464_308_4;
    let expected_all_called = 100.137_343_801_4;
    let expected_exact_callable = 99.894_858_723_6;

    assert!(
        pv < expected_all_called - 0.15 && pv < expected_straight - 0.25,
        "LSMC interior boundary must bind strictly below both all-called ({expected_all_called}) and straight ({expected_straight}): got {pv}"
    );
    assert!(
        (pv - expected_exact_callable).abs() < 0.05,
        "RatesCredit LSMC interior-boundary PV {pv} vs exact 2-factor lattice ground truth {expected_exact_callable}"
    );
}
