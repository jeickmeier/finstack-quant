//! A warehouse line against five first-lien loans: the borrowing base
//! excludes ineligible and over-concentrated collateral, a deficiency repays
//! the lender before the residual sees a cent, the commitment fee accrues on the
//! undrawn commitment, the term-out amortizes the facility sequentially,
//! and the instrument prices and reports its metrics through the registry.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::{
    AmortizationEvent, AssetBackedFacility, TermOutSpec,
};
use finstack_quant_valuations::instruments::fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AdvanceRate, BorrowingBaseRules, ConcentrationLimit, ConcentrationScope, EligibilityRule,
};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, DealType, LiquidationSpec, PoolAsset, ReinvestmentAssumptions, ReinvestmentCriteria,
    ReinvestmentPeriod,
};
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::ModelKey;
use finstack_quant_valuations::pricer::STANDARD;
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn market() -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Five bullet first-lien loans at 8%: 30/20/20/15/15M, each its own obligor.
fn collateral() -> AssetPool {
    let mut pool = AssetPool::new("WH-POOL", DealType::Clo, Currency::USD);
    for (i, size) in [
        30_000_000.0,
        20_000_000.0,
        20_000_000.0,
        15_000_000.0,
        15_000_000.0,
    ]
    .into_iter()
    .enumerate()
    {
        let mut loan = PoolAsset::floating_rate_loan(
            format!("L{i}"),
            usd(size),
            "USD-SOFR-3M",
            0.0,
            d(2032, 1, 1),
            DayCount::Act360,
            2,
        );
        loan.forward_curve_id = None;
        loan.reset_lag_days = None;
        loan.spread_bp = None;
        loan.rate = 0.08;
        loan.obligor_id = Some(format!("OBL-{i}"));
        loan.industry = Some(if i < 3 { "software" } else { "services" }.to_string());
        pool.assets.push(loan);
    }
    pool
}

fn rules() -> BorrowingBaseRules {
    BorrowingBaseRules {
        advance_rates: vec![AdvanceRate {
            asset_class: "first_lien_loan".to_string(),
            rate: 0.8,
            eligibility: EligibilityRule::default(),
        }],
        concentration_limits: vec![ConcentrationLimit {
            scope: ConcentrationScope::Obligor,
            max_pct: 20.0,
        }],
    }
}

/// Clean facility: 6% fixed, 50 bp commitment fee, quarterly, two-year revolving
/// period and a 24-month term-out; no prepayments or defaults.
fn facility(drawn: f64, commitment: f64) -> AssetBackedFacility {
    AssetBackedFacility::builder()
        .id(InstrumentId::new("WH-1".to_string()))
        .collateral(collateral())
        .borrowing_base_rules(rules())
        .commitment(usd(commitment))
        .drawn(usd(drawn))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .commitment_fee_bp(rust_decimal::Decimal::from(50))
        .closing_date(close())
        .revolving_end(d(2026, 1, 1))
        .maturity(d(2032, 1, 1))
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .calendar_id("nyse".into())
        .term_out(TermOutSpec { months: 24 })
        .liquidation_price_pct(100.0)
        .reinvestment(ReinvestmentPeriod {
            end: d(2026, 1, 1),
            is_active: true,
            criteria: ReinvestmentCriteria::default(),
            amortizing_tranches: Vec::new(),
            assumptions: Some(ReinvestmentAssumptions {
                spread_bp: 800.0,
                price_pct: 100.0,
                maturity_months: 96,
                forward_curve_id: None,
                reset_lag_days: None,
                all_in_floor_bp: None,
                day_count: DayCount::Act360,
            }),
        })
        .discount_curve_id(CurveId::new("USD-OIS".to_string()))
        .prepayment_spec(PrepaymentModelSpec::constant_cpr(0.0).expect("valid model"))
        .default_spec(DefaultModelSpec::constant_cdr(0.0).expect("valid model"))
        .recovery_spec(RecoveryModelSpec::constant(0.5, 6).expect("valid model"))
        .build()
        .expect("facility")
}

