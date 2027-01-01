//! Loss-allocation policy: CLO/ABS notes carry par until legal final
//! (`ParPreserving`), RMBS/CMBS notes are written down at default
//! (`WriteDown`). The 2026-09-15 audit found every deal type written down at
//! default, so a CLO Class D lost its coupon while equity kept receiving
//! residual cash.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, LossAllocationPolicy, LossRecognition, NonWaterfallSource, PoolAsset,
    StepDownSpec, StepDownTrigger, StructuredCredit, Tranche, TrancheStructure, WaterfallRules,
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

/// Five-class CLO from the audit: ten 10M loans at 8%, A 60 / B 15 / C 10 /
/// D 5 / E 10 (equity), CDR 5%, recovery 40% with an 18-month lag, no
/// coverage tests.
fn clo(policy: Option<LossAllocationPolicy>) -> (StructuredCredit, Date) {
    let close = d(2024, 1, 1);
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
            id: "CLO-LOSS-POLICY".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.05).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 18).expect("valid model");
    deal.loss_allocation = policy;
    (deal, close)
}

#[test]
fn missing_loss_policy_or_recognition_is_rejected() {
    let (deal, _) = clo(None);
    assert!(
        deal.effective_loss_allocation().is_err(),
        "explicit loss_allocation is required (family defaults removed)"
    );
    let (deal_rec, _) = rmbs(None);
    assert!(
        deal_rec.effective_loss_recognition().is_err(),
        "explicit loss_recognition is required (family defaults removed)"
    );
}

#[test]
fn clo_notes_keep_par_and_their_coupon_until_legal_final() {
    let (deal, as_of) = clo(Some(LossAllocationPolicy::ParPreserving));
    let market = market(as_of);
    let results = deal
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation");
    let d_note = &results["D"];

    // Record 14 item 5: par-preserving notes are only written down at legal
    // discharge (adjusted legal final date 2032-01-02), never interim and not
    // deferred past legal final onto lagged recovery settlements.
    let legal_final = d(2032, 1, 2);
    assert!(
        !d_note.writedown_flows.is_empty()
            && d_note
                .writedown_flows
                .iter()
                .all(|(date, _)| *date == legal_final),
        "a par-preserving note is only written down at legal final ({legal_final}); got {:?}",
        d_note.writedown_flows.first()
    );
    assert!(
        d_note.total_deferred.amount() < 1.0,
        "with ample interest proceeds D's coupon is never deferred, got {}",
        d_note.total_deferred.amount()
    );
    // 5M × 12% × ~0.25 (Act/360 quarter) ≈ 150k every period on full par.
    assert!(
        d_note.interest_flows.len() >= 30,
        "D is paid every period, got {} coupons",
        d_note.interest_flows.len()
    );
    for (date, coupon) in &d_note.interest_flows {
        assert!(
            coupon.amount() > 140_000.0,
            "D coupon on {date} must accrue on full par, got {}",
            coupon.amount()
        );
    }
    // Eight years of 5% annual defaults and 40% recovery leave
    // USD 79.81m, below the USD 85m ranking ahead of D.
    assert_eq!(d_note.total_principal.amount(), 0.0);
    assert_eq!(d_note.total_writedown.amount(), 5_000_000.0);
    assert!(
        d_note.final_balance.amount().abs() < 1.0,
        "nothing is outstanding after legal final"
    );
}

#[test]
fn residual_is_paid_only_after_the_junior_note_coupon() {
    let (deal, as_of) = clo(Some(LossAllocationPolicy::ParPreserving));
    let market = market(as_of);
    let results = deal
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation");
    let d_note = &results["D"];
    let equity = &results["E"];
    for (date, residual) in &equity.interest_flows {
        if residual.amount() <= 0.0 {
            continue;
        }
        let d_coupon = d_note
            .interest_flows
            .iter()
            .find(|(cd, _)| cd == date)
            .expect("D coupon on equity payment date")
            .1
            .amount();
        assert!(
            d_coupon > 140_000.0,
            "equity received {} on {date} while D's coupon was {d_coupon}",
            residual.amount()
        );
    }
}

#[test]
fn write_down_policy_allocates_losses_at_default() {
    let (deal, as_of) = clo(Some(LossAllocationPolicy::WriteDown));
    let market = market(as_of);
    let results = deal
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation");
    let d_note = &results["D"];
    // The 15th quarterly default exhausts USD 10m of first-loss capital.
    assert_eq!(d_note.writedown_flows[0].0, d(2027, 10, 1));
    assert!((d_note.writedown_flows[0].1.amount() - 498_909.072_618_729).abs() < 1e-6);
    let (par_preserving, _) = clo(Some(LossAllocationPolicy::ParPreserving));
    let pp = par_preserving
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation");
    // Independent unadjusted ACT/360 coupons on USD 5m at par over 2,922 days
    // and on D's opening pre-writedown balance per period (Decision #15 Option A)
    // at 5% annual CDR with 60% severity (58-digit Python Decimal).
    assert!((pp["D"].total_interest.amount() - 4_870_000.0).abs() < 1e-6);
    assert!((d_note.total_interest.amount() - 2_854_340.522_465_303).abs() < 1e-6);
}

