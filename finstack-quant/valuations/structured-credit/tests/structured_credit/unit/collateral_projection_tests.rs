//! Collateral projections against hand-checkable schedules: lifetime default
//! targets deliver their stated amount for every payment frequency and pool
//! form, severity vectors reach pools of real instruments, curve months
//! follow the payment schedule, and floating rows project their index over
//! its own value dates.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, DefaultModelSpec, PrepaymentModelSpec, RateSpec, RecoveryModelSpec,
};
use finstack_quant_core::dates::{Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetType, CallAssumption, DelinquencyModel, InstrumentCollateral, OasConfig,
    PeriodDiagnostics, PoolAsset, RepLine, StructuredCredit, tranche_metrics, tranche_oas,
};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

use super::instrument_pool_tests::{DealSpec, deal_with, fixed_revolver, usd};

const CLOSE: Date = date!(2024 - 01 - 15);
const MATURITY: Date = date!(2029 - 01 - 15);

/// Quarterly CLO of one 100M 7% five-year bond, A 90M / E 10M.
fn bond_deal(bond: Bond) -> StructuredCredit {
    let mut deal = deal_with(DealSpec {
        collateral: InstrumentCollateral {
            bonds: vec![bond],
            ..Default::default()
        },
        reserve: 0.0,
        reserve_target: None,
        closing: CLOSE,
        maturity: MATURITY,
        senior: 90_000_000.0,
        senior_coupon: 0.04,
        equity: 10_000_000.0,
    });
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    deal.pool.original_balance = Some(usd(100_000_000.0));
    deal
}

fn bullet() -> Bond {
    {
        let __issue = CLOSE;
        let __maturity = MATURITY;
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.07).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::None,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("B1".into())
                .notional(usd(100_000_000.0))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond")
}

/// The same capital structure over one 100M representative line.
fn line_deal(closing: Date, first_payment: Date, maturity: Date, months: u32) -> StructuredCredit {
    let mut deal = bond_deal(bullet());
    deal.pool.instruments = None;
    deal.pool.rep_lines = Some(vec![RepLine::new(
        "L",
        usd(100_000_000.0),
        0.07,
        maturity,
        DayCount::Thirty360,
        AssetType::FirstLienLoan {},
    )]);
    deal.closing_date = closing;
    deal.first_payment_date = first_payment;
    deal.maturity = maturity;
    for tranche in &mut deal.tranches.tranches {
        tranche.maturity = maturity;
    }
    deal.frequency = Tenor::new(months, finstack_quant_core::dates::TenorUnit::Months)
        .expect("payment frequency");
    deal
}

fn discount_market(base: Date) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount("USD-OIS", base, 0.03, DayCount::Act360))
        .expect("insert market curve")
}

fn periods(deal: &StructuredCredit, as_of: Date) -> Vec<PeriodDiagnostics> {
    deal.run_simulation(&discount_market(as_of), as_of)
        .expect("simulation")
        .diagnostics
        .periods
}

fn total_defaults(periods: &[PeriodDiagnostics]) -> f64 {
    periods.iter().map(|p| p.defaults.amount()).sum()
}

fn assert_amount(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{what}: {actual} vs {expected}"
    );
}

/// 10% of a 100M pool defaults over five equal years: 500,000 every quarter
/// and 10,000,000 in all, whatever else shrinks the pool. The net-loss curve
/// states the same defaults as 0.1% a month at 60% severity.
#[test]
fn instrument_pools_deliver_lifetime_default_targets_at_any_prepayment_speed() {
    let net_loss_pct: Vec<f64> = (1..=60_u8).map(|month| f64::from(month) / 10.0).collect();
    for default_spec in [
        DefaultModelSpec::timing(0.10, vec![20.0; 5]).expect("valid model"),
        DefaultModelSpec::cumulative_loss(net_loss_pct, 0.6).expect("valid model"),
    ] {
        for cpr in [0.0, 0.20] {
            let mut deal = bond_deal(bullet());
            deal.credit_model.default_spec = default_spec.clone();
            deal.credit_model.prepayment_spec =
                PrepaymentModelSpec::constant_cpr(cpr).expect("valid model");
            let periods = periods(&deal, CLOSE);
            assert_eq!(periods.len(), 20);
            for period in &periods {
                assert_amount(period.defaults.amount(), 500_000.0, "quarterly defaults");
            }
            assert_amount(total_defaults(&periods), 10_000_000.0, "lifetime defaults");
        }
    }
}

