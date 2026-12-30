use super::*;
use finstack_quant_core::Result;
use serde_json::json;

#[test]
fn standalone_liquidity_quantities_cannot_encode_invalid_numbers_as_null() {
    for invalid in [-1.0, f64::NAN, f64::INFINITY] {
        for spread in [
            SpreadVolatility::Relative(invalid),
            SpreadVolatility::Absolute(invalid),
        ] {
            assert!(serde_json::to_value(spread).is_err());
        }
        assert!(serde_json::to_value(LiquidationHorizon::Finite { days: invalid }).is_err());
    }
    for kind in ["absolute", "relative"] {
        assert!(
            serde_json::from_value::<SpreadVolatility>(json!({"kind":kind,"value":-1})).is_err()
        );
    }
}

#[test]
fn frozen_profile_preserves_missing_volatility_and_mathematical_mid() -> Result<()> {
    let profile = LiquidityProfile::new("AC", 99.0, 101.0, 0.0, 20, None)?;
    assert_eq!(profile.mid(), 100.0);
    assert_eq!(profile.relative_spread()?, 0.02);
    assert_eq!(profile.relative_spread_volatility()?, None);
    let wire = serde_json::to_value(&profile).unwrap();
    assert_eq!(wire.get("spread_volatility"), Some(&json!(null)));
    assert_eq!(
        serde_json::from_value::<LiquidityProfile>(wire.clone()).unwrap(),
        profile
    );
    for (k, v) in [
        ("mid", json!(99)),
        ("instrument_id", json!(" ")),
        ("instrument_id", json!(" AC")),
        ("ask", json!(98)),
        ("bid", json!(0)),
        ("avg_daily_volume", json!(-1)),
        ("observation_days", json!(0)),
        ("spread_volatility", json!(0.1)),
        ("spread_volatility", json!({"kind":"absolute","value":-1})),
        ("spread_volatility_kind", json!("relative")),
    ] {
        let mut bad = wire.clone();
        bad[k] = v;
        assert!(serde_json::from_value::<LiquidityProfile>(bad).is_err());
    }
    let mut missing = wire;
    missing.as_object_mut().unwrap().remove("spread_volatility");
    assert!(serde_json::from_value::<LiquidityProfile>(missing).is_err());
    let u = f64::from_bits(1);
    let tiny = LiquidityProfile::new(
        "AC",
        u,
        f64::from_bits(2),
        0.0,
        1,
        Some(SpreadVolatility::Absolute(u)),
    )?;
    assert_eq!(tiny.relative_spread()?, 0.6666666666666666);
    assert_eq!(tiny.relative_spread_volatility()?, Some(0.6666666666666666));
    assert!(tiny.half_spread().is_err());
    let locked = LiquidityProfile::new(
        "AC",
        f64::MAX,
        f64::MAX,
        0.0,
        1,
        Some(SpreadVolatility::Relative(0.0)),
    )?;
    assert_eq!(locked.mid(), f64::MAX);
    assert_eq!(locked.spread(), 0.0);
    assert_eq!(locked.relative_spread_volatility()?, Some(0.0));
    Ok(())
}

#[test]
fn checked_capacity_and_tiers() -> Result<()> {
    use LiquidationHorizon::{Finite, NoCapacity};
    let u = f64::from_bits(1);
    assert_eq!(days_to_liquidate(-u, u, 0.5)?, Finite { days: 2.0 });
    assert_eq!(days_to_liquidate(0.0, 0.0, 0.0)?, Finite { days: 0.0 });
    assert_eq!(days_to_liquidate(-1.0, 0.0, 1.0)?, NoCapacity);
    assert_eq!(days_to_liquidate(1.0, 1.0, 0.0)?, NoCapacity);
    assert_eq!(
        serde_json::to_value(NoCapacity).unwrap(),
        json!({"kind":"no_capacity"})
    );
    assert!(days_to_liquidate(0.0, 0.0, 2.0).is_err());
    assert!(days_to_liquidate(0.0, -1.0, 0.0).is_err());
    assert!(days_to_liquidate(1.0, u, 0.5).is_err());
    assert!(days_to_liquidate(u, 2.0, 1.0).is_err());
    let policy = [2.0, 5.0, 20.0, 60.0];
    for (days, tier) in [
        (0.0, LiquidityTier::Tier1),
        (2.0, LiquidityTier::Tier2),
        (5.0, LiquidityTier::Tier3),
        (20.0, LiquidityTier::Tier4),
        (60.0, LiquidityTier::Tier5),
    ] {
        assert_eq!(liquidity_tier(days, policy)?, tier);
    }
    assert!(liquidity_tier(f64::INFINITY, policy).is_err());
    assert!(liquidity_tier(0.0, [1.0, 2.0, 2.0, 4.0]).is_err());
    Ok(())
}

