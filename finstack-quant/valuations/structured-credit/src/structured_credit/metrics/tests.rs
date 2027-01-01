use crate::structured_credit::{
    AssetPool, AssetType, CardPortfolioSpec, DealFees, DealType, PoolAsset, ReinvestmentCriteria,
    ReinvestmentPeriod, StandardDealParams, StructuredCredit, Tranche, TrancheStructure,
    pool_report,
};
use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RateSpec, RecoveryModelSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::InstrumentType;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use std::sync::Arc;
use time::Month;

use super::deal_specific::{
    AbsChargeOffCalculator, AbsCreditEnhancementCalculator, AbsExcessSpreadCalculator,
    AbsPaymentRateCalculator, CmbsDscrCalculator,
};
use super::pool::{CdrCalculator, CloWarfCalculator, CprCalculator};

/// Pool and deal-level metrics that compute purely from the deal model are
/// reachable through the registry, so `price_instrument` and
/// `list_standard_metrics` surface them by id without extra wiring.
#[test]
fn data_complete_deal_metrics_are_registered_for_structured_credit() {
    let registry = crate::STRUCTURED_CREDIT.metrics();
    for id in [
        MetricId::CloWas,
        MetricId::AbsChargeOff,
        MetricId::AbsDelinquency,
        MetricId::AbsExcessSpread,
        MetricId::AbsPaymentRate,
        MetricId::AbsCreditEnhancement,
    ] {
        assert!(
            registry.is_applicable(&id, InstrumentType::StructuredCredit),
            "metric {id} should be registered for StructuredCredit"
        );
    }
}

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn rating_factors() -> finstack_quant_models::credit::RatingFactorTable {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../models/tests/data/rating_factors.json"
    )))
    .expect("synthetic rating-factor snapshot")
}

fn empty_metric_context(instrument: StructuredCredit, as_of: Date) -> MetricContext {
    MetricContext::new(
        Arc::new(instrument),
        Arc::new(MarketContext::new()),
        as_of,
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    )
}

fn cmbs_close() -> Date {
    d(2024, 1, 1)
}

fn cmbs_maturity() -> Date {
    d(2032, 1, 1)
}

/// A 10M interest-only commercial mortgage at 8%, 30/360: a
/// `CommercialMortgage` row whose interest-only window runs to maturity.
fn cmbs_loan(id: &str, maturity: Date) -> PoolAsset {
    let mut loan =
        PoolAsset::fixed_rate_bond(id, usd(10_000_000.0), 0.08, maturity, DayCount::Thirty360);
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    loan.io_months = Some(cmbs_close().months_until(maturity).expect("forward range"));
    loan
}

const CMBS_TRANCHES_10M: [f64; 3] = [7_000_000.0, 2_000_000.0, 1_000_000.0];
const CMBS_TRANCHES_20M: [f64; 3] = [14_000_000.0, 4_000_000.0, 2_000_000.0];
const CMBS_TRANCHES_100M: [f64; 3] = [70_000_000.0, 20_000_000.0, 10_000_000.0];

