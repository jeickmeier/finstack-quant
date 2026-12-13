use super::*;
use crate::{MertonMcCalibrationSpec, PikSchedule};
use finstack_quant_models::credit::ThresholdDirection;
use finstack_quant_models::credit::{
    AssetDynamics, CreditStateVariable, DynamicRecoverySpec, EndogenousHazardSpec,
    MertonBarrierType, MertonModel, ToggleExerciseModel,
};

#[test]
fn merton_reserves_exact_coordinates_across_a_geometric_growth_boundary() {
    use finstack_quant_core::currency::Currency;
    let model = MertonModel::new(200., 1e-8, 100., 0.03, None, None, None).unwrap();
    let config = MertonMcConfig::new(model, 0.4).unwrap().steps_per_year(32);
    let mut run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 42,
        antithetic: false,
    };
    let price = |settings: &MertonMcRun| {
        MertonMcEngine::price(100., 0.08, 1., 1, &config, settings, 0.03).unwrap()
    };
    let plain = price(&run);
    run.capture = Some((PathRequest::sample(1, 3).with_payoffs(), Currency::USD));
    let captured = price(&run);
    assert_eq!(
        plain.dirty_price_pct.to_bits(),
        captured.dirty_price_pct.to_bits()
    );
    let data = captured.capture.unwrap().paths.unwrap();
    assert_eq!(data.paths.len(), 1);
    let path = &data.paths[0];
    // 2^5 steps plus the origin would grow an unreserved Vec to 64.
    assert_eq!(path.times.len(), 33);
    assert_eq!(path.times.capacity(), 33);
    assert_eq!(path.states.capacity(), 99);
    assert_eq!(path.payoffs.capacity(), 33);
    assert_eq!(path.events.capacity(), 2);
    assert_eq!(path.cashflows.capacity(), 2);
    assert_eq!(path.dates.capacity(), 0);
    assert!(path.bank_discounts.is_none());
}

#[test]
fn merton_admits_sparse_records_before_allocating_the_grid() {
    use finstack_quant_core::currency::Currency;
    let mut recorder = PathRecorder::new(
        PathRequest::all().with_payoffs(),
        2,
        Currency::USD,
        "merton_pik",
        &["asset_value", "debt", "barrier"],
    )
    .unwrap();
    let layout = MertonLayout {
        knots: 33,
        dates: 33,
        events: CaptureBudget::MAX_BYTES / size_of::<PricingEvent>(),
        payments: 2,
        discounts: 2,
    };
    let mut path = CapturedPath::new(0);
    let error = layout.reserve(&recorder, &mut path).unwrap_err();
    assert_eq!(path.times.capacity(), 0);
    assert_eq!(path.states.capacity(), 0);
    assert_eq!(path.dates.capacity(), 0);
    assert_eq!(path.payoffs.capacity(), 0);
    assert_eq!(path.events.capacity(), 0);
    recorder.fail(error.to_string());
    assert!(!recorder.includes(1));
    let result = recorder.finish();
    assert!(result.paths.is_none() && result.error.is_some());
}

#[test]
fn merton_coupon_before_a_terminal_default_survives_a_coarse_grid() {
    // At the six-month coupon V = 120 exp(-0.1) > 100, at maturity V < 100.
    // The first coupon must not be extinguished by a later terminal default.
    let model = MertonModel::new(120.0, 1e-8, 100.0, -0.2, None, None, None).unwrap();
    let config = MertonMcConfig::new(model, 0.4).unwrap().steps_per_year(1);
    let run = MertonMcRun {
        capture: Some((
            finstack_quant_models::capture::PathRequest::all(),
            finstack_quant_core::currency::Currency::USD,
        )),
        num_paths: 2,
        seed: 42,
        antithetic: false,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 1.0, 2, &config, &run, 0.0).unwrap();
    assert_eq!(result.path_statistics.default_rate, 1.0);
    assert!((result.dirty_price_pct - 44.0).abs() < 1e-12);
    let dataset = result.capture.unwrap().paths.unwrap();
    for path in dataset.paths {
        assert_eq!(path.events[0].kind, "coupon");
        assert_eq!(path.events[1].kind, "default");
        assert_eq!(path.outcomes["default_time"], 1.0);
        assert_eq!(path.cashflows[0].amount.amount(), 4.0);
        assert_eq!(path.cashflows[1].amount.amount(), 40.0);
    }
}