#[test]
fn roll_separates_errors_absence_and_tiny_negative_covariance() -> Result<()> {
    for bad in [-1.0, -2.0, f64::NAN, f64::INFINITY] {
        assert!(roll_effective_spread(&[bad]).is_err());
        assert!(roll_effective_spread(&[bad, 0.0]).is_err());
    }
    assert_eq!(roll_effective_spread(&[0.0, 1e-200])?, Some(1e-200));
    assert_eq!(
        roll_effective_spread(&[0.0, f64::from_bits(1)])?,
        Some(f64::from_bits(1))
    );
    assert_eq!(roll_effective_spread(&[0.0, 1.0, 2.0])?, None);
    let adjacent = 1.0_f64.next_up();
    assert_eq!(roll_effective_spread(&[1.0, adjacent])?, Some(f64::EPSILON));
    assert_eq!(roll_effective_spread(&[0.0, f64::MAX])?, Some(f64::MAX));
    // Offline decimal lag-one sample covariance for lengths 2 through 17.
    let alternating = [
        0.125, -0.125, 0.125, -0.125, 0.125, -0.125, 0.125, -0.125, 0.125, -0.125, 0.125, -0.125,
        0.125, -0.125, 0.125, -0.125, 0.125,
    ];
    for (n, expected) in (2..18).zip([
        0.25,
        0.23570226039551584,
        0.25,
        0.2449489742783178,
        0.25,
        0.24743582965269675,
        0.25,
        0.24845199749997662,
        0.25,
        0.2489647988659846,
        0.25,
        0.24925925763107154,
        0.25,
        0.24944382578492943,
        0.25,
        0.24956709924231088,
    ]) {
        assert!((roll_effective_spread(&alternating[..n])?.unwrap() - expected).abs() < 1e-15);
    }
    let spread = roll_effective_spread(&[0.0078125, -0.0078125, 0.015625])?.unwrap();
    assert!((spread - 0.018414239093399676).abs() < 1e-16);
    Ok(())
}

#[test]
fn trade_checks_inputs_before_zero_and_restore() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(TradeParams::new(bad, 1.0, 0.0, 1.0).is_err());
        assert!(TradeParams::new(0.0, bad, 0.0, 1.0).is_err());
    }
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
        assert!(TradeParams::new(0.0, 1.0, bad, 1.0).is_err());
        assert!(TradeParams::new(0.0, 1.0, 0.0, bad).is_err());
    }
    let trade = TradeParams::new(0.0, 1.0, 0.0, 1.0).unwrap();
    let wire = serde_json::to_value(&trade).unwrap();
    assert_eq!(
        serde_json::from_value::<TradeParams>(wire.clone()).unwrap(),
        trade
    );
    for (k, v) in [
        ("profile", json!({})),
        ("reference_price", json!(null)),
        ("reference_price", json!(0)),
        ("horizon_days", json!(0)),
        ("daily_volatility", json!(-1)),
    ] {
        let mut bad = wire.clone();
        bad[k] = v;
        assert!(serde_json::from_value::<TradeParams>(bad).is_err());
    }
}

#[test]
fn cancelling_factors_preserve_finite_execution_and_proxy_results() -> Result<()> {
    // Equal volume and arrival price cancel, even for a non-power-of-two scale.
    assert_eq!(kyle_volume_proxy(&[f64::MAX], &[3.0], 3.0)?, Some(f64::MAX));
    assert_eq!(kyle_volume_proxy(&[3.0], &[3.0], f64::MAX)?, Some(f64::MAX));
    assert!(kyle_volume_proxy(&[f64::MAX], &[3.0], 3.0_f64.next_up()).is_err());

    // At T = 3 the timing-risk multiplier sqrt(T/3) is exactly one.
    let kyle = KyleLambdaModel::new(0.0)?;
    let trade = TradeParams::new(5.0, 3.0, 1.0, 3.5953862697246315e307)?;
    assert_eq!(kyle.estimate_cost(&trade)?.execution_risk(), f64::MAX);

    // Linear temporary cost is exactly eta when T = Q². Multiplying by
    // the rounded reciprocal of 529 first can overflow at restoration.
    let model = AlmgrenChrissModel::new(0.0, f64::MAX, 1.0)?;
    let trade = TradeParams::new(23.0, 529.0, 0.0, f64::MAX)?;
    assert_eq!(model.estimate_cost(&trade)?.total_cost(), f64::MAX);
    assert_eq!(
        model.optimal_trajectory(&trade, 1, 0.0)?.expected_cost(),
        f64::MAX
    );
    let too_short = TradeParams::new(23.0, 529.0_f64.next_down(), 0.0, f64::MAX)?;
    assert!(model.estimate_cost(&too_short).is_err());
    Ok(())
}