/// Two-class RMBS on a 100M bullet pool at 6%: A 90M / M 10M, CDR 3%,
/// recovery 40% with a 24-month lag, write-down policy, and a step-down at
/// month 37 gated on cumulative losses of 3% of the original pool.
fn rmbs(recognition: Option<LossRecognition>) -> (StructuredCredit, Date) {
    let close = d(2024, 1, 1);
    let maturity = d(2034, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Rmbs, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.06,
            maturity,
            DayCount::Thirty360,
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
        tr("A", 0.0, 90.0, TrancheSeniority::Senior, 90_000_000.0, 0.05),
        tr(
            "M",
            90.0,
            100.0,
            TrancheSeniority::Mezzanine,
            10_000_000.0,
            0.07,
        ),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "RMBS-LOSS-TIMING".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.03).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 24).expect("valid model");
    deal.loss_allocation = Some(LossAllocationPolicy::WriteDown);
    deal.loss_recognition = recognition;
    deal.waterfall_rules = Some(WaterfallRules {
        step_down: Some(StepDownSpec {
            step_down_date: d(2027, 2, 1),
            triggers: vec![StepDownTrigger::MaxCumulativeLoss(0.03)],
        }),
        ..Default::default()
    });
    (deal, close)
}

/// RMBS/CMBS book the loss when the defaulted loan liquidates: with a
/// 24-month recovery lag the mezzanine is first written down on the first
/// settlement (month 25) and keeps its full coupon until then, and the
/// month-37 step-down sees only the losses settled so far (about 1.9% of the
/// pool) instead of every default booked at its expected loss (about 5.4%),
/// so the step-down passes and the mezzanine shares in principal.
#[test]
fn at_liquidation_books_the_loss_when_the_claim_settles() {
    let (deal, as_of) = rmbs(Some(LossRecognition::AtLiquidation));
    assert_eq!(
        deal.effective_loss_recognition()
            .expect("explicit recognition"),
        LossRecognition::AtLiquidation,
    );
    let market = market(as_of);
    let at_liquidation = deal
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation");
    let (at_default_deal, _) = rmbs(Some(LossRecognition::AtDefault));
    let at_default = at_default_deal
        .run_simulation(&market, as_of)
        .map(|run| run.tranches)
        .expect("simulation");

    // The first monthly loss on the USD 100m pool at 3% annual CDR
    // and 60% severity settles 24 months after the first default.
    for (notes, date) in [
        (&at_default, d(2024, 2, 1)),
        (&at_liquidation, d(2026, 2, 2)),
    ] {
        assert_eq!(notes["M"].writedown_flows[0].0, date);
        assert!((notes["M"].writedown_flows[0].1.amount() - 152_102.916_830_203).abs() < 1e-6);
    }

    // Full coupon on the undiminished 10M balance until the first settlement:
    // 10M × 7% × 29/360 for the February 2024 accrual (Act/360 notes).
    // At-default recognition uses period-2 opening pre-writedown balance
    // (Decision #15 Option A): 10M less period-1 loss, 58-digit Python Decimal.
    assert!((at_liquidation["M"].interest_flows[1].1.amount() - 56_388.888_888_889).abs() < 1e-6);
    assert!((at_default["M"].interest_flows[1].1.amount() - 55_531.197_441_207).abs() < 1e-6);

    // With the settled-loss trigger M shares the March 2027 recovery.
    assert_eq!(at_liquidation["M"].principal_flows[0].0, d(2027, 3, 1));
    assert!(at_default["M"].principal_flows.is_empty());
}

/// Collateral that outlives the notes (here every loan matures two years
/// after legal final) is realized at legal final, at par when the deal sets
/// no liquidation price, and pays the notes by priority. It used to be
/// dropped, so with no default and no prepayment every note was written
/// down in full under either loss policy.
#[test]
fn collateral_outstanding_at_legal_final_is_realized_not_written_off() {
    for policy in [
        LossAllocationPolicy::ParPreserving,
        LossAllocationPolicy::WriteDown,
    ] {
        let (mut deal, as_of) = clo(Some(policy));
        deal.liquidation_price_pct = Some(100.0);
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
        for asset in &mut deal.pool.assets {
            asset.maturity = d(2034, 1, 1);
        }
        let run = deal
            .run_simulation(&market(as_of), as_of)
            .expect("simulation");
        for (id, face) in [
            ("A", 60_000_000.0),
            ("B", 15_000_000.0),
            ("C", 10_000_000.0),
            ("D", 5_000_000.0),
            ("E", 10_000_000.0),
        ] {
            let note = &run.tranches[id];
            assert_eq!(note.total_writedown.amount(), 0.0, "{policy:?} {id}");
            assert!(
                (note.total_principal.amount() - face).abs() < 1e-6,
                "{policy:?} {id} {:?}",
                note.total_principal
            );
        }
        // The 100M pool at par repays exactly the 100M capital structure on
        // the legal-final payment date (2032-01-01 is a holiday: 2032-01-02).
        let liquidation: Vec<_> = run
            .diagnostics
            .periods
            .last()
            .expect("legal-final period")
            .non_waterfall_payments
            .iter()
            .filter(|payment| payment.source == NonWaterfallSource::LegalFinalLiquidation)
            .collect();
        assert_eq!(liquidation.len(), 5, "{policy:?}");
        let realized: f64 = liquidation
            .iter()
            .map(|payment| payment.principal.amount())
            .sum();
        assert!(
            (realized - 100_000_000.0).abs() < 1e-6,
            "{policy:?} {realized}"
        );
        assert!(
            liquidation
                .iter()
                .all(|payment| payment.payment_date == d(2032, 1, 2))
        );
    }
}
