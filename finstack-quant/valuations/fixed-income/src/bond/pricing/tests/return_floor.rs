use super::*;
use crate::bond::Bond;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use time::macros::date;

fn fixed_10pct_bullet() -> Bond {
    // 2-year, 10% annual (semi-annual by Bond::fixed convention), bullet, $100 notional.
    Bond::fixed(
        "L",
        Money::from((100_i64, Currency::USD)),
        Rate::from_percent(10.0).expect("valid rate fixture"),
        date!(2024 - 01 - 15),
        date!(2026 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap()
}

#[test]
fn distributions_accumulate_coupons_and_outstanding_is_constant_for_bullet() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    let dist =
        realized_distributions(&bond, &curves, date!(2024 - 01 - 15), bond.issue_date).unwrap();

    // Bullet: outstanding stays at notional until the terminal redemption.
    assert!(
        dist.iter()
            .filter(|d| d.date < bond.maturity)
            .all(|d| (d.outstanding - 100.0).abs() < 1e-6),
        "Expected outstanding == 100.0 for bullet; got: {:?}",
        dist.iter().map(|d| d.outstanding).collect::<Vec<_>>()
    );
    assert!(
        dist.last()
            .is_some_and(|point| point.date == bond.maturity && point.outstanding.abs() < 1e-6),
        "terminal redemption must reduce outstanding to zero: {dist:?}"
    );

    // Cumulative-before-date is monotonically non-decreasing.
    for w in dist.windows(2) {
        assert!(
            w[1].cum_before + 1e-9 >= w[0].cum_before,
            "cum_before not non-decreasing: {} < {}",
            w[1].cum_before,
            w[0].cum_before
        );
    }

    // Semi-annual 10% on $100 notional → ~$5 per coupon (30/360 basis).
    // There should be 4 coupon dates for a 2-year bullet.
    assert_eq!(
        dist.len(),
        4,
        "Expected 4 coupon dates for a 2-year semi-annual bullet"
    );
    for d in &dist {
        assert!(
            (d.coupon - 5.0).abs() < 0.1,
            "Expected ~$5 coupon, got {}",
            d.coupon
        );
    }
}

#[test]
fn seasoned_pik_and_amortization_follow_canonical_balance_path() {
    use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, Notional};
    use finstack_quant_core::cashflow::CashFlowParams;

    let issue = date!(2024 - 01 - 01);
    let pik_date = date!(2024 - 07 - 01);
    let negative_cash_date = date!(2024 - 10 - 01);
    let amort_date = date!(2025 - 01 - 01);
    let maturity = date!(2026 - 01 - 01);
    let money = |amount| Money::new(amount, Currency::USD).expect("valid money fixture");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            {
                let cash = money(-1_000.0);
                CashFlowParams::new(issue, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(
                        finstack_quant_core::money::Money::zero(cash.currency()),
                        issue,
                    )
                    .build()
                    .expect("valid cashflow")
            },
            CashFlowParams::new(pik_date, None, money(0.0), CFKind::Pik, 0.0, None)
                .with_principal(money(50.0), pik_date)
                .build()
                .expect("valid cashflow"),
            CashFlowParams::new(
                negative_cash_date,
                None,
                money(-25.0),
                CFKind::Fixed,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(amort_date, None, money(50.0), CFKind::Fixed, 0.0, None)
                .build()
                .expect("valid cashflow"),
            {
                let cash = money(200.0);
                CashFlowParams::new(amort_date, None, cash, CFKind::Amortization, 0.0, None)
                    .with_principal(cash.checked_neg(), amort_date)
                    .build()
                    .expect("valid cashflow")
            },
            {
                let cash = money(850.0);
                CashFlowParams::new(maturity, None, cash, CFKind::Notional, 0.0, None)
                    .with_principal(cash.checked_neg(), maturity)
                    .build()
                    .expect("valid cashflow")
            },
        ],
        Notional::par(1_000.0, Currency::USD).expect("valid notional fixture"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(maturity),
            ..CashFlowMeta::default()
        },
    )
    .expect("valid schedule fixture");
    let bond = Bond::from_cashflows(
        "SEASONED-PIK-AMORT",
        schedule,
        finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        "USD-OIS",
        None,
    )
    .expect("custom bond");

    let dist = realized_distributions(&bond, &MarketContext::new(), issue, issue)
        .expect("realized distributions");
    let pik = dist
        .iter()
        .find(|point| point.date == pik_date)
        .expect("pure PIK balance event");
    assert_eq!(pik.coupon, 0.0, "PIK is not a holder cash distribution");
    assert_eq!(pik.outstanding, 1_050.0);
    assert!(
        dist.iter().all(|point| point.date != negative_cash_date),
        "negative signed cash is not a holder-positive distribution"
    );

    let amort = dist
        .iter()
        .find(|point| point.date == amort_date)
        .expect("amortization distribution");
    assert_eq!(amort.coupon, 250.0);
    assert_eq!(
        amort.cum_before, 0.0,
        "negative signed cash must not increase realized holder distributions"
    );
    assert_eq!(amort.outstanding, 850.0);
}

