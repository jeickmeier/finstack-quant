//! Tier 5 adversarial regression tests for M2 Table Wire Encoding & JSON Bridge
//! (`src/builder/schedule/table.rs`, `src/json.rs`), closing Challenger 1
//! `GAP-10` and `GAP-11`.

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingRateSpec, Notional,
    PrepaymentApplicationOrder, PrincipalExchange,
};
use finstack_quant_cashflows::{
    CashflowScheduleBuildSpec, CouponLegSpec, MarginStepSpec, PaymentProgramSpec, PaymentStepSpec,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, Tenor, TenorUnit};
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::super::support::{d, flat_forward_market, money_dec, quarterly_act360, usd_i};

// ---------------------------------------------------------------------------
// GAP-10: to_table exact byte-for-byte wire encoding vs serde_json::to_string
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap10_to_table_byte_exact_wire_encoding_all_variants_and_escapes() {
    let all_day_counts = [
        DayCount::OneOne,
        DayCount::Act360,
        DayCount::Act365F,
        DayCount::Act365L,
        DayCount::Thirty360,
        DayCount::Thirty360Isda,
        DayCount::ThirtyE360,
        DayCount::ThirtyE360Isda,
        DayCount::Thirty360It,
        DayCount::Nl365,
        DayCount::ActAct,
        DayCount::ActActIsma,
        DayCount::ActActAfb,
        DayCount::Bus252,
    ];
    let all_tenors = [
        Tenor::new(7, TenorUnit::Days).expect("7D"),
        Tenor::new(2, TenorUnit::Weeks).expect("2W"),
        Tenor::new(3, TenorUnit::Months).expect("3M"),
        Tenor::new(1, TenorUnit::Years).expect("1Y"),
    ];
    // Explicit wire cases by June day, kind, settlement cash and principal posting.
    let all_kinds = [
        (1, CFKind::Fixed, 1, None),
        (2, CFKind::Floating, 2, None),
        (3, CFKind::InflationCoupon, 3, None),
        (4, CFKind::Fee, 4, None),
        (5, CFKind::CommitmentFee, 5, None),
        (6, CFKind::UsageFee, 6, None),
        (7, CFKind::FacilityFee, 7, None),
        (8, CFKind::LcFee, 8, None),
        (9, CFKind::FrontingFee, 9, None),
        (10, CFKind::Notional, 10, Some(10)),
        (11, CFKind::Pik, 0, Some(11)),
        (12, CFKind::Amortization, 12, Some(-12)),
        (13, CFKind::PrePayment, 13, Some(-13)),
        (14, CFKind::RevolvingDraw, 14, Some(14)),
        (15, CFKind::RevolvingRepayment, 15, Some(-15)),
        (16, CFKind::DefaultedNotional, 0, Some(-16)),
        (17, CFKind::Recovery, 17, None),
        (18, CFKind::AccruedOnDefault, 18, None),
        (19, CFKind::ProtectionPayment, 19, None),
        (20, CFKind::Stub, 20, None),
        (21, CFKind::InitialMarginPost, 21, None),
        (22, CFKind::InitialMarginReturn, 22, None),
        (23, CFKind::VariationMarginReceive, 23, None),
        (24, CFKind::VariationMarginPay, 24, None),
        (25, CFKind::MarginInterest, 25, None),
        (26, CFKind::CollateralSubstitutionIn, 26, None),
        (27, CFKind::CollateralSubstitutionOut, 27, None),
        (28, CFKind::DerivativeSettlement, 28, None),
    ];
    let mut flows = Vec::new();
    let s = d(2025, Month::January, 15);
    let e = d(2025, Month::April, 15);

    // 1. All 14 DayCounts in BOTH fast-path (`projected_index_rate: None`) AND fallback (`Some`),
    //    varying TenorUnits, calendar_id None/Some, bus_basis, coupon_period, end_is_termination_date.
    for (i, &dc) in all_day_counts.iter().enumerate() {
        let cal = if i.is_multiple_of(3) {
            None
        } else {
            Some("usny".to_string())
        };
        let freq = Some(all_tenors[i % all_tenors.len()]);
        let bus_basis = match i % 3 {
            0 => None,
            1 => Some(252),
            _ => Some(u16::MAX),
        };
        let cp = if matches!(dc, DayCount::ActActIsma | DayCount::Act365L) || i.is_multiple_of(2) {
            Some((s, e))
        } else {
            None
        };
        let term = match i % 3 {
            0 => None,
            1 => Some(false),
            _ => Some(true),
        };
        let freq_valid = if dc == DayCount::ActActIsma {
            Some(Tenor::quarterly())
        } else {
            freq
        };
        let cal_valid = if dc == DayCount::Bus252 {
            Some("usny".to_string())
        } else {
            cal
        };
        let ctx =
            DayCountContextState::new(cal_valid, freq_valid, bus_basis, cp, term).expect("ctx");

        for proj in [None, Some(0.0425)] {
            let acc = CashFlowAccrual::new(s, e, dc, proj, ctx.clone()).expect("acc");
            flows.push(
                CashFlowParams::new(e, None, usd_i(100 + i as i64), CFKind::Fixed, 0.25, None)
                    .with_accrual(acc)
                    .build()
                    .expect("dc flow"),
            );
        }
    }

    // 2. Fallback triggers in `encode_accrual_json`: escaping calendar_ids, BCE/boundary years,
    //    segmented `with_coupon_period`, and multi-period `from_nominal_dates`.
    for bad_escape_cal in ["quote\"cal", "back\\slash", "ctrl\n\t\x01cal", "utf8_café"] {
        let ctx = DayCountContextState::new(Some(bad_escape_cal.into()), None, None, None, None)
            .expect("escape ctx");
        let acc = CashFlowAccrual::new(s, e, DayCount::Act365F, None, ctx).expect("escape acc");
        flows.push(
            CashFlowParams::new(e, None, usd_i(50), CFKind::Fixed, 0.25, None)
                .with_accrual(acc)
                .build()
                .expect("escape flow"),
        );
    }

    for (yr_s, yr_e) in [
        (d(-5, Month::January, 1), d(-5, Month::June, 15)),
        (d(0, Month::January, 1), d(0, Month::July, 1)),
        (d(1, Month::January, 1), d(1, Month::July, 1)),
        (d(99, Month::January, 1), d(99, Month::December, 31)),
        (d(9999, Month::January, 1), d(9999, Month::December, 31)),
    ] {
        let acc = CashFlowAccrual::new(
            yr_s,
            yr_e,
            DayCount::Act365F,
            None,
            DayCountContextState::default(),
        )
        .expect("year acc");
        flows.push(
            CashFlowParams::new(yr_e, None, usd_i(75), CFKind::Fixed, 0.5, None)
                .with_accrual(acc)
                .build()
                .expect("year flow"),
        );
    }

    let parent_acc = CashFlowAccrual::new(
        s,
        e,
        DayCount::Act360,
        None,
        DayCountContextState::default(),
    )
    .expect("parent");
    let seg_acc = CashFlowAccrual::new(
        s,
        d(2025, Month::March, 1),
        DayCount::Act360,
        None,
        DayCountContextState::default(),
    )
    .expect("seg")
    .with_coupon_period(&parent_acc)
    .expect("with_coupon_period");
    flows.push(
        CashFlowParams::new(e, None, usd_i(30), CFKind::Fixed, 0.125, None)
            .with_accrual(seg_acc)
            .build()
            .expect("seg flow"),
    );

    let multi_ctx =
        DayCountContextState::new(None, Some(Tenor::quarterly()), None, None, None).expect("mctx");
    let multi_acc = CashFlowAccrual::from_nominal_dates(
        d(2025, Month::January, 15),
        d(2025, Month::October, 15),
        DayCount::ActActIsma,
        None,
        multi_ctx,
        vec![
            d(2025, Month::January, 15),
            d(2025, Month::April, 15),
            d(2025, Month::July, 15),
            d(2025, Month::October, 15),
        ],
    )
    .expect("multi_acc");
    flows.push(
        CashFlowParams::new(
            d(2025, Month::October, 15),
            None,
            usd_i(90),
            CFKind::Fixed,
            0.75,
            None,
        )
        .with_accrual(multi_acc)
        .build()
        .expect("multi flow"),
    );

    // 3. Extreme `push_decimal_wire` values on `principal_delta`.
    let extreme_decimals = [
        Decimal::ZERO,
        Decimal::MAX,
        Decimal::MIN,
        dec!(0.0000000000000000000000000001),
        dec!(-0.0000000000000000000000000001),
        Decimal::from_str_exact("-7.9228162514264337593543950335").expect("neg max frac"),
        dec!(10.00),
        dec!(-50.5000),
    ];
    for (i, &dec_val) in extreme_decimals.iter().enumerate() {
        let dt = d(2025, Month::May, 1 + i as u8);
        flows.push(
            CashFlowParams::new(
                dt,
                None,
                money_dec(dec!(1), Currency::EUR),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal(money_dec(dec_val, Currency::EUR), dt)
            .build()
            .expect("dec delta flow"),
        );
    }

    // 4. All 28 `CFKind` arms of `cf_kind_to_string`.
    for (day, kind, amount, delta) in all_kinds {
        let dt = d(2025, Month::June, day);
        let mut params = CashFlowParams::new(dt, None, usd_i(amount), kind, 0.0, None);
        if let Some(change) = delta {
            params = params.with_principal(usd_i(change), dt);
        }
        flows.push(params.build().expect("kind flow"));
    }

    let sched = CashFlowSchedule::from_flows(
        flows,
        None,
        CashFlowMeta::new(finstack_quant_cashflows::builder::CashflowRepresentation::Contractual),
    )
    .expect("wire test schedule");

    let table = sched.to_table(false).expect("to_table(false)");
    assert_eq!(table.get_row_count(), sched.get_flows().len());

    let TableColumnData::String(ref kind_col) = table.get_columns()[2].data else {
        panic!("col 2 must be kind String");
    };
    let TableColumnData::NullableString(ref accrual_col) = table.get_columns()[7].data else {
        panic!("col 7 must be accrual NullableString");
    };
    let TableColumnData::NullableString(ref delta_col) = table.get_columns()[8].data else {
        panic!("col 8 must be principal_delta NullableString");
    };

    for (i, flow) in sched.get_flows().iter().enumerate() {
        assert_eq!(
            kind_col[i],
            flow.get_kind().to_string(),
            "row {i} kind string mismatch"
        );
        let expected_acc = flow
            .get_accrual()
            .as_ref()
            .map(|a| serde_json::to_string(a).expect("serde accrual"));
        assert_eq!(
            accrual_col[i], expected_acc,
            "row {i} accrual JSON byte-exact mismatch"
        );
        let expected_delta = flow
            .get_principal_delta()
            .map(|m| serde_json::to_string(&m).expect("serde money"));
        assert_eq!(
            delta_col[i], expected_delta,
            "row {i} principal_delta JSON byte-exact mismatch"
        );
    }
}

// ---------------------------------------------------------------------------
// GAP-11: CashflowScheduleBuildSpec::build steps.len() in [0, 16, 17]
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap11_json_build_spec_program_step_boundaries_0_16_17() {
    let issue = d(2025, Month::January, 15);
    let as_of = d(2025, Month::January, 10);
    let mat = d(2045, Month::January, 15);
    let market = flat_forward_market("USD-SOFR-3M", as_of, 0.04, DayCount::Act360);

    let base_float = FloatingCouponSpec {
        rate_spec: FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            all_in_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        },
        coupon_type: CouponType::Cash,
        schedule: quarterly_act360(),
    };

    for step_count in [0_usize, 16, 17] {
        let margin_steps: Vec<MarginStepSpec> = [
            110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 210, 220, 230, 240, 250, 260, 270,
        ]
        .into_iter()
        .take(step_count)
        .enumerate()
        .map(|(i, spread)| MarginStepSpec {
            from_date: d(2026 + i as i32, Month::January, 15),
            spread_bp: Decimal::from(spread),
        })
        .collect();
        let payment_steps: Vec<PaymentStepSpec> = (0..step_count)
            .map(|i| PaymentStepSpec {
                until: d(2026 + i as i32, Month::January, 15),
                split: if i.is_multiple_of(2) {
                    CouponType::split(dec!(0.7)).expect("cash share")
                } else {
                    CouponType::Cash
                },
            })
            .collect();

        let spec =
            CashflowScheduleBuildSpec::new(finstack_quant_cashflows::CashflowScheduleBuildInput {
                notional: Notional::new(
                    usd_i(1_000_000),
                    issue,
                    finstack_quant_cashflows::builder::AmortizationSpec::None,
                )
                .expect("dated opening"),
                issue_date: issue,
                maturity: mat,
                coupon_program: vec![CouponLegSpec::FloatingMarginProgram {
                    steps: margin_steps.clone(),
                    base: base_float.clone(),
                }],
                payment_program: vec![PaymentProgramSpec::Program {
                    steps: payment_steps.clone(),
                }],
                fees: vec![],
                principal_events: vec![],
                principal_exchange: PrincipalExchange::InitialAndFinal,
                prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
                as_of: Some(as_of),
            })
            .expect("valid cashflow program");
        let from_spec = spec
            .build(Some(&market), None)
            .unwrap_or_else(|err| panic!("spec build failed for step_count={step_count}: {err}"));

        let mut direct_builder = CashFlowSchedule::builder();
        let _ = direct_builder
            .principal(usd_i(1_000_000), issue, issue, mat)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization");
        if step_count == 0 {
            let _ = direct_builder
                .floating_cf(base_float.clone())
                .expect("valid floating cf");
        } else {
            let m_pairs: Vec<(Date, Decimal)> = margin_steps
                .iter()
                .map(|s| (s.from_date, s.spread_bp))
                .collect();
            let _ = direct_builder
                .float_margin_steps(&m_pairs, base_float.clone())
                .expect("valid float margin steps");
            let p_pairs: Vec<(Date, CouponType)> =
                payment_steps.iter().map(|s| (s.until, s.split)).collect();
            let _ = direct_builder
                .payment_splits_until(&p_pairs)
                .expect("valid payment split program");
        }
        let direct = direct_builder
            .build(Some(&market), Some(as_of))
            .expect("direct build");

        assert_eq!(
            serde_json::to_string(&from_spec).expect("spec json"),
            serde_json::to_string(&direct).expect("direct json"),
            "CashflowScheduleBuildSpec::build diverged from direct builder at step_count={step_count}"
        );
    }
}
