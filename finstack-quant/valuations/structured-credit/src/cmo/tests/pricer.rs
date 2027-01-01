use super::*;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use time::Month;
use time::macros::date;

fn create_test_market(as_of: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96),
            (5.0, 0.80),
            (10.0, 0.60),
            (30.0, 0.30),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

#[test]
fn test_generate_tranche_cashflows() {
    let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

    let cfs = generate_tranche_cashflows(&cmo, as_of, Some(12)).expect("should generate");

    assert!(!cfs.is_empty());

    // Sequential A tranche should get principal first
    for cf in &cfs {
        // Should have some cashflow
        assert!(cf.total >= 0.0);
    }
}

#[test]
fn test_reference_tranche_schedule_preserves_scheduled_and_prepay_rows() {
    let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let schedule = build_reference_tranche_schedule(&cmo, as_of, Some(6))
        .expect("reference tranche schedule should build");

    assert!(!schedule.get_flows().is_empty());
    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::Fixed)
    );
    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::Amortization)
    );
    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::PrePayment)
    );
}

#[test]
fn principal_tranche_receipts_retire_exact_face_including_z_accretion() {
    let as_of = time::macros::date!(2024 - 01 - 15);
    let mut cmo = AgencyCmo::example_accrual().unwrap();
    let face = Money::from_decimal_str("39999999.99999999991111", Currency::USD).expect("face");
    cmo.waterfall.tranches[0].current_face = face;
    for (id, opening, pik_count) in [
        ("A", face, 0),
        ("B", Money::from((30_000_000_i64, Currency::USD)), 0),
        ("Z", Money::from((30_000_000_i64, Currency::USD)), 124),
    ] {
        let mut reference = cmo.clone();
        reference.reference_tranche_id = id.into();
        let schedule = build_reference_tranche_schedule(&reference, as_of, None).expect("schedule");
        // The production balance replay rejects overpayments and retains
        // sub-cent precision. A and B retire before Z switches to cash.
        let horizon = schedule
            .get_opening()
            .expect("tracked tranche")
            .through_date;
        assert!(schedule.outstanding_at_dates(&[Date::MAX]).is_err());
        let balances = schedule
            .outstanding_at_dates(&[as_of, horizon])
            .expect("principal path");
        assert_eq!(balances, [opening, Money::zero(Currency::USD)], "{id}");
        let pik: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|row| row.get_kind() == CFKind::Pik)
            .collect();
        assert_eq!(pik.len(), pik_count);
        for row in pik {
            assert_eq!(row.get_amount(), Money::zero(Currency::USD));
            assert!(
                row.get_principal_delta()
                    .expect("capitalized interest")
                    .amount()
                    > 0.0
            );
        }
    }
}

/// Within the collar the PAC receives scheduled principal only.
#[test]
fn test_pac_support_reference_schedule_preserves_prepayment_rows() {
    let cmo = AgencyCmo::example_pac_support().expect("PAC/support example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

    // PAC reference: within the collar it amortizes on its schedule, so it
    // has scheduled-principal (`Amortization`) rows.
    let pac_schedule =
        build_reference_tranche_schedule(&cmo, as_of, Some(12)).expect("PAC schedule should build");
    assert!(
        pac_schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::Amortization),
        "PAC tranche should receive scheduled principal"
    );
    // The PAC tranche, priced on its schedule, must not show prepayment
    // rows while inside the collar — prepayment variability is diverted to
    // the support tranche. (Under the pre-fix sequential fallback the PAC
    // wrongly carried prepayment rows.)
    assert!(
        !pac_schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_kind() == CFKind::PrePayment),
        "PAC tranche within collar must not carry prepayment rows"
    );
}

#[test]
fn test_price_cmo() {
    let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);

    let pv = price_cmo(&cmo, &market, as_of).expect("should price");

    // USD dirty price on the independent 100 PSA monthly ledger (January
    // 2024, the issue month, is PSA month 1), US bank following dates, and
    // linear Act/365F discount factors (.plans/notebook-analyst-remediation/psa-references/t_cmo_prices.py).
    assert!((pv.amount() - 38_658_244.357_052_23).abs() < 1e-6, "{pv}");
}