#[test]
fn merton_keeps_the_actual_discount_factor_on_an_off_coupon_default() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::table::TableColumnData;
    use finstack_quant_models::capture::{PathRequest, with_path_chunks};

    // The first quarter's negative drift crosses the barrier before an
    // annual coupon. The supplied curve has no knot on that payment time.
    let model = MertonModel::new(
        101.0,
        1e-8,
        100.0,
        -0.2,
        None,
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        None,
    )
    .unwrap();
    let config = MertonMcConfig::new(model, 0.4)
        .unwrap()
        .steps_per_year(4)
        .cashflow_dfs(vec![(0.5, 0.95), (1., 0.85)]);
    let run = MertonMcRun {
        capture: Some((PathRequest::all(), Currency::USD)),
        num_paths: 2,
        seed: 17,
        antithetic: true,
    };
    let price = || MertonMcEngine::price(100., 0.06, 1., 1, &config, &run, 0.01).unwrap();
    let result = price();
    assert_eq!(result.num_paths, 2);
    assert_eq!(result.num_simulated_paths, 4);
    assert_eq!(
        result
            .to_table()
            .unwrap()
            .column("num_simulated_paths")
            .unwrap()
            .data,
        TableColumnData::Int64(vec![4])
    );
    let paths = result.capture.as_ref().unwrap().paths.as_ref().unwrap();
    let df = MertonMcEngine::df_at_time(config.cashflow_dfs.as_deref(), 0.25, 0.01);
    for path in &paths.paths {
        assert_eq!(path.termination_step, Some(1));
        assert_eq!(path.cashflows.len(), 1);
        let paid = &path.cashflows[0];
        assert_eq!(paid.payment_time, Some(0.25));
        assert_eq!(paid.payment_date, None);
        assert_eq!(paid.discount_factor, Some(df));
        assert_eq!(path.pv, paid.amount.amount() * df);
    }
    assert_eq!(
        paths
            .cashflows_table()
            .unwrap()
            .column("discount_factor")
            .unwrap()
            .data,
        TableColumnData::NullableFloat64(vec![Some(df); 4])
    );

    let valid = serde_json::to_value(&result).unwrap();
    assert!(serde_json::from_value::<MertonMcResult>(valid.clone()).is_ok());
    for (key, replacement) in [("num_paths", 4), ("num_simulated_paths", 2)] {
        let mut bad = valid.clone();
        bad[key] = replacement.into();
        assert!(serde_json::from_value::<MertonMcResult>(bad).is_err());
    }
    let failed = with_path_chunks(
        |_| {
            Err(finstack_quant_core::Error::Validation(
                "sink exhausted".into(),
            ))
        },
        price,
    );
    assert_eq!(
        failed.dirty_price_pct.to_bits(),
        result.dirty_price_pct.to_bits()
    );
    assert_eq!(
        failed.standard_error.to_bits(),
        result.standard_error.to_bits()
    );
    let diagnostics = failed.capture.unwrap();
    assert!(diagnostics.error.is_some() && diagnostics.paths.is_none());
    let mut streamed = with_path_chunks(|_| Ok(()), price);
    assert_eq!(streamed.dirty_price_pct, result.dirty_price_pct);
    let mut bad = serde_json::to_value(&streamed).unwrap();
    assert_eq!(bad["capture"]["streamed_paths"], 4);
    bad["capture"]["streamed_paths"] = 2.into();
    assert!(serde_json::from_value::<MertonMcResult>(bad).is_err());
    streamed.capture.as_mut().unwrap().streamed_paths = 2;
    assert!(serde_json::to_value(streamed).is_err());
}

#[test]
fn tail_uses_exact_fractional_leg_mass_and_signed_loss_on_face() {
    // The worst 1.05 legs contribute 80 plus 0.05 × 40 in currency.
    let mut sample = [100.0; 21];
    sample[19] = 60.0;
    sample[20] = 20.0;
    let tail = MertonMcEngine::tail_loss_95(&mut sample, 100.0, 100.0).expect("tail");
    assert_eq!(tail, 82.0 / 105.0);
    for count in [2, 19, 20, 21, 40, 41] {
        let mut tied = vec![110.0; count];
        assert_eq!(
            MertonMcEngine::tail_loss_95(&mut tied, 90.0, 80.0).expect("signed gain"),
            -0.25
        );
        assert_eq!(
            MertonMcEngine::tail_loss_95(&mut tied, 110.0, 80.0).expect("zero"),
            0.0
        );
    }
    let mut huge = [f64::MAX; 40];
    assert_eq!(
        MertonMcEngine::tail_loss_95(&mut huge, f64::MAX * 0.5, f64::MAX)
            .expect("weighted PV sum overflows but tail fraction is representable"),
        -0.5
    );
}

#[test]
fn toggle_requires_explicit_no_default_elections_for_loss_diagnostics() {
    use finstack_quant_core::table::TableColumnData;
    let config = MertonMcConfig::new(test_merton(), 0.4)
        .expect("valid config")
        .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
            cash_rate: 0.1,
            pik_rate: 0.1,
        }))
        .toggle_model(
            ToggleExerciseModel::threshold(
                CreditStateVariable::Leverage,
                0.8,
                ThresholdDirection::Above,
            )
            .expect("rule"),
        );
    let run = MertonMcRun {
        capture: None,
        num_paths: 21,
        seed: 42,
        antithetic: false,
    };
    let price = |cfg: &MertonMcConfig| MertonMcEngine::price(80.0, 0.1, 2.0, 1, cfg, &run, 0.0);
    let result = price(&config).expect("price without benchmark");
    let wire = serde_json::to_value(&result).expect("serialize");
    let table = result.to_table().expect("table");
    for field in [
        "expected_loss",
        "expected_shortfall_95",
        "effective_spread_bp",
    ] {
        assert_eq!(wire.get(field), Some(&serde_json::Value::Null));
        let column = table
            .columns
            .iter()
            .find(|c| c.name == field)
            .expect("column");
        assert_eq!(column.data, TableColumnData::NullableFloat64(vec![None]));
    }
    let mut retired = wire;
    retired["unexpected_loss"] = 0.0.into();
    assert!(serde_json::from_value::<MertonMcResult>(retired).is_err());
    let elected = config
        .clone()
        .benchmark_pik_schedule(PikSchedule::Uniform(PikMode::Pik))
        .expect("deterministic elections");
    let with_reference = price(&elected).expect("explicit benchmark");
    assert_eq!(result.dirty_price_pct, with_reference.dirty_price_pct);
    assert_eq!(
        result.path_pv_dispersion_fraction,
        with_reference.path_pv_dispersion_fraction
    );
    let expected = 1.0 - result.dirty_price_pct / 121.0;
    assert!((with_reference.expected_loss.expect("loss") - expected).abs() < 1e-14);
    assert!(with_reference.expected_shortfall_95.is_some());
    assert!(
        config
            .clone()
            .benchmark_pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
                cash_rate: 0.08,
                pik_rate: 0.08
            }))
            .is_err()
    );
    assert!(
        config
            .benchmark_pik_schedule(PikSchedule::Stepped(vec![(2.0, PikMode::Cash)]))
            .is_err()
    );
}