#[test]
fn borrowing_base_excludes_concentration_excess_and_ineligible_collateral() {
    let facility = facility(60_000_000.0, 100_000_000.0);
    let report = facility.borrowing_base().expect("report");
    // 100M eligible; OBL-0 holds 30M against a 20M cap -> 10M excess; 80% of 90M.
    assert!((report.eligible_collateral.amount() - 100_000_000.0).abs() < 1e-6);
    assert!((report.concentration_excess.amount() - 10_000_000.0).abs() < 1e-6);
    assert!((report.borrowing_base.amount() - 72_000_000.0).abs() < 1e-6);

    // A defaulted loan drops out of the eligible balance.
    let mut defaulted = facility.clone();
    defaulted.collateral.assets[4].defaulted = true;
    let report = defaulted.borrowing_base().expect("report");
    assert!((report.eligible_collateral.amount() - 85_000_000.0).abs() < 1e-6);
    // Cap is now 17M: OBL-0 (30M) and the two 20M obligors are trimmed to 17M
    // each -> 19M excess; base = 0.8 × 66M.
    assert!(
        (report.concentration_excess.amount() - 19_000_000.0).abs() < 1e-6,
        "excess {} base {}",
        report.concentration_excess.amount(),
        report.borrowing_base.amount()
    );
    assert!((report.borrowing_base.amount() - 52_800_000.0).abs() < 1e-6);

    // Collateral without a matching class is ineligible unless a "*" rate exists,
    // and a maturity limit knocks out long-dated collateral.
    let mut narrow = facility.clone();
    narrow.borrowing_base_rules.advance_rates[0].asset_class = "high_yield_bond".to_string();
    assert_eq!(
        narrow
            .borrowing_base()
            .expect("report")
            .borrowing_base
            .amount(),
        0.0
    );
    narrow.borrowing_base_rules.advance_rates.push(AdvanceRate {
        asset_class: "*".to_string(),
        rate: 0.5,
        eligibility: EligibilityRule {
            exclude_defaulted: true,
            max_maturity: Some(d(2030, 1, 1)),
            max_days_past_due: None,
            exclude_non_performing: true,
        },
    });
    assert_eq!(
        narrow
            .borrowing_base()
            .expect("report")
            .borrowing_base
            .amount(),
        0.0
    );
    narrow.borrowing_base_rules.advance_rates[1]
        .eligibility
        .max_maturity = None;
    assert!(
        (narrow
            .borrowing_base()
            .expect("report")
            .borrowing_base
            .amount()
            - 45_000_000.0)
            .abs()
            < 1e-6
    );

    // Live balances drive the base as the pool amortizes.
    let live: Vec<f64> = vec![15e6, 10e6, 10e6, 7.5e6, 7.5e6];
    let report = facility
        .borrowing_base_rules
        .evaluate(&facility.collateral, Some(&live))
        .expect("report");
    assert!((report.borrowing_base.amount() - 36_000_000.0).abs() < 1e-6);
}

/// Drawn above the borrowing base: every dollar of interest left after the
/// facility coupon repays the facility, and the residual receives nothing
/// until the deficiency is cured.
#[test]
fn borrowing_base_deficiency_forces_repayment_before_the_residual() {
    let deficient = facility(90_000_000.0, 100_000_000.0);
    assert!(
        deficient
            .borrowing_base()
            .expect("report")
            .borrowing_base
            .amount()
            < 90_000_000.0
    );
    let projection = deficient.project(&market(), close()).expect("projection");
    // Independently prepared 91-day ACT/360 cash ledger. USD 100M
    // collateral at 8%, USD 90M facility at 6%, remainder cures the
    // borrowing base deficiency before any distribution to equity.
    let first_date = d(2024, 4, 1);
    let first_period = &projection.diagnostics.periods[0];
    assert!((first_period.interest_collections.amount() - 2_022_222.222_222_222).abs() < 1e-6);
    let (principal_date, principal) = projection.facility.principal_flows[0];
    let (interest_date, interest) = projection.facility.interest_flows[0];
    assert_eq!(principal_date, first_date);
    assert_eq!(interest_date, first_date);
    assert!((principal.amount() - 657_222.222_222_222).abs() < 1e-6);
    assert!((interest.amount() - 1_365_000.0).abs() < 1e-6);
    assert!(
        projection
            .residual
            .cashflows
            .iter()
            .all(|(date, cash)| *date > first_date || cash.amount() == 0.0)
    );
    let test = &first_period.coverage_tests[0];
    assert_eq!(test.test_id, "BB_FACILITY");
    assert!(!test.passing);
    assert!((test.ratio.expect("a drawn facility") - 0.8).abs() < 1e-9);

    // A facility inside its borrowing base pays the residual from day one and
    // repays nothing while revolving.
    let covered = facility(60_000_000.0, 100_000_000.0);
    let projection = covered.project(&market(), close()).expect("projection");
    assert!(projection.diagnostics.periods[0].coverage_tests[0].passing);
    let first_date = projection.facility.cashflows[0].0;
    assert!(
        projection
            .facility
            .principal_flows
            .iter()
            .all(|(date, amount)| *date > d(2026, 1, 1) || amount.amount().abs() < 1e-6)
    );
    assert!(
        projection
            .residual
            .cashflows
            .iter()
            .any(|(date, amount)| *date == first_date && amount.amount() > 0.0)
    );
}

