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
    let model = MertonModel::new(
        200.,
        1e-8,
        100.,
        0.03,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let config = MertonMcConfig::new(model, 0.4, 12)
        .unwrap()
        .steps_per_year(32);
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
    let model = MertonModel::new(
        120.0,
        1e-8,
        100.0,
        -0.2,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let config = MertonMcConfig::new(model, 0.4, 12)
        .unwrap()
        .steps_per_year(1);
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
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let config = MertonMcConfig::new(model, 0.4, 12)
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
    // Flat first zero rate through the supplied six-month 0.95 knot.
    let df = 0.9746794344808963;
    for path in &paths.paths {
        assert_eq!(path.termination_step, Some(1));
        assert_eq!(path.cashflows.len(), 1);
        let paid = &path.cashflows[0];
        assert_eq!(paid.payment_time, Some(0.25));
        assert_eq!(paid.payment_date, None);
        assert_eq!(paid.discount_factor, Some(df));
        assert_eq!(paid.amount.amount(), 40.0);
        assert!((path.pv - 38.98717737923585).abs() < 1e-12);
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
    assert_eq!(tail, 0.780952380952381);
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
    let config = MertonMcConfig::new(test_merton(), 0.4, 12)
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
            .get_columns()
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
    // An offline NumPy PCG64 replay of the 21 seed-42 paths gives three
    // defaults, in months 14, 16 and 18. Each has paid one cash coupon and
    // recovers 40, 50 per 100 face, and the other 18 paths pay 120. The mean
    // is 110 against the all-PIK benchmark of 121.
    assert_eq!(
        with_reference.path_statistics.default_rate,
        0.142_857_142_857_142_85
    );
    assert!((with_reference.dirty_price_pct - 110.0).abs() < 1e-12);
    assert!((with_reference.expected_loss.expect("loss") - 0.090_909_090_909_090_91).abs() < 1e-14);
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
        0.0,
        MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("model");
    let config = MertonMcConfig::new(model, 0.4, 12)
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
    assert!((result.path_pv_dispersion_fraction - 0.2884546715880601).abs() < 1e-14);
    assert!(result.standard_error < 1e-14);
}

fn test_merton() -> MertonModel {
    MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid merton")
}

#[test]
fn config_accepts_recovery_boundaries_and_rejects_invalid_values() {
    for recovery in [0.0, 1.0] {
        let config = MertonMcConfig::new(test_merton(), recovery, 12)
            .expect("boundary recovery should be valid");
        assert_eq!(config.recovery_rate, recovery);
    }

    for recovery in [-f64::EPSILON, 1.0 + f64::EPSILON, f64::NAN] {
        assert!(MertonMcConfig::new(test_merton(), recovery, 12).is_err());
    }
}

#[test]
fn hazard_and_recovery_do_not_increase_pik_price() {
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let price = |cfg: &MertonMcConfig| {
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, cfg, &run, 0.04)
            .expect("PIK valuation")
            .dirty_price_pct
    };
    let baseline = price(&config);
    let hazard = EndogenousHazardSpec::power_law(0.06, 0.5, 2.5).expect("valid hazard");
    let with_hazard = price(&config.clone().endogenous_hazard(hazard));
    assert_eq!(
        with_hazard, baseline,
        "A hazard map must leave fixed PIK cash flows and structural defaults unchanged"
    );

    let recovery = DynamicRecoverySpec::floored_inverse(0.40, 100.0, 0.10).expect("valid recovery");
    let with_recovery = price(&config.dynamic_recovery(recovery));
    assert!(
        with_recovery <= baseline,
        "Dynamic recovery raised PIK price from {baseline} to {with_recovery}"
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
        MertonMcConfig::new(test_merton(), 0.40, 12).expect("0.40 recovery should be valid");
    let config_cash_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_pik = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_pik_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_toggle = MertonMcConfig::new(test_merton(), 0.40, 12)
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
    let min_price = pik.dirty_price_pct.min(cash.dirty_price_pct) - 5.0;
    let max_price = pik.dirty_price_pct.max(cash.dirty_price_pct) + 5.0;
    assert!(
        toggle_result.dirty_price_pct >= min_price && toggle_result.dirty_price_pct <= max_price,
        "Toggle should be between cash and PIK: cash={}, pik={}, toggle={}",
        cash.dirty_price_pct,
        pik.dirty_price_pct,
        toggle_result.dirty_price_pct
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
    for ((t, accrual), expected) in aligned.zip([0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0])
    {
        assert!((t - expected).abs() < 1e-9);
        assert!((accrual - 0.5).abs() < 1e-12);
    }
}

#[test]
fn synthetic_coupon_is_due_when_maturity_exceeds_one_period_by_one_ulp() {
    let model = MertonModel::new(
        1e9,
        1e-8,
        100.0,
        0.0,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let config = MertonMcConfig::new(model, 0.4, 12)
        .unwrap()
        .steps_per_year(1);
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
        assert!(price.clean_price_pct.is_none());
    }
}

/// Under VALUATIONS-BONDS-09 §5, synthetic-schedule Merton MC omits
/// `clean_price_pct` because it lacks a contractual calendar and settlement
/// accrual basis.
#[test]
fn synthetic_schedule_clean_price_subtracts_accrued() {
    let config = MertonMcConfig::new(test_merton(), 0.40, 12).expect("valid config");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 100,
        seed: 3,
        antithetic: true,
    };
    let stub =
        MertonMcEngine::price(100.0, 0.08, 4.6, 2, &config, &config_run, 0.04).expect("price");
    assert!(stub.clean_price_pct.is_none());
    assert!(stub.dirty_price_pct.is_finite() && stub.dirty_price_pct > 0.0);
    let aligned =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("price");
    assert!(aligned.clean_price_pct.is_none());
    assert!(aligned.dirty_price_pct.is_finite() && aligned.dirty_price_pct > 0.0);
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
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid merton");
    let config = MertonMcConfig::new(merton, 0.40, 12).expect("0.40 recovery should be valid");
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
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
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
        (r1.dirty_price_pct - r2.dirty_price_pct).abs() < 1e-10,
        "Same seed should give same result"
    );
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
fn split_and_stepped_prices_stay_between_cash_and_pik() {
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .effective_spread_bracket(-0.05, 0.50)
        .expect("valid spread bracket");
    let run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    let price = |cfg: &MertonMcConfig| MertonMcEngine::price(100.0, 0.08, 5.0, 2, cfg, &run, 0.04);
    let cash = price(&config).expect("cash price");
    assert!(
        cash.dirty_price_pct > 50.0 && cash.dirty_price_pct < 150.0,
        "Cash clean price should be between 50 and 150 percent of par, got {}",
        cash.dirty_price_pct
    );
    let spread_bp = cash
        .effective_spread_bp
        .expect("missing cash bond effective spread");
    assert!(
        spread_bp > 0.0,
        "Cash effective spread should be positive, got {spread_bp} bp"
    );
    assert!(
        cash.standard_error > 0.001 && cash.standard_error < 10.0,
        "Cash standard error should be between 0.001 and 10 percent of par, got {}",
        cash.standard_error
    );

    let pik = price(
        &config
            .clone()
            .pik_schedule(PikSchedule::Uniform(PikMode::Pik)),
    )
    .expect("PIK price");
    assert!(
        pik.dirty_price_pct > 50.0 && pik.dirty_price_pct < 150.0,
        "PIK clean price should be between 50 and 150 percent of par, got {}",
        pik.dirty_price_pct
    );
    let default_rate = pik.path_statistics.default_rate;
    assert!(
        (0.0..=1.0).contains(&default_rate),
        "PIK default rate should be in [0, 1], got {default_rate}"
    );
    let pik_term = pik
        .path_statistics
        .avg_terminal_notional
        .expect("surviving PIK paths");
    assert!(
        pik_term >= 100.0,
        "PIK should accrete notional, got {pik_term}"
    );
    assert!(
        pik.standard_error > 0.0,
        "PIK standard error should be positive, got {} percent of par",
        pik.standard_error
    );

    let split = price(
        &config
            .clone()
            .pik_schedule(PikSchedule::Uniform(PikMode::Split {
                cash_fraction: rust_decimal::Decimal::new(5, 1),
            })),
    )
    .expect("split price");
    let step = price(&config.pik_schedule(PikSchedule::Stepped(vec![
        (0.0, PikMode::Pik),
        (2.0, PikMode::Cash),
    ])))
    .expect("stepped price");

    let lo = cash.dirty_price_pct.min(pik.dirty_price_pct) - 2.0;
    let hi = cash.dirty_price_pct.max(pik.dirty_price_pct) + 2.0;
    for (schedule, value) in [
        ("50/50 split", split.dirty_price_pct),
        ("stepped PIK to cash", step.dirty_price_pct),
    ] {
        assert!(
            (lo..=hi).contains(&value),
            "{schedule} price {value} outside cash and PIK bounds [{lo}, {hi}]"
        );
    }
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
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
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
        result.dirty_price_pct > 50.0 && result.dirty_price_pct < 150.0,
        "Toggle window price should be reasonable: {}",
        result.dirty_price_pct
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
        let model = MertonModel::new(
            100.0,
            1e-20,
            100.0,
            growth,
            0.0,
            barrier,
            finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        let config = MertonMcConfig::new(model, 0.4, 12)
            .unwrap()
            .steps_per_year(1)
            .barrier_crossing(BarrierCrossing::Discrete)
            .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
        let result = MertonMcEngine::price(100.0, 0.1, 1.0, 1, &config, &run, 0.0).unwrap();
        assert_eq!(result.path_statistics.default_rate, 1.0);
        assert_eq!(result.path_statistics.avg_default_time, Some(expected_time));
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
    let model = MertonModel::new(
        100.0,
        0.2,
        80.0,
        1000.0,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .unwrap();
    let cfg = MertonMcConfig::new(model, 0.4, 12)
        .unwrap()
        .steps_per_year(1);
    assert!(MertonMcEngine::price(100.0, 0.1, 1.0, 1, &cfg, &run, 0.0).is_err());
    let cfg = MertonMcConfig::new(test_merton(), 0.4, 12)
        .unwrap()
        .steps_per_year(0);
    assert!(MertonMcEngine::price(100.0, 0.1, 1.0, 1, &cfg, &run, 0.0).is_err());
}

#[test]
fn active_toggle_requires_a_rule_and_its_selected_inputs() {
    let config = MertonMcConfig::new(test_merton(), 0.4, 12)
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
    let same_seed = |stream| {
        let rule = ToggleExerciseModel::equity_comparison(
            finstack_quant_models::credit::EquityComparisonParams {
                seed: run.seed,
                stream,
                paths: 2,
                steps: 1,
                work_budget: 2,
                horizon: 1.0,
                asset_vol: 0.2,
                risk_free_rate: 0.04,
            },
        )
        .expect("comparison");
        price(&config.clone().toggle_model(rule))
    };
    // The first published SplitMix64 output for seed 0 is the stream of outer
    // path 0. The one coupon and two legs of this bond use two decision
    // streams per path, so the stream just below it also reaches it.
    const OUTER_PATH_0: u64 = 16_294_208_416_658_607_535;
    for stream in [OUTER_PATH_0, OUTER_PATH_0 - 1] {
        let error = same_seed(stream).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("overlaps an outer Merton stream")
        );
    }
    assert!(same_seed(0).is_ok());
}

fn solvent_toggle_config(rule: ToggleExerciseModel) -> MertonMcConfig {
    MertonMcConfig::new(
        MertonModel::new(
            1000.0,
            0.01,
            1.0,
            0.0,
            0.0,
            finstack_quant_models::credit::MertonBarrierType::Terminal,
            finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
        )
        .expect("solvent"),
        0.4,
        12,
    )
    .expect("model")
    .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
        cash_rate: 0.08,
        pik_rate: 0.03,
    }))
    .toggle_model(rule)
}

