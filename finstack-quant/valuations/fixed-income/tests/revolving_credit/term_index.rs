//! Term-index projection on a revolver: each reset fixes one index deposit,
//! whatever the payment frequency.
//!
//! Expected rates were derived outside the engine with QuantLib's SOFR
//! calendar: fixing two business days before the reset, value date two
//! business days later, end three months on (modified following), ACT/360, and
//! discount factors log-linear in the knots of [`market`].

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FloatingRateSpec, RateSpec,
};
use finstack_quant_cashflows::fixings::roll_fixings;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::returns::YieldBasis;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    CreditSpreadProcessSpec, DrawRepaySpec, McConfig, RevolvingCredit, RevolvingCreditFees,
    StochasticUtilizationSpec, UtilizationProcess,
};
use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use time::macros::date;

const ISSUE: Date = date!(2024 - 01 - 15);
const AS_OF: Date = date!(2025 - 03 - 12);
const MATURITY: Date = date!(2027 - 01 - 15);
const TERM_SOFR: &str = "USD-SOFR-3M";
/// Lender's own index: not registered, so it has no tenor of its own.
const COST_OF_FUNDS: &str = "LENDER-COF";
const MARGIN: f64 = 0.025;

/// Three-month index at each quarterly reset still to fix on [`AS_OF`].
const QUARTERLY_RESETS: [(Date, f64); 7] = [
    (date!(2025 - 04 - 15), 0.025_079_159_716_181_076),
    (date!(2025 - 07 - 15), 0.025_080_031_457_693_584),
    (date!(2025 - 10 - 15), 0.025_080_031_457_694_45),
    (date!(2026 - 01 - 15), 0.029_441_152_285_185_623),
    (date!(2026 - 04 - 15), 0.035_155_283_995_066_46),
    (date!(2026 - 07 - 15), 0.035_156_995_507_876_48),
    (date!(2026 - 10 - 15), 0.035_156_995_507_876_48),
];

/// Three-month index at each monthly reset still to fix on [`AS_OF`].
const MONTHLY_RESETS: [(Date, f64); 22] = [
    (date!(2025 - 03 - 15), 0.025_080_031_457_693_584),
    (date!(2025 - 04 - 15), 0.025_079_159_716_181_076),
    (date!(2025 - 05 - 15), 0.025_080_031_457_693_584),
    (date!(2025 - 06 - 15), 0.025_080_031_457_694_45),
    (date!(2025 - 07 - 15), 0.025_080_031_457_693_584),
    (date!(2025 - 08 - 15), 0.025_081_775_061_862_953),
    (date!(2025 - 09 - 15), 0.025_079_159_716_181_954),
    (date!(2025 - 10 - 15), 0.025_080_031_457_694_45),
    (date!(2025 - 11 - 15), 0.025_080_031_457_694_45),
    (date!(2025 - 12 - 15), 0.026_074_564_915_586_97),
    (date!(2026 - 01 - 15), 0.029_441_152_285_185_623),
    (date!(2026 - 02 - 15), 0.033_136_500_117_109_335),
    (date!(2026 - 03 - 15), 0.035_156_995_507_877_35),
    (date!(2026 - 04 - 15), 0.035_155_283_995_066_46),
    (date!(2026 - 05 - 15), 0.035_160_418_866_559_53),
    (date!(2026 - 06 - 15), 0.035_156_995_507_877_35),
    (date!(2026 - 07 - 15), 0.035_156_995_507_876_48),
    (date!(2026 - 08 - 15), 0.035_156_995_507_877_35),
    (date!(2026 - 09 - 15), 0.035_155_283_995_065_58),
    (date!(2026 - 10 - 15), 0.035_156_995_507_876_48),
    (date!(2026 - 11 - 15), 0.035_156_995_507_877_35),
    (date!(2026 - 12 - 15), 0.036_610_974_509_543_76),
];

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid money fixture")
}

fn months(count: u32) -> Tenor {
    Tenor::new(count, TenorUnit::Months).expect("tenor")
}

/// Forwards rise by about 1% a year; every published fixing is 4%.
fn market() -> MarketContext {
    let mut market = MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.05, DayCount::Act365F))
        .expect("discount curve");
    for index in [TERM_SOFR, COST_OF_FUNDS] {
        market = market
            .insert(
                ForwardCurve::builder(index)
                    .base_date(AS_OF)
                    .day_count(DayCount::Act360)
                    .knots([
                        (0.0, 1.0),
                        (1.0, 0.975_309_912_028_332_6),
                        (2.0, 0.941_764_533_584_248_7),
                        (3.0, 0.900_324_522_586_265_6),
                        (4.0, 0.852_143_788_966_211_3),
                    ])
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("forward curve"),
            )
            .expect("forward curve");
        let mut published = Vec::new();
        let mut day = date!(2024 - 01 - 01);
        while day <= AS_OF {
            published.push((day, 0.04));
            day = day.next_day().expect("calendar day");
        }
        market = market.insert_series(
            ScalarTimeSeries::new(
                format!("FIXING:{index}"),
                published,
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );
    }
    market
}