#[test]
fn cum_before_starts_at_zero_for_first_coupon() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    let dist =
        realized_distributions(&bond, &curves, date!(2024 - 01 - 15), bond.issue_date).unwrap();

    assert!(!dist.is_empty(), "Expected at least one distribution point");
    assert!(
        dist[0].cum_before.abs() < 1e-12,
        "cum_before for first coupon should be 0, got {}",
        dist[0].cum_before
    );
}

#[test]
fn empty_when_anchor_is_at_maturity() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    // Anchor at maturity → no dates strictly after anchor.
    let dist =
        realized_distributions(&bond, &curves, date!(2026 - 01 - 15), bond.issue_date).unwrap();
    assert!(
        dist.is_empty(),
        "Expected no distribution points when anchor == maturity"
    );
}

// ── lower_return_floor tests ──────────────────────────────────────────────

use crate::bond::{MakeWholeSpec, ReturnFloorSpec};
use finstack_quant_core::types::CurveId;

#[test]
fn moic_floor_steps_down_to_par() {
    // 2y, 10% (semi-annual), par-100 bullet; MOIC 1.25.
    // By 1y, total coupons = 10, so floor redemption = 125 - 10 = 115 => 115% of par.
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    let spec = ReturnFloorSpec::moic(1.25);
    let sched = lower_return_floor(&bond, &spec, &curves, date!(2024 - 01 - 15)).unwrap();
    let yr1 = sched
        .calls
        .iter()
        .find(|c| c.start == date!(2025 - 01 - 15))
        .unwrap();
    assert!(
        (yr1.price_pct_of_par - 115.0).abs() < 0.5,
        "got {}",
        yr1.price_pct_of_par
    );
}

#[test]
fn xirr_floor_meets_target_at_each_call() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    let spec = ReturnFloorSpec::xirr(
        finstack_quant_core::types::Rate::from_percent(12.0).expect("valid rate fixture"),
    );
    let sched = lower_return_floor(&bond, &spec, &curves, date!(2024 - 01 - 15)).unwrap();
    let yr1 = sched
        .calls
        .iter()
        .find(|c| c.start == date!(2025 - 01 - 15))
        .unwrap();
    // Realized cashflows if called at year 1: -100 invested, two $5 coupons, redemption.
    let redemption = yr1.price_pct_of_par; // % of par == cash on $100 notional
    let flows = [
        (date!(2024 - 01 - 15), -100.0),
        (date!(2024 - 07 - 15), 5.0),
        (date!(2025 - 01 - 15), 5.0 + redemption),
    ];
    let realized = finstack_quant_core::cashflow::xirr(&flows).unwrap();
    assert!(
        (realized - 0.12).abs() < 1e-4,
        "realized XIRR {realized} != 12% (redemption {redemption})"
    );
}

#[test]
fn floor_never_below_par_or_contractual() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    let sched = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(1.25),
        &curves,
        date!(2024 - 01 - 15),
    )
    .unwrap();
    assert!(
        sched
            .calls
            .iter()
            .all(|c| c.price_pct_of_par >= 100.0 - 1e-9)
    );
}