/// PAC targets come from the persisted contract, including its payment dates.
#[test]
fn test_pac_tranche_amortizes_on_pac_schedule_not_sequential() {
    let cmo = AgencyCmo::example_pac_support().expect("PAC/support example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

    // PAC reference tranche cashflows (PAC context active).
    let pac_cfs = generate_tranche_cashflows(&cmo, as_of, Some(24))
        .expect("PAC tranche cashflows should generate");
    assert!(!pac_cfs.is_empty());

    let schedule = cmo
        .waterfall
        .get_tranche("PAC")
        .expect("PAC tranche")
        .pac_schedule
        .as_ref()
        .expect("dated PAC contract");

    // Independent 24-month PAC contract on a USD 100m mortgage annuity
    // at 4.5% with a 100–300 PSA collar. The lower speed sets each target
    // in this window. Allow sub-cent differences from annuity arithmetic.
    // The collateral runs at 100 PSA on the same pool ages as the contract
    // (January 2024, the issue month, is PSA month 1), so every month pays
    // its full target (.plans/notebook-analyst-remediation/psa-references/t_cmo_ledgers.py).
    let expected = [
        148_345.306_124_45,
        165_458.008_084_4,
        182_522.577_260_9,
        199_530.159_652_37,
        216_471.918_291_49,
        233_339.040_859_97,
        250_122.747_311_4,
        266_814.297_494_31,
        283_404.998_764_74,
        299_886.213_581_2,
        316_249.367_070_6,
        332_485.954_558_09,
        348_587.549_049_81,
        364_545.808_660_84,
        380_352.483_977_87,
        395_999.425_348_58,
        411_478.590_088_07,
        426_782.049_593_39,
        441_901.996_357_29,
        456_830.750_872_66,
        471_560.768_418_46,
        486_084.645_718_87,
        500_395.127_467_48,
        514_485.112_707_3,
    ];
    assert_eq!(pac_cfs.len(), expected.len());
    let mut live_face = cmo.waterfall.tranches[0].current_face.amount();
    for (cf, target) in pac_cfs.iter().zip(expected) {
        let claim = schedule
            .claim_for_date(cf.payment_date, live_face)
            .expect("PAC claim for date");
        assert!((claim - target).abs() < 1e-6);
        assert!((cf.scheduled_principal - target).abs() < 1e-6);
        assert!(cf.prepayment_principal.abs() < 1e-6);
        live_face -= cf.scheduled_principal + cf.prepayment_principal;
    }
}

#[test]
fn mixed_io_references_match_waterfall_and_conserve_collateral_cash() {
    use super::super::types::CmoWaterfall;
    use finstack_quant_valuations_core::instruments::Instrument;

    // Offline 12-month, 4% level-payment loan ledger with no prepayments.
    // Exact rational monthly growth (301/300), cash quoted to 8 decimals.
    // The PO retires in month seven. SEQ receives its 3.5% coupon first.
    // The remaining interest funds one 175 bp or two ordered 87.5 bp strips.
    const PO: [f64; 12] = [
        8_181_657.086_222_46,
        8_208_929.276_509_87,
        8_236_292.374_098_23,
        8_263_746.682_011_89,
        8_291_292.504_285_27,
        8_318_930.145_966_22,
        499_151.930_906_06,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    const SEQ: [f64; 12] = [
        145_833.333_333_33,
        145_833.333_333_33,
        145_833.333_333_33,
        145_833.333_333_33,
        145_833.333_333_33,
        145_833.333_333_33,
        7_993_341.315_546_71,
        8_497_426.881_215_05,
        8_500_916.248_762_06,
        8_504_417.247_534_23,
        8_507_929.916_302_3,
        8_511_454.293_966_28,
    ];
    const SINGLE: [f64; 12] = [
        145_833.333_333_33,
        121_970.166_831_85,
        98_027.456_442_03,
        74_004.937_017_58,
        49_902.342_528_38,
        25_719.406_057_54,
        1_455.859_798_48,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    const FIRST: [f64; 12] = [
        72_916.666_666_67,
        66_950.875_041_3,
        60_965.197_443_84,
        54_959.567_587_73,
        48_933.918_965_43,
        25_719.406_057_54,
        1_455.859_798_48,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    const SECOND: [f64; 12] = [
        72_916.666_666_67,
        55_019.291_790_56,
        37_062.258_998_19,
        19_045.369_429_85,
        968.423_562_95,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ];

    let face = |amount| Money::new(amount, Currency::USD).expect("money");
    for strips in [
        vec![("IO0", 0.0175, 3, SINGLE)],
        vec![("IO0", 0.00875, 3, FIRST), ("IO1", 0.00875, 4, SECOND)],
    ] {
        let mut cmo = AgencyCmo::example_io_po().expect("CMO");
        let mut po = CmoTranche::po_strip("PO", face(50_000_000.0));
        po.priority = 1;
        let mut tranches = vec![
            po,
            CmoTranche::sequential("SEQ", face(50_000_000.0), 0.035, 2),
        ];
        let mut expectations = vec![("PO", PO), ("SEQ", SEQ)];
        for (id, coupon, priority, expected) in strips {
            let mut io = CmoTranche::io_strip(id, face(100_000_000.0), coupon);
            io.priority = priority;
            tranches.push(io);
            expectations.push((id, expected));
        }
        cmo.waterfall = CmoWaterfall::new(tranches);
        cmo.reference_tranche_id = "IO0".into();
        let mut pool = AgencyMbsPassthrough::example().expect("pool");
        pool.original_face = face(100_000_000.0);
        pool.current_face = pool.original_face;
        pool.issue_date = cmo.issue_date;
        pool.last_paid_accrual_end = None;
        pool.factor_vintage = None;
        pool.maturity = date!(2025 - 01 - 01);
        pool.wam_months = 12;
        pool.wac = 0.04;
        pool.coupon = 0.035;
        pool.servicing_fee_bp = Some(25.0);
        pool.guarantee_fee_bp = Some(25.0);
        pool.prepayment_spec =
            finstack_quant_cashflows::builder::PrepaymentModelSpec::constant_cpr(0.0)
                .expect("valid model");
        *cmo.collateral = pool.clone();
        cmo.validate_invariants().expect("accepted deal");
        let as_of = cmo.issue_date;
        let collateral = generate_cashflows(&pool, as_of, None).expect("cashflows");
        let reference_flows: Vec<_> = expectations
            .into_iter()
            .map(|(id, expected)| {
                let mut reference = cmo.clone();
                reference.reference_tranche_id = id.into();
                let flows = generate_tranche_cashflows(&reference, as_of, None).expect("reference");
                assert_eq!(flows.len(), expected.len());
                for (flow, cash) in flows.iter().zip(expected) {
                    assert!(
                        (flow.total - cash).abs() < 1e-6,
                        "{id} on {}: {}",
                        flow.payment_date,
                        flow.total
                    );
                }
                (id, flows)
            })
            .collect();
        let mut waterfall = cmo.waterfall.clone();
        assert_eq!(collateral.len(), 12);
        for (period, cf) in collateral.iter().enumerate() {
            let result = execute_waterfall_with_principal_breakdown(
                &mut waterfall,
                cf.scheduled_principal,
                cf.prepayment,
                cf.interest,
                collateral_survival(cf.beginning_balance, cf.ending_balance),
                cf.accrual_fraction,
                cf.payment_date,
            )
            .expect("waterfall");
            for (id, flows) in &reference_flows {
                let allocation = result
                    .allocations
                    .iter()
                    .find(|a| a.tranche_id == *id)
                    .expect("allocation");
                let flow = &flows[period];
                assert!((flow.interest - allocation.interest).abs() < 1e-7);
                assert!((flow.scheduled_principal - allocation.principal).abs() < 1e-7);
                assert!(flow.prepayment_principal.abs() < 1e-7);
                assert!((flow.ending_balance - allocation.ending_balance).abs() < 1e-7);
            }
            assert!(result.residual_interest.abs() < 1e-6);
            assert!(result.residual_principal.abs() < 1e-6);
        }
    }
}

/// Interest conservation (finding 17): the IO strip's interest is capped
/// at the collateral interest each period, so IO + PO PV cannot exceed
/// the PV of the collateral's total cashflows.
#[test]
fn io_plus_po_pv_bounded_by_collateral_pv() {
    let cmo = AgencyCmo::example_io_po().expect("AgencyCmo IO/PO example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);

    let mut io_cmo = cmo.clone();
    io_cmo.reference_tranche_id = "IO".to_string();
    let io_pv = price_cmo(&io_cmo, &market, as_of).expect("IO prices");
    assert!(io_pv.amount() > 0.0, "IO PV must be positive");

    let mut po_cmo = cmo;
    po_cmo.reference_tranche_id = "PO".to_string();
    let po_pv = price_cmo(&po_cmo, &market, as_of).expect("PO prices");
    assert!(po_pv.amount() > 0.0, "PO PV must be positive");

    // Independently valued monthly strip ledgers in USD. 100 PSA on
    // 4% WAC, 3.5% pass-through, January 2024 as PSA month 1, Federal
    // Reserve following on the 25th, Act/365F dated linear discounts
    // (.plans/notebook-analyst-remediation/psa-references/t_cmo_prices.py). The two strips exhaust the
    // collateral. The tolerance permits only floating-point accumulation.
    assert!(
        (io_pv.amount() - 27_308_428.186_116_483).abs() < 1e-6,
        "IO {io_pv}"
    );
    assert!(
        (po_pv.amount() - 65_478_001.936_619_6).abs() < 1e-6,
        "PO {po_pv}"
    );
}

/// The IO strip's notional must amortize with the collateral: its
/// reported ending balance tracks `current_face × collateral balance /
/// collateral current face` and declines as the pool pays down.
#[test]
fn io_notional_amortizes_with_collateral_factor() {
    let cmo = AgencyCmo::example_io_po().expect("AgencyCmo IO/PO example is valid");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

    let mut io_cmo = cmo;
    io_cmo.reference_tranche_id = "IO".to_string();
    let cfs = generate_tranche_cashflows(&io_cmo, as_of, Some(60)).expect("IO cashflows");
    assert!(cfs.len() > 12);

    let original = io_cmo
        .waterfall
        .get_tranche("IO")
        .expect("IO tranche")
        .original_face
        .amount();

    // Balances strictly decrease (positive prepayment + amortization)
    // and stay below the unamortized notional after the first period.
    for window in cfs.windows(2) {
        assert!(
            window[1].ending_balance < window[0].ending_balance,
            "IO notional must amortize with the pool factor: {} -> {}",
            window[0].ending_balance,
            window[1].ending_balance
        );
    }
    let last = cfs.last().expect("non-empty");
    assert!(
        last.ending_balance < original,
        "IO ending balance {} must fall below original notional {original}",
        last.ending_balance
    );
}

/// Accrual (Z) acceleration: with the Z accreting, the front tranche A
/// retires strictly faster than in the identical deal where the third
/// tranche is a plain current-pay sequential (`example()` vs
/// `example_accrual()` differ only in the third tranche's type).
#[test]
fn z_accretion_accelerates_senior_retirement() {
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

    let retirement_period = |cmo: &AgencyCmo| -> usize {
        let mut cmo = cmo.clone();
        cmo.reference_tranche_id = "A".to_string();
        let cfs = generate_tranche_cashflows(&cmo, as_of, None).expect("cashflows");
        cfs.iter()
            .position(|cf| cf.ending_balance < 0.01)
            .expect("A retires within the projection")
    };

    let plain = AgencyCmo::example().expect("plain sequential example");
    let accrual = AgencyCmo::example_accrual().expect("accrual example");

    let plain_retire = retirement_period(&plain);
    let accrual_retire = retirement_period(&accrual);
    // Zero-based payoff rows on the independent monthly ledgers
    // (.plans/notebook-analyst-remediation/psa-references/t_cmo_ledgers.py).
    assert_eq!(plain_retire, 85);
    assert_eq!(accrual_retire, 68);
}

/// Deal-level cash conservation with a Z tranche: across every period,
/// cash distributed to tranches plus residuals equals collateral cash
/// received. The accretion-directed principal is redirected interest, not
/// new money.
#[test]
fn z_deal_cash_conservation_across_periods() {
    let cmo = AgencyCmo::example_accrual().expect("accrual example");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

    let collateral = resolve_collateral(&cmo, as_of).expect("collateral resolves");
    let collateral_cfs =
        generate_cashflows(&collateral, as_of, None).expect("collateral cashflows");

    // Offline ledger in USD for each of the 360 contractual months.
    // Columns are A, B, Z, excess interest and collateral cash. The
    // 4.5% mortgage annuity runs at 100 PSA after scheduled amortization.
    // Pool age counts calendar months from the January 2024 issue month to
    // each accrual month's end, so January is PSA month 1
    // (.plans/notebook-analyst-remediation/psa-references/t_cmo_ledgers.py writes this ledger).
    // Z accrues 4% annually, compounded monthly until A and B retire, directing
    // its coupon to them. Roundoff allowance is below one cent per row.
    let ledger: Vec<[f64; 5]> =
        serde_json::from_str(include_str!("accrual_cashflows.json")).expect("monthly ledger");
    assert_eq!(ledger.len(), 360);
    assert_eq!(collateral_cfs.len(), ledger.len());
    for (id, column) in [("A", 0), ("B", 1), ("Z", 2)] {
        let mut reference = cmo.clone();
        reference.reference_tranche_id = id.into();
        let flows = generate_tranche_cashflows(&reference, as_of, None).expect("tranche");
        assert_eq!(flows.len(), ledger.len());
        for (flow, row) in flows.iter().zip(&ledger) {
            assert!(
                (flow.total - row[column]).abs() < 1e-4,
                "{id} on {}: {}",
                flow.payment_date,
                flow.total
            );
        }
    }

    let mut waterfall = cmo.waterfall;
    for (cf, row) in collateral_cfs.iter().zip(&ledger) {
        let result = execute_waterfall_with_principal_breakdown(
            &mut waterfall,
            cf.scheduled_principal,
            cf.prepayment,
            cf.interest,
            collateral_survival(cf.beginning_balance, cf.ending_balance),
            cf.accrual_fraction,
            cf.payment_date,
        )
        .expect("waterfall");
        assert!((result.residual_interest - row[3]).abs() < 1e-4);
        assert!(result.residual_principal.abs() < 1e-4);
        assert!((cf.total - row[4]).abs() < 1e-4);
    }
}

/// Priced Z cashflows are cash-only: no phantom interest while the
/// current-pay tranches are outstanding, positive cash after they retire,
/// and a positive PV discounted from actual cash.
#[test]
fn z_tranche_priced_on_cash_only() {
    let cmo = AgencyCmo::example_accrual().expect("accrual example");
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);

    let cfs = generate_tranche_cashflows(&cmo, as_of, None).expect("Z cashflows");
    assert!(!cfs.is_empty());

    // During the accretion phase (balance strictly growing) the Z pays no
    // cash at all; afterwards it pays cash interest + principal.
    let original = 30_000_000.0;
    assert!(
        cfs[0].total.abs() < 1e-9 && cfs[0].ending_balance > original,
        "period 0 must be pure accretion: total {} balance {}",
        cfs[0].total,
        cfs[0].ending_balance
    );
    let first_cash = cfs
        .iter()
        .position(|cf| cf.total > 0.0)
        .expect("Z eventually pays cash");
    assert_eq!(first_cash, 123);
    for cf in &cfs[..first_cash] {
        assert!(
            cf.interest.abs() < 1e-9 && (cf.total - cf.interest).abs() < 1e-9,
            "no phantom cash during accretion"
        );
    }
    // Balance accretes strictly during the accretion phase.
    for window in cfs[..first_cash].windows(2) {
        assert!(
            window[1].ending_balance > window[0].ending_balance,
            "Z balance must grow during accretion"
        );
    }
    // Once current-pay, the Z receives cash interest on its accreted
    // balance.
    assert!(
        cfs[first_cash..].iter().any(|cf| cf.interest > 0.0),
        "Z must receive cash interest after seniors retire"
    );
    // And it is fully retired by the end of the projection.
    let last = cfs.last().expect("non-empty");
    assert!(
        last.ending_balance < 1.0,
        "Z must be retired at the end, balance {}",
        last.ending_balance
    );

    let pv = price_cmo(&cmo, &market, as_of).expect("Z prices");
    assert!(pv.amount() > 0.0, "Z PV must be positive");
}

/// Explicit collateral pool seasoning drives PSA ramp month on month 1.
#[test]
fn explicit_collateral_reads_its_loan_age_at_issue() {
    let mut cmo = AgencyCmo::example().expect("cmo");
    let as_of = cmo.issue_date;
    for (age, principal) in [(0, 148_345.306_124_472_5), (10, 316_649.769_464_358_6)] {
        cmo.collateral.issue_loan_age_months = age;
        let first = &generate_tranche_cashflows(&cmo, as_of, Some(1)).expect("flows")[0];
        let paid = first.scheduled_principal + first.prepayment_principal;
        assert!((paid - principal).abs() < 1e-6, "age {age}: {paid}");
    }
}

#[test]
fn wire_deserialization_rejects_missing_explicit_collateral() {
    let cmo = AgencyCmo::example_io_po().expect("cmo");
    let mut json = serde_json::to_value(&cmo).expect("serialize");
    json.as_object_mut().expect("object").remove("collateral");
    assert!(
        serde_json::from_value::<AgencyCmo>(json).is_err(),
        "explicit collateral is required (Record 18 item 1)"
    );
}

#[test]
fn seasoned_io_uses_current_reference_balance() {
    let mut cmo = AgencyCmo::example_io_po().expect("cmo");
    for tranche in &mut cmo.waterfall.tranches {
        tranche.current_face = Money::new(60_000_000.0, Currency::USD).expect("money");
        if tranche.tranche_type == CmoTrancheType::InterestOnly {
            tranche.coupon = 0.01;
        }
    }
    let as_of = date!(2024 - 01 - 15);
    let flows = generate_tranche_cashflows(&cmo, as_of, Some(1)).expect("flows");
    let expected = 50_000.0;
    assert!(
        (flows[0].interest - expected).abs() < 1e-8,
        "{} versus {expected}",
        flows[0].interest
    );
}
/// Deal issued on seasoned collateral: the pool has original face 100mm
/// and factor 0.7, so it enters the deal with 70mm current face. The IO
/// references that 70mm (original = current = 70mm) and the PO carries the
/// 70mm of principal. The IO's first coupon is `70mm × 3.5% / 12 =
/// 204_166.67`. Scaling the IO's original face by the pool's *original*
/// factor (the old rule) gave `70mm × 0.7 × 3.5% / 12 = 142_916.67`.
#[test]
fn io_on_seasoned_collateral_accrues_on_its_current_notional() {
    let as_of = date!(2024 - 01 - 15);
    let mut pool = AgencyMbsPassthrough::example().expect("pool");
    pool.original_face = Money::new(100_000_000.0, Currency::USD).expect("money");
    pool.current_face = Money::new(70_000_000.0, Currency::USD).expect("money");
    pool.issue_date = date!(2024 - 01 - 01);
    pool.last_paid_accrual_end = None;
    pool.factor_vintage = None;
    pool.maturity = date!(2054 - 01 - 01);
    pool.wam_months = 360;
    let notional = Money::new(70_000_000.0, Currency::USD).expect("money");
    let mut cmo = AgencyCmo::example_io_po().expect("cmo");
    cmo.waterfall.tranches = vec![
        CmoTranche::io_strip("IO", notional, 0.035),
        CmoTranche::po_strip("PO", notional),
    ];
    *cmo.collateral = pool;
    cmo.validate().expect("deal is consistent");

    let flows = generate_tranche_cashflows(&cmo, as_of, Some(2)).expect("flows");
    let expected = 204_166.666_666_666_66;
    assert!(
        (flows[0].interest - expected).abs() < 1e-6,
        "IO first coupon {} versus {expected}",
        flows[0].interest
    );
    assert!((flows[0].interest - 142_916.666_666_67).abs() > 1.0);
}

/// Named agency MBS collateral enforces `DayCount::Thirty360` (Rec 13), so
/// `Fnma` with `DayCount::Act360` is rejected while `Thirty360` produces the
/// full-month 1/12 coupon (`40mm × 3.5% / 12 = 116_666.67`).
#[test]
fn tranche_interest_uses_collateral_day_count() {
    let as_of = date!(2024 - 01 - 15);
    let cmo = AgencyCmo::example().expect("cmo");
    let flows = generate_tranche_cashflows(&cmo, as_of, Some(1)).expect("flows");
    let expected = 116_666.666_666_666_67;
    assert!(
        (flows[0].interest - expected).abs() < 1e-6,
        "{} versus {expected}",
        flows[0].interest
    );

    let mut invalid = cmo;
    let mut pool = resolve_collateral(&invalid, as_of).expect("collateral");
    pool.day_count = finstack_quant_core::dates::DayCount::Act360;
    *invalid.collateral = pool;
    let err = generate_tranche_cashflows(&invalid, as_of, Some(1))
        .expect_err("agency MBS requires Thirty360");
    assert!(err.to_string().contains("DayCount::Thirty360"), "{err}");
}

/// The collateral backs exactly the principal tranches: a pool whose
/// current face disagrees with the sum of principal-tranche current faces
/// is an inconsistent deal.
#[test]
fn collateral_face_must_match_principal_tranches() {
    let mut pool = AgencyMbsPassthrough::example().expect("pool");
    pool.original_face = Money::new(100_000_000.0, Currency::USD).expect("money");
    pool.factor_vintage = None;
    let mut cmo = AgencyCmo::example_io_po().expect("cmo");
    for face in ["90000000", "99999999.999999999"] {
        pool.current_face = Money::from_decimal_str(face, Currency::USD).unwrap();
        *cmo.collateral = pool.clone();
        let err = cmo.validate().expect_err("underfunded PO");
        assert!(err.to_string().contains("collateral current face"), "{err}");
    }
}

#[test]
fn seasoned_pac_keeps_original_dated_targets_after_serialization() {
    let mut cmo = AgencyCmo::example_pac_support().expect("PAC contract");
    let original = serde_json::to_value(&cmo.waterfall.tranches[0].pac_schedule).expect("schedule");
    // After 2 months the collateral is 80M (50M PAC still above its planned
    // ending balance + 30M Support), so the PAC schedule's dated ending
    // balances stay intact and the first three months are collateral-limited.
    cmo.waterfall.tranches[0].current_face = Money::from((50_000_000_i64, Currency::USD));
    cmo.waterfall.tranches[1].current_face = Money::from((30_000_000_i64, Currency::USD));
    cmo.collateral.current_face = Money::from((80_000_000_i64, Currency::USD));
    cmo.collateral.wam_months = 358;
    cmo.collateral.last_paid_accrual_end = Some(date!(2024 - 01 - 31));
    cmo.collateral.issue_loan_age_months = 0;
    let roundtrip: AgencyCmo =
        serde_json::from_str(&serde_json::to_string(&cmo).expect("serialize"))
            .expect("reconstruct");
    let flows = generate_tranche_cashflows(&roundtrip, date!(2024 - 03 - 15), Some(3))
        .expect("seasoned cashflows");
    let plan = roundtrip.waterfall.tranches[0]
        .pac_schedule
        .as_ref()
        .expect("contract");
    assert_eq!(serde_json::to_value(plan).expect("schedule"), original);
    assert!(flows[0].payment_date > plan.payments[0].date);
    // Offline 4.5% WAC ledger on 80M with 358 months left, February to
    // April 2024 being PSA months 2 to 4 (.plans/notebook-analyst-remediation/psa-references/t_cmo_ledgers.py).
    // The first three months at 100 PSA are collateral-limited. All available
    // principal pays the scheduled PAC claim, including the in-flight row.
    let expected = [
        (date!(2024 - 03 - 25), 133_100.789_533_010_65),
        (date!(2024 - 04 - 25), 146_774.202_818_540_6),
        (date!(2024 - 05 - 28), 160_401.692_391_205_64),
    ];
    assert_eq!(flows.len(), expected.len());
    for (flow, (date, principal)) in flows.iter().zip(expected) {
        assert_eq!(flow.payment_date, date);
        assert!(
            (flow.scheduled_principal - principal).abs() < 1e-7,
            "{flow:?}"
        );
        assert_eq!(flow.prepayment_principal, 0.0);
    }
}

/// DV01 rebuilds the collateral at the bumped prepayment speed; see the
/// dollar-roll metrics tests in `finstack-quant-valuations-fixed-income` for
/// the TBA and roll cases of the same invariant.
mod rate_risk_rebuild_tests {
    use crate::cmo::AgencyCmo;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    const AS_OF: Date = date!(2026 - 01 - 15);

    fn market() -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(AS_OF)
                    .knots([(0.0, 1.0), (40.0, 0.201_896_517_994_655_4)])
                    .interp(InterpStyle::LogLinear)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve")
    }

    fn dv01(instrument: &dyn Instrument) -> f64 {
        instrument
            .price_with_metrics(
                &market(),
                AS_OF,
                &[MetricId::Dv01],
                PricingOptions::default(),
            )
            .expect("metrics")
            .get_measures()["dv01"]
    }

    #[test]
    fn cmo_dv01_shifts_the_collateral_speed() {
        let mut cmo = AgencyCmo::example().expect("cmo");
        // Seasoned at 2026-01-15 with December 2025's accrual in flight
        // (last paid 2025-11-30, 360 remaining months aligned to maturity).
        cmo.collateral.last_paid_accrual_end = Some(date!(2025 - 11 - 30));
        cmo.collateral.maturity = date!(2055 - 11 - 30);
        cmo.collateral.prepayment_response = Some(
            finstack_quant_valuations_fixed_income::mbs_passthrough::PrepaymentResponseSpec::responsive(
                std::f64::consts::LN_2 / 0.01,
                120,
                None,
            )
            .expect("responsive"),
        );
        // Offline 60-digit Python Decimal sequential Class A ledger including
        // December 2025's in-flight payment (January 2024 is PSA month 1),
        // 360 remaining months aligned to maturity 2055-11-30. Under Rec 14 §2
        // `PrepaymentResponseSpec::responsive(ln(2)/0.01, 120, None)`, each
        // monthly SMM transforms by survival exponent `1 - (1-smm)^exp(-k*dq)`
        // at ±1 bp parallel zero shock (USNY following dates).
        let actual = dv01(&cmo);
        let expected = -13_467.744_670_750_282_f64;
        assert!(
            (actual - expected).abs() < 1e-6 * expected.abs(),
            "DV01 {actual} vs {expected}"
        );
    }
}