fn price_solvent_toggle(config: &MertonMcConfig, num_paths: usize) -> MertonMcResult {
    let run = MertonMcRun {
        capture: None,
        num_paths,
        seed: 42,
        antithetic: true,
    };
    MertonMcEngine::price(100.0, 0.04, 1.0, 1, config, &run, 0.0).expect("toggle price")
}

#[test]
fn hazard_toggle_elects_cash_or_pik_from_mapped_intensity() {
    let rule = ToggleExerciseModel::threshold(
        CreditStateVariable::HazardRate,
        0.01,
        ThresholdDirection::Above,
    )
    .expect("hazard threshold");
    let config = solvent_toggle_config(rule);

    // Debt of 100 against assets near 1,000 gives about 10% leverage.
    // The same 1% base intensity maps to about 0.5% or 2% at that leverage.
    for (base_leverage, pik_fraction, redemption, price) in
        [(0.20, 0.0, 100.0, 108.0), (0.05, 1.0, 103.0, 103.0)]
    {
        let hazard = EndogenousHazardSpec::power_law(0.01, base_leverage, 1.0).expect("hazard");
        let result = price_solvent_toggle(&config.clone().endogenous_hazard(hazard), 2);
        assert_eq!(
            result.average_pik_fraction, pik_fraction,
            "base leverage {base_leverage}"
        );
        assert_eq!(
            result.path_statistics.avg_terminal_notional,
            Some(redemption)
        );
        assert!((result.dirty_price_pct - price).abs() < 1e-10);
    }
}