#[test]
fn floor_is_exercisable_between_coupon_dates() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    // Valued between coupons: the first exercise candidate is `as_of`.
    let between_coupon_date = date!(2024 - 03 - 20);
    let schedule = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(1.25),
        &curves,
        between_coupon_date,
    )
    .unwrap();

    let call = schedule
        .calls
        .iter()
        .find(|call| call.start == between_coupon_date)
        .expect("the protection window starts at as_of");
    assert_eq!(call.end, between_coupon_date);
    let full_schedule = bond
        .full_cashflow_schedule(&curves, between_coupon_date)
        .unwrap();
    let accrued = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &full_schedule,
        &bond.accrual_config(),
    )
    .unwrap()
    .accrued_at(between_coupon_date)
    .unwrap()
    .amount();
    assert!(accrued > 0.0, "fixture must exercise between coupons");
    assert!(
        (call.price_pct_of_par + accrued - 125.0).abs() < 1.0e-10,
        "clean floor plus accrued must meet 1.25x exactly: clean={}, accrued={accrued}",
        call.price_pct_of_par
    );
}

#[test]
fn between_coupon_xirr_floor_adds_accrued_exactly_once() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    // A month-end exercise candidate between the Jan/Jul coupons.
    let exercise_date = date!(2024 - 03 - 31);
    let target = 0.12;
    let schedule = lower_return_floor(
        &bond,
        &ReturnFloorSpec::xirr(
            finstack_quant_core::types::Rate::from_decimal(target).expect("valid rate fixture"),
        ),
        &curves,
        date!(2024 - 01 - 15),
    )
    .unwrap();
    let call = schedule
        .calls
        .iter()
        .find(|call| call.start == exercise_date)
        .expect("between-coupon floor date");
    let full_schedule = bond
        .full_cashflow_schedule(&curves, bond.issue_date)
        .unwrap();
    let accrued = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &full_schedule,
        &bond.accrual_config(),
    )
    .unwrap()
    .accrued_at(exercise_date)
    .unwrap()
    .amount();
    let flows = [
        (bond.issue_date, -bond.notional.amount()),
        (exercise_date, call.price_pct_of_par + accrued),
    ];
    let realized = finstack_quant_core::cashflow::xirr(&flows).unwrap();
    assert!(
        (realized - target).abs() < 1.0e-10,
        "realized XIRR {realized} must equal target {target}; clean={}, accrued={accrued}",
        call.price_pct_of_par
    );
}

#[test]
fn floor_composes_with_make_whole_on_the_same_date() {
    let mut bond = fixed_10pct_bullet();
    let exercise_date = date!(2025 - 01 - 15);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise_date,
            end: exercise_date,
            price_pct_of_par: 101.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: CurveId::new("USD-TREASURY"),
                spread_bp: 25.0,
            }),
        }],
        puts: Vec::new(),
    });
    let schedule = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(1.25),
        &MarketContext::new(),
        date!(2024 - 01 - 15),
    )
    .unwrap();
    let call = schedule
        .calls
        .iter()
        .find(|call| call.start == exercise_date && call.make_whole.is_some())
        .expect("contractual make-whole must survive return-floor lowering");
    assert!((call.price_pct_of_par - 115.0).abs() < 0.5);
}

#[test]
fn effective_for_pricing_lowers_floor_into_call_put() {
    let curves = MarketContext::new();
    let as_of = date!(2024 - 01 - 15);

    // Plain bond: effective == itself, no call schedule added, no floor.
    let plain = fixed_10pct_bullet();
    let eff_plain = plain.effective_for_pricing(&curves, as_of).unwrap();
    assert!(eff_plain.call_put.is_none());
    assert!(eff_plain.return_floor.is_none());

    // Floored bond: floor lowered into call_put, return_floor cleared.
    let floored = fixed_10pct_bullet().min_moic(1.25);
    let eff_floored = floored.effective_for_pricing(&curves, as_of).unwrap();
    assert!(eff_floored.return_floor.is_none());
    assert!(
        eff_floored
            .call_put
            .as_ref()
            .is_some_and(|c| !c.calls.is_empty())
    );
    assert_eq!(
        eff_floored
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility,
        None,
        "return-floor lowering must not invent a short-rate volatility"
    );
}

