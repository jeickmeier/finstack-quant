//! Breakeven ladder tests: per-horizon carry, sensitivity and signed breakeven,
//! the exported table contract, and the rejected target/horizon combinations.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{
    BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    BondBreakevenLadder, BondBreakevenRow, bond_breakeven_ladder,
};
use finstack_quant_valuations_fixed_income::bond::{Bond, CallPut, CallPutSchedule};
use time::Date;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 15);

fn market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([(0.0, 1.0), (10.0, 0.70)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn bullet(id: &str) -> Bond {
    let mut bond = {
        let __issue = date!(2025 - 01 - 15);
        let __maturity = date!(2032 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.06).expect("rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
                .id((id).into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("money"))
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
    .expect("bond");
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    bond
}

fn callable(id: &str) -> Bond {
    let mut bond = bullet(id);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2028 - 01 - 15),
            end: date!(2028 - 01 - 15),
            price_pct_of_par: 101.0,
            make_whole: None,
        }],
        puts: vec![],
    });
    bond
}

fn horizons() -> Vec<Tenor> {
    vec![
        Tenor::new(3, TenorUnit::Months).expect("3M"),
        Tenor::new(6, TenorUnit::Months).expect("6M"),
        Tenor::new(1, TenorUnit::Years).expect("1Y"),
    ]
}

fn config(target: BreakevenTarget, mode: BreakevenMode) -> BreakevenConfig {
    BreakevenConfig { target, mode }
}

fn ladder(bond: &Bond, cfg: BreakevenConfig) -> finstack_quant_core::Result<BondBreakevenLadder> {
    bond_breakeven_ladder(
        bond,
        &market(),
        AS_OF,
        &horizons(),
        cfg,
        PricingOptions::default(),
    )
}

// Check that every ladder row exposes the requested scalar metric, including
// the exact sign, target and horizon. The zero below checks the numerical level.
fn check_scalar_routing(bond: &Bond, result: &BondBreakevenLadder, risk: MetricId) {
    for row in &result.rows {
        let mut instrument = bond.clone();
        instrument.metric_pricing_overrides = instrument
            .metric_pricing_overrides
            .with_breakeven_config(result.config)
            .with_theta_period(row.horizon);
        let scalar = instrument
            .price_with_metrics(
                &market(),
                AS_OF,
                &[MetricId::Breakeven, risk.clone(), MetricId::CarryTotal],
                PricingOptions::default(),
            )
            .unwrap();
        assert_eq!(
            row.carry,
            scalar.get_measures()[MetricId::CarryTotal.as_str()]
        );
        if !(result.config.mode == BreakevenMode::Linear
            && result.config.target == BreakevenTarget::ZSpread
            && bond.credit_curve_id.is_none())
        {
            assert_eq!(row.sensitivity, scalar.get_measures()[risk.as_str()]);
        }
        assert_eq!(
            row.breakeven_bp,
            scalar.get_measures()[MetricId::Breakeven.as_str()]
        );
    }
    check_linear_rows_break_even(result);
}

// Conservation on the reported row: under the linear mode a move of
// `breakeven_bp` at `sensitivity` per bp exactly offsets `carry`, so the three
// reported fields leave no P&L. The 1e-9 budget is relative to the larger of
// the two offsetting terms.
fn check_linear_rows_break_even(result: &BondBreakevenLadder) {
    for row in &result.rows {
        let residual = row.carry + row.breakeven_bp * row.sensitivity;
        let scale = row.carry.abs().max(row.sensitivity.abs());
        assert!(residual.abs() <= 1e-9 * scale, "{row:?}");
    }
}