#[test]
fn scaled_cost_and_bps_survive_overflowing_intermediates() -> Result<()> {
    let kyle = KyleLambdaModel::new(2.0)?;
    let ac = AlmgrenChrissModel::new(2.0, 1e-154, 1.0)?;
    let params = TradeParams::new(-1e154, 1.0, 0.0, 1e155)?;
    for estimate in [kyle.estimate_cost(&params)?, ac.estimate_cost(&params)?] {
        assert_eq!(estimate.permanent_impact(), 1e308);
        assert!((estimate.cost_bp().unwrap() - 1000.0).abs() < 1e-10);
        assert_eq!(estimate.execution_risk(), 0.0);
    }
    assert_eq!(kyle.uniform_trajectory(&params, 3)?.expected_cost(), 1e308);
    let cost = ac.estimate_cost(&TradeParams::new(0.0, 1.0, 0.0, 100.0)?)?;
    assert_eq!(cost.cost_bp(), None);
    assert_eq!(serde_json::to_value(cost).unwrap()["cost_bp"], json!(null));
    assert!(
        kyle.estimate_cost(&TradeParams::new(1e155, 1.0, 0.0, 1.0)?)
            .is_err()
    );
    assert!(
        kyle.estimate_cost(&TradeParams::new(1.0, 1.0, 0.0, 1e-310)?)
            .is_err()
    );
    Ok(())
}

#[test]
fn trajectories_reject_invalid_grids_and_score_stored_holdings() -> Result<()> {
    let kyle = KyleLambdaModel::new(0.001)?;
    let ac = AlmgrenChrissModel::new(0.001, 0.02, 1.0)?;
    let params = TradeParams::new(-1000.0, 4.0, 0.02, 50.0)?;
    for (trade, n) in [
        (&params, usize::MAX),
        (&params, 100_000_000),
        (&TradeParams::new(1.0, f64::from_bits(1), 0.0, 1.0)?, 2),
    ] {
        assert!(kyle.uniform_trajectory(trade, n).is_err());
        assert!(ac.optimal_trajectory(trade, n, 0.005).is_err());
    }
    let traj = ac.optimal_trajectory(&params, 2, 0.005)?;
    assert!((traj.remaining()[1] + 324.0271368).abs() < 1e-7);
    assert!((traj.expected_cost() - 6119.328971).abs() < 1e-6);
    assert!((traj.cost_variance() - 1_022_676.205_093).abs() < 1e-6);
    for path in [
        kyle.uniform_trajectory(&params, 7)?,
        ac.optimal_trajectory(&params, 7, 0.005)?,
    ] {
        assert_eq!(path.remaining()[7].to_bits(), 0);
        assert_eq!(path.time_points()[7], 4.0);
        for (pair, trade) in path.remaining().windows(2).zip(path.quantities()) {
            assert_eq!(pair[0] - pair[1], *trade);
            assert!(*trade <= 0.0);
        }
    }
    Ok(())
}

#[test]
fn nonlinear_rate_and_optimal_inventory_survive_extreme_intermediates() -> Result<()> {
    let model = AlmgrenChrissModel::new(0.0, 1e-300, 0.5)?;
    let trade = TradeParams::new(1e200, 1e-200, 0.0, 1.0)?;
    // 10^-300 × 10^200 × sqrt(10^400)
    assert!((model.estimate_cost(&trade)?.temporary_impact() / 1e100 - 1.0).abs() < 1e-14);

    let model = AlmgrenChrissModel::new(0.0, 1.0, 1.0)?;
    let trade = TradeParams::new(1e150, 2.0, 1.0, 1.0)?;
    let path = model.optimal_trajectory(&trade, 2, 640_000.0)?;
    // The midpoint factor 1/(2 cosh(800)) underflows on its own.
    let midpoint = 3.667874584177687e-198; // Decimal hyperbolic inventory.
    assert!((path.remaining()[1] / midpoint - 1.0).abs() < 1e-12);
    assert!((path.expected_cost() / 1e300 - 1.0).abs() < 1e-14);
    assert!((path.cost_variance() / 3.3333333333333335e299 - 1.0).abs() < 1e-14);
    Ok(())
}

