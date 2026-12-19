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
    let mut bond = Bond::fixed(
        id,
        Money::new(1_000_000.0, Currency::USD).expect("money"),
        Rate::from_decimal(0.06).expect("rate"),
        date!(2025 - 01 - 15),
        date!(2032 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("bond");
    bond.settlement_convention = None;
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
        assert_eq!(row.carry, scalar.measures[MetricId::CarryTotal.as_str()]);
        assert_eq!(row.sensitivity, scalar.measures[risk.as_str()]);
        assert_eq!(
            row.breakeven_bp,
            scalar.measures[MetricId::Breakeven.as_str()]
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
    let mut bond = Bond::fixed(
        "ZERO",
        Money::from((100_i64, Currency::USD)),
        Rate::from_decimal(0.0).unwrap(),
        AS_OF,
        date!(2026 - 01 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap();
    bond.settlement_convention = None;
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
    let table = result.to_table();

    assert_eq!(table.row_count, 3);
    assert!(table.metadata.is_empty());
    table.validate().expect("consistent table");
    let names: Vec<&str> = table.columns.iter().map(|c| c.name.as_str()).collect();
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
        table.columns[0].data,
        TableColumnData::String(vec!["3M".into(), "6M".into(), "1Y".into()])
    );
    assert_eq!(
        table.columns[1].data,
        TableColumnData::Float64(result.rows.iter().map(|r| r.carry).collect())
    );
    assert_eq!(
        table.columns[2].data,
        TableColumnData::Float64(result.rows.iter().map(|r| r.sensitivity).collect())
    );
    assert_eq!(
        table.columns[3].data,
        TableColumnData::Float64(result.rows.iter().map(|r| r.breakeven_bp).collect())
    );
    assert_eq!(
        table.columns[4].data,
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
    let table = ladder.to_table();
    assert_eq!(table.row_count, 1);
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
    let empty = ladder.to_table();
    assert_eq!(empty.row_count, 0);
    assert_eq!(empty.columns.len(), 5);
    assert!(empty.columns.iter().all(|c| c.is_empty()));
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
fn linear_oas_ladder_prices_option_bearing_bonds() {
    let mut bond = callable("BE-OAS");
    bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.01);
    let result =
        ladder(&bond, config(BreakevenTarget::Oas, BreakevenMode::Linear)).expect("OAS ladder");
    assert_eq!(result.rows.len(), 3);
    check_scalar_routing(&bond, &result, MetricId::Cs01);
}