#[test]
fn physical_leg_tail_and_dispersion_stay_separate_from_antithetic_group_error() {
    // Matched assets and barrier with zero log drift produce one default
    // per antithetic pair. The benchmark is discounted par.
    let model = MertonModel::new(
        100.0,
        0.2,
        100.0,
        0.02,
        None,
        Some(MertonBarrierType::Terminal),
        None,
    )
    .expect("model");
    let config = MertonMcConfig::new(model, 0.4)
        .expect("config")
        .cashflow_dfs(vec![(1.0, 0.95)]);
    let run = MertonMcRun {
        capture: None,
        num_paths: 21,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(80.0, 0.0, 1.0, 1, &config, &run, 0.0).expect("price");
    assert_eq!(result.path_statistics.default_rate, 0.5);
    assert!((result.expected_loss.expect("loss") - 0.30).abs() < 1e-14);
    assert!((result.expected_shortfall_95.expect("tail") - 0.57).abs() < 1e-14);
    assert!((result.path_pv_dispersion_fraction - 0.285 * (42.0_f64 / 41.0).sqrt()).abs() < 1e-14);
    assert!(result.standard_error < 1e-14);
}

fn test_merton() -> MertonModel {
    MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid merton")
}

#[test]
fn config_accepts_recovery_boundaries_and_rejects_invalid_values() {
    for recovery in [0.0, 1.0] {
        let config = MertonMcConfig::new(test_merton(), recovery)
            .expect("boundary recovery should be valid");
        assert_eq!(config.recovery_rate, recovery);
    }

    for recovery in [-f64::EPSILON, 1.0 + f64::EPSILON, f64::NAN] {
        assert!(MertonMcConfig::new(test_merton(), recovery).is_err());
    }
}

#[test]
fn cash_bond_produces_positive_price() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result.clean_price_pct > 50.0 && result.clean_price_pct < 150.0,
        "Price should be reasonable: got {}",
        result.clean_price_pct
    );
}

#[test]
fn pik_bond_produces_positive_price() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result.clean_price_pct > 50.0 && result.clean_price_pct < 150.0,
        "Price should be reasonable: got {}",
        result.clean_price_pct
    );
}

#[test]
fn endogenous_hazard_lowers_pik_price() {
    let endo = EndogenousHazardSpec::power_law(0.06, 0.5, 2.5).expect("valid");
    let config_no = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_no_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_yes = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik))
        .endogenous_hazard(endo);
    let config_yes_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let result_no =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_no, &config_no_run, 0.04).expect("ok");
    let result_yes =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_yes, &config_yes_run, 0.04).expect("ok");
    assert!(
        result_yes.clean_price_pct <= result_no.clean_price_pct,
        "Endogenous hazard should lower or maintain PIK price: no={}, yes={}",
        result_no.clean_price_pct,
        result_yes.clean_price_pct
    );
}

#[test]
fn dynamic_recovery_lowers_pik_price() {
    let dyn_rec = DynamicRecoverySpec::floored_inverse(0.40, 100.0, 0.10).expect("valid");
    let config_no = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_no_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_yes = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik))
        .dynamic_recovery(dyn_rec);
    let config_yes_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let result_no =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_no, &config_no_run, 0.04).expect("ok");
    let result_yes =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_yes, &config_yes_run, 0.04).expect("ok");
    assert!(
        result_yes.clean_price_pct <= result_no.clean_price_pct,
        "Dynamic recovery should lower or maintain PIK price: no={}, yes={}",
        result_no.clean_price_pct,
        result_yes.clean_price_pct
    );
}

#[test]
fn toggle_price_between_cash_and_pik() {
    let toggle = ToggleExerciseModel::threshold(
        CreditStateVariable::Leverage,
        0.8,
        ThresholdDirection::Above,
    )
    .expect("finite threshold");
    let config_cash =
        MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_cash_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_pik = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_pik_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_toggle = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
            cash_rate: 0.08,
            pik_rate: 0.08,
        }))
        .toggle_model(toggle);
    let config_toggle_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let cash = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_cash, &config_cash_run, 0.04)
        .expect("ok");
    let pik =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_pik, &config_pik_run, 0.04).expect("ok");
    let toggle_result = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_toggle,
        &config_toggle_run,
        0.04,
    )
    .expect("ok");
    let min_price = pik.clean_price_pct.min(cash.clean_price_pct) - 5.0;
    let max_price = pik.clean_price_pct.max(cash.clean_price_pct) + 5.0;
    assert!(
        toggle_result.clean_price_pct >= min_price && toggle_result.clean_price_pct <= max_price,
        "Toggle should be between cash and PIK: cash={}, pik={}, toggle={}",
        cash.clean_price_pct,
        pik.clean_price_pct,
        toggle_result.clean_price_pct
    );
}