#[test]
fn hazard_toggle_uses_uncapped_intensity_and_propagates_unrepresentable_maps() {
    let rule = ToggleExerciseModel::threshold(
        CreditStateVariable::HazardRate,
        1e7,
        ThresholdDirection::Above,
    )
    .expect("hazard threshold");
    let config = solvent_toggle_config(rule);
    let high = EndogenousHazardSpec::tabular(vec![0.0], vec![1e8]).expect("constant intensity");
    let result = price_solvent_toggle(&config.clone().endogenous_hazard(high), 2);
    assert_eq!(result.average_pik_fraction, 1.0);

    let overflowing = EndogenousHazardSpec::exponential(0.03, 0.01, 1e6).expect("map");
    let config = config.endogenous_hazard(overflowing);
    let run = MertonMcRun {
        capture: None,
        num_paths: 2,
        seed: 42,
        antithetic: true,
    };
    let err = MertonMcEngine::price(100.0, 0.04, 1.0, 1, &config, &run, 0.0)
        .expect_err("unrepresentable hazard must reject the evaluation");
    assert!(err.to_string().contains("scaled exponential"));
}

#[test]
fn toggle_uses_the_same_distinct_rates_for_election_payment_and_benchmark() {
    let rule = ToggleExerciseModel::equity_comparison(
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
    .expect("comparison");
    let config = solvent_toggle_config(rule)
        .benchmark_pik_schedule(PikSchedule::Uniform(PikMode::Cash))
        .expect("benchmark");
    let result = price_solvent_toggle(&config, 2);
    assert_eq!(result.average_pik_fraction, 1.0);
    assert!((result.dirty_price_pct - 103.0).abs() < 1e-10);
    assert!((result.expected_loss.expect("loss") - 0.046296296296296294).abs() < 1e-12);
}

#[test]
fn logistic_half_probability_reflects_every_antithetic_election() {
    let rule = ToggleExerciseModel::stochastic(CreditStateVariable::Leverage, 0.0, 0.0)
        .expect("half probability");
    let result = price_solvent_toggle(&solvent_toggle_config(rule), 7);
    assert_eq!(result.average_pik_fraction, 0.5);
    assert!((result.dirty_price_pct - 105.5).abs() < 1e-10);
}

#[test]
fn default_pik_schedule_is_cash() {
    let config =
        MertonMcConfig::new(test_merton(), 0.40, 12).expect("0.40 recovery should be valid");
    assert!(
        matches!(config.pik_schedule, PikSchedule::Uniform(PikMode::Cash)),
        "Default pik_schedule should be Uniform(Cash)"
    );
    assert_eq!(
        config.barrier_crossing,
        BarrierCrossing::BrownianBridge,
        "First-passage default should use a Brownian bridge"
    );
}

// Brownian-bridge crossing tests

#[test]
fn brownian_bridge_increases_default_rate() {
    let config_discrete = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .barrier_crossing(BarrierCrossing::Discrete);
    let config_discrete_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_bridge = MertonMcConfig::new(test_merton(), 0.40, 12)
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
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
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
        (r1.dirty_price_pct - r2.dirty_price_pct).abs() < 1e-10,
        "Same seed + bridge should give same result"
    );
}