fn floating(index: &str) -> RateSpec {
    RateSpec::Floating(FloatingRateSpec {
        index_id: index.into(),
        forward_curve_id: Some(index.into()),
        spread_bp: rust_decimal::Decimal::from(250),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: Some(DayCount::Act360),
    })
}

/// Monthly-pay facility with 15m drawn and no scheduled activity.
fn facility(
    rate: RateSpec,
    reset: Tenor,
    day_count: DayCount,
    draws: DrawRepaySpec,
) -> RevolvingCredit {
    let mut builder = RevolvingCredit::builder()
        .id("RC-TERM-INDEX".into())
        .commitment(usd(30_000_000.0))
        .drawn(usd(15_000_000.0))
        .issue_date(ISSUE)
        .maturity(MATURITY)
        .rate(rate)
        .reset_frequency_opt(Some(reset))
        .day_count(day_count)
        .yield_basis(YieldBasis::Act360)
        .frequency(months(1))
        .quote_compounding(finstack_quant_core::math::Compounding::MONTHLY)
        .calendar_id("usny".into())
        .fees(RevolvingCreditFees::default())
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.4)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        );
    if matches!(draws, DrawRepaySpec::Stochastic(_)) {
        builder = builder.instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_mc_paths(2)
                .with_mc_antithetic(false)
                .with_mc_seed_scenario("base"),
        );
    }
    builder
        .draw_repay_spec(draws)
        .build()
        .expect("facility fixture")
}

fn undrawn_events() -> DrawRepaySpec {
    DrawRepaySpec::Deterministic(vec![])
}

/// `(accrual_start, all-in rate, interest)` of every coupon.
fn coupons(schedule: &CashFlowSchedule) -> Vec<(Date, f64, f64)> {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Floating)
        .map(|flow| {
            let accrual = flow.get_accrual().as_ref().expect("coupon accrual");
            (
                accrual.get_start(),
                flow.get_rate().expect("coupon rate"),
                flow.get_amount().amount(),
            )
        })
        .collect()
}

/// Every projected coupon carries the index of the reset in force at its start.
#[track_caller]
fn assert_index(coupons: &[(Date, f64, f64)], resets: &[(Date, f64)], expected_count: usize) {
    let mut projected = 0;
    for (start, rate, _) in coupons {
        let Some((reset, index)) = resets.iter().rev().find(|(reset, _)| reset <= start) else {
            continue;
        };
        projected += 1;
        assert!(
            (rate - MARGIN - index).abs() < 1e-12,
            "coupon from {start} (reset {reset}): index {} expected {index}",
            rate - MARGIN
        );
    }
    assert_eq!(projected, expected_count);
}

#[test]
fn quarterly_reset_sets_one_index_for_its_three_monthly_coupons() {
    let quarterly = floating(TERM_SOFR);
    let schedule = facility(
        quarterly.clone(),
        Tenor::quarterly(),
        DayCount::Act360,
        undrawn_events(),
    )
    .raw_cashflow_schedule(&market(), AS_OF)
    .expect("schedule");
    let act360 = coupons(&schedule);
    assert_index(&act360, &QUARTERLY_RESETS, 21);

    // 15m at 2.9441152285% + 2.50% for 31, 28 and 31 days, ACT/360.
    let january: Vec<f64> = act360
        .iter()
        .filter(|(start, ..)| (date!(2026 - 01 - 15)..date!(2026 - 04 - 15)).contains(start))
        .map(|(_, _, interest)| *interest)
        .collect();
    let expected = [
        70_319.821_701_698_09,
        63_514.677_666_049_894,
        70_319.821_701_698_09,
    ];
    assert_eq!(january.len(), expected.len());
    for (interest, expected) in january.iter().zip(expected) {
        assert!(
            (interest - expected).abs() < 0.01,
            "{interest} vs {expected}"
        );
    }

    // The index keeps its own ACT/360 basis when the facility accrues ACT/365F.
    let act365 = facility(
        quarterly,
        Tenor::quarterly(),
        DayCount::Act365F,
        undrawn_events(),
    )
    .raw_cashflow_schedule(&market(), AS_OF)
    .expect("schedule");
    assert_index(&coupons(&act365), &QUARTERLY_RESETS, 21);
}