/// A target stays stated against the 100M original balance when the deal is
/// valued mid-life: the bond has amortized to 80M by January 2025, and the
/// April 2025 quarter still defaults 500,000.
#[test]
fn a_seasoned_instrument_pool_sizes_the_target_on_its_original_balance() {
    let mut bond = bullet();
    bond.cashflow_spec = CashflowSpec::amortizing(
        bond.cashflow_spec.clone(),
        AmortizationSpec::StepRemaining {
            schedule: vec![(date!(2024 - 07 - 15), usd(80_000_000.0))],
        },
    );
    let mut deal = bond_deal(bond);
    deal.credit_model.default_spec =
        DefaultModelSpec::timing(0.10, vec![20.0; 5]).expect("valid model");
    let periods = periods(&deal, date!(2025 - 01 - 16));
    assert_eq!(periods[0].payment_date, date!(2025 - 04 - 15));
    assert_amount(
        periods[0].pool_balance.amount(),
        79_500_000.0,
        "closing pool balance",
    );
    assert_amount(
        periods[0].defaults.amount(),
        500_000.0,
        "April 2025 defaults",
    );
}

/// Draws lift a pool above the balance the target is stated on without
/// changing the target: a 100M bond and a facility drawn 10M default 550,000
/// a quarter through a 5M draw, a 3M repayment and the facility's maturity.
#[test]
fn a_drawing_instrument_pool_keeps_its_default_target() {
    let mut deal = bond_deal(bullet());
    deal.pool.instruments = Some(InstrumentCollateral {
        bonds: vec![bullet()],
        revolvers: vec![fixed_revolver(CLOSE, date!(2027 - 01 - 15))],
        ..Default::default()
    });
    deal.pool.original_balance = Some(usd(110_000_000.0));
    deal.pool.reserve_account = usd(5_000_000.0);
    deal.credit_model.default_spec =
        DefaultModelSpec::timing(0.10, vec![20.0; 5]).expect("valid model");
    let periods = periods(&deal, CLOSE);
    assert_eq!(periods.len(), 20);
    assert!(periods[0].pool_balance.amount() > 110_000_000.0);
    for period in &periods {
        assert_amount(period.defaults.amount(), 550_000.0, "quarterly defaults");
    }
}

/// The severity vector sets the recovery of a pool of real instruments by
/// month of default: each quarter's 500,000 of defaults recovers 60% through
/// month 12 and 20% afterwards.
#[test]
fn instrument_pools_recover_by_the_severity_vector() {
    let mut deal = bond_deal(bullet());
    deal.credit_model.default_spec =
        DefaultModelSpec::timing(0.10, vec![20.0; 5]).expect("valid model");
    let mut severities = vec![0.4; 12];
    severities.push(0.8);
    deal.credit_model.recovery_spec =
        RecoveryModelSpec::vector(severities, 0).expect("valid model");
    let quarters = periods(&deal, CLOSE);
    assert_eq!(quarters.len(), 20);
    for (quarter, period) in quarters.iter().enumerate() {
        let expected = if quarter < 4 { 300_000.0 } else { 100_000.0 };
        assert_amount(period.recoveries.amount(), expected, "recoveries");
    }

    // A 100% severity leaves the value of the deal at a zero recovery rate.
    let value = |recovery: RecoveryModelSpec| {
        let mut deal = deal.clone();
        deal.credit_model.recovery_spec = recovery;
        deal.value(&discount_market(CLOSE), CLOSE)
            .expect("value")
            .amount()
    };
    let total_loss = value(RecoveryModelSpec::vector(vec![1.0], 0).expect("valid model"));
    assert_eq!(
        total_loss,
        value(RecoveryModelSpec::constant(0.0, 0).expect("valid model"))
    );
}