#[test]
fn base_value_hook_prices_floored_bond_via_tree() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::Instrument;

    let as_of = date!(2024 - 01 - 15);

    // Build a flat 5% discount curve so the tree engine has something to work with.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (3.0, 0.857)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve for smoke test");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // A floored bond must route through the base_value hook and return Ok with a
    // positive price. The plain bond (no floor) must also still price correctly.
    let plain = fixed_10pct_bullet();
    let price_plain = plain.base_value(&market, as_of).unwrap();
    assert!(
        price_plain.amount() > 0.0,
        "plain bond price should be positive"
    );

    let mut floored = fixed_10pct_bullet().min_moic(1.25);
    floored.instrument_pricing_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03);
    let price_floored = floored.base_value(&market, as_of).unwrap();
    assert!(
        price_floored.amount() > 0.0,
        "floored bond price should be positive"
    );
    assert_eq!(
        price_floored.currency(),
        price_plain.currency(),
        "currency should match notional"
    );
}

#[test]
fn floating_floor_uses_projected_coupons() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::InterpStyle;

    let bond = Bond::example_floating().unwrap().min_moic(1.20);
    let as_of = date!(2024 - 01 - 15);

    // Build a flat 5% discount curve named "USD-OIS" (the bond's discount_curve_id).
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (6.0, 0.741)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve for FRN smoke test");

    // Build a flat 4.5% forward curve named "USD-SOFR-3M" (the bond's forward_curve_id).
    // Tenor 0.25 = quarterly (3M SOFR), matching the FloatingRateSpec in example_floating.
    let fwd = ForwardCurve::flat(
        "USD-SOFR-3M",
        as_of - time::Duration::days(10),
        0.045,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("flat forward curve for FRN smoke test");

    // MarketContext must carry BOTH the discount curve and the forward curve so that
    // Bond::full_cashflow_schedule can project the floating coupons.
    let curves = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(crate::bond::tests::usd_fixings(
            "USD-SOFR-3M",
            &[(date!(2024 - 01 - 11), 0.045)],
        ));

    let spec = bond.return_floor.as_ref().unwrap();
    let sched = lower_return_floor(&bond, spec, &curves, as_of).unwrap();

    // The FRN has quarterly coupons over 5 years inside the protection window,
    // so the schedule must be non-empty.
    assert!(
        !sched.calls.is_empty(),
        "Expected non-empty call schedule for floored FRN; got 0 entries"
    );

    // Every floored redemption price must be at or above par.
    assert!(
        sched
            .calls
            .iter()
            .all(|c| c.price_pct_of_par >= 100.0 - 1e-9),
        "All floored call prices must be >= 100% of par; got: {:?}",
        sched
            .calls
            .iter()
            .map(|c| c.price_pct_of_par)
            .collect::<Vec<_>>()
    );
}

// ── Task 11: guarantee tests ──────────────────────────────────────────────
//
// These tests prove that the return floor is CALL-PROTECTION ONLY: every
// early-call path in the lowered schedule delivers MOIC/XIRR >= target across
// rate scenarios.  They do NOT assert MoicToWorst >= target (that would be
// wrong — the unfloored maturity path can legitimately be below target).

/// Build a flat discount curve for the test bond's discount_curve_id "USD-OIS".
///
/// `rate` is the continuously-compounding equivalent approximated via
/// `df(T) = exp(-r*T)`.  For simplicity we pass in discount factors at
/// representative tenors; the curve is flat so we only need two knots.
fn flat_discount_market(rate: f64, as_of: finstack_quant_core::dates::Date) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    // df at t=0 is always 1.0; df at t=6y approximates a flat r curve.
    let df6 = (-rate * 6.0_f64).exp();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0_f64, 1.0_f64), (6.0_f64, df6)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve");
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

