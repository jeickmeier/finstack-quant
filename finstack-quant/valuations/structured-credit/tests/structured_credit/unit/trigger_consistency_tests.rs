//! Coverage tests are evaluated on the cash and waterfall the executor uses
//! (hedge payments ranked as fees, hedge receipts, call premia and reserve
//! interest in the interest proceeds), so the reinvestment decision follows
//! the executor's own test result; `divert_pct` caps what a failing test
//! diverts, and `after_junior_fees` places a test ahead of the residual.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestDiagnostic, CoverageTestSpec, DealType, HedgeSwap, PaymentCalculation,
    PaymentType, PeriodDiagnostics, PoolAsset, Recipient, RecipientType, ReinvestmentCriteria,
    ReinvestmentPeriod, StructuredCredit, SwapNotional, Tranche, TrancheStructure, Waterfall,
    WaterfallContext, WaterfallTier, execute_waterfall,
};
use time::macros::date;

use crate::support::rates::usd_irs_swap;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;

const CLOSE: Date = date!(2024 - 01 - 01);
const MATURITY: Date = date!(2030 - 01 - 01);
const INDEX: &str = "USD-SOFR-3M";

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market(forward: f64) -> MarketContext {
    let fixings: Vec<(Date, f64)> = (0..25)
        .rev()
        .map(|days| (CLOSE - time::Duration::days(days), forward))
        .collect();
    MarketContext::new()
        .insert(flat_discount("USD-OIS", CLOSE, 0.03, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(forward, CLOSE, INDEX))
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                format!("FIXING:{INDEX}"),
                fixings,
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        )
}