#[test]
fn commitment_fee_accrues_on_the_undrawn_commitment() {
    let facility = facility(60_000_000.0, 100_000_000.0);
    let projection = facility.project(&market(), close()).expect("projection");
    let period = &projection.facility.accrual_periods[0];
    // ACT/360 on USD 40M undrawn at 50 bp for the 91-day first quarter.
    let expected = 50_555.555_555_555_555;
    let (date, fee) = projection.commitment_fees[0];
    assert_eq!(date, period.payment_date);
    assert!(
        (fee.amount() - expected).abs() < 1e-6,
        "{} vs {expected}",
        fee.amount()
    );
    // The commitment ends with the revolving period: only accrual periods
    // starting before 2026-01-01 carry a fee.
    assert_eq!(projection.commitment_fees.len(), 8);
    assert!(projection.facility.accrual_periods.len() > 8);

    let lender: Vec<_> = projection.lender_cashflows().expect("lender flows");
    // First 91-day ACT/360 quarter, USD 60M drawn at 6% with the
    // separate undrawn fee above. Dollar amounts rounded to 1e-9.
    assert!((projection.facility.interest_flows[0].1.amount() - 910_000.0).abs() < 1e-6);
    assert_eq!(lender[0].0, d(2024, 4, 1));
    assert!((lender[0].1.amount() - 960_555.555_555_556).abs() < 1e-6);

    let no_fee = {
        let mut f = facility;
        f.commitment_fee_bp = rust_decimal::Decimal::ZERO;
        f
    };
    assert!(
        no_fee
            .project(&market(), close())
            .expect("projection")
            .commitment_fees
            .is_empty()
    );
}

/// After revolving ends (here accelerated by a dated amortization event),
/// collateral principal repays the facility first; the residual only sees
/// principal once the facility is retired inside the term-out window.
#[test]
fn term_out_amortizes_the_facility_sequentially() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    facility.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.60).expect("valid model");
    facility.amortization_events = vec![AmortizationEvent::Date {
        date: d(2025, 1, 1),
    }];
    if let Some(reinv) = &mut facility.reinvestment {
        reinv.end = d(2025, 1, 1);
    }
    assert_eq!(facility.effective_revolving_end(), d(2025, 1, 1));
    assert_eq!(
        facility.repayment_date().expect("valid repayment date"),
        d(2027, 1, 1)
    );
    let deal = facility.synthesized_deal().expect("deal");
    assert_eq!(deal.maturity, d(2032, 1, 1));
    assert_eq!(
        deal.call_assumption.as_ref().map(|call| call.date),
        Some(d(2027, 1, 1))
    );
    assert_eq!(
        deal.pool.reinvestment_period.as_ref().map(|p| p.end),
        Some(d(2025, 1, 1))
    );

    let projection = facility.project(&market(), close()).expect("projection");
    // Revolving: no facility principal before the event date.
    let early: Vec<_> = projection
        .facility
        .principal_flows
        .iter()
        .filter(|(date, amount)| *date <= d(2025, 1, 1) && amount.amount().abs() >= 1e-6)
        .map(|(date, amount)| (*date, amount.amount()))
        .collect();
    let early_tests: Vec<_> = projection
        .diagnostics
        .periods
        .iter()
        .filter(|p| p.payment_date <= d(2025, 1, 1))
        .map(|p| {
            (
                p.payment_date,
                p.pool_balance.amount(),
                p.funding_account.amount(),
                p.coverage_tests.clone(),
            )
        })
        .collect();
    assert!(
        early.is_empty(),
        "early principal {early:?}; periods {early_tests:?}"
    );
    let total_principal = projection.facility.total_principal.amount();
    assert!(
        (total_principal - 60_000_000.0).abs() < 1e-6,
        "{total_principal}"
    );
    assert_eq!(projection.facility.final_balance.amount(), 0.0);
    let repaid_on = projection
        .facility
        .principal_flows
        .iter()
        .filter(|(_, amount)| amount.amount() > 0.0)
        .map(|(date, _)| *date)
        .max()
        .expect("repayment dates");
    assert!(repaid_on <= d(2027, 1, 1));
    // Sequential: the residual receives principal only once the facility is gone.
    let residual_principal_start = projection
        .residual
        .principal_flows
        .iter()
        .filter(|(_, amount)| amount.amount() > 0.0)
        .map(|(date, _)| *date)
        .min();
    assert!(residual_principal_start.is_some_and(|date| date >= repaid_on));
}