#[test]
fn monthly_reset_projects_the_three_month_index_as_a_term_loan_does() {
    let monthly = floating(TERM_SOFR);
    let revolver = facility(
        monthly.clone(),
        months(1),
        DayCount::Act360,
        undrawn_events(),
    )
    .raw_cashflow_schedule(&market(), AS_OF)
    .expect("schedule");
    let revolver = coupons(&revolver);
    assert_index(&revolver, &MONTHLY_RESETS, 22);

    let loan = TermLoan::builder()
        .id("TL-TERM-INDEX".into())
        .currency(Currency::USD)
        .notional_limit(usd(15_000_000.0))
        .issue_date(ISSUE)
        .maturity(MATURITY)
        .rate(monthly)
        .frequency(months(1))
        .quote_compounding(finstack_quant_core::math::Compounding::MONTHLY)
        .day_count(DayCount::Act360)
        .yield_basis(YieldBasis::Act360)
        .calendar_id_opt(Some("usny".into()))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .stub(StubKind::None)
        .discount_curve_id("USD-OIS".into())
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .build()
        .expect("term loan")
        .raw_cashflow_schedule(&market(), AS_OF)
        .expect("loan schedule");
    let loan = coupons(&loan);
    let mut compared = 0;
    for (start, rate, interest) in &revolver {
        let (_, loan_rate, loan_interest) = loan
            .iter()
            .find(|(loan_start, ..)| loan_start == start)
            .expect("loan coupon on the revolver's date");
        assert!((rate - loan_rate).abs() < 1e-12, "{start}");
        assert!((interest - loan_interest).abs() < 0.01, "{start}");
        compared += 1;
    }
    assert!(compared >= 22);
}

#[test]
fn index_without_a_tenor_runs_from_reset_to_reset() {
    // The lender's index pays the deposit from one quarterly reset to the
    // next. Those dates coincide with the term index's own deposit here.
    let schedule = facility(
        floating(COST_OF_FUNDS),
        Tenor::quarterly(),
        DayCount::Act360,
        undrawn_events(),
    )
    .raw_cashflow_schedule(&market(), AS_OF)
    .expect("schedule");
    assert_index(&coupons(&schedule), &QUARTERLY_RESETS, 21);
}

#[test]
fn simulated_path_projects_the_same_index() {
    for (reset, resets, count) in [
        (Tenor::quarterly(), &QUARTERLY_RESETS[..], 21),
        (months(1), &MONTHLY_RESETS[..], 22),
    ] {
        // Zero volatility at the current 50% utilization leaves the balance flat.
        let mut simulated = facility(
            floating(TERM_SOFR),
            reset,
            DayCount::Act360,
            DrawRepaySpec::Stochastic(Box::new(StochasticUtilizationSpec {
                utilization_process: UtilizationProcess::MeanReverting {
                    theta: 0.5,
                    kappa: 1.0,
                    sigma: 0.0,
                    spread_sensitivity: 0.0,
                },
                mc_config: Some(McConfig {
                    correlation_matrix: None,
                    credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
                    interest_rate_process: None,
                    util_credit_corr: None,
                }),
            })),
        );
        simulated.instrument_pricing_overrides.model_config.mc_paths = Some(2);
        let (_, dataset) = super::captured(&simulated, &market(), AS_OF);
        let path = dataset.paths[0].schedule.as_ref().expect("path schedule");
        assert_index(&coupons(path), resets, count);
    }
}

#[test]
fn rolling_across_a_reset_freezes_one_projection_per_fixing_date() {
    let rolled = date!(2025 - 05 - 12);
    for reset in [Tenor::quarterly(), months(1)] {
        let schedule = facility(
            floating(TERM_SOFR),
            reset,
            DayCount::Act360,
            undrawn_events(),
        )
        .raw_cashflow_schedule(&market(), AS_OF)
        .expect("schedule");
        let frozen = roll_fixings(
            &market(),
            &schedule.get_meta().projected_fixings,
            AS_OF,
            rolled,
        )
        .expect("one projection per fixing date");
        let fixing = frozen
            .get_series("FIXING:USD-SOFR-3M")
            .expect("fixing series")
            .get_value_exact(date!(2025 - 04 - 11))
            .expect("April fixing");
        assert!(
            (fixing - 0.025_079_159_716_181_076).abs() < 1e-12,
            "{fixing}"
        );
    }
}