/// The synthetic coupon schedule is anchored backward from maturity; the
/// valuation date sits inside the first period, whose coupon is still paid
/// in full (dirty valuation), and aligned maturities stay regular.
#[test]
fn coupon_schedule_handles_stub_and_aligned_maturities() {
    // 4.6y semi-annual: 10 coupons, the first 0.1y away and paying a full
    // half-year coupon; the last lands exactly at maturity.
    let sched: Vec<_> = MertonMcEngine::coupon_schedule(4.6, 2).unwrap().collect();
    assert_eq!(sched.len(), 10);
    let (t_first, accrual_first) = sched[0];
    assert!((t_first - 0.1).abs() < 1e-9, "first coupon time: {t_first}");
    assert!(
        (accrual_first - 0.5).abs() < 1e-12,
        "first coupon accrual: {accrual_first}"
    );
    let (t_last, accrual_last) = sched[sched.len() - 1];
    assert!(
        (t_last - 4.6).abs() < 1e-12,
        "final coupon at maturity: {t_last}"
    );
    assert!((accrual_last - 0.5).abs() < 1e-12);

    // Aligned 5.0y semi-annual: 10 full coupons at 0.5, 1.0, …, 5.0.
    let aligned = MertonMcEngine::coupon_schedule(5.0, 2).unwrap();
    assert_eq!(aligned.len(), 10);
    for (i, (t, accrual)) in aligned.enumerate() {
        assert!((t - 0.5 * (i + 1) as f64).abs() < 1e-9);
        assert!((accrual - 0.5).abs() < 1e-12);
    }
}

#[test]
fn synthetic_coupon_is_due_when_maturity_exceeds_one_period_by_one_ulp() {
    let model = MertonModel::new(1e9, 1e-8, 100.0, 0.0, None, None, None).unwrap();
    let config = MertonMcConfig::new(model, 0.4).unwrap().steps_per_year(1);
    let run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 3,
        antithetic: false,
    };
    for (horizon, dirty) in [
        (1.0_f64.next_down(), 108.0),
        (1.0, 108.0),
        (1.0_f64.next_up(), 116.0),
    ] {
        let price = MertonMcEngine::price(100.0, 0.08, horizon, 1, &config, &run, 0.0).unwrap();
        assert!((price.dirty_price_pct - dirty).abs() < 1e-12);
        assert!((price.clean_price_pct - 108.0).abs() < 1e-12);
    }
}

/// Dirty minus clean equals the accrued interest of the elapsed part of the
/// current period: 4.6y semi-annual 8% on 100 has 0.4y elapsed, so accrued
/// = 100 × 0.08 × 0.4 = 3.2 per 100.
#[test]
fn synthetic_schedule_clean_price_subtracts_accrued() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("valid config");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 100,
        seed: 3,
        antithetic: true,
    };
    let stub =
        MertonMcEngine::price(100.0, 0.08, 4.6, 2, &config, &config_run, 0.04).expect("price");
    assert!((stub.dirty_price_pct - stub.clean_price_pct - 3.2).abs() < 1e-9);
    let aligned =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("price");
    assert!((aligned.dirty_price_pct - aligned.clean_price_pct).abs() < 1e-12);
}

/// M2.12: with default risk switched off (asset value far above the
/// barrier, negligible vol) the MC price of a stub-maturity bond must
/// reproduce the risk-free PV — i.e. every coupon in the risk-free leg is
/// reachable on the simulation grid and the grid ends exactly at
/// maturity. Before the fix, `round(maturity·frequency)` and a fixed
/// `dt = 1/steps_per_year` let the legs disagree on stub maturities.
#[test]
fn stub_maturity_mc_matches_risk_free_pv_without_default_risk() {
    let merton = MertonModel::new(
        1.0e9,
        // asset value far above the barrier: no defaults
        1e-8,
        // negligible asset vol: deterministic paths
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid merton");
    let config = MertonMcConfig::new(merton, 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 32,
        seed: 42,
        antithetic: true,
    };

    for maturity in [4.6, 4.8, 5.0] {
        let result = MertonMcEngine::price(100.0, 0.08, maturity, 2, &config, &config_run, 0.04)
            .expect("price succeeds");
        assert_eq!(
            result.path_statistics.default_rate, 0.0,
            "no defaults expected at maturity {maturity}"
        );
        // expected_loss = 1 − mean_mc_pv / risk_free_pv: with default
        // risk off, the two legs must agree (shared coupon schedule,
        // grid ending exactly at maturity).
        assert!(
            result.expected_loss.expect("deterministic benchmark").abs() < 1e-6,
            "default-free MC price must equal the risk-free PV at maturity \
             {maturity}: expected_loss = {}",
            result.expected_loss.expect("deterministic benchmark")
        );
    }
}

#[test]
fn mc_is_deterministic_with_seed() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 500,
        seed: 42,
        antithetic: true,
    };
    let r1 = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    let r2 = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        (r1.clean_price_pct - r2.clean_price_pct).abs() < 1e-10,
        "Same seed should give same result"
    );
}

#[test]
fn path_statistics_reasonable() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result.path_statistics.default_rate >= 0.0 && result.path_statistics.default_rate <= 1.0
    );
    assert!(
        result.path_statistics.avg_terminal_notional >= 100.0,
        "PIK should accrete notional, got {}",
        result.path_statistics.avg_terminal_notional
    );
    assert!(result.standard_error > 0.0);
}

// PikSchedule tests

#[test]
fn pik_schedule_mode_at_uniform() {
    let s = PikSchedule::Uniform(PikMode::Pik);
    assert_eq!(s.mode_at(0.0).unwrap(), PikMode::Pik);
    assert_eq!(s.mode_at(5.0).unwrap(), PikMode::Pik);
}

#[test]
fn pik_schedule_mode_at_stepped() {
    let s = PikSchedule::Stepped(vec![(0.0, PikMode::Pik), (2.0, PikMode::Cash)]);
    assert_eq!(s.mode_at(0.5).unwrap(), PikMode::Pik);
    assert_eq!(s.mode_at(1.9).unwrap(), PikMode::Pik);
    assert_eq!(s.mode_at(2.0).unwrap(), PikMode::Cash);
    assert_eq!(s.mode_at(5.0).unwrap(), PikMode::Cash);
}