#[test]
fn facility_prices_and_reports_metrics_through_the_registry() {
    let facility = facility(60_000_000.0, 100_000_000.0);
    let market = market();
    let value = facility.base_value(&market, close()).expect("value");
    assert!(
        value.amount() > 55_000_000.0 && value.amount() < 70_000_000.0,
        "{}",
        value.amount()
    );

    let registry = STANDARD.pricers();
    let result = registry
        .price_with_metrics(
            &facility,
            ModelKey::Discounting,
            &market,
            close(),
            &[
                MetricId::AbfBorrowingBase,
                MetricId::AbfBorrowingBaseCushion,
                MetricId::AbfAdvanceRateUtilization,
                MetricId::AbfFacilityIrr,
                MetricId::AbfResidualIrr,
                MetricId::Dv01,
            ],
            Default::default(),
        )
        .expect("priced");
    assert_eq!(result.value, value);
    let metric = |id: MetricId| result.metric(id).expect("metric");
    assert!((metric(MetricId::AbfBorrowingBase) - 72_000_000.0).abs() < 1e-6);
    assert!((metric(MetricId::AbfBorrowingBaseCushion) - 16.666_666_666_666_668).abs() < 1e-9);
    assert!((metric(MetricId::AbfAdvanceRateUtilization) - 0.833_333_333_333_333_4).abs() < 1e-12);
    let irr = metric(MetricId::AbfFacilityIrr);
    assert!(
        irr > 0.055 && irr < 0.075,
        "a 6% par facility earns ~6%: {irr}"
    );
    assert!(metric(MetricId::AbfResidualIrr).is_finite());
    assert!(metric(MetricId::Dv01) < 0.0);

    // JSON round trip through the canonical envelope.
    let json = serde_json::to_string(&InstrumentEnvelope::new(
        InstrumentJson::AssetBackedFacility(Box::new(facility.clone())),
    ))
    .expect("serialize");
    let envelope: InstrumentEnvelope = serde_json::from_str(&json).expect("deserialize");
    match envelope.instrument {
        InstrumentJson::AssetBackedFacility(parsed) => {
            assert_eq!(parsed.drawn, facility.drawn);
            assert_eq!(parsed.borrowing_base_rules, facility.borrowing_base_rules);
        }
        other => panic!("unexpected instrument {}", other.type_tag()),
    }
    let example = AssetBackedFacility::example().expect("example facility builds");
    example.validate_invariants().expect("example validates");
    assert_eq!(
        example
            .closing_date
            .add_months(24)
            .expect("valid date shift"),
        example.revolving_end
    );
}

/// A dated amortization event ends the commitment with the revolving
/// period: no commitment fee accrues on accrual periods starting after it.
#[test]
fn commitment_fee_stops_at_a_dated_amortization_event() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    facility.amortization_events = vec![AmortizationEvent::Date {
        date: d(2025, 1, 1),
    }];
    if let Some(reinv) = &mut facility.reinvestment {
        reinv.end = d(2025, 1, 1);
    }
    let projection = facility.project(&market(), close()).expect("projection");
    assert!(
        projection
            .commitment_fees
            .iter()
            .all(|(date, _)| *date <= d(2025, 1, 15)),
        "fees after the event: {:?}",
        projection.commitment_fees
    );
    assert_eq!(
        projection.commitment_fees.len(),
        4,
        "four quarterly accruals before the event"
    );
}