/// A facility's own 40% recovery rate governs its defaults whatever severity
/// the deal model states.
#[test]
fn an_instrument_recovery_rate_wins_over_the_severity_vector() {
    let run = |recovery: RecoveryModelSpec| {
        let mut deal = bond_deal(bullet());
        deal.pool.instruments = Some(InstrumentCollateral {
            revolvers: vec![fixed_revolver(CLOSE, date!(2027 - 01 - 15))],
            ..Default::default()
        });
        deal.pool.reserve_account = usd(50_000_000.0);
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
        deal.credit_model.recovery_spec = recovery;
        periods(&deal, CLOSE)
            .iter()
            .map(|period| period.recoveries)
            .collect::<Vec<_>>()
    };
    let recoveries = run(RecoveryModelSpec::vector(vec![1.0], 0).expect("valid model"));
    assert!(recoveries[0].amount() > 0.0);
    assert_eq!(
        recoveries,
        run(RecoveryModelSpec::constant(0.1, 0).expect("valid model"))
    );
}

/// The OAS path engine reads the same lifetime targets and severities as the
/// deterministic schedule engine, from closing and from mid-life on a bond
/// that has amortized since: with no stochastic dimension the OAS of a bond
/// pool is the z-spread of its deterministic cashflows.
#[test]
fn oas_paths_of_an_instrument_pool_read_the_same_credit_curves() {
    let mut amortized = bullet();
    amortized.cashflow_spec = CashflowSpec::amortizing(
        amortized.cashflow_spec.clone(),
        AmortizationSpec::StepRemaining {
            schedule: vec![(date!(2024 - 07 - 15), usd(95_000_000.0))],
        },
    );
    for (bond, as_of) in [(bullet(), CLOSE), (amortized, date!(2025 - 01 - 16))] {
        let mut deal = bond_deal(bond);
        deal.credit_model.default_spec =
            DefaultModelSpec::timing(0.10, vec![40.0, 40.0, 20.0]).expect("valid model");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
        deal.credit_model.recovery_spec =
            RecoveryModelSpec::vector(vec![0.7, 0.8, 0.9], 0).expect("valid model");
        let market = discount_market(as_of);
        let price = 98.0;
        let z_spread = tranche_metrics(
            &deal,
            "A",
            &market,
            as_of,
            Some(price),
            &[MetricId::ZSpread],
        )
        .expect("tranche metrics")
        .metrics[&MetricId::ZSpread];
        let config = OasConfig {
            stochastic_rates: false,
            stochastic_credit: false,
            tolerance: 1e-14,
            ..OasConfig::default()
        };
        let oas = tranche_oas(&deal, "A", &market, as_of, price, &config)
            .expect("OAS")
            .oas;
        assert!(
            (oas - z_spread).abs() < 1e-8,
            "{as_of}: OAS {oas} vs {z_spread}"
        );
    }
}

/// Recovery01 bumps the severities in force. Every quarter 1% of the 500,000
/// of defaults arrives on the NYSE-adjusted payment date, discounted at 3%
/// continuously compounded on ACT/360: USD 92,409.18 offline. At a 100%
/// severity recovery can only rise, and the flat rate under the vector is not
/// in use, so the sensitivity is the same.
#[test]
fn recovery01_of_an_instrument_pool_bumps_the_severity_vector() {
    for recovery in [
        RecoveryModelSpec::constant(0.4, 0).expect("valid model"),
        RecoveryModelSpec::vector(vec![1.0], 0).expect("valid model"),
    ] {
        let mut deal = bond_deal(bullet());
        deal.credit_model.default_spec =
            DefaultModelSpec::timing(0.10, vec![20.0; 5]).expect("valid model");
        deal.credit_model.recovery_spec = recovery;
        let result = deal
            .price_with_metrics(
                &discount_market(CLOSE),
                CLOSE,
                &[MetricId::Recovery01],
                PricingOptions::default(),
            )
            .expect("metrics");
        let recovery01 = result.metric(MetricId::Recovery01).expect("Recovery01");
        assert_amount(recovery01, 92_409.177_888, "Recovery01");
    }
}