#[test]
fn pik_schedule_stepped_toggle_then_cash() {
    let s = PikSchedule::Stepped(vec![
        (
            0.0,
            PikMode::Toggle {
                cash_rate: 0.08,
                pik_rate: 0.08,
            },
        ),
        (3.0, PikMode::Cash),
    ]);
    assert_eq!(
        s.mode_at(1.0).unwrap(),
        PikMode::Toggle {
            cash_rate: 0.08,
            pik_rate: 0.08
        }
    );
    assert_eq!(
        s.mode_at(2.9).unwrap(),
        PikMode::Toggle {
            cash_rate: 0.08,
            pik_rate: 0.08
        }
    );
    assert_eq!(s.mode_at(3.0).unwrap(), PikMode::Cash);
}

#[test]
fn split_schedule_prices_between_cash_and_pik() {
    let config_cash =
        MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_cash_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let config_pik = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_pik_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let config_split = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: 0.5,
            pik_fraction: 0.5,
        }));
    let config_split_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };

    let cash = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_cash, &config_cash_run, 0.04)
        .expect("ok");
    let pik =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_pik, &config_pik_run, 0.04).expect("ok");
    let split = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_split, &config_split_run, 0.04)
        .expect("ok");

    let lo = cash.clean_price_pct.min(pik.clean_price_pct) - 2.0;
    let hi = cash.clean_price_pct.max(pik.clean_price_pct) + 2.0;
    assert!(
        split.clean_price_pct >= lo && split.clean_price_pct <= hi,
        "50/50 split should be between cash ({}) and PIK ({}), got {}",
        cash.clean_price_pct,
        pik.clean_price_pct,
        split.clean_price_pct
    );
}

#[test]
fn stepped_schedule_pik_then_cash() {
    // PIK for first 2 years, then cash for remaining 3 years.
    // Should be between full cash and full PIK.
    let config_cash =
        MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_cash_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let config_pik = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_pik_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let config_step = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Stepped(vec![
            (0.0, PikMode::Pik),
            (2.0, PikMode::Cash),
        ]));
    let config_step_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };

    let cash = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_cash, &config_cash_run, 0.04)
        .expect("ok");
    let pik =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_pik, &config_pik_run, 0.04).expect("ok");
    let step = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_step, &config_step_run, 0.04)
        .expect("ok");

    let lo = cash.clean_price_pct.min(pik.clean_price_pct) - 2.0;
    let hi = cash.clean_price_pct.max(pik.clean_price_pct) + 2.0;
    assert!(
        step.clean_price_pct >= lo && step.clean_price_pct <= hi,
        "Stepped PIK→cash should be between full cash ({}) and full PIK ({}), got {}",
        cash.clean_price_pct,
        pik.clean_price_pct,
        step.clean_price_pct
    );
    assert!(
        step.average_pik_fraction > 0.0 && step.average_pik_fraction < 1.0,
        "Stepped schedule should have partial PIK fraction, got {}",
        step.average_pik_fraction
    );
}

#[test]
fn toggle_window_then_cash() {
    // Toggle for first 3 years, mandatory cash after.
    let toggle = ToggleExerciseModel::threshold(
        CreditStateVariable::Leverage,
        0.8,
        ThresholdDirection::Above,
    )
    .expect("finite threshold");
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Stepped(vec![
            (
                0.0,
                PikMode::Toggle {
                    cash_rate: 0.08,
                    pik_rate: 0.08,
                },
            ),
            (3.0, PikMode::Cash),
        ]))
        .toggle_model(toggle);
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };

    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result.clean_price_pct > 50.0 && result.clean_price_pct < 150.0,
        "Toggle window price should be reasonable: {}",
        result.clean_price_pct
    );
}

#[test]
fn merton_checks_origin_and_terminal_touches_before_coupon_elections() {
    let run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 42,
        antithetic: false,
    };
    for (barrier, growth, expected_time) in [
        (MertonBarrierType::Terminal, 0.0, 1.0),
        (
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            1.0,
            0.0,
        ),
    ] {
        let model =
            MertonModel::new(100.0, 1e-20, 100.0, growth, None, Some(barrier), None).unwrap();
        let config = MertonMcConfig::new(model, 0.4)
            .unwrap()
            .steps_per_year(1)
            .barrier_crossing(BarrierCrossing::Discrete)
            .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
        let result = MertonMcEngine::price(100.0, 0.1, 1.0, 1, &config, &run, 0.0).unwrap();
        assert_eq!(result.path_statistics.default_rate, 1.0);
        assert_eq!(result.path_statistics.avg_default_time, expected_time);
        assert_eq!(result.dirty_price_pct, 40.0);
        assert_eq!(result.path_statistics.pik_exercise_rate, 0.0);
    }
}

#[test]
fn merton_rejects_overflow_before_reporting_survival() {
    let run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 42,
        antithetic: false,
    };
    let model = MertonModel::new(100.0, 0.2, 80.0, 1000.0, None, None, None).unwrap();
    let cfg = MertonMcConfig::new(model, 0.4).unwrap().steps_per_year(1);
    assert!(MertonMcEngine::price(100.0, 0.1, 1.0, 1, &cfg, &run, 0.0).is_err());
    let cfg = MertonMcConfig::new(test_merton(), 0.4)
        .unwrap()
        .steps_per_year(0);
    assert!(MertonMcEngine::price(100.0, 0.1, 1.0, 1, &cfg, &run, 0.0).is_err());
}