/// A non-performing loan (an unresolved liquidation timeline) is ineligible
/// like a defaulted one: with the 15M loan in workout the base is 52.8M.
#[test]
fn a_non_performing_loan_is_ineligible_until_it_resolves() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    facility.collateral.assets[4].liquidation = Some(LiquidationSpec {
        months_to_resolution: 12,
        resolution_date: None,
        anchor: Default::default(),
        proceeds_pct: 60.0,
        carry_cost_pct: 5.0,
        reperformance_prob: 0.0,
        modified_rate: None,
    });
    let report = facility.borrowing_base().expect("report");
    assert!((report.eligible_collateral.amount() - 85_000_000.0).abs() < 1e-6);
    assert!((report.borrowing_base.amount() - 52_800_000.0).abs() < 1e-6);

    let mut lenient = facility.clone();
    lenient.borrowing_base_rules.advance_rates[0]
        .eligibility
        .exclude_non_performing = false;
    assert!(
        (lenient
            .borrowing_base()
            .expect("report")
            .eligible_collateral
            .amount()
            - 100_000_000.0)
            .abs()
            < 1e-6
    );
}

/// An excess-spread event (three recorded periods below the floor, so the
/// fourth payment date, month 12) starts the 24-month term-out clock there:
/// the facility is repaid by month 36, well before the scheduled 2028
/// term-out end.
#[test]
fn an_amortization_event_starts_the_term_out_clock() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    // A floor no deal can meet fails after three periods.
    facility.amortization_events = vec![AmortizationEvent::ExcessSpread {
        min_excess_spread_3m: 1.0,
    }];
    facility.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
    let projection = facility.project(&market(), close()).expect("projection");
    let event = projection
        .diagnostics
        .early_amortization_date
        .expect("the excess-spread event fires");
    // Rec 13: min_excess_spread_3m integrates three completed calendar months,
    // so on a quarterly facility the first completed quarter satisfies the window
    // and the event fires on the second payment date (2024-07-01).
    assert!(
        event >= d(2024, 7, 1) && event < d(2024, 8, 1),
        "second payment date after 3 completed calendar months: {event}"
    );
    let repaid_on = projection
        .facility
        .principal_flows
        .iter()
        .filter(|(_, amount)| amount.amount() > 0.0)
        .map(|(date, _)| *date)
        .max()
        .expect("repayment dates");
    assert!(
        repaid_on >= event.add_months(24).expect("valid date shift")
            && repaid_on < event.add_months(25).expect("valid date shift"),
        "the term-out ends 24 months after the event: {repaid_on}"
    );
    assert!(
        repaid_on < d(2028, 1, 1),
        "before the scheduled term-out end"
    );
    assert!(projection.facility.final_balance.amount().abs() < 1e-6);
    let total_principal = projection.facility.total_principal.amount();
    assert!((total_principal - 60_000_000.0).abs() < 1e-6);
}

/// A scheduled 10M draw lifts the facility balance and its interest, and
/// shows up as a lender outflow.
#[test]
fn a_scheduled_draw_lifts_the_facility_balance_and_interest() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    facility.draws = vec![DrawEvent {
        date: d(2025, 1, 1),
        amount: usd(10_000_000.0),
    }];
    let projection = facility.project(&market(), close()).expect("projection");
    assert_eq!(projection.draws.len(), 1);
    let (draw_date, draw_amount) = projection.draws[0];
    assert!(draw_date >= d(2025, 1, 1) && draw_date < d(2025, 2, 1));
    assert!((draw_amount.amount() - 10_000_000.0).abs() < 1e-6);
    let lender: Vec<_> = projection.lender_cashflows().expect("lender flows");
    let on_draw_date = lender
        .iter()
        .find(|(date, _)| *date == draw_date)
        .map(|(_, amount)| amount.amount())
        .expect("lender flow on the draw date");
    assert!(
        on_draw_date < 0.0,
        "the draw is a lender outflow net of the coupon: {on_draw_date}"
    );
    // Interest after the draw accrues on 70M.
    let after = projection
        .facility
        .accrual_periods
        .iter()
        .find(|period| period.start >= draw_date)
        .expect("period after the draw");
    assert!((after.opening_balance.amount() - 70_000_000.0).abs() < 1e-6);
    let baseline = facility_baseline_interest(&facility, draw_date);
    let interest_after = projection
        .facility
        .interest_flows
        .iter()
        .find(|(date, _)| *date == after.payment_date)
        .map(|(_, amount)| amount.amount())
        .expect("interest after the draw");
    // The first full period after the January 2 draw runs Apr 1–Jul 1,
    // 91 ACT/360 days at 6% on USD 60M or USD 70M.
    assert!((baseline - 910_000.0).abs() < 1e-6);
    assert!((interest_after - 1_061_666.666_666_666_7).abs() < 1e-6);
    let total_principal = projection.facility.total_principal.amount();
    assert!(
        (total_principal - 70_000_000.0).abs() < 1e-6,
        "{total_principal}"
    );
}