/// A 30% lifetime target over 40/40/20 is 12M, 12M and 6M of a 100M pool, so
/// every quarter of the first two years defaults 3M and of the third 1.5M,
/// and semiannual periods double that. Prepayments at 10% CPR change nothing.
#[test]
fn multi_month_periods_deliver_the_lifetime_default_target() {
    for (months, first_payment, early, third_year) in [
        (1, date!(2024 - 02 - 15), 1_000_000.0, 500_000.0),
        (3, date!(2024 - 04 - 15), 3_000_000.0, 1_500_000.0),
        (6, date!(2024 - 07 - 15), 6_000_000.0, 3_000_000.0),
    ] {
        let mut deal = line_deal(CLOSE, first_payment, MATURITY, months);
        deal.credit_model.default_spec =
            DefaultModelSpec::timing(0.30, vec![40.0, 40.0, 20.0]).expect("valid model");
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
        let periods = periods(&deal, CLOSE);
        let year = (12 / months) as usize;
        assert_eq!(periods.len(), 5 * year);
        for (index, period) in periods.iter().enumerate() {
            let expected = match index / year {
                0 | 1 => early,
                2 => third_year,
                _ => 0.0,
            };
            assert_amount(period.defaults.amount(), expected, "period defaults");
        }
        assert_amount(total_defaults(&periods), 30_000_000.0, "lifetime defaults");
    }
}

/// An irregular first period posts the increments of the curve months it
/// completes once and in full. January 10 to April 15 completes three months
/// of a 1M-a-month target and the lifetime total stays 30M; January 20 to
/// February 1 completes none, so the first full month posts month one.
#[test]
fn a_first_stub_posts_each_default_increment_once() {
    let target = DefaultModelSpec::timing(0.30, vec![40.0, 40.0, 20.0]).expect("valid model");
    let mut long = line_deal(
        date!(2024 - 01 - 10),
        date!(2024 - 04 - 15),
        date!(2029 - 01 - 15),
        3,
    );
    long.credit_model.default_spec = target.clone();
    let long = periods(&long, date!(2024 - 01 - 10));
    assert_amount(long[0].defaults.amount(), 3_000_000.0, "long stub");
    assert_amount(long[1].defaults.amount(), 3_000_000.0, "second quarter");
    assert_amount(total_defaults(&long), 30_000_000.0, "lifetime defaults");

    let mut short = line_deal(
        date!(2024 - 01 - 20),
        date!(2024 - 02 - 01),
        date!(2029 - 02 - 01),
        1,
    );
    short.credit_model.default_spec = target;
    let short = periods(&short, date!(2024 - 01 - 20));
    assert_eq!(short[0].defaults, usd(0.0));
    assert_amount(short[1].defaults.amount(), 1_000_000.0, "first full month");
    assert_amount(total_defaults(&short), 30_000_000.0, "lifetime defaults");
}