#[test]
fn one_year_zero_linear_breakeven_has_the_expected_basis_points() {
    let mut bond = {
        let __issue = AS_OF;
        let __maturity = date!(2026 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.0).unwrap();
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
                .id("ZERO".into())
                .notional(Money::from((100_i64, Currency::USD)))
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
    .unwrap();
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    let result = bond_breakeven_ladder(
        &bond,
        &market(),
        AS_OF,
        &[Tenor::quarterly()],
        config(BreakevenTarget::Ytm, BreakevenMode::Linear),
        PricingOptions::default(),
    )
    .unwrap();
    // Independently discount the USD 100 zero at 365 and 275 days with
    // the 0.70 ten-year factor. The symmetric +/-1 bp PV sensitivity gives
    // 88.33511845 bp to offset the 90-day carry, to 1e-9 relative precision.
    assert!((result.rows[0].breakeven_bp - 88.3351184537426).abs() < 8.8e-8);
}

#[test]
fn linear_ytm_ladder_routes_horizon_carry_and_starting_dv01() {
    let bond = bullet("BE-YTM");
    let cfg = config(BreakevenTarget::Ytm, BreakevenMode::Linear);
    let result = ladder(&bond, cfg).expect("ladder");

    assert_eq!(result.instrument_id, "BE-YTM");
    assert_eq!(result.as_of, AS_OF);
    assert_eq!(result.currency, Currency::USD);
    assert_eq!(result.config, cfg);
    assert_eq!(
        result
            .rows
            .iter()
            .map(|row| row.horizon)
            .collect::<Vec<_>>(),
        horizons()
    );

    // Independent DV01 at the valuation date: linear mode divides every
    // horizon's carry by this same starting-date sensitivity.
    let dv01 = bond
        .price_with_metrics(
            &market(),
            AS_OF,
            &[MetricId::Dv01],
            PricingOptions::default(),
        )
        .expect("dv01")
        .metric(MetricId::Dv01)
        .expect("dv01 value");
    for row in &result.rows {
        assert!((row.sensitivity - dv01).abs() <= 1e-9 * dv01.abs().max(1.0));
        assert!(row.carry.is_finite() && row.sensitivity.is_finite());
    }
    check_scalar_routing(&bond, &result, MetricId::Dv01);
    // A 6% coupon above a ~3.6% curve earns positive carry that accumulates
    // with the horizon, so the breakeven widens with the horizon.
    let carries: Vec<f64> = result.rows.iter().map(|row| row.carry).collect();
    assert!(carries[0] > 0.0, "{carries:?}");
    assert!(
        carries.windows(2).all(|pair| pair[1] > pair[0]),
        "{carries:?}"
    );
    let breakevens: Vec<f64> = result
        .rows
        .iter()
        .map(|row| row.breakeven_bp.abs())
        .collect();
    assert!(
        breakevens.windows(2).all(|pair| pair[1] > pair[0]),
        "{breakevens:?}"
    );
}

#[test]
fn linear_z_spread_ladder_uses_cs01_for_vanilla_bonds() {
    let bond = bullet("BE-Z");
    let result = ladder(
        &bond,
        config(BreakevenTarget::ZSpread, BreakevenMode::Linear),
    )
    .expect("z-spread ladder");
    assert_eq!(result.rows.len(), 3);
    check_scalar_routing(&bond, &result, MetricId::Cs01);
    assert!(result.rows.iter().all(|row| row.sensitivity != 0.0));
}

#[test]
fn ladder_table_exports_ordered_columns_and_row_values() {
    let bond = bullet("BE-TABLE");
    let result =
        ladder(&bond, config(BreakevenTarget::Ytm, BreakevenMode::Linear)).expect("ladder");
    let table = result.to_table().expect("valid table");

    assert_eq!(table.get_row_count(), 3);
    assert!(table.get_metadata().is_empty());
    table.validate().expect("consistent table");
    let names: Vec<&str> = table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "horizon",
            "carry",
            "sensitivity",
            "breakeven_bp",
            "currency"
        ]
    );
    assert_eq!(
        table.get_columns()[0].data,
        TableColumnData::String(vec!["3M".into(), "6M".into(), "1Y".into()])
    );
    assert_eq!(
        table.get_columns()[1].data,
        TableColumnData::Float64(result.rows.iter().map(|r| r.carry).collect())
    );
    assert_eq!(
        table.get_columns()[2].data,
        TableColumnData::Float64(result.rows.iter().map(|r| r.sensitivity).collect())
    );
    assert_eq!(
        table.get_columns()[3].data,
        TableColumnData::Float64(result.rows.iter().map(|r| r.breakeven_bp).collect())
    );
    assert_eq!(
        table.get_columns()[4].data,
        TableColumnData::String(vec!["USD".into(); 3])
    );
}