/// Interest the undrawn facility pays on the first payment date after `date`.
fn facility_baseline_interest(facility: &AssetBackedFacility, date: Date) -> f64 {
    let mut undrawn = facility.clone();
    undrawn.draws.clear();
    let projection = undrawn.project(&market(), close()).expect("projection");
    let period = projection
        .facility
        .accrual_periods
        .iter()
        .find(|period| period.start >= date)
        .expect("period");
    projection
        .facility
        .interest_flows
        .iter()
        .find(|(flow_date, _)| *flow_date == period.payment_date)
        .map(|(_, amount)| amount.amount())
        .expect("interest")
}

/// Re-advancing to the borrowing base draws the line up to
/// `min(commitment, borrowing base)` each revolving period: 72M on the
/// first payment date, so 12M is drawn and the residual is unchanged.
#[test]
fn readvance_draws_up_to_the_borrowing_base_while_revolving() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    facility.readvance_to_borrowing_base = true;
    let projection = facility.project(&market(), close()).expect("projection");
    let (first_date, first_draw) = projection.draws[0];
    assert!(
        first_date < d(2024, 5, 1),
        "first payment date: {first_date}"
    );
    assert!(
        (first_draw.amount() - 12_000_000.0).abs() < 1e-6,
        "drawn to the 72M borrowing base: {}",
        first_draw.amount()
    );
    assert!(
        projection
            .draws
            .iter()
            .all(|(date, _)| *date <= d(2026, 1, 15)),
        "no re-advances after the revolving period: {:?}",
        projection.draws
    );
    // Reinvested advances expand collateral until the revolving period
    // ends. At 80% advance on 90% eligible, each successive draw is 72%
    // of the preceding draw. Offline seven-term series plus USD 60M opening.
    let draws = [
        12_000_000.0,
        8_640_000.0,
        6_220_800.0,
        4_478_976.0,
        3_224_862.72,
        2_321_901.158_4,
        1_671_768.834_048,
    ];
    assert_eq!(projection.draws.len(), draws.len());
    for ((_, draw), expected) in projection.draws.iter().zip(draws) {
        assert!((draw.amount() - expected).abs() < 1e-6);
    }
    assert!((projection.facility.total_principal.amount() - 98_558_308.712_448).abs() < 1e-6);
}

/// Offline ACT/360 lender schedule on USD 60M, increasing to 70M with
/// the fourth coupon, 50 bp on unused commitment through January 2026.
/// Sixteen NYSE payment dates (QuantLib 1.43), principal at the January
/// 2028 call, flat 5% continuous ACT/365F discounting. The original
/// relative PV tolerance allows for accrual and curve evaluation noise.
#[test]
fn price_is_the_npv_of_the_lender_flows_including_draws() {
    let mut facility = facility(60_000_000.0, 100_000_000.0);
    facility.draws = vec![DrawEvent {
        date: d(2025, 1, 1),
        amount: usd(10_000_000.0),
    }];
    let as_of = close();
    let projection = facility.project(&market(), as_of).expect("projection");
    let lender = projection.lender_cashflows().expect("lender flows");
    assert_eq!(lender.len(), 16);
    assert_eq!(lender[3].0, d(2025, 1, 2));
    // 60-digit Python Decimal: pre-draw 40M undrawn fee (51,111.111...) over 2024-10-01..2025-01-01
    // plus 70M coupon (1,073,333.333...) less 10M draw = -8,875,555.555555556 (d96e75f992).
    assert!((lender[3].1.amount() + 8_875_555.555_555_556).abs() < 1e-6);
    let expected: f64 = 63_020_131.781_593_31;

    let price = facility
        .base_value(&market(), as_of)
        .expect("price")
        .amount();
    assert!(
        (price - expected).abs() < 1e-6 * expected.abs(),
        "price {price} vs lender-flow NPV {expected}"
    );
    // The old schedule omitted the draw and overstated the price by its PV.
    assert!(
        (price - 72_517_669.006_925_43).abs() > 1_000_000.0,
        "price must not ignore the draw"
    );
}

