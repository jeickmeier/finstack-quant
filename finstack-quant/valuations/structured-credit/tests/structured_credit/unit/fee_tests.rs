//! Subordinated and incentive management fees in the standard template: the
//! subordinated fee ranks after every note coupon, the incentive fee takes
//! its share of the residual once equity has earned its hurdle IRR. The
//! 2026-09-15 audit found `DealFees.subordinated_mgmt_fee_bp` inert and no
//! incentive fee at all, so CLO equity was overstated.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealFees, DealType, FundingSource, IncentiveFeeSpec, PoolAsset, StructuredCredit,
    Tranche, TrancheCashflows, TrancheStructure,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

const CLOSE: (i32, u8, u8) = (2024, 1, 1);

/// Five-class CLO on a flat 100M pool at 8% (no prepayments or defaults)
/// with the standard CLO fees, adjusted by `adjust`.
fn clo(adjust: impl FnOnce(&mut DealFees)) -> StructuredCredit {
    let close = d(CLOSE.0, CLOSE.1, CLOSE.2);
    let maturity = d(2032, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.08,
            maturity,
            DayCount::Act360,
        ));
    }
    let tr = |id: &str, a: f64, b: f64, sen: TrancheSeniority, bal: f64, cpn: f64| {
        Tranche::new(
            id,
            a,
            b,
            sen,
            usd(bal),
            RateSpec::Fixed {
                rate: finstack_quant_core::decimal::f64_to_decimal(cpn)
                    .expect("exact fixture rate"),
            },
            maturity,
        )
        .expect("tranche")
    };
    let tranches = TrancheStructure::new(vec![
        tr("A", 0.0, 60.0, TrancheSeniority::Senior, 60_000_000.0, 0.05),
        tr(
            "B",
            60.0,
            75.0,
            TrancheSeniority::Mezzanine,
            15_000_000.0,
            0.07,
        ),
        tr(
            "C",
            75.0,
            85.0,
            TrancheSeniority::Mezzanine,
            10_000_000.0,
            0.09,
        ),
        tr(
            "D",
            85.0,
            90.0,
            TrancheSeniority::Subordinated,
            5_000_000.0,
            0.12,
        ),
        tr(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            10_000_000.0,
            0.0,
        ),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-FEES".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse")
    .with_standard_fees()
    .expect("starter fees");
    let mut fees = deal.fees.take().expect("standard fees");
    adjust(&mut fees);
    deal.fees = Some(fees);
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 0).expect("valid model");
    deal
}

fn simulate(deal: &StructuredCredit) -> FxHashMap<String, TrancheCashflows> {
    let close = d(CLOSE.0, CLOSE.1, CLOSE.2);
    deal.run_simulation(&market(close), close)
        .map(|run| run.tranches)
        .expect("simulation")
}

#[test]
fn clo_template_ranks_junior_and_incentive_fee_tiers() {
    let waterfall = clo(|_| {}).create_waterfall().expect("waterfall");
    let ids: Vec<&str> = waterfall.tiers.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "fees",
            "A_interest",
            "B_interest",
            "C_interest",
            "D_interest",
            "junior_fees",
            "principal",
            "incentive_fee",
            "equity"
        ]
    );
    let funding = |id: &str| {
        waterfall
            .tiers
            .iter()
            .find(|t| t.id == id)
            .expect("tier")
            .effective_funding()
    };
    assert_eq!(funding("fees"), FundingSource::InterestThenPrincipal);
    assert_eq!(
        funding("junior_fees"),
        FundingSource::Interest,
        "the subordinated fee never draws on principal"
    );
    assert_eq!(funding("incentive_fee"), FundingSource::Interest);
}