/// Month `k` of the default curve is `k / 10` percent a year and of the
/// severity curve `k` percent, so each period's defaults and recoveries name
/// the curve month it read. Months run 1, 2, 3, ... through a month-end
/// closing and through one after the payment day, as they do from the 15th to
/// the 15th. Offline ledger: a 100M bullet, monthly default
/// `1 - (1 - k/1000)^(1/12)` on the opening balance, no prepayment; January 30
/// to February 25 is 26/30 of a month.
#[test]
fn curve_months_follow_the_payment_schedule_through_month_ends() {
    const WHOLE_MONTHS: [(f64, f64); 13] = [
        (8_337.155_2, 8_253.783_7),
        (16_680.573_2, 16_346.961_7),
        (25_028.178_0, 24_277.332_6),
        (33_377.888_4, 32_042.772_9),
        (41_727.619_1, 39_641.238_1),
        (50_075.280_9, 47_070.764_1),
        (58_418.782_4, 54_329.467_6),
        (66_756.030_1, 61_415.547_7),
        (75_084.929_8, 68_327.286_1),
        (83_403.387_2, 75_063.048_5),
        (91_709.308_8, 81_621.284_9),
        (100_000.603_1, 88_000.530_7),
        (108_275.180_8, 94_199.407_3),
    ];
    const MONTH_END_DRIFT: [(f64, f64); 13] = [
        (8_337.155_2, 8_253.783_7),
        (16_680.573_2, 16_346.961_7),
        (24_505.755_0, 23_770.582_4),
        (33_090.575_5, 31_766.952_5),
        (41_204.873_8, 39_144.630_1),
        (49_788.145_8, 46_800.857_1),
        (57_879.832_4, 53_828.244_2),
        (66_233.723_5, 60_935.025_6),
        (74_798.850_0, 68_066.953_5),
        (82_881.892_5, 74_593.703_2),
        (91_424.346_7, 81_367.668_6),
        (99_464.024_8, 87_528.341_8),
        (107_772.292_3, 93_761.894_3),
    ];
    const FIRST_STUB: [(f64, f64); 13] = [
        (7_225.574_7, 7_153.318_9),
        (15_529.875_1, 15_219.277_6),
        (23_644.472_4, 22_935.138_2),
        (32_024.080_9, 30_743.117_7),
        (40_343.658_4, 38_326.475_5),
        (48_721.941_7, 45_798.625_2),
        (57_035.941_9, 53_043.426_0),
        (65_411.825_1, 60_178.879_1),
        (73_734.839_9, 67_098.704_3),
        (82_024.792_1, 73_822.312_9),
        (90_363.102_6, 80_423.161_3),
        (98_626.568_9, 86_791.380_6),
        (107_015.399_1, 93_103.397_2),
    ];
    for (closing, first_payment, maturity, expected) in [
        (
            date!(2024 - 01 - 15),
            date!(2024 - 02 - 15),
            date!(2029 - 01 - 15),
            WHOLE_MONTHS,
        ),
        (
            date!(2024 - 01 - 31),
            date!(2024 - 02 - 29),
            date!(2029 - 01 - 29),
            MONTH_END_DRIFT,
        ),
        (
            date!(2024 - 01 - 30),
            date!(2024 - 02 - 25),
            date!(2029 - 01 - 25),
            FIRST_STUB,
        ),
    ] {
        let mut deal = line_deal(closing, first_payment, maturity, 1);
        deal.credit_model.default_spec =
            DefaultModelSpec::vector((1..=60_u8).map(|k| f64::from(k) / 1_000.0).collect())
                .expect("valid model");
        deal.credit_model.recovery_spec =
            RecoveryModelSpec::vector((1..=60_u8).map(|k| f64::from(k) / 100.0).collect(), 0)
                .expect("valid model");
        // A dated loan reads the curves at its own age, here the pool's.
        let mut loan = PoolAsset::fixed_rate_bond(
            "L",
            usd(100_000_000.0),
            0.07,
            maturity,
            DayCount::Thirty360,
        );
        loan.origination_date = Some(closing);
        let mut dated = deal.clone();
        dated.pool.rep_lines = None;
        dated.pool.assets = vec![loan];
        for deal in [deal, dated] {
            let periods = periods(&deal, closing);
            assert_eq!(periods.len(), 60);
            for (month, (period, (defaults, recoveries))) in
                periods.iter().zip(expected).enumerate()
            {
                let what = format!("closing {closing}, period {}", month + 1);
                assert_amount(period.defaults.amount(), defaults, &what);
                assert_amount(period.recoveries.amount(), recoveries, &what);
            }
        }
    }
}