/// A facility with an index pays floating coupons: its schedule tags the
/// interest `Floating`; a fixed-rate facility keeps `Fixed`.
#[test]
fn floating_facility_interest_is_tagged_floating() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let fixed = facility(60_000_000.0, 100_000_000.0);
    let mut floating = fixed.clone();
    floating.rate = RateSpec::Floating(finstack_quant_cashflows::builder::FloatingRateSpec {
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: Some(CurveId::new("USD-SOFR-3M".to_string())),
        spread_bp: rust_decimal::Decimal::from(250),
        gearing: rust_decimal::Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    });
    let fwd = ForwardCurve::flat(
        "USD-SOFR-3M",
        close(),
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("forward curve");
    let fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(close(), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixing");
    let market = market()
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(fixing);
    let kinds = |f: &AssetBackedFacility| -> Vec<CFKind> {
        f.cashflow_schedule(&market, close())
            .expect("schedule")
            .coupons()
            .map(|cf| cf.get_kind())
            .collect()
    };
    let floating_kinds = kinds(&floating);
    assert!(!floating_kinds.is_empty());
    assert!(floating_kinds.iter().all(|k| *k == CFKind::Floating));
    assert!(kinds(&fixed).iter().all(|k| *k == CFKind::Fixed));
}

#[test]
fn borrowing_base_items_and_amortization_events_validate_on_their_own() {
    let rate = |asset_class: &str, rate: f64| AdvanceRate {
        asset_class: asset_class.to_string(),
        rate,
        eligibility: EligibilityRule::default(),
    };
    assert!(rate("commercial_mortgage", 0.8).validate().is_ok());
    assert!(rate("", 0.8).validate().is_err());
    assert!(rate("commercial_mortgage", 1.5).validate().is_err());

    let limit = |max_pct: f64| ConcentrationLimit {
        scope: ConcentrationScope::Obligor,
        max_pct,
    };
    assert!(limit(100.0).validate().is_ok());
    assert!(limit(0.0).validate().is_err());
    assert!(limit(150.0).validate().is_err());

    let loss = |max_cumulative_loss: f64| AmortizationEvent::CumulativeLoss {
        max_cumulative_loss,
    };
    assert!(loss(0.04).validate().is_ok());
    assert!(loss(0.0).validate().is_err());
    assert!(loss(2.5).validate().is_err());
    assert!(
        AmortizationEvent::ExcessSpread {
            min_excess_spread_3m: f64::NAN
        }
        .validate()
        .is_err()
    );
}

#[test]
fn commitment_fee_clips_mid_period_end_and_preserves_payment_date() {
    let end = d(2024, 2, 15);
    for early_event in [false, true] {
        for frequency in [Tenor::quarterly(), Tenor::semi_annual()] {
            let mut f = facility(60_000_000.0, 100_000_000.0);
            f.frequency = frequency;
            if early_event {
                f.amortization_events = vec![AmortizationEvent::Date { date: end }];
            } else {
                f.revolving_end = end;
            }
            let projection = f.project(&market(), close()).expect("projection");
            let period = &projection.facility.accrual_periods[0];
            assert!(period.start < end && end < period.end);
            // 45 ACT/360 days on USD 40M undrawn at 50 bp.
            let expected = 25_000.0;
            assert_eq!(projection.commitment_fees.len(), 1);
            let (payment_date, fee) = projection.commitment_fees[0];
            assert_eq!(payment_date, period.payment_date);
            assert!(
                (fee.amount() - expected).abs() < 1e-6,
                "event={early_event}, frequency={frequency:?}: {} != {expected}",
                fee.amount()
            );
        }
    }
}

#[test]
fn commitment_fee_exact_period_end_charges_one_full_period() {
    let mut f = facility(60_000_000.0, 100_000_000.0);
    let projection = f.project(&market(), close()).expect("projection");
    let end = projection.facility.accrual_periods[0].end;
    let first_fee = projection.commitment_fees[0];
    f.revolving_end = end;
    let clipped = f.project(&market(), close()).expect("boundary projection");
    assert_eq!(clipped.commitment_fees.len(), 1);
    assert_eq!(clipped.commitment_fees[0], first_fee);
}