#[test]
fn terminal_barrier_only_defaults_at_maturity() {
    let merton_terminal = MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        finstack_quant_models::credit::MertonBarrierType::Terminal,
        finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
    )
    .expect("valid");
    let config =
        MertonMcConfig::new(merton_terminal, 0.40, 12).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 2500,
        seed: 42,
        antithetic: true,
    };
    assert_eq!(config.barrier_crossing, BarrierCrossing::Discrete);

    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    // Terminal lognormal default probability is 9.3718%. A 3 percentage
    // point band exceeds four standard errors for 2,500 independent pairs.
    let stats = result.path_statistics;
    assert!(
        (stats.default_rate - 0.093_718_059_844_81).abs() < 0.03,
        "terminal default rate {}",
        stats.default_rate
    );
    let avg_dt = stats.avg_default_time.expect("terminal defaults");
    assert!(
        (avg_dt - 5.0).abs() < 1e-12,
        "terminal default time {avg_dt}"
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
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::JumpDiffusion {
            jump_intensity: 0.5,
            jump_mean: -0.05,
            jump_vol: 0.10,
            omitted_mass_budget: 1e-16,
            max_terms: 1_000_000,
        },
    )
    .expect("valid");
    let config = MertonMcConfig::new(merton_jd, 0.40, 12).expect("0.40 recovery should be valid");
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
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: rust_decimal::Decimal::new(12, 1),
        }));
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 50,
        seed: 42,
        antithetic: true,
    };
    let result = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04);
    assert!(result.is_err(), "Split fraction > 1 should be rejected");
}