/// Build a 5-year 10% annual coupon (semi-annual by Bond::fixed convention),
/// par-100, bullet bond.
fn fixed_5y_10pct() -> Bond {
    Bond::fixed(
        "T11",
        Money::from((100_i64, Currency::USD)),
        Rate::from_percent(10.0).expect("valid rate fixture"),
        date!(2024 - 01 - 15),
        date!(2029 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap()
}

/// Test 1 — MOIC floor holds on every early-call path across rate scenarios.
///
/// For a 5y 10% bullet at par-100 with min_moic(1.25), every call date in
/// the lowered schedule must deliver MOIC >= 1.25 regardless of the discount
/// rate environment (the floor is a contractual redemption price guarantee,
/// not rate-dependent).
#[test]
fn moic_floor_holds_on_every_early_call_path_across_rate_scenarios() {
    let moic_target = 1.25_f64;
    let v0 = 100.0_f64;
    let bond = fixed_5y_10pct().min_moic(moic_target);
    let as_of = date!(2024 - 01 - 15);
    let spec = bond.return_floor.as_ref().unwrap();

    let flat_rates = [0.0_f64, 0.02, 0.05, 0.10, 0.20];

    // For a FIXED-coupon bond the discount rate does NOT affect
    // `realized_distributions` — the cashflow schedule is curve-independent,
    // so this loop is effectively redundant for a fixed bond. It is kept for
    // parity with the floating test (Test 3), where varying the forward level
    // genuinely changes the projected coupons and thus the floored redemption.
    for &r in &flat_rates {
        let market = flat_discount_market(r, as_of);
        let sched = lower_return_floor(&bond, spec, &market, as_of)
            .unwrap_or_else(|e| panic!("lower_return_floor failed at rate={r}: {e}"));

        assert!(
            !sched.calls.is_empty(),
            "Expected non-empty call schedule at rate={r}"
        );

        let dist = realized_distributions(&bond, &market, bond.issue_date, as_of)
            .unwrap_or_else(|e| panic!("realized_distributions failed at rate={r}: {e}"));
        let cashflow_schedule = bond
            .full_cashflow_schedule(&market, as_of)
            .expect("cashflow schedule");
        let accrual_index = finstack_quant_cashflows::accrual::AccrualIndex::build(
            &cashflow_schedule,
            &bond.accrual_config(),
        )
        .expect("accrual index");

        for call in &sched.calls {
            let cash_incl = dist
                .iter()
                .filter(|point| point.date <= call.start)
                .map(|point| point.coupon)
                .sum::<f64>();
            // Schedule prices are clean; exercise pays accrued once.
            let redemption = call.price_pct_of_par / 100.0 * v0
                + accrual_index
                    .accrued_at(call.start)
                    .expect("call-date accrued")
                    .amount();
            let moic = (cash_incl + redemption) / v0;

            assert!(
                moic >= moic_target - 1e-9,
                "MOIC floor violated: rate={r}, date={}, moic={moic:.8}, target={moic_target}",
                call.start
            );
        }
    }
}

/// Test 1b ("teeth") — the MOIC check is not vacuous.
///
/// Test 1 verifies `(cash_incl + lowered_redemption)/V0 >= target`, but on the
/// dates where the floor binds above par the lowered redemption is derived from
/// the same arithmetic, so that check cannot fail there. This mutation test
/// proves the lowered redemption is the GENUINE minimum: cutting it by 5 points
/// breaks the target. That confirms the lowering sets redemption to exactly
/// what's needed (not arbitrarily high), so the property tests have bite.
#[test]
fn moic_check_has_teeth_redemption_below_floor_breaks_target() {
    let moic_target = 1.25_f64;
    let v0 = 100.0_f64;
    let bond = fixed_5y_10pct().min_moic(moic_target);
    let as_of = date!(2024 - 01 - 15);
    let spec = bond.return_floor.as_ref().unwrap();

    let market = flat_discount_market(0.05, as_of);
    let sched = lower_return_floor(&bond, spec, &market, as_of).unwrap();
    let dist = realized_distributions(&bond, &market, bond.issue_date, as_of).unwrap();
    let cashflow_schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("cashflow schedule");
    let accrual_index = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &cashflow_schedule,
        &bond.accrual_config(),
    )
    .expect("accrual index");

    // Find a call date where the floor binds strictly ABOVE par — an early
    // date where coupons received so far do not yet clear the target alone.
    let binding_call = sched
        .calls
        .iter()
        .find(|c| c.price_pct_of_par > 100.0 + 1e-9)
        .expect("expected at least one early call where the floor binds above par");

    let cash_incl = dist
        .iter()
        .filter(|point| point.date <= binding_call.start)
        .map(|point| point.coupon)
        .sum::<f64>();

    // Sanity: the lowered redemption hits the target exactly (within tol).
    let accrued = accrual_index
        .accrued_at(binding_call.start)
        .expect("call-date accrued")
        .amount();
    let at_floor = binding_call.price_pct_of_par / 100.0 * v0 + accrued;
    let moic_at_floor = (cash_incl + at_floor) / v0;
    assert!(
        (moic_at_floor - moic_target).abs() < 1e-6,
        "lowered redemption should hit target exactly: moic={moic_at_floor:.8}"
    );

    // Mutation: a redemption 5 points BELOW the lowered price breaches target.
    let short = (binding_call.price_pct_of_par - 5.0) / 100.0 * v0 + accrued;
    assert!(
        (cash_incl + short) / v0 < moic_target,
        "lowered redemption is not the binding minimum (date={}, price_pct={})",
        binding_call.start,
        binding_call.price_pct_of_par
    );
}

/// Test 2 — XIRR floor holds on every early-call path (fixed-rate bond).
///
/// For a 5y 10% bullet at par-100 with min_xirr(0.12), we reconstruct the
/// full investor cashflow stream for each call path and verify the solved
/// XIRR is >= 12%.  By construction the floor binds on every early call for
/// a 10% bond with a 12% target, so each path should return ~0.12 exactly.
#[test]
fn xirr_floor_holds_on_every_early_call_path() {
    let xirr_target = 0.12_f64;
    let v0 = 100.0_f64;
    let bond = fixed_5y_10pct().min_xirr(Rate::from_percent(12.0).expect("valid rate fixture"));
    let as_of = date!(2024 - 01 - 15);
    let spec = bond.return_floor.as_ref().unwrap();

    let market = flat_discount_market(0.05, as_of);
    let sched = lower_return_floor(&bond, spec, &market, as_of).unwrap();

    assert!(
        !sched.calls.is_empty(),
        "Expected non-empty call schedule for XIRR-floored bond"
    );

    let dist = realized_distributions(&bond, &market, bond.issue_date, as_of).unwrap();
    let cashflow_schedule = bond
        .full_cashflow_schedule(&market, as_of)
        .expect("cashflow schedule");
    let accrual_index = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &cashflow_schedule,
        &bond.accrual_config(),
    )
    .expect("accrual index");

    for call in &sched.calls {
        // Reconstruct the investor cashflow stream for this call path:
        //   (issue, -V0), then each coupon point.date <= call.start,
        //   then the redemption at call.start.
        let mut flows: Vec<(finstack_quant_core::dates::Date, f64)> = vec![(bond.issue_date, -v0)];

        for p in &dist {
            if p.date > call.start {
                break;
            }
            if p.date < call.start {
                flows.push((p.date, p.coupon));
            }
        }

        // At the call date: any scheduled distribution is paid before
        // exercise; between coupon dates this component is zero.
        let distribution_on_call = dist
            .iter()
            .filter(|point| point.date == call.start)
            .map(|point| point.coupon)
            .sum::<f64>();
        let redemption = call.price_pct_of_par / 100.0 * v0
            + accrual_index
                .accrued_at(call.start)
                .expect("call-date accrued")
                .amount();
        flows.push((call.start, distribution_on_call + redemption));

        let realized = finstack_quant_core::cashflow::xirr(&flows)
            .unwrap_or_else(|e| panic!("XIRR solver failed at call date {}: {e}", call.start));

        assert!(
            realized >= xirr_target - 1e-6,
            "XIRR floor violated: date={}, realized={realized:.8}, target={xirr_target}",
            call.start
        );
    }
}