/// Quarterly CLO: ten 10M 8% bullets, A 60M at 5%, equity 40M, reinvesting
/// 20% CPR proceeds through legal final, with `tests` on the template.
fn clo(tests: Vec<CoverageTestSpec>) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.08,
            MATURITY,
            DayCount::Act360,
        ));
    }
    pool.reinvestment_period = Some(ReinvestmentPeriod {
        end: MATURITY,
        is_active: true,
        amortizing_tranches: Vec::new(),
        assumptions: Some(
            finstack_quant_valuations_structured_credit::structured_credit::ReinvestmentAssumptions {
                spread_bp: 800.0,
                price_pct: 100.0,
                maturity_months: 120,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: finstack_quant_core::dates::DayCount::Act360,
            },
        ),
        criteria: ReinvestmentCriteria::default(),
    });
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            60.0,
            TrancheSeniority::Senior,
            usd(60_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            MATURITY,
        )
        .expect("A"),
        Tranche::new(
            "E",
            60.0,
            100.0,
            TrancheSeniority::Equity,
            usd(40_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            MATURITY,
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit {
        coverage_triggers: tests,
        ..StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CLO-TRIGGERS".into(),
                pool,
                tranches,
                closing_date: CLOSE,
                maturity: MATURITY,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse")
    };
    deal.fees = None;
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    deal
}

/// Pay 6% fixed against SOFR on the senior par: with SOFR at 2% the net
/// payment is about 600k a quarter, ranked as a senior fee.
fn hedged(mut deal: StructuredCredit) -> StructuredCredit {
    let mut swap = usd_irs_swap(
        InstrumentId::new("HEDGE-A"),
        usd(60_000_000.0),
        0.06,
        CLOSE,
        MATURITY,
        PayReceive::Pay,
    )
    .expect("swap");
    swap.fixed_leg.frequency = Tenor::quarterly();
    swap.float_leg.frequency = Tenor::quarterly();
    deal.hedge_swaps.push(HedgeSwap {
        notional: SwapNotional::TranchePar("A".into()),
        ..HedgeSwap::new(swap)
    });
    deal
}

fn periods(deal: &StructuredCredit) -> Vec<PeriodDiagnostics> {
    deal.run_simulation(&market(0.02), CLOSE)
        .expect("simulation")
        .diagnostics
        .periods
}

/// Pool interest is about 2M a quarter against 750k of senior coupon, so an
/// IC test at 2.2x passes on the collateral alone but fails once the 600k
/// hedge payment ranks as a senior fee. The reinvestment decision must
/// follow the executor's result: the hedged deal stops buying collateral
/// in the periods the executor reports the test failing.
#[test]
fn reinvestment_suspends_on_the_executors_test_result() {
    let unhedged = periods(&clo(vec![CoverageTestSpec::ic("A", 2.2)]));
    let hedged = periods(&hedged(clo(vec![CoverageTestSpec::ic("A", 2.2)])));
    fn ic(period: &PeriodDiagnostics) -> &CoverageTestDiagnostic {
        period
            .coverage_tests
            .iter()
            .find(|test| test.test_id == "IC_A")
            .expect("the executor evaluated the IC test")
    }
    assert!(ic(&unhedged[0]).passing, "{:?}", ic(&unhedged[0]));
    assert!(
        unhedged[0].reinvested_par.amount() > 0.0,
        "the unhedged deal reinvests its prepayments"
    );
    assert!(!ic(&hedged[0]).passing, "{:?}", ic(&hedged[0]));
    assert_eq!(
        hedged[0].reinvested_par.amount(),
        0.0,
        "reinvestment stops in the period the executor's test fails"
    );
    for period in hedged.iter().take(4) {
        assert_eq!(
            period.reinvested_par.amount() > 0.0,
            ic(period).passing,
            "{}: reinvestment must agree with the executor's test",
            period.payment_date
        );
    }
}

/// Fees 50k, A coupon, sub-management fee 100k, A principal, equity.
fn junior_fee_waterfall() -> Waterfall {
    Waterfall::new(Currency::USD)
        .add_tier(
            WaterfallTier::new("fees", 1, PaymentType::Fee).add_recipient(Recipient::fixed_fee(
                "trustee",
                "Trustee",
                usd(50_000.0),
            )),
        )
        .add_tier(
            WaterfallTier::new("a_interest", 2, PaymentType::Interest)
                .add_recipient(Recipient::tranche_interest("a_int", "A")),
        )
        .add_tier(
            WaterfallTier::new("junior_fees", 3, PaymentType::Fee)
                .add_recipient(Recipient::fixed_fee("sub_mgmt", "Manager", usd(100_000.0))),
        )
        .add_tier(
            WaterfallTier::new("principal", 4, PaymentType::Principal)
                .add_recipient(Recipient::tranche_principal("a_prin", "A", None)),
        )
        .add_tier(
            WaterfallTier::new("equity", 5, PaymentType::Residual).add_recipient(Recipient::new(
                "equity_dist",
                RecipientType::Equity,
                PaymentCalculation::ResidualCash,
            )),
        )
        .validated()
        .expect("waterfall")
}

/// Run one quarter of 1.5M interest through `waterfall`; returns
/// `(diverted, equity)`.
fn diverted_and_equity(deal: &StructuredCredit, waterfall: &Waterfall) -> (f64, f64) {
    let market = market(0.02);
    let context = WaterfallContext {
        available_cash: usd(1_500_000.0),
        interest_collections: usd(1_500_000.0),
        principal_collections: usd(0.0),
        payment_date: date!(2024 - 04 - 01),
        accrual_end: date!(2024 - 04 - 01),
        period_start: CLOSE,
        valuation_date: CLOSE,
        pool_balance: usd(100_000_000.0),
        market: &market,
        tranche_balances: None,
        opening_tranche_balances: None,
        asset_balances: None,
        live_collateral: None,
        special_serviced: None,
        deferred_interest: None,
        reserve_balance: usd(0.0),
        restricted_cash: usd(0.0),
        defaulted_collateral_value: usd(0.0),
        recovery_proceeds: usd(0.0),
        floating_rate_shift: 0.0,
        equity_history: None,
        prior_breach_states: None,
    };
    let result =
        execute_waterfall(waterfall, &deal.tranches, &deal.pool, context).expect("waterfall");
    let equity = result
        .distributions()
        .expect("distributions")
        .get(&RecipientType::Equity)
        .expect("equity receives a residual")
        .amount();
    (result.diverted_cash.amount(), equity)
}

/// A test placed after the junior fees with `divert_pct = 50` diverts half
/// of what would otherwise reach equity, and the other half still does.
#[test]
fn a_fifty_percent_diversion_after_the_sub_fee_diverts_half_the_residual() {
    let deal = clo(Vec::new());
    let mut waterfall = junior_fee_waterfall();
    waterfall.insert_coverage_test(CoverageTestSpec {
        divert_pct: Some(50.0),
        ..CoverageTestSpec::ic("A", 5.0).after_junior_fees()
    });
    let ids: Vec<&str> = waterfall.tiers.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "fees",
            "a_interest",
            "junior_fees",
            "junior_fees_coverage",
            "principal",
            "equity"
        ]
    );
    let (diverted, equity) = diverted_and_equity(&deal, &waterfall);
    // USD 591,666.666667 left after the 91-day senior coupon and fees.
    assert!((diverted - 295_833.333_333_333).abs() < 1e-6);
    assert!((equity - 295_833.333_333_333).abs() < 1e-6);
}