#[test]
fn negative_split_fractions_rejected() {
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: rust_decimal::Decimal::new(-1, 1),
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
        "Negative split fraction should be rejected"
    );
}

#[test]
fn unsorted_stepped_schedule_rejected() {
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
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

    let dup = MertonMcConfig::new(test_merton(), 0.40, 12)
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
    let config =
        MertonMcConfig::new(test_merton(), 0.40, 12).expect("0.40 recovery should be valid");
    let price = |num_paths| {
        let run = MertonMcRun {
            capture: None,
            num_paths,
            seed: 42,
            antithetic: true,
        };
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &run, 0.04)
    };

    for num_paths in [0, 1] {
        let err = price(num_paths).expect_err("a variance estimate needs two independent paths");
        assert!(
            matches!(&err, finstack_quant_core::Error::Validation(message) if message.contains("mc_paths >= 2")),
            "Unexpected error for {num_paths} paths: {err}"
        );
    }
    let result = price(2).expect("two independent estimators should be sufficient");
    assert!(result.dirty_price_pct.is_finite());
    assert!(result.standard_error.is_finite());
}

/// Pair averages must reduce the error for this negatively correlated fixture.
/// The matched barrier test above separately pins zero error despite positive
/// physical leg dispersion.
#[test]
fn antithetic_se_uses_pair_averages() {
    let config =
        MertonMcConfig::new(test_merton(), 0.40, 12).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 7,
        antithetic: true,
    };
    let result =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");

    // Independent NumPy PCG64 / Box-Muller replay on SplitMix64-mixed
    // streams with reflected normals and GBM bridge defaults. The price and its sampling error are
    // percentage points of par for 5,000 independent pair averages.
    assert_eq!(result.num_paths, 5_000);
    assert_eq!(result.num_simulated_paths, 10_000);
    assert!((result.path_statistics.default_rate - 0.195).abs() < 1e-14);
    assert!((result.dirty_price_pct - 105.651_031_417_091_59).abs() < 1e-10);
    assert!((result.standard_error - 0.216_340_454_919_640_43).abs() < 1e-12);
}