#[test]
fn rounded_uniform_times_use_actual_adjacent_widths() -> Result<()> {
    let u = f64::from_bits(1);
    let model = AlmgrenChrissModel::new(0.0, u, 1.0)?;
    let trade = TradeParams::new(3.0, f64::from_bits(3), 1.0, 1.0)?;
    let path = model.optimal_trajectory(&trade, 2, 0.0)?;
    assert_eq!(
        path.time_points(),
        &[0.0, f64::from_bits(2), f64::from_bits(3)]
    );
    assert_eq!(path.remaining(), &[3.0, 1.0, 0.0]);
    assert!((path.expected_cost() - 3.0).abs() < 1e-14);
    assert_eq!(path.cost_variance(), f64::from_bits(9));
    Ok(())
}

#[test]
fn trading_history_measures_pair_each_return_with_its_day() -> Result<()> {
    // Returns 0.25, -0.5, 1.0; cash traded 100 on each of the last three days.
    let history = trading_liquidity(&[4.0, 5.0, 2.5, 5.0], &[10.0, 20.0, 40.0, 20.0])?;
    assert_eq!(history.observation_days, 4);
    assert_eq!(history.last_close, 5.0);
    assert_eq!(history.avg_daily_volume, 22.5);
    // Deviations 0, -0.75, 0.75 from the mean 0.25: covariance -0.5625 / 2.
    let roll = history.roll_spread.expect("negative covariance");
    assert!((roll - 1.060_660_171_779_821_2).abs() < 1e-12, "{roll}");
    // (0.25 + 0.5 + 1.0) / 3 / 100.
    let amihud = history.amihud.expect("amihud");
    assert!(
        (amihud - 0.005_833_333_333_333_333).abs() < 1e-15,
        "{amihud}"
    );
    // 5 x (0.25 / 20 + 0.5 / 40 + 1.0 / 20) / 3.
    let kyle = history.kyle_proxy.expect("kyle");
    assert!((kyle - 0.125).abs() < 1e-15, "{kyle}");
    assert_eq!(history.units_for_value(-50.0)?, -10.0);
    let horizon = days_to_liquidate(45.0, history.avg_daily_volume, 0.5)?;
    assert_eq!(horizon.days(), Some(4.0));
    assert_eq!(days_to_liquidate(1.0, 0.0, 0.5)?.days(), None);
    assert_eq!(history.to_table()?.get_row_count(), 1);

    assert!(trading_liquidity(&[4.0], &[10.0]).is_err());
    assert!(trading_liquidity(&[4.0, 5.0], &[10.0]).is_err());
    assert!(trading_liquidity(&[4.0, 5.0], &[10.0, 0.0]).is_err());
    assert!(trading_liquidity(&[4.0, -5.0], &[10.0, 10.0]).is_err());
    Ok(())
}

#[test]
fn liquidation_table_lists_days_and_tiers_per_position() {
    use finstack_quant_core::table::TableColumnData;
    // 100 held against 1,000 a day at 10% takes exactly one day, which enters
    // tier 2 at a 1-day cutoff; zero volume has no horizon and no tier.
    let ids = vec!["A".to_string(), "B".to_string()];
    let table = super::liquidation_table(
        &ids,
        &[100.0, 50.0],
        &[1_000.0, 0.0],
        0.1,
        [1.0, 5.0, 20.0, 60.0],
    )
    .expect("table");
    assert_eq!(
        table.column("days_to_exit").map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![Some(1.0), None]))
    );
    assert_eq!(
        table.column("tier").map(|column| &column.data),
        Some(&TableColumnData::NullableString(vec![
            Some("tier2".to_string()),
            None
        ]))
    );
    assert!(
        super::liquidation_table(&ids, &[1.0], &[1.0, 1.0], 0.1, [1.0, 5.0, 20.0, 60.0]).is_err()
    );
}