/// Collateral realized at a call or at legal final recovers its delinquent
/// balance at the severity of the pool's month then. With 12% of a 100M loan
/// turning delinquent a year and never curing or charging off, month 6 holds
/// `100M (1 - 0.88^(1/2))` = 6,191,684.80 of arrears worth 94%, and month 12
/// holds 12M worth 88%. The 90M senior is repaid; equity takes the loss. No
/// coupon is paid, so every cash flow is principal.
#[test]
fn realized_collateral_recovers_at_the_severity_of_its_month() {
    let closing = date!(2024 - 01 - 31);
    let mut deal = line_deal(closing, date!(2024 - 02 - 29), date!(2025 - 01 - 29), 1);
    let line = &mut deal.pool.rep_lines.as_mut().expect("lines")[0];
    line.maturity = date!(2030 - 01 - 29);
    line.rate = 0.0;
    for tranche in &mut deal.tranches.tranches {
        tranche.coupon = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        };
    }
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.12).expect("valid model");
    deal.credit_model.delinquency = Some(DelinquencyModel::new(vec![0.0], vec![0.0]));
    deal.credit_model.recovery_spec =
        RecoveryModelSpec::vector((1..=60_u8).map(|k| f64::from(k) / 100.0).collect(), 0)
            .expect("valid model");
    deal.liquidation_price_pct = Some(100.0);
    let mut called = deal.clone();
    called.call_assumption = Some(CallAssumption::new(date!(2024 - 07 - 29), 100.0));
    for (deal, equity) in [(called, 9_628_498.911_8), (deal, 8_560_000.0)] {
        let run = deal
            .run_simulation(&discount_market(closing), closing)
            .expect("simulation");
        assert_amount(
            run.tranches["A"].total_principal.amount(),
            90_000_000.0,
            "senior principal",
        );
        assert_amount(
            run.tranches["EQ"].total_principal.amount(),
            equity,
            "equity principal",
        );
    }
}