#[test]
fn active_toggle_requires_a_rule_and_its_selected_inputs() {
    let config = MertonMcConfig::new(test_merton(), 0.4)
        .expect("model")
        .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
            cash_rate: 0.08,
            pik_rate: 0.10,
        }));
    let run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 42,
        antithetic: true,
    };
    let price = |cfg: &MertonMcConfig| MertonMcEngine::price(100.0, 0.08, 1.0, 1, cfg, &run, 0.04);
    assert!(price(&config).is_err());
    for variable in [
        CreditStateVariable::HazardRate,
        CreditStateVariable::DistanceToDefault,
    ] {
        let rule = ToggleExerciseModel::threshold(variable, 0.01, ThresholdDirection::Above)
            .expect("rule");
        assert!(price(&config.clone().toggle_model(rule)).is_err());
    }
    let nested = ToggleExerciseModel::equity_comparison(
        finstack_quant_models::credit::EquityComparisonParams {
            seed: 42,
            stream: u64::MAX,
            paths: 2,
            steps: 1,
            work_budget: 2,
            horizon: 1.0,
            asset_vol: 0.2,
            risk_free_rate: 0.04,
        },
    )
    .expect("comparison");
    assert!(price(&config.clone().toggle_model(nested)).is_err());
    // The inner grid alone fits by one f64. It cannot coexist even with
    // one worker's outer path, so reject it before drawing or allocating.
    let oversized = ToggleExerciseModel::equity_comparison(
        finstack_quant_models::credit::EquityComparisonParams {
            seed: 43,
            stream: 0,
            paths: 1,
            steps: 31_999_999,
            work_budget: 31_999_999,
            horizon: 1.0,
            asset_vol: 0.2,
            risk_free_rate: 0.04,
        },
    )
    .expect("inner grid fits independently");
    let error = price(&config.clone().toggle_model(oversized)).unwrap_err();
    assert!(error.to_string().contains("storage limit"));
    let overlapping = ToggleExerciseModel::equity_comparison(
        finstack_quant_models::credit::EquityComparisonParams {
            seed: run.seed,
            stream: 0,
            paths: 2,
            steps: 1,
            work_budget: 2,
            horizon: 1.0,
            asset_vol: 0.2,
            risk_free_rate: 0.04,
        },
    )
    .expect("comparison");
    assert!(price(&config.toggle_model(overlapping)).is_err());
}

#[test]
fn toggle_uses_the_same_distinct_rates_for_election_payment_and_benchmark() {
    let config = MertonMcConfig::new(
        MertonModel::new(1000.0, 0.01, 1.0, 0.0, None, None, None).expect("solvent"),
        0.4,
    )
    .expect("model")
    .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
        cash_rate: 0.08,
        pik_rate: 0.03,
    }))
    .toggle_model(
        ToggleExerciseModel::equity_comparison(
            finstack_quant_models::credit::EquityComparisonParams {
                seed: 42,
                stream: 42,
                paths: 2,
                steps: 2,
                work_budget: 4,
                horizon: 1.0,
                asset_vol: 0.0,
                risk_free_rate: 0.0,
            },
        )
        .expect("comparison"),
    )
    .benchmark_pik_schedule(PikSchedule::Uniform(PikMode::Cash))
    .expect("benchmark");
    let run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.04, 1.0, 1, &config, &run, 0.0).expect("comparison price");
    assert_eq!(result.average_pik_fraction, 1.0);
    assert!((result.dirty_price_pct - 103.0).abs() < 1e-10);
    assert!((result.expected_loss.expect("loss") - (1.0 - 103.0 / 108.0)).abs() < 1e-12);
}

#[test]
fn logistic_half_probability_reflects_every_antithetic_election() {
    let config = MertonMcConfig::new(
        MertonModel::new(1000.0, 0.01, 1.0, 0.0, None, None, None).expect("solvent"),
        0.4,
    )
    .expect("model")
    .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
        cash_rate: 0.08,
        pik_rate: 0.03,
    }))
    .toggle_model(
        ToggleExerciseModel::stochastic(CreditStateVariable::Leverage, 0.0, 0.0)
            .expect("half probability"),
    );
    let run = MertonMcRun {
        capture: None,
        num_paths: 7,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.04, 1.0, 1, &config, &run, 0.0).expect("logistic price");
    assert_eq!(result.average_pik_fraction, 0.5);
    assert!((result.dirty_price_pct - 105.5).abs() < 1e-10);
}

#[test]
fn default_pik_schedule_is_cash() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    assert!(
        matches!(config.pik_schedule, PikSchedule::Uniform(PikMode::Cash)),
        "Default pik_schedule should be Uniform(Cash)"
    );
}

// Brownian-bridge crossing tests

#[test]
fn brownian_bridge_increases_default_rate() {
    let config_discrete = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .barrier_crossing(BarrierCrossing::Discrete);
    let config_discrete_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_bridge = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .barrier_crossing(BarrierCrossing::BrownianBridge);
    let config_bridge_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };

    let result_discrete = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_discrete,
        &config_discrete_run,
        0.04,
    )
    .expect("ok");
    let result_bridge = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_bridge,
        &config_bridge_run,
        0.04,
    )
    .expect("ok");

    assert!(
        result_bridge.path_statistics.default_rate >= result_discrete.path_statistics.default_rate,
        "Brownian-bridge should detect at least as many defaults as discrete: bb={}, discrete={}",
        result_bridge.path_statistics.default_rate,
        result_discrete.path_statistics.default_rate
    );
}

#[test]
fn brownian_bridge_is_deterministic() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .barrier_crossing(BarrierCrossing::BrownianBridge);
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 1000,
        seed: 99,
        antithetic: true,
    };
    let r1 = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    let r2 = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        (r1.clean_price_pct - r2.clean_price_pct).abs() < 1e-10,
        "Same seed + bridge should give same result"
    );
}