/// Two failing tests at the same position with different caps each bind:
/// the 50% IC test diverts half of the residual R, then the 25% OC test
/// diverts a quarter of the R/2 left, so 0.625 R is diverted and 0.375 R
/// reaches equity (diverted / equity = 5/3). Merging both into one tier
/// under the first cap would split R 50/50.
#[test]
fn tests_with_different_caps_at_one_position_each_bind() {
    let deal = clo(Vec::new());
    let mut waterfall = junior_fee_waterfall();
    waterfall.insert_coverage_test(CoverageTestSpec {
        divert_pct: Some(50.0),
        ..CoverageTestSpec::ic("A", 5.0).after_junior_fees()
    });
    // OC = 100M / 60M = 1.67x against a 3x trigger: the cure (pay A down
    // to 33.3M) far exceeds the residual, so only the cap binds.
    waterfall.insert_coverage_test(CoverageTestSpec {
        divert_pct: Some(25.0),
        ..CoverageTestSpec::oc("A", 3.0).after_junior_fees()
    });
    let test_tiers: Vec<Vec<&str>> = waterfall
        .tiers
        .iter()
        .filter(|tier| tier.payment_type == PaymentType::CoverageTest)
        .map(|tier| tier.tests.iter().map(|test| test.id.as_str()).collect())
        .collect();
    assert_eq!(test_tiers, vec![vec!["IC_A"], vec!["OC_A"]]);

    let (diverted, equity) = diverted_and_equity(&deal, &waterfall);
    // Apply the contractual caps in order to the same residual as above.
    assert!((diverted - 369_791.666_666_667).abs() < 1e-6);
    assert!((equity - 221_875.0).abs() < 1e-6);
}

/// A tier whose tests disagree on `divert_pct` diverts once, so one of the
/// caps could not apply: validation rejects it.
#[test]
fn a_tier_mixing_diversion_caps_is_rejected() {
    let mut waterfall = junior_fee_waterfall();
    waterfall.insert_coverage_test(CoverageTestSpec {
        divert_pct: Some(50.0),
        ..CoverageTestSpec::ic("A", 5.0).after_junior_fees()
    });
    // Deliberately malformed input: a single tier cannot apply two caps.
    let mixed = waterfall
        .tiers
        .iter_mut()
        .find(|tier| tier.id == "junior_fees_coverage")
        .expect("junior fee coverage tier");
    mixed.tests.push(CoverageTestSpec {
        divert_pct: Some(25.0),
        ..CoverageTestSpec::oc("A", 3.0).after_junior_fees()
    });
    let deal = StructuredCredit {
        waterfall: Some(waterfall),
        ..clo(Vec::new())
    };
    let err = deal
        .validate_invariants()
        .expect_err("mixed caps in one tier must be rejected");
    assert!(err.to_string().contains("divert_pct"), "{err}");
}