// Semiannual discount factors for continuously compounded zero rates
// declining from 4.9% to 4.0% over the ten coupon dates.
fn steep_cashflow_dfs() -> Vec<(f64, f64)> {
    vec![
        (0.5, 0.9757976889184073),
        (1.0, 0.9531337870775047),
        (1.5, 0.9319277395258003),
        (2.0, 0.9121051495450904),
        (2.5, 0.8935973471085157),
        (3.0, 0.8763409950793732),
        (3.5, 0.8602777300074131),
        (4.0, 0.8453538346846587),
        (4.5, 0.8315199398994041),
        (5.0, 0.8187307530779818),
    ]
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
        0.0,
        MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        },
        AssetDynamics::GeometricBrownian,
    )
    .expect("valid merton");
    let steep_dfs = steep_cashflow_dfs();
    let config = MertonMcConfig::new(merton, 0.40, 12)
        .expect("0.40 recovery should be valid")
        .cashflow_dfs(steep_dfs)
        .effective_spread_bracket(-0.05, 0.50)
        .expect("valid spread bracket");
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
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Split {
            cash_fraction: rust_decimal::Decimal::new(3, 1),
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
        MertonMcConfig::new(test_merton(), 0.40, 12).expect("0.40 recovery should be valid");
    let flat_config_run = MertonMcRun {
        capture: None,
        num_paths: 1000,
        seed: 42,
        antithetic: true,
    };
    let flat = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &flat_config, &flat_config_run, 0.04)
        .expect("ok");

    // Build steeper curve DFs (higher short rates, lower long rates)
    let steep_dfs = steep_cashflow_dfs();
    let ts_config = MertonMcConfig::new(test_merton(), 0.40, 12)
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
        (flat.dirty_price_pct - ts.dirty_price_pct).abs() > 0.01,
        "Term-structure DFs should produce a different price: flat={}, ts={}",
        flat.dirty_price_pct,
        ts.dirty_price_pct
    );
}

#[test]
fn antithetic_bridge_uses_complementary_uniform() {
    let config = MertonMcConfig::new(test_merton(), 0.40, 12)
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

    // An independent NumPy PCG64/reflected Box–Muller calculation on
    // SplitMix64-mixed streams evolves log(V/B), counts the first default
    // month, then discounts each month's recovery and surviving coupons.
    // Using 1-u on the mirror leg gives 1,940 defaults. Reusing u gives 1,946
    // and a price of 105.73372644902.
    let expected_default_rate = 0.194;
    let expected_price = 105.778_194_148_088_22;
    assert_eq!(result.path_statistics.default_rate, expected_default_rate);
    assert!(
        (result.dirty_price_pct - expected_price).abs() < 5e-10,
        "expected complementary-uniform price {expected_price}, got {}",
        result.dirty_price_pct
    );

    let replay =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("ok");
    assert_eq!(
        result.dirty_price_pct.to_bits(),
        replay.dirty_price_pct.to_bits()
    );
}

#[test]
fn merton_mc_config_roundtrips_via_bond_json() {
    use crate::bond::Bond;
    // Ensures MertonMcConfig round-trips directly on Bond alongside ModelConfig sampling settings.
    let cfg = MertonMcConfig::new(test_merton(), 0.40, 12)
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
        MertonMcConfig::new(test_merton(), 0.40, 12).expect("0.40 recovery should be valid"),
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
    let spec = MertonMcCalibrationSpec {
        target: crate::BondQuoteInput::ZSpread(0.0),
        parameter: crate::CalibrationParameter::DebtBarrier,
        low_paths: 2_000,
        max_iterations: 40,
        tolerance_pv: 1e-4,
        bracket: None,
        seed: None,
    };
    let mut json = serde_json::to_value(spec).expect("ser");
    let obj = json.as_object_mut().expect("spec object");
    let value = obj.remove("max_iterations").expect("canonical key present");
    obj.insert("max_iter".to_string(), value);
    let err = serde_json::from_value::<MertonMcCalibrationSpec>(json)
        .expect_err("retired max_iter key must be rejected");
    assert!(err.to_string().contains("max_iter"), "{err}");
}