#[test]
fn terminal_barrier_only_defaults_at_maturity() {
    let merton_terminal =
        MertonModel::new(200.0, 0.25, 100.0, 0.04, None, None, None).expect("valid");
    let config = MertonMcConfig::new(merton_terminal, 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    assert_eq!(config.barrier_crossing, BarrierCrossing::Discrete);

    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    if result.path_statistics.default_rate > 0.0 {
        let expected_default_time = 5.0;
        assert!(
            (result.path_statistics.avg_default_time - expected_default_time).abs() < 0.5,
            "Terminal barrier defaults should only occur near maturity, got avg_default_time={}",
            result.path_statistics.avg_default_time
        );
    }
}

#[test]
fn first_passage_default_config_uses_brownian_bridge() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    assert_eq!(
        config.barrier_crossing,
        BarrierCrossing::BrownianBridge,
        "FirstPassage should default to BrownianBridge"
    );
}

// Validation tests

#[test]
fn non_gbm_dynamics_rejected() {
    let merton_jd = MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::Terminal),
        Some(AssetDynamics::JumpDiffusion {
            jump_intensity: 0.5,
            jump_mean: -0.05,
            jump_vol: 0.10,
        }),
    )
    .expect("valid");
    let config = MertonMcConfig::new(merton_jd, 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 50,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04);
    assert!(result.is_err(), "JumpDiffusion should be rejected");
}

#[test]
fn invalid_split_fractions_rejected() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: 0.6,
            pik_fraction: 0.6,
        }));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 50,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04);
    assert!(result.is_err(), "Split fractions > 1.0 should be rejected");
}

#[test]
fn negative_split_fractions_rejected() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: -0.1,
            pik_fraction: 1.1,
        }));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 50,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04);
    assert!(
        result.is_err(),
        "Negative split fractions should be rejected"
    );
}

#[test]
fn unsorted_stepped_schedule_rejected() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Stepped(vec![
            (2.0, PikMode::Cash),
            (0.0, PikMode::Pik),
        ]));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 50,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04);
    assert!(
        result.is_err(),
        "Out-of-order Stepped times must be rejected"
    );

    let dup = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Stepped(vec![
            (1.0, PikMode::Pik),
            (1.0, PikMode::Cash),
        ]));
    let dup_run = MertonMcRun {
        capture: None,
        num_paths: 50,
        seed: 42,
        antithetic: true,
    };
    assert!(
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &dup, &dup_run, 0.04).is_err(),
        "Duplicate Stepped times must be rejected"
    );
}

#[test]
fn single_path_rejected() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 0,
        seed: 42,
        antithetic: true,
    };
    assert!(
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).is_err(),
        "num_paths < 2 must be rejected"
    );
}

/// Antithetic SE must be computed over pair averages, not individual
/// legs: pairs are negatively correlated, so the pair-based SE differs
/// from the naive 2N-independent-legs SE (and is typically smaller).
#[test]
fn antithetic_se_uses_pair_averages() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 7,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");

    // Naive SE treating all legs as i.i.d.
    let naive_se = result.path_pv_dispersion_fraction * 100.0 / (result.num_paths as f64).sqrt();
    assert!(
        result.standard_error > 0.0 && (result.standard_error - naive_se).abs() > 1e-12,
        "pair-aware SE ({}) should differ from naive per-leg SE ({naive_se})",
        result.standard_error
    );
}

/// The effective spread must be solved on the same discount basis as the
/// MC PV: with term-structure DFs set, a default-free bond must imply a
/// ~zero spread even when the curve shape differs from the flat rate.
#[test]
fn effective_spread_zero_for_default_free_bond_on_term_structure_basis() {
    let merton = MertonModel::new(
        1.0e9,
        1e-8,
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid merton");
    let steep_dfs: Vec<(f64, f64)> = (1..=60)
        .map(|i| {
            let t = i as f64 / 12.0;
            let r = 0.05 - 0.002 * t;
            (t, (-r * t).exp())
        })
        .collect();
    let config = MertonMcConfig::new(merton, 0.40)
        .expect("0.40 recovery should be valid")
        .cashflow_dfs(steep_dfs);
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 32,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result
            .effective_spread_bp
            .expect("deterministic benchmark")
            .abs()
            < 0.1,
        "default-free bond must imply ~zero spread on the curve basis, got {} bp",
        result.effective_spread_bp.expect("deterministic benchmark")
    );
}

#[test]
fn valid_split_fractions_accepted() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: 0.3,
            pik_fraction: 0.7,
        }));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 500,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04);
    assert!(result.is_ok(), "Valid 30/70 split should be accepted");
}

// Term-structure discounting tests

#[test]
fn cashflow_dfs_overrides_flat_rate() {
    let flat_config =
        MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let flat_config_run = MertonMcRun {
        capture: None,
        num_paths: 1000,
        seed: 42,
        antithetic: true,
    };
    let flat = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &flat_config, &flat_config_run, 0.04)
        .expect("ok");

    // Build steeper curve DFs (higher short rates, lower long rates)
    let steep_dfs: Vec<(f64, f64)> = (1..=60)
        .map(|i| {
            let t = i as f64 / 12.0;
            let r = 0.05 - 0.002 * t; // inverted for visible difference
            (t, (-r * t).exp())
        })
        .collect();
    let ts_config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .cashflow_dfs(steep_dfs);
    let ts_config_run = MertonMcRun {
        capture: None,
        num_paths: 1000,
        seed: 42,
        antithetic: true,
    };
    let ts =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &ts_config, &ts_config_run, 0.04).expect("ok");

    assert!(
        (flat.clean_price_pct - ts.clean_price_pct).abs() > 0.01,
        "Term-structure DFs should produce a different price: flat={}, ts={}",
        flat.clean_price_pct,
        ts.clean_price_pct
    );
}

// Spread solver test