#[test]
fn subordinated_fee_reduces_the_residual_by_its_accrual_each_period() {
    let with_fee = simulate(&clo(|fees| fees.incentive_fee = None));
    let without = simulate(&clo(|fees| {
        fees.subordinated_mgmt_fee_bp = 0.0;
        fees.incentive_fee = None;
    }));
    // Independent USD residuals with and without the 35 bp subordinated fee.
    // USD 100m at 8%, USD 5.55m of annual note coupons, 15 bp senior fee
    // on Act/360 and USD 12,500 trustee fee per quarter. Legal final has
    // zero fee base after the bullets mature, so check all 31 prior periods.
    let days_90 = (475_000.0, 562_500.0);
    let days_91 = (480_416.666_667, 568_888.888_889);
    let days_92 = (485_833.333_333, 575_277.777_778);
    let expected = [
        days_91, days_91, days_92, days_92, // 2024
        days_90, days_91, days_92, days_92, days_90, days_91, days_92, days_92, days_90, days_91,
        days_92, days_92, days_91, days_91, days_92, days_92, // 2028
        days_90, days_91, days_92, days_92, days_90, days_91, days_92, days_92, days_90, days_91,
        days_92,
    ];
    let paid = &with_fee["E"].interest_flows;
    let unfeed = &without["E"].interest_flows;
    assert_eq!(paid.len(), 32);
    assert_eq!(unfeed.len(), 32);
    for (index, (net, gross)) in expected.into_iter().enumerate() {
        let (date, actual_net) = paid[index];
        let (other_date, actual_gross) = unfeed[index];
        assert_eq!(date, other_date);
        assert!(
            (actual_net.amount() - net).abs() < 1.0,
            "net residual on {date} was {actual_net}"
        );
        assert!(
            (actual_gross.amount() - gross).abs() < 1.0,
            "gross residual on {date} was {actual_gross}"
        );
    }
    // All four notes accrue for 2,922 days on ACT/360 ahead of the fee.
    for (note, coupons) in [
        ("A", 24_350_000.0),
        ("B", 8_522_500.0),
        ("C", 7_305_000.0),
        ("D", 4_870_000.0),
    ] {
        for book in [&with_fee, &without] {
            assert!((book[note].total_interest.amount() - coupons).abs() < 1.0);
        }
    }
}

#[test]
fn incentive_fee_starts_once_equity_earns_the_hurdle() {
    let hurdle = 0.04;
    let with_incentive = simulate(&clo(|fees| {
        fees.subordinated_mgmt_fee_bp = 0.0;
        fees.incentive_fee = Some(IncentiveFeeSpec {
            hurdle_irr: hurdle,
            share: 0.20,
        });
    }));
    let without = simulate(&clo(|fees| {
        fees.subordinated_mgmt_fee_bp = 0.0;
        fees.incentive_fee = None;
    }));
    let paid = &with_incentive["E"].interest_flows;
    let gross = &without["E"].interest_flows;
    assert_eq!(paid.len(), 32);
    assert_eq!(gross.len(), 32);

    // Independent ACT/360 residual ledger on NYSE Following payment dates.
    // No manager incentive is payable for the first 19 quarters.
    let days_90 = usd(562_500.0);
    let days_91 = usd(568_888.888_888_889);
    let days_92 = usd(575_277.777_777_778);
    let distributions = [
        (d(2024, 4, 1), days_91),
        (d(2024, 7, 1), days_91),
        (d(2024, 10, 1), days_92),
        (d(2025, 1, 2), days_92),
        (d(2025, 4, 1), days_90),
        (d(2025, 7, 1), days_91),
        (d(2025, 10, 1), days_92),
        (d(2026, 1, 2), days_92),
        (d(2026, 4, 1), days_90),
        (d(2026, 7, 1), days_91),
        (d(2026, 10, 1), days_92),
        (d(2027, 1, 4), days_92),
        (d(2027, 4, 1), days_90),
        (d(2027, 7, 1), days_91),
        (d(2027, 10, 1), days_92),
        (d(2028, 1, 3), days_92),
        (d(2028, 4, 3), days_91),
        (d(2028, 7, 3), days_91),
        (d(2028, 10, 2), days_92),
    ];
    for (i, (date, expected)) in distributions.iter().enumerate() {
        for receipts in [paid, gross] {
            assert_eq!(receipts[i].0, *date);
            assert!((receipts[i].1.amount() - expected.amount()).abs() < 1.0);
        }
    }

    // Offline ACT/365F discounting at 4% leaves USD 186,243.90 to
    // clear on Jan 2. The manager takes 20% of the excess.
    let history = finstack_quant_valuations_structured_credit::structured_credit::EquityHistory {
        invested_on: d(2024, 1, 1),
        invested: usd(10_000_000.0),
        distributions: distributions.to_vec(),
    };
    let date = d(2029, 1, 2);
    let shortfall = history
        .hurdle_shortfall(date, days_92, hurdle)
        .expect("hurdle shortfall");
    assert!((shortfall.amount() - 186_243.903_079).abs() < 1.0);
    for (index, date, net, full) in [
        (19, date, 497_471.002_838, 575_277.777_778),
        (20, d(2029, 4, 2), 450_000.0, 562_500.0),
    ] {
        assert_eq!(paid[index].0, date);
        assert_eq!(gross[index].0, date);
        assert!((paid[index].1.amount() - net).abs() < 1.0);
        assert!((gross[index].1.amount() - full).abs() < 1.0);
    }
    // Lifetime coupon ledger includes the final trustee fee and no
    // senior management fee on the matured collateral.
    assert!((with_incentive["E"].total_interest.amount() - 16_852_026.558_394).abs() < 1.0);
    assert!((without["E"].total_interest.amount() - 18_306_666.666_667).abs() < 1.0);

    // Independent ACT/365F bisection on the two gross distribution dates.
    let irr = history.irr_with(date, days_92).expect("crossing IRR");
    assert!((irr - 0.052_989_222_474).abs() < 1e-8);
    let before = finstack_quant_valuations_structured_credit::structured_credit::EquityHistory {
        distributions: distributions[..18].to_vec(),
        ..history
    };
    let prev_irr = before
        .irr_with(d(2028, 10, 2), days_92)
        .expect("pre-hurdle IRR");
    assert!((prev_irr - 0.033_436_385_502).abs() < 1e-8);
}