/// CMBS on `loans`: A 70% at 6%, B 20% at 9%, E 10%; fee-free, no
/// prepayments or defaults unless a test says otherwise.
fn cmbs_deal(loans: Vec<PoolAsset>, [senior, mezz, equity]: [f64; 3]) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Cmbs, Currency::USD);
    pool.assets = loans;
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            70.0,
            TrancheSeniority::Senior,
            usd(senior),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            },
            cmbs_maturity(),
        )
        .expect("A"),
        Tranche::new(
            "B",
            70.0,
            90.0,
            TrancheSeniority::Mezzanine,
            usd(mezz),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(9, 2),
            },
            cmbs_maturity(),
        )
        .expect("B"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(equity),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            cmbs_maturity(),
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        DealType::Cmbs,
        StandardDealParams {
            id: "CMBS-T14".into(),
            pool,
            tranches,
            closing_date: cmbs_close(),
            maturity: cmbs_maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    deal.fees = None;
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal
}

/// Loan-level NOI drives the pool DSCR: interest-only debt service is the
/// coupon on the balance, level-pay debt service is twelve contractual
/// payments.
#[test]
fn dscr_comes_from_loan_level_noi_and_debt_service() {
    let mut io_loan = cmbs_loan("L1", cmbs_maturity());
    io_loan.noi = Some(usd(1_200_000.0));
    let mut level_loan = cmbs_loan("L2", cmbs_maturity());
    level_loan.io_months = None;
    level_loan.contractual_payment = Some(usd(100_000.0));
    level_loan.noi = Some(usd(1_466_666.666_666_666_7));
    let deal = cmbs_deal(vec![io_loan, level_loan], CMBS_TRANCHES_20M);

    let mut context = MetricContext::new(
        Arc::new(deal),
        Arc::new(MarketContext::new()),
        cmbs_close(),
        usd(0.0),
        MetricContext::default_config(),
    );
    let dscr = CmbsDscrCalculator::new()
        .calculate(&mut context)
        .expect("dscr");
    // (1.2M + 1.4667M) / (0.8M + 1.2M)
    assert!((dscr - 1.333_333_333_333_333_3).abs() < 1e-9, "{dscr}");

    let mut without_noi = MetricContext::new(
        Arc::new(cmbs_deal(
            vec![cmbs_loan("L1", cmbs_maturity())],
            CMBS_TRANCHES_10M,
        )),
        Arc::new(MarketContext::new()),
        cmbs_close(),
        usd(0.0),
        MetricContext::default_config(),
    );
    let err = CmbsDscrCalculator::new()
        .calculate(&mut without_noi)
        .expect_err("no NOI anywhere");
    assert!(err.to_string().contains("pool.assets[].noi"));
}

/// DSCR on live terms: a floating SOFR + 300 loan at a flat 4.3% curve pays
/// about 7.3% (not its 3% spread alone), and a level-pay loan's debt service
/// is twelve level payments over its remaining schedule, resolved as of the
/// valuation date rather than from the closing coupon.
#[test]
fn dscr_uses_the_live_floating_coupon_and_the_amortization_schedule() {
    let mut floating = PoolAsset::floating_rate_loan(
        "F1",
        usd(100_000_000.0),
        "USD-SOFR-3M",
        300.0,
        cmbs_maturity(),
        DayCount::Act360,
        2,
    );
    floating.asset_type = AssetType::CommercialMortgage { ltv: None };
    floating.io_months = Some(
        cmbs_close()
            .months_until(cmbs_maturity())
            .expect("forward range"),
    );
    floating.noi = Some(usd(8_000_000.0));
    let sofr = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(cmbs_close())
        .day_count(DayCount::Act360)
        .index_tenor(Tenor::quarterly())
        .knots([(0.0, 1.0), (10.0, 0.650_509_094_723_316_5)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    let market = MarketContext::new()
        .insert(sofr)
        .expect("insert market curve");
    let mut context = MetricContext::new(
        Arc::new(cmbs_deal(vec![floating], CMBS_TRANCHES_100M)),
        Arc::new(market.clone()),
        cmbs_close(),
        usd(0.0),
        MetricContext::default_config(),
    );
    let dscr = CmbsDscrCalculator::new()
        .calculate(&mut context)
        .expect("dscr");
    assert!(
        (dscr - 1.095_890_410_958_904).abs() < 0.01,
        "8M NOI over 7.3% on 100M: {dscr}, not the spread-only 2.667"
    );

    // A level-pay 8% loan on a 30-year schedule: twelve level payments.
    let mut amortizing = PoolAsset::fixed_rate_bond(
        "A1",
        usd(10_000_000.0),
        0.08,
        cmbs_maturity(),
        DayCount::Thirty360,
    );
    amortizing.asset_type = AssetType::CommercialMortgage { ltv: None };
    amortizing.amortization_term_months = Some(360);
    amortizing.noi = Some(usd(1_200_000.0));

    // Offline 360-month level-payment schedule at 8% on USD 10M.
    let mut context = MetricContext::new(
        Arc::new(cmbs_deal(vec![amortizing], CMBS_TRANCHES_10M)),
        Arc::new(market),
        cmbs_close(),
        usd(0.0),
        MetricContext::default_config(),
    );
    let dscr = CmbsDscrCalculator::new()
        .calculate(&mut context)
        .expect("dscr");
    assert!(
        (dscr - 1.362_834_941_339_629).abs() < 1e-6,
        "NOI over twelve level payments: {dscr}"
    );
}

fn cmbs_instrument() -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Cmbs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "MORTGAGE-1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        DayCount::Thirty360,
    ));

    let tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let tranches = TrancheStructure::new(vec![tranche]).unwrap();

    StructuredCredit::new_standard(
        DealType::Cmbs,
        StandardDealParams {
            id: "CMBS-TEST".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
}

fn abs_instrument() -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "AUTO-1",
        Money::new(80_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        DayCount::Thirty360,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "AUTO-2",
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        DayCount::Thirty360,
    ));

    let senior = Tranche::new(
        "A",
        0.0,
        80.0,
        TrancheSeniority::Senior,
        Money::new(80_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let subordinate = Tranche::new(
        "B",
        80.0,
        100.0,
        TrancheSeniority::Subordinated,
        Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(8, 2),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    let tranches = TrancheStructure::new(vec![senior, subordinate]).unwrap();

    StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "ABS-TEST".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
}

#[test]
fn test_abs_deal_specific_calculators_return_expected_values() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut abs = abs_instrument();
    abs.pool.original_balance =
        Some(Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"));
    abs.pool.cumulative_defaults =
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture");

    let charge_off = AbsChargeOffCalculator
        .calculate(&mut empty_metric_context(abs.clone(), as_of))
        .unwrap();
    let credit_enhancement = AbsCreditEnhancementCalculator
        .calculate(&mut empty_metric_context(abs, as_of))
        .unwrap();

    assert_eq!(charge_off, 5.0);
    assert!((credit_enhancement - 20.0).abs() < 1e-12);
}

#[test]
fn test_abs_charge_off_and_credit_enhancement_handle_zero_balances() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut empty_pool = AssetPool::new("EMPTY", DealType::Abs, Currency::USD);
    empty_pool.cumulative_defaults =
        Money::new(10_000.0, Currency::USD).expect("valid money fixture");
    let mut paid_off_tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::from((1_000_000_i64, Currency::USD)),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    paid_off_tranche.current_balance = Money::from((0_i64, Currency::USD));
    let empty_abs = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "ABS-EMPTY".into(),
            pool: empty_pool,
            tranches: TrancheStructure::new(vec![paid_off_tranche]).unwrap(),
            closing_date: as_of,
            maturity: Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");

    let charge_off =
        AbsChargeOffCalculator.calculate(&mut empty_metric_context(empty_abs.clone(), as_of));
    let credit_enhancement =
        AbsCreditEnhancementCalculator.calculate(&mut empty_metric_context(empty_abs, as_of));

    assert!(
        charge_off.is_err(),
        "abs_charge_off must be unavailable when original_balance is missing/zero"
    );
    assert!(
        credit_enhancement.is_err(),
        "abs_credit_enhancement must be unavailable when collateral is zero"
    );
}

#[test]
fn test_cmbs_dscr_calculator_uses_loan_level_noi() {
    // The fixture loan is a non-amortizing 5% fixed-rate bond on 10mm par, so
    // its annual debt service is interest only: 10_000_000 * 0.05 = 500_000.
    let mut cmbs = cmbs_instrument();
    cmbs.pool.assets[0].noi =
        Some(Money::new(675_000.0, Currency::USD).expect("valid money fixture"));

    let dscr = CmbsDscrCalculator::new()
        .calculate(&mut empty_metric_context(
            cmbs,
            Date::from_calendar_date(2025, Month::January, 1).unwrap(),
        ))
        .unwrap();

    assert!((dscr - 1.35).abs() < 1e-12);
}

#[test]
fn test_cmbs_dscr_requires_loan_noi_and_matching_currency() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let missing = CmbsDscrCalculator::new()
        .calculate(&mut empty_metric_context(cmbs_instrument(), as_of))
        .expect_err("a pool without loan NOI should be rejected");
    assert!(missing.to_string().contains("pool.assets[].noi"));

    let mut mismatch = cmbs_instrument();
    let mut second = mismatch.pool.assets[0].clone();
    second.id = "MORTGAGE-2".into();
    second.noi = Some(Money::new(675_000.0, Currency::EUR).expect("valid money fixture"));
    mismatch.pool.assets[0].noi =
        Some(Money::new(675_000.0, Currency::USD).expect("valid money fixture"));
    mismatch.pool.assets.push(second);
    let err = CmbsDscrCalculator::new()
        .calculate(&mut empty_metric_context(mismatch, as_of))
        .expect_err("currency mismatch should be rejected");
    assert!(matches!(
        err,
        finstack_quant_core::Error::CurrencyMismatch { .. }
    ));

    let mut zero_service = cmbs_instrument();
    zero_service.pool.assets[0].rate = 0.0;
    zero_service.pool.assets[0].noi =
        Some(Money::new(675_000.0, Currency::USD).expect("valid money fixture"));
    let err = CmbsDscrCalculator::new()
        .calculate(&mut empty_metric_context(zero_service, as_of))
        .expect_err("zero debt service should be rejected");
    assert!(err.to_string().contains("positive loan debt service"));
}

fn card_close() -> Date {
    d(2024, 1, 1)
}

fn card_maturity() -> Date {
    d(2029, 1, 1)
}

fn card_market() -> MarketContext {
    let curve =
        DiscountCurve::flat("USD-OIS", card_close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn card_spec(charge_off: f64) -> CardPortfolioSpec {
    CardPortfolioSpec::new(0.15, 0.18, charge_off)
}

fn card_fees(servicing_fee_bp: f64) -> DealFees {
    DealFees {
        trustee_fee: usd(0.0),
        senior_mgmt_fee_bp: 0.0,
        subordinated_mgmt_fee_bp: 0.0,
        servicing_fee_bp,
        master_servicer_fee_bp: None,
        special_servicer_fee_bp: None,
        workout_fee_pct: None,
        liquidation_fee_pct: None,
        incentive_fee: None,
    }
}

fn card_trust(spec: CardPortfolioSpec, revolving_end: Date) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Card, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("R{i}"),
            usd(10_000_000.0),
            0.0,
            card_maturity(),
            DayCount::Thirty360,
        ));
    }
    pool.reinvestment_period = Some(ReinvestmentPeriod {
        end: revolving_end,
        is_active: true,
        criteria: ReinvestmentCriteria::default(),
        amortizing_tranches: Vec::new(),
        assumptions: Some(crate::structured_credit::ReinvestmentAssumptions {
            spread_bp: 0.0,
            price_pct: 100.0,
            maturity_months: 120,
            forward_curve_id: None,
            reset_lag_days: None,
            all_in_floor_bp: None,
            day_count: DayCount::Act360,
        }),
    });
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(90_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            card_maturity(),
        )
        .expect("A"),
        Tranche::new(
            "E",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(10_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            card_maturity(),
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit {
        fees: Some(card_fees(0.0)),
        // The ABS constructor explicitly supports Card collateral.
        ..StructuredCredit::new_standard(
            DealType::Abs,
            StandardDealParams {
                id: "CARD-MT".into(),
                pool,
                tranches,
                closing_date: card_close(),
                maturity: card_maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse")
    };
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    deal.credit_model.card = Some(spec);
    deal
}

fn card_metric_context(deal: StructuredCredit) -> MetricContext {
    MetricContext::new(
        Arc::new(deal),
        Arc::new(card_market()),
        card_close(),
        usd(0.0),
        MetricContext::default_config(),
    )
}

/// Excess spread = yield − weighted note coupon − servicing − charge-offs:
/// 18% − (90M × 5%) / 100M − 1% − 5% = 7.5% per annum; the payment rate
/// metric reports the monthly rate in percent.
#[test]
fn static_excess_spread_and_payment_rate_metrics_match_the_hand_computation() {
    let deal = StructuredCredit {
        fees: Some(card_fees(100.0)),
        ..card_trust(card_spec(0.05), d(2027, 1, 1))
    };

    let excess = AbsExcessSpreadCalculator
        .calculate(&mut card_metric_context(deal.clone()))
        .expect("excess spread");
    let payment_rate = AbsPaymentRateCalculator
        .calculate(&mut card_metric_context(deal))
        .expect("payment rate");

    assert!((excess - 7.5).abs() < 1e-9, "excess spread {excess}");
    assert!(
        (payment_rate - 15.0).abs() < 1e-12,
        "payment rate {payment_rate}"
    );

    let mut plain = card_trust(card_spec(0.05), d(2027, 1, 1));
    plain.credit_model.card = None;
    assert!(
        AbsExcessSpreadCalculator
            .calculate(&mut card_metric_context(plain))
            .is_err()
    );
}

fn pool_maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn pool_as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn pool_tranche_structure() -> TrancheStructure {
    let tranche = Tranche::new(
        "A",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(8_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(4, 2),
        },
        pool_maturity_date(),
    )
    .unwrap();
    TrancheStructure::new(vec![tranche]).unwrap()
}

#[test]
fn test_clo_warf_calculator_matches_weighted_average_factors() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD)
        .with_rating_factor_table(rating_factors());
    pool.assets.push(
        PoolAsset::fixed_rate_bond(
            "B1",
            Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            pool_maturity_date(),
            DayCount::Thirty360,
        )
        .with_rating(CreditRating::BB),
    );
    pool.assets.push(
        PoolAsset::fixed_rate_bond(
            "B2",
            Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"),
            0.08,
            pool_maturity_date(),
            DayCount::Thirty360,
        )
        .with_rating(CreditRating::B),
    );

    let instrument = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "TEST_CLO_WARF".into(),
            pool,
            tranches: pool_tranche_structure(),
            closing_date: pool_as_of(),
            maturity: pool_maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let mut context = empty_metric_context(instrument, pool_as_of());

    let warf = CloWarfCalculator.calculate(&mut context).unwrap();
    // Hand-weighted rating factors 1,350 (BB) and 2,720 (B), 5:3 by face.
    let expected = 1_863.75;

    assert!(
        (warf - expected).abs() < 1e-10,
        "Expected WARF {expected}, got {warf}"
    );
}

#[test]
fn test_pool_report_warf_equals_the_clo_warf_metric() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD)
        .with_rating_factor_table(rating_factors());
    let bond = |id: &str, balance: f64| {
        PoolAsset::fixed_rate_bond(
            id,
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            0.06,
            pool_maturity_date(),
            DayCount::Thirty360,
        )
    };
    pool.assets
        .push(bond("BB", 500.0).with_rating(CreditRating::BB));
    pool.assets
        .push(bond("B", 300.0).with_rating(CreditRating::B));
    let mut defaulted = bond("DEFAULTED", 200.0).with_rating(CreditRating::CCC);
    defaulted.defaulted = true;
    defaulted.default_date = Some(pool_as_of());
    defaulted.recovery_amount = Some(Money::new(50.0, Currency::USD).expect("valid money fixture"));
    pool.assets.push(defaulted);
    let report = pool_report(&pool, pool_as_of()).expect("report");

    let instrument = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "TEST_POOL_REPORT_WARF".into(),
            pool,
            tranches: pool_tranche_structure(),
            closing_date: pool_as_of(),
            maturity: pool_maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let metric = CloWarfCalculator
        .calculate(&mut empty_metric_context(instrument, pool_as_of()))
        .unwrap();

    // Weights 500 BB and 300 B on the performing balance.
    assert_eq!(report.warf, Some(1_863.75));
    assert_eq!(metric, 1_863.75);
}