#[test]
fn effective_spread_positive_for_risky_bond() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result.effective_spread_bp.expect("deterministic benchmark") > 0.0,
        "Risky bond should have positive effective spread, got {}",
        result.effective_spread_bp.expect("deterministic benchmark")
    );
}

#[test]
fn standard_error_in_pct_of_par() {
    let config = MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert!(
        result.standard_error > 0.001 && result.standard_error < 10.0,
        "SE in pct-of-par should be small but positive: got {}",
        result.standard_error
    );
}

#[test]
fn antithetic_bridge_uses_complementary_uniform() {
    let config = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .steps_per_year(12)
        .barrier_crossing(BarrierCrossing::BrownianBridge);
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 777,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");

    // An independent PCG64/reflected Box–Muller calculation evolves
    // log(V/B), counts the first default month, then discounts each month's
    // recovery and surviving coupons. Using 1-u on the mirror leg gives
    // 1,925 defaults. Reusing u gives 1,914 and a price of 105.86241187685.
    let expected_default_rate = 1_925.0 / 10_000.0;
    let expected_price = 105.798_557_343_964_09;
    assert_eq!(result.path_statistics.default_rate, expected_default_rate);
    assert!(
        (result.clean_price_pct - expected_price).abs() < 5e-10,
        "expected complementary-uniform price {expected_price}, got {}",
        result.clean_price_pct
    );

    let replay =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert_eq!(
        result.clean_price_pct.to_bits(),
        replay.clean_price_pct.to_bits()
    );
}

#[test]
fn merton_mc_config_roundtrips_via_bond_json() {
    use crate::bond::Bond;
    // Ensures MertonMcConfig round-trips directly on Bond alongside ModelConfig sampling settings.
    let cfg = MertonMcConfig::new(test_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Cash))
        .steps_per_year(24);
    let bond = Bond::example()
        .expect("example bond")
        .with_merton_mc_config(cfg);
    let json = serde_json::to_string(&bond).expect("ser");
    let back: Bond = serde_json::from_str(&json).expect("de");
    let restored = back
        .merton_mc_config
        .as_deref()
        .expect("merton_mc_config should be populated");
    assert_eq!(restored.steps_per_year, 24);
    assert_eq!(restored.recovery_rate, 0.40);

    let mut notebook_shape = serde_json::to_value(&bond).expect("bond json value");
    let spec = notebook_shape.as_object_mut().expect("bond object");
    spec.insert(
        "instrument_pricing_overrides".to_string(),
        serde_json::json!({
            "model_config": {
                "mc_paths": 2000,
                "mc_seed_scenario": "notebook"
            }
        }),
    );
    spec.insert(
        "merton_mc_config".to_string(),
        serde_json::json!({
            "merton": {
                "asset_value": 200.0,
                "asset_vol": 0.25,
                "debt_barrier": 100.0,
                "risk_free_rate": 0.04,
                "payout_rate": 0.0,
                "barrier_type": {"first_passage": {"barrier_growth_rate": 0.0}},
                "dynamics": "geometric_brownian"
            },
            "pik_schedule": {"uniform": "pik"},
            "steps_per_year": 50,
            "recovery_rate": 0.40,
            "barrier_crossing": "brownian_bridge"
        }),
    );
    let from_notebook: Bond =
        serde_json::from_value(notebook_shape).expect("notebook merton_mc_config shape");
    assert_eq!(
        from_notebook
            .instrument_pricing_overrides
            .model_config
            .mc_paths,
        Some(2000)
    );
    let restored = from_notebook
        .merton_mc_config
        .as_deref()
        .expect("merton_mc_config should be populated");
    assert_eq!(restored.steps_per_year, 50);
    assert_eq!(restored.recovery_rate, 0.40);
    assert!(matches!(
        restored.pik_schedule,
        PikSchedule::Uniform(PikMode::Pik)
    ));
}

fn merton_config_json_with(extra_key: &str, value: serde_json::Value) -> serde_json::Value {
    let mut json = serde_json::to_value(
        MertonMcConfig::new(test_merton(), 0.40).expect("0.40 recovery should be valid"),
    )
    .expect("ser");
    json.as_object_mut()
        .expect("config object")
        .insert(extra_key.to_string(), value);
    json
}

#[test]
// schema-rejection-test
fn merton_mc_config_rejects_retired_sampling_keys() {
    // Path count, seed and antithetic moved to `model_config.mc_paths`,
    // `mc_seed_scenario` and `mc_antithetic`; `time_steps_per_year` became
    // `steps_per_year` and `default_recovery_rate` became `recovery_rate`.
    for (key, value) in [
        ("num_paths", serde_json::json!(2000)),
        ("seed", serde_json::json!(42)),
        ("antithetic", serde_json::json!(true)),
        ("time_steps_per_year", serde_json::json!(12)),
        ("default_recovery_rate", serde_json::json!(0.4)),
    ] {
        let json = merton_config_json_with(key, value);
        let err = serde_json::from_value::<MertonMcConfig>(json)
            .expect_err("retired MertonMcConfig key must be rejected");
        assert!(
            err.to_string().contains(key),
            "error should name retired key {key}: {err}"
        );
    }
}

#[test]
// schema-rejection-test
fn merton_mc_calibration_spec_rejects_max_iter() {
    let mut json = serde_json::to_value(MertonMcCalibrationSpec::default()).expect("ser");
    let obj = json.as_object_mut().expect("spec object");
    let value = obj.remove("max_iterations").expect("canonical key present");
    obj.insert("max_iter".to_string(), value);
    let err = serde_json::from_value::<MertonMcCalibrationSpec>(json)
        .expect_err("retired max_iter key must be rejected");
    assert!(err.to_string().contains("max_iter"), "{err}");
}