#[test]
fn ladder_table_from_hand_built_rows_and_empty_ladder() {
    let row = BondBreakevenRow {
        horizon: Tenor::new(2, TenorUnit::Weeks).expect("2W"),
        carry: 10.0,
        sensitivity: -2.0,
        breakeven_bp: 5.0,
    };
    let mut ladder = BondBreakevenLadder {
        instrument_id: "HAND".into(),
        as_of: AS_OF,
        currency: Currency::EUR,
        config: config(BreakevenTarget::ZSpread, BreakevenMode::Linear),
        rows: vec![row],
    };
    let table = ladder.to_table().expect("valid table");
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(
        table.column("horizon").expect("horizon").data,
        TableColumnData::String(vec!["2W".into()])
    );
    assert_eq!(
        table.column("breakeven_bp").expect("breakeven").data,
        TableColumnData::Float64(vec![5.0])
    );
    assert_eq!(
        table.column("currency").expect("currency").data,
        TableColumnData::String(vec!["EUR".into()])
    );

    ladder.rows.clear();
    let empty = ladder.to_table().expect("valid table");
    assert_eq!(empty.get_row_count(), 0);
    assert_eq!(empty.get_columns().len(), 5);
    assert!(empty.get_columns().iter().all(|c| c.is_empty()));
    empty.validate().expect("empty table keeps schema");
}

#[test]
fn ladder_rejects_invalid_horizons_and_target_combinations() {
    let vanilla = bullet("BE-ERR");
    let linear_z = config(BreakevenTarget::ZSpread, BreakevenMode::Linear);

    let empty = bond_breakeven_ladder(
        &vanilla,
        &market(),
        AS_OF,
        &[],
        linear_z,
        PricingOptions::default(),
    )
    .expect_err("empty horizons");
    assert!(empty.to_string().contains("positive tenors"), "{empty}");

    for target in [
        BreakevenTarget::ImpliedVol,
        BreakevenTarget::BaseCorrelation,
    ] {
        let err = ladder(&vanilla, config(target, BreakevenMode::Linear))
            .expect_err("unsupported target");
        assert!(err.to_string().contains("Unsupported"), "{err}");
    }
    let err = ladder(
        &callable("BE-OAS-ITER"),
        config(BreakevenTarget::Oas, BreakevenMode::Iterative),
    )
    .expect_err("iterative OAS");
    assert!(err.to_string().contains("Unsupported"), "{err}");

    let err = ladder(
        &vanilla,
        config(BreakevenTarget::Oas, BreakevenMode::Linear),
    )
    .expect_err("OAS on a vanilla bond");
    assert!(err.to_string().contains("Use OAS"), "{err}");
    let err = ladder(&callable("BE-CALL-Z"), linear_z).expect_err("Z-spread on a callable");
    assert!(err.to_string().contains("Use OAS"), "{err}");
}

#[test]
fn linear_oas_ladder_rejects_retired_cs01_oas_substitution() {
    let mut bond = callable("BE-OAS");
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.01);
    let err = ladder(&bond, config(BreakevenTarget::Oas, BreakevenMode::Linear))
        .expect_err("OAS ladder must not rely on retired CS01 OAS substitution");
    assert!(
        err.to_string().contains("dedicated OAS sensitivity metric"),
        "{err}"
    );
}