/// Principal proceeds reaching equity share the incentive fee too: at
/// maturity the 100M pool pays down through the principal tier, the notes
/// take 90M and the manager (whose hurdle equity earned years earlier) takes
/// 20% of the 10M reaching equity.
#[test]
fn incentive_fee_shares_principal_proceeds_above_the_hurdle() {
    let deal = clo(|fees| {
        fees.subordinated_mgmt_fee_bp = 0.0;
        fees.incentive_fee = Some(IncentiveFeeSpec {
            hurdle_irr: 0.04,
            share: 0.20,
        });
    });
    let run = deal
        .run_simulation(
            &market(d(CLOSE.0, CLOSE.1, CLOSE.2)),
            d(CLOSE.0, CLOSE.1, CLOSE.2),
        )
        .expect("simulation");
    let equity_principal = run.tranches["E"].total_principal.amount();
    assert!(
        (equity_principal - 8_000_000.0).abs() < 1.0,
        "equity keeps 80% of its 10M principal: {equity_principal}"
    );
    for (id, principal) in [
        ("A", 60_000_000.0),
        ("B", 15_000_000.0),
        ("C", 10_000_000.0),
        ("D", 5_000_000.0),
    ] {
        assert_eq!(run.tranches[id].total_principal, usd(principal));
    }
    // Trustee fee and 20% of both residual coupon and principal at maturity.
    let last = run.diagnostics.periods.last().expect("periods");
    assert!((last.fees_paid.amount() - 2_135_222.222_222).abs() < 1.0);

    // During a revolving period principal is recycled, not shared.
    let mut revolving = clo(|fees| {
        fees.subordinated_mgmt_fee_bp = 0.0;
        fees.incentive_fee = Some(IncentiveFeeSpec {
            hurdle_irr: 0.0,
            share: 0.20,
        });
    });
    revolving.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.20).expect("valid model");
    revolving.pool.reinvestment_period = Some(
        finstack_quant_valuations_structured_credit::structured_credit::ReinvestmentPeriod {
            end: d(2028, 1, 1),
            is_active: true,
            criteria: Default::default(),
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
        },
    );
    let run = revolving
        .run_simulation(
            &market(d(CLOSE.0, CLOSE.1, CLOSE.2)),
            d(CLOSE.0, CLOSE.1, CLOSE.2),
        )
        .expect("simulation");
    for period in run
        .diagnostics
        .periods
        .iter()
        .filter(|period| period.payment_date <= d(2028, 1, 1))
    {
        assert!(
            period.reinvested_par.amount() > 0.0,
            "principal is recycled while revolving on {}",
            period.payment_date
        );
    }
}

/// `IncentiveFeeSpec.share` is a decimal fraction; a percent-style `20`
/// must be rejected rather than paying 20x the residual.
#[test]
fn incentive_fee_share_outside_unit_interval_is_rejected() {
    let deal = clo(|fees| {
        fees.incentive_fee = Some(IncentiveFeeSpec {
            hurdle_irr: 0.12,
            share: 20.0,
        });
    });
    let err = deal
        .create_waterfall()
        .expect_err("share = 20 is a percent, not a decimal");
    assert!(
        err.to_string().contains("fees.incentive_fee.share"),
        "error must name the wire path: {err}"
    );
}