/// Test 3 — Floating: MOIC floor holds on every early-call path.
///
/// `Bond::example_floating().min_moic(1.20)` is a quarterly SOFR-linked FRN
/// with $1M notional over 5 years.  We vary the forward rate across two
/// levels (4.5% and 8%) to confirm the floor holds regardless of where
/// projected coupons land.
#[test]
fn floating_moic_floor_holds_on_every_early_call_path() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::InterpStyle;

    let moic_target = 1.20_f64;
    let bond = Bond::example_floating().unwrap().min_moic(moic_target);
    let as_of = date!(2024 - 01 - 15);
    let v0 = bond.notional.amount(); // $1,000,000
    let spec = bond.return_floor.as_ref().unwrap();

    let forward_levels = [0.045_f64, 0.08_f64];

    for &fwd_rate in &forward_levels {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0_f64, 1.0_f64), (6.0_f64, 0.741_f64)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("flat discount curve for FRN test");

        let fwd = ForwardCurve::flat(
            "USD-SOFR-3M",
            as_of - time::Duration::days(10),
            fwd_rate,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("flat forward curve for FRN test");

        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_series(crate::bond::tests::usd_fixings(
                "USD-SOFR-3M",
                &[(date!(2024 - 01 - 11), 0.045)],
            ));

        let sched = lower_return_floor(&bond, spec, &market, as_of)
            .unwrap_or_else(|e| panic!("lower_return_floor failed at fwd={fwd_rate}: {e}"));

        assert!(
            !sched.calls.is_empty(),
            "Expected non-empty call schedule at fwd_rate={fwd_rate}"
        );

        let dist =
            realized_distributions(&bond, &market, bond.issue_date, as_of).unwrap_or_else(|e| {
                panic!("realized_distributions failed at fwd_rate={fwd_rate}: {e}")
            });
        let cashflow_schedule = bond
            .full_cashflow_schedule(&market, as_of)
            .expect("cashflow schedule");
        // The already fixed first coupon stays at 4.5% plus the 150 bp margin
        // under both projection-curve scenarios.
        let observed_coupon = cashflow_schedule
            .get_flows()
            .iter()
            .find(|flow| flow.get_reset_date() == Some(date!(2024 - 01 - 11)))
            .expect("first coupon uses the January 11 fixing");
        assert!((observed_coupon.get_rate().expect("coupon rate") - 0.06).abs() < 1e-14);
        let accrual_index = finstack_quant_cashflows::accrual::AccrualIndex::build(
            &cashflow_schedule,
            &bond.accrual_config(),
        )
        .expect("accrual index");

        for call in &sched.calls {
            let cash_incl = dist
                .iter()
                .filter(|point| point.date <= call.start)
                .map(|point| point.coupon)
                .sum::<f64>();
            let redemption = call.price_pct_of_par / 100.0 * v0
                + accrual_index
                    .accrued_at(call.start)
                    .expect("call-date accrued")
                    .amount();
            let moic = (cash_incl + redemption) / v0;

            assert!(
                moic >= moic_target - 1e-9,
                "Floating MOIC floor violated: fwd={fwd_rate}, date={}, moic={moic:.8}, target={moic_target}",
                call.start
            );
        }
    }
}