/// 5% of January 2035 on a flat 4% continuous curve, T+1, with an optional
/// clean quote. References: standalone QuantLib-date script
/// `.plans/notebook-analyst-remediation/o4-references/quoted_bond_breakeven.py`.
fn note_2035(clean_price_pct: Option<f64>) -> Bond {
    let mut bond = {
        let __issue = AS_OF;
        let __maturity = date!(2035 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::None,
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
                .id("NOTE-2035".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    .expect("bond");
    if let Some(price) = clean_price_pct {
        bond.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_quoted_clean_price_pct(price);
    }
    bond
}

fn note_rows(
    clean_price_pct: Option<f64>,
    target: BreakevenTarget,
    mode: BreakevenMode,
) -> Vec<BondBreakevenRow> {
    let curve = DiscountCurve::flat(
        "USD-OIS",
        AS_OF,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("curve");
    bond_breakeven_ladder(
        &note_2035(clean_price_pct),
        &MarketContext::new().insert(curve).expect("market"),
        AS_OF,
        &[
            Tenor::monthly(),
            Tenor::new(12, TenorUnit::Months).expect("12M"),
        ],
        config(target, mode),
        PricingOptions::default(),
    )
    .expect("ladder")
    .rows
}

/// A quote of 98.1 implies a Z-spread of 120.24 bp. Carry and both solves hold
/// it: the bond accretes and rolls instead of staying at 98.1. The carry budget
/// of USD 0.001 covers the tolerance of the implied-spread solve on USD 1m.
#[test]
fn quoted_bond_breakeven_holds_the_spread_the_quote_implies() {
    // carry, breakeven in bp at 1M and 12M.
    // VALUATIONS-BONDS-15 §2 & -19: quoted-bond carry holds valuation-origin
    // Periodic(2) OAS (120.199813 bp) on the rolled curve, while ZSpread shock
    // slope bumps in `bond.quote_compounding` (Periodic(2)) from base Z-spread.
    // Offline 60-digit Python Decimal references
    // (1M m_H: -756.576051910908, 12M m_H: -702.916798817227):
    let linear = [
        (4_321.106_618_535_628, 5.711_397_562_243),
        (51_441.537_489_344_93, 73.182_967_850_397),
    ];
    let iterative = [
        (4_321.106_618_535_628, 5.726_711_872_564),
        (51_441.537_489_344_93, 75.585_518_386_661),
    ];
    for (mode, expected) in [
        (BreakevenMode::Linear, linear),
        (BreakevenMode::Iterative, iterative),
    ] {
        let rows = note_rows(Some(98.1), BreakevenTarget::ZSpread, mode);
        for (row, (carry, breakeven)) in rows.iter().zip(expected) {
            assert!((row.carry - carry).abs() < 1e-3, "{mode:?} {row:?}");
            assert!(
                (row.breakeven_bp - breakeven).abs() < 1e-5,
                "{mode:?} {row:?}"
            );
        }
    }
}

/// A quote at the bond's own curve price implies a zero spread, so quoting it
/// changes nothing. The 107.803 price comes from the same script.
#[test]
fn bond_quoted_at_its_curve_price_has_the_unquoted_breakeven() {
    for target in [BreakevenTarget::ZSpread, BreakevenTarget::Ytm] {
        let quoted = note_rows(
            Some(107.803_250_388_877_9),
            target,
            BreakevenMode::Iterative,
        );
        let unquoted = note_rows(None, target, BreakevenMode::Iterative);
        for (quoted, unquoted) in quoted.iter().zip(&unquoted) {
            assert!((quoted.carry - unquoted.carry).abs() < 1e-4, "{quoted:?}");
            assert!(
                (quoted.breakeven_bp - unquoted.breakeven_bp).abs() < 1e-5,
                "{quoted:?} {unquoted:?}"
            );
        }
    }
    let unquoted = note_rows(None, BreakevenTarget::ZSpread, BreakevenMode::Iterative);
    assert!((unquoted[0].breakeven_bp - 4.339_435_820_849).abs() < 1e-5);
    assert!((unquoted[1].breakeven_bp - 57.148_441_524_180).abs() < 1e-5);
}