#[test]
fn workspace_bytes_is_independent_of_host_thread_count() {
    let n_base = 1000_usize;
    let outcome_size = 80_usize;
    let leg_count = 2000_usize;
    let shared = 500_usize;
    let per_worker = 10_000_usize;
    let expected = n_base as u128 * outcome_size as u128
        + (leg_count as u128 + shared as u128 + MAX_LOGICAL_WORKERS as u128 * per_worker as u128)
            * size_of::<f64>() as u128;
    assert_eq!(
        workspace_bytes(n_base, outcome_size, leg_count, shared, per_worker),
        expected
    );

    let small_n = 4_usize;
    let expected_small = small_n as u128 * outcome_size as u128
        + (small_n as u128 + shared as u128 + small_n as u128 * per_worker as u128)
            * size_of::<f64>() as u128;
    assert_eq!(
        workspace_bytes(small_n, outcome_size, small_n, shared, per_worker),
        expected_small
    );
}

#[test]
fn solve_effective_spread_converges_and_rejects_invalid_or_unbracketable_targets() {
    let terms = MertonBondTerms {
        notional: 100.0,
        maturity_years: 5.0,
        settlement_clean_accrued: None,
        coupons: Vec::new(),
        calendar: None,
        quote_compounding: Compounding::Continuous,
    };
    // Single 5Y zero-coupon payment of 100 with flat df=1.0:
    // target_pv = 100 * exp(-0.15 * 5) = 47.23665527410147 corresponds to exactly 1500 bp.
    let single = Benchmark {
        payments: vec![(5.0, 1.0, 100.0)],
        pv: 100.0,
    };
    let spread = MertonMcEngine::solve_effective_spread(
        &terms,
        47.236_655_274_101_47,
        &single,
        (-0.50, 2.0),
    )
    .expect("distressed continuous zero-coupon spread must converge");
    assert!((spread - 1_500.0).abs() < 1e-6, "got {spread} bp");

    // Non-finite target must fail instead of returning Ok(NaN).
    assert!(
        MertonMcEngine::solve_effective_spread(&terms, f64::NAN, &single, (-0.50, 2.0)).is_err()
    );

    // Target strictly below a t=0 payment cannot be reached by any finite spread.
    let unbracketable = Benchmark {
        payments: vec![(0.0, 1.0, 50.0), (5.0, 1.0, 50.0)],
        pv: 100.0,
    };
    assert!(
        MertonMcEngine::solve_effective_spread(&terms, 40.0, &unbracketable, (-0.50, 2.0)).is_err()
    );

    // Negative effective spread (target_pv > rf_pv):
    // target_pv = 100 * exp(+0.05 * 5) = 128.40254166877415 -> exactly -500 bp.
    let neg_spread = MertonMcEngine::solve_effective_spread(
        &terms,
        128.402_541_668_774_15,
        &single,
        (-0.50, 2.0),
    )
    .expect("signed negative effective spread must converge");
    assert!(
        (neg_spread + 500.0).abs() < 1e-6,
        "expected -500 bp, got {neg_spread} bp"
    );
}