/// Discount curve plus a term SOFR curve steepening from 2% at `base`.
fn sofr_market(base: Date) -> MarketContext {
    let forward = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([
            (0.0, 1.0),
            (1.0, 0.975_309_912_028_333),
            (2.0, 0.941_764_533_584_249),
            (3.0, 0.900_324_522_586_266),
            (4.0, 0.852_143_788_966_211),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    discount_market(base)
        .insert(forward)
        .expect("insert market curve")
}

/// Quarterly deal over one 100M line at term SOFR plus 300 bp.
fn floating_line_deal(day_count: DayCount) -> StructuredCredit {
    let mut deal = line_deal(CLOSE, date!(2024 - 04 - 15), date!(2027 - 01 - 15), 3);
    let line = &mut deal.pool.rep_lines.as_mut().expect("lines")[0];
    line.spread_bp = Some(300.0);
    line.forward_curve_id = Some("USD-SOFR-3M".into());
    line.reset_lag_days = Some(2);
    line.day_count = day_count;
    deal
}

/// A floating row accrues on its own day count, but its index keeps the
/// benchmark's: term SOFR fixes two SOFR days before the coupon, runs three
/// months from spot and is quoted on ACT/360. January 15, 2024 is a holiday,
/// so the first coupon fixes on January 11 for January 16 to April 16.
///
/// QuantLib 1.44 SOFR dates on `P(t) = exp(-(0.02 t + 0.005 t²))` at whole
/// years, log-linear between, for 100M at the index plus 300 bp.
#[test]
fn floating_rows_project_the_benchmark_over_its_own_dates_and_day_count() {
    let as_of = date!(2024 - 01 - 10);
    let market = sofr_market(as_of);
    for (day_count, expected) in [
        (
            DayCount::Act360,
            [
                1_392_278.759_5,
                1_392_278.759_5,
                1_407_600.803_9,
                1_438_356.899_1,
                1_628_839.314_8,
                1_646_980.789_9,
            ],
        ),
        (
            DayCount::Thirty360,
            [
                1_376_978.992_9,
                1_376_978.992_9,
                1_377_000.786_4,
                1_407_088.270_8,
                1_628_839.314_8,
                1_628_882.099_9,
            ],
        ),
    ] {
        let deal = floating_line_deal(day_count);
        let run = deal.run_simulation(&market, as_of).expect("simulation");
        assert_eq!(run.diagnostics.periods.len(), 12);
        for (period, interest) in run.diagnostics.periods.iter().zip(expected) {
            assert_amount(
                period.interest_collections.amount(),
                interest,
                "pool interest",
            );
        }

        // The schedule reports the same resets the coupons were projected from.
        let schedule = deal
            .raw_cashflow_schedule(&market, as_of)
            .expect("projected schedule");
        let fixings = &schedule.get_meta().projected_fixings;
        assert_eq!(fixings.len(), 12);
        for (fixing, (day, rate)) in fixings.iter().zip([
            (date!(2024 - 01 - 11), 0.025_079_159_716_182),
            (date!(2024 - 04 - 11), 0.025_079_159_716_182),
            (date!(2024 - 07 - 11), 0.025_080_031_457_694),
            (date!(2024 - 10 - 10), 0.026_283_530_833_149),
            (date!(2025 - 01 - 13), 0.035_153_572_593_265),
            (date!(2025 - 04 - 11), 0.035_155_283_995_066),
        ]) {
            assert_eq!(fixing.index_id(), "USD-SOFR-3M");
            assert_eq!(fixing.date(), day);
            assert!((fixing.value() - rate).abs() < 1e-12);
        }
    }
}

/// The January 11 reset is projected through its fixing date until the
/// benchmark publishes, and is read from the fixing series afterwards even when
/// the forward curve is older than the reset. At 4% plus 300 bp the 91-day
/// ACT/360 coupon on 100M is USD 1,769,444.44.
#[test]
fn a_floating_reset_is_observed_from_its_publication() {
    let reset = date!(2024 - 01 - 11);
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(reset, 0.04)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let deal = floating_line_deal(DayCount::Act360);
    let first_interest = |market: &MarketContext, as_of: Date| {
        deal.run_simulation(market, as_of)
            .expect("simulation")
            .diagnostics
            .periods[0]
            .interest_collections
            .amount()
    };
    let market = sofr_market(date!(2024 - 01 - 10)).insert_series(series);
    let observed = 1_769_444.444_4;
    assert_amount(
        first_interest(&market, reset),
        1_392_278.759_5,
        "before publication",
    );
    assert_amount(
        first_interest(&market, date!(2024 - 01 - 12)),
        observed,
        "the day after",
    );
    let published = market
        .with_published_fixings(reset, vec!["USD-SOFR-3M".into()])
        .expect("published fixing");
    assert_amount(first_interest(&published, reset), observed, "published");
}

/// A 100M 7% loan over twelve monthly payments repays 8,069,341.28 of
/// principal in its first month (annuity formula). The first payment, due
/// Saturday 1 June 2024, moves to Monday; the payment count does not change.
#[test]
fn a_rolled_payment_date_keeps_the_number_of_level_payments() {
    let mut deal = line_deal(
        date!(2024 - 05 - 01),
        date!(2024 - 06 - 01),
        date!(2025 - 05 - 01),
        1,
    );
    for line in deal.pool.rep_lines.iter_mut().flatten() {
        line.asset_type = AssetType::SingleFamilyMortgage { ltv: Some(0.8) };
    }
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    let periods = periods(&deal, date!(2024 - 05 - 01));
    assert_eq!(periods.len(), 12);
    assert_eq!(periods[0].payment_date, date!(2024 - 06 - 03));
    assert_amount(
        periods[0].principal_collections.amount(),
        8_069_341.28,
        "first level principal",
    );
}