/// Test 4 — Honesty: `XirrToWorst` is NOT bounded by the floor target.
///
/// For a 5y 10% bond with min_xirr(0.12), the held-to-maturity path returns
/// ~10% (below the 12% target).  Since `XirrToWorst` takes the minimum over
/// ALL exits including maturity, it must be < 0.12.  This confirms the metric
/// is honest: call protection does NOT guarantee the maturity return.
#[test]
fn xirr_to_worst_is_not_bounded_by_floor_target_maturity_path_dominates() {
    use crate::bond::metrics::return_metrics::xirr::XirrToWorstCalculator;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;

    let xirr_target = 0.12_f64;
    let bond = fixed_5y_10pct().min_xirr(Rate::from_percent(12.0).expect("valid rate fixture"));
    let as_of = date!(2024 - 01 - 15);

    // Use a 5% flat discount environment — the XIRR to worst should be ~10%
    // (the bond's coupon rate) since the maturity path is the worst exit.
    let market = Arc::new(flat_discount_market(0.05, as_of));
    let base_value = Money::from((100_i64, Currency::USD));

    let mut ctx = MetricContext::new(
        Arc::new(bond),
        market,
        as_of,
        base_value,
        MetricContext::default_config(),
    );

    let xirr_worst = XirrToWorstCalculator.calculate(&mut ctx).unwrap();

    // The maturity path (10% coupon, par redemption) dominates — so XirrToWorst
    // is near 10%, well below the 12% floor target.
    assert!(
        xirr_worst < xirr_target,
        "XirrToWorst should be < floor target {xirr_target} (maturity path dominates), got {xirr_worst:.6}"
    );
}