#[test]
fn test_clo_warf_calculator_requires_a_snapshot_and_covered_ratings() {
    let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "UNRATED",
        Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
        0.07,
        pool_maturity_date(),
        DayCount::Thirty360,
    ));

    let instrument = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "TEST_CLO_UNRATED".into(),
            pool,
            tranches: pool_tranche_structure(),
            closing_date: pool_as_of(),
            maturity: pool_maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    let mut context = empty_metric_context(instrument.clone(), pool_as_of());
    let missing = CloWarfCalculator.calculate(&mut context).unwrap_err();
    assert!(missing.to_string().contains("rating_factor_table"));

    let mut selected = instrument;
    selected.pool.rating_factor_table = Some(rating_factors());
    let mut context = empty_metric_context(selected, pool_as_of());
    let incomplete = CloWarfCalculator.calculate(&mut context).unwrap_err();
    assert!(incomplete.to_string().contains("coverage"));
}

#[test]
fn test_rmbs_cpr_and_cdr_use_current_deal_seasoning() {
    let mut pool = AssetPool::new("POOL", DealType::Rmbs, Currency::USD);
    // Seasoning is weighted over actual collateral, so supply the mortgage
    // whose six-month age is being measured rather than an empty pool.
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "MORTGAGE",
        Money::from((1_000_000_i64, Currency::USD)),
        0.05,
        pool_maturity_date(),
        DayCount::Thirty360,
    ));
    let mut instrument = StructuredCredit::new_standard(
        DealType::Rmbs,
        StandardDealParams {
            id: "TEST_RMBS_SPEEDS".into(),
            pool,
            tranches: pool_tranche_structure(),
            closing_date: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
            maturity: pool_maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    instrument.credit_model.prepayment_spec = PrepaymentModelSpec::psa(1.0).expect("valid model");
    instrument.credit_model.default_spec = DefaultModelSpec::sda_age(1.0).expect("valid model");

    let mut context = MetricContext::new(
        Arc::new(instrument),
        Arc::new(MarketContext::new()),
        Date::from_calendar_date(2025, Month::July, 1).unwrap(),
        Money::new(0.0, Currency::USD).expect("valid money fixture"),
        MetricContext::default_config(),
    );

    let cpr = CprCalculator.calculate(&mut context).unwrap();
    let cdr = CdrCalculator.calculate(&mut context).unwrap();

    assert!(
        (cpr - 0.012).abs() < 1e-12,
        "six-month 100 PSA CPR should be 1.2%, got {cpr}"
    );
    assert!(
        (cdr - 0.0012).abs() < 1e-12,
        "six-month 100 SDA CDR should be 0.12%, got {cdr}"
    );
}