#[test]
fn merton_mc_and_calibration_reject_custom_cashflows() {
    use crate::bond::pricing::merton_mc::calibration::calibrate_parameter_to_market;
    use finstack_quant_cashflows::builder::{
        CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Rate;
    use time::Month;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let maturity = Date::from_calendar_date(2027, Month::January, 1).expect("date");
    let mut bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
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
            crate::bond::Bond::builder()
                .id("MERTON-CUSTOM-CF".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("bond");
    bond.cashflow_spec = crate::bond::CashflowSpec::custom(
        CashFlowSchedule::from_flows(
            Vec::new(),
            None,
            CashFlowMeta::new(CashflowRepresentation::NoResidual),
        )
        .expect("empty custom schedule"),
    );
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (2.0, 0.92)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert");
    let model = MertonModel::new(
        150.0,
        0.25,
        100.0,
        0.03,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("model");
    let cfg = MertonMcConfig::new(model, 0.4, 12).expect("cfg");
    let run = MertonMcRun {
        capture: None,
        num_paths: 16,
        seed: 7,
        antithetic: false,
    };
    let err = bond
        .price_merton_mc_with_run(&cfg, &run, 0.03, as_of)
        .expect_err("custom_cashflows must be rejected by Merton MC");
    assert!(
        err.to_string().to_lowercase().contains("custom"),
        "unexpected error: {err}"
    );
    let spec = MertonMcCalibrationSpec {
        target: crate::BondQuoteInput::ZSpread(0.0),
        parameter: crate::CalibrationParameter::DebtBarrier,
        low_paths: 2_000,
        max_iterations: 40,
        tolerance_pv: 1e-4,
        bracket: None,
        seed: None,
    };
    let cal_err = calibrate_parameter_to_market(&bond, &market, as_of, 0.03, &cfg, &spec)
        .expect_err("custom_cashflows must be rejected by Merton calibration");
    assert!(
        cal_err.to_string().to_lowercase().contains("custom"),
        "unexpected error: {cal_err}"
    );
}

#[test]
fn merton_calibration_validates_explicit_controls_disjoint_seed_and_pik_history() {
    use crate::bond::Bond;
    use crate::bond::pricing::merton_mc::calibration::calibrate_parameter_to_market;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use time::Month;

    let as_of = Date::from_calendar_date(2026, Month::January, 15).expect("date");
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("date");
    let maturity = Date::from_calendar_date(2028, Month::January, 15).expect("date");
    let bond = Bond::zero_coupon(
        "MERTON-CAL-VALID",
        Money::from((100_i64, Currency::USD)),
        as_of,
        maturity,
        finstack_quant_core::math::Compounding::Continuous,
        "USD-OIS",
    )
    .expect("bond");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat(
                "USD-OIS",
                as_of,
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("curve"),
        )
        .expect("insert");
    let model = MertonModel::new(
        150.0,
        0.25,
        100.0,
        0.04,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("model");
    let cfg = MertonMcConfig::new(model, 0.4, 12).expect("cfg");
    let mut bond = bond;
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(200);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("merton_cal_valid".to_string());
    let full_run = MertonMcRun::resolve(&bond.id, &bond.instrument_pricing_overrides.model_config)
        .expect("full run");

    let valid = MertonMcCalibrationSpec {
        target: crate::BondQuoteInput::DirtyPriceCurrency(85.0),
        parameter: crate::CalibrationParameter::DebtBarrier,
        low_paths: 100,
        max_iterations: 10,
        tolerance_pv: 0.01,
        bracket: Some((50.0, 140.0)),
        seed: Some(full_run.seed.wrapping_add(1)),
    };

    // Seasoned PIK bond with historical PIK coupon on/before as_of must be rejected
    // rather than rewriting capitalized history via make_cash_pay().
    let mut pik_spec = crate::bond::CashflowSpec::fixed(
        0.06,
        finstack_quant_core::dates::Tenor::semi_annual(),
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("fixed");
    if let crate::bond::CashflowSpec::Fixed(ref mut inner) = pik_spec {
        inner.coupon_type = finstack_quant_cashflows::builder::CouponType::Pik;
    }
    let pik_bond = Bond::builder()
        .id("MERTON-CAL-PIK-HIST".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(pik_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::Continuous)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("pik bond");
    let err = calibrate_parameter_to_market(&pik_bond, &market, as_of, 0.04, &cfg, &valid)
        .expect_err("seasoned PIK history must not be rewritten");
    assert!(
        err.to_string().contains("historical PIK"),
        "unexpected error: {err}"
    );

    for (label, bad) in [
        (
            "missing bracket",
            MertonMcCalibrationSpec {
                bracket: None,
                ..valid.clone()
            },
        ),
        (
            "low_paths < 2",
            MertonMcCalibrationSpec {
                low_paths: 1,
                ..valid.clone()
            },
        ),
        (
            "max_iterations == 0",
            MertonMcCalibrationSpec {
                max_iterations: 0,
                ..valid.clone()
            },
        ),
        (
            "tolerance_pv <= 0",
            MertonMcCalibrationSpec {
                tolerance_pv: 0.0,
                ..valid.clone()
            },
        ),
        (
            "seed collides with full pricing seed",
            MertonMcCalibrationSpec {
                seed: Some(full_run.seed),
                ..valid
            },
        ),
    ] {
        assert!(
            calibrate_parameter_to_market(&bond, &market, as_of, 0.04, &cfg, &bad).is_err(),
            "{label} must be rejected"
        );
    }
}
