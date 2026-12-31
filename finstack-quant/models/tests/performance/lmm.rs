//! CCM-I5 LMM gates against independent NumPy covariance-matrix calculations.
//!
//! The offline reference panel uses the strictly upper triangle of the
//! loading Gram matrix under the terminal measure (Andersen & Piterbarg,
//! Interest Rate Modeling, vol. II, chapters 15-16). Innovations use a
//! separate Random123 Philox4x32-10 implementation checked against the
//! published zero-key vector, followed by Box-Muller on 52-bit midpoints.
//! Arrays retain the forward ordering in the corresponding case. Each
//! stream has a primary and an antithetic leg, in that order.

use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::closed_form::black_shifted_price;
use finstack_quant_models::monte_carlo::{
    discretization::lmm_predictor_corrector::LmmPredictorCorrector,
    process::lmm::{LmmParams, LmmProcess},
    simulate::{
        PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
    },
    traits::{Discretization, PathState, StochasticProcess},
};
use finstack_quant_models::types::OptionType;
use serde::Deserialize;
use serde_json::{Value, json};

const SEEDS: [u64; 3] = [7, 42, 20_261_107];
const PATH_STREAMS: usize = 64;
// Absolute binary64 roundoff budget below the smallest prior path budget
// (1.1e-15) even for the 32-step scenario.
const PATH_TOL: f64 = 1e-15;
const CASES: &str = include_str!("../fixtures/lmm_cases.json");
const DRIFTS: &str = include_str!("../fixtures/lmm_drift.json");
const INNOVATIONS: &str = include_str!("../fixtures/lmm_innovations.json");
const PATHS: [&str; 2] = [
    include_str!("../fixtures/lmm_paths.json"),
    include_str!("../fixtures/lmm_paths_remaining.json"),
];
const FIXINGS: &str = include_str!("../fixtures/lmm_fixings.json");

#[derive(Deserialize)]
struct Case {
    id: String,
    params: LmmParams,
    times: Vec<f64>,
    frozen: Vec<usize>,
}

#[derive(Deserialize)]
struct Drift {
    case: usize,
    times: Vec<f64>,
    state: Vec<f64>,
    drift: Vec<f64>,
}

#[derive(Deserialize)]
struct PathPanel {
    case: usize,
    seed: u64,
    first_pair: [Vec<Vec<f64>>; 2],
    means: Vec<Vec<f64>>,
    variance: Vec<Vec<f64>>,
    terminal: Vec<[f64; 2]>,
}

fn cases() -> [Case; 15] {
    serde_json::from_str(CASES).expect("LMM scenarios")
}

fn simulate(case: &Case, seed: u64, num_paths: usize, antithetic: bool) -> PathSummary {
    let paths = simulate_paths(&PathSimulationSpec {
        process: ProcessSpec::Lmm(case.params.clone()),
        scheme: SchemeSpec::LmmPredictorCorrector,
        initial_state: vec![],
        time_grid: TimeGridSpec::Times {
            times: case.times.clone(),
        },
        num_paths,
        seed,
        antithetic,
        use_parallel: false,
    })
    .unwrap();
    paths.validate().unwrap();
    assert_eq!(paths.times, case.times);
    assert_eq!(paths.dim, case.params.num_forwards);
    paths
}

// Export fingerprints are diagnostics only. The checks use independent values.
// Explicitly named, deterministic non-cryptographic fingerprints. The campaign
// archives source files and their cryptographic hashes separately.
struct Fingerprint(u64);

impl Fingerprint {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }

    fn values(&mut self, values: &[f64]) {
        for value in values {
            self.bytes(&value.to_bits().to_le_bytes());
        }
    }

    fn finish(&self) -> String {
        format!("fnv1a64:{:016x}", self.0)
    }
}

fn json_fingerprint(value: &impl serde::Serialize) -> String {
    let mut hash = Fingerprint::new();
    hash.bytes(&serde_json::to_vec(value).expect("serialize finite numerical fixture"));
    hash.finish()
}
struct Errors {
    count: u64,
    squared: f64,
    max_abs: f64,
    max_bound_fraction: f64,
    worst: Value,
    reference_values: Fingerprint,
    candidate_values: Fingerprint,
}

impl Errors {
    fn new() -> Self {
        Self {
            count: 0,
            squared: 0.0,
            max_abs: 0.0,
            max_bound_fraction: 0.0,
            worst: Value::Null,
            reference_values: Fingerprint::new(),
            candidate_values: Fingerprint::new(),
        }
    }

    fn observe(&mut self, actual: f64, expected: f64, bound: f64, location: Value) {
        assert!(actual.is_finite() && expected.is_finite() && bound.is_finite() && bound > 0.0);
        let error = (actual - expected).abs();
        assert!(
            error <= bound,
            "LMM error {error} exceeds {bound} at {location}"
        );
        let fraction = error / bound;
        if self.count == 0 || fraction > self.max_bound_fraction {
            self.worst = json!({"location": location, "actual": actual, "reference": expected, "bound": bound});
        }
        self.count += 1;
        self.squared += error * error;
        self.max_abs = self.max_abs.max(error);
        self.max_bound_fraction = self.max_bound_fraction.max(fraction);
        self.reference_values.values(&[expected]);
        self.candidate_values.values(&[actual]);
    }

    fn record(&self) -> Value {
        json!({
            "components": self.count,
            "max_absolute_error": self.max_abs,
            "rms_error": (self.squared / self.count.max(1) as f64).sqrt(),
            "max_bound_fraction": self.max_bound_fraction,
            "worst": self.worst,
            "reference_values_fingerprint": self.reference_values.finish(),
            "candidate_values_fingerprint": self.candidate_values.finish(),
        })
    }
}

fn scalar_panel(cases: &[Case]) -> Value {
    let rows: Vec<Drift> = serde_json::from_str(DRIFTS).unwrap();
    let mut errors = Errors::new();
    let mut probes = Vec::new();
    let mut count = 0;
    let mut boundary_rejections = 0;
    for row in rows {
        let case = &cases[row.case];
        case.params.validate().unwrap();
        let process = LmmProcess::new(case.params.clone()).expect("valid LMM");
        assert_eq!(row.state.len(), case.params.num_forwards);
        assert_eq!(row.drift.len(), case.params.num_forwards);
        for t in row.times {
            count += 1;
            // Each historical pole probe is outside displaced support.
            // The checked transition must reject the supplied state before
            // evaluating the drift or updating another coordinate.
            if case.id == "probe" {
                let mut state = row.state.clone();
                assert!(
                    LmmPredictorCorrector::new()
                        .step(&process, t, 0.25, &mut state, &[0., 0.], &mut [0.; 12])
                        .is_err()
                );
                assert_eq!(state, row.state);
                probes.push(json!({"state_bits":row.state[2].to_bits(),"rejected":true}));
                continue;
            }
            let mut actual = vec![f64::NAN; case.params.num_forwards];
            // The panel includes a literal -50bp boundary for each
            // 50bp-shift scenario. It is inadmissible even on a frozen row.
            if row.state.contains(&-0.005) {
                assert!(process.drift(t, &row.state, &mut actual).is_err());
                boundary_rejections += 1;
                continue;
            }
            process
                .drift(t, &row.state, &mut actual)
                .expect("valid drift");
            for (i, (&observed, &expected)) in actual.iter().zip(&row.drift).enumerate() {
                // 1e-14 relative plus the original 1e-18 absolute floor.
                // This is stricter than 512 eps on an absolute contribution
                // sum, including the near-pole and cancellation probes.
                let bound = 1e-18 + 1e-14 * expected.abs();
                errors.observe(
                    observed,
                    expected,
                    bound,
                    json!({"case":case.id,"time":t,"forward":i}),
                );
                if expected == 0.0 {
                    assert_eq!(observed, 0.0);
                }
            }
        }
    }
    // Eight scenarios, five states and twelve times, three matrix controls
    // and four independently enumerated points around the denominator pole.
    assert_eq!(count, 487);
    assert_eq!(boundary_rejections, 96);
    assert_eq!(probes.len(), 4);
    json!({"errors":errors.record(),"denominator_probes":probes})
}

fn compare_paths(case: &Case, panel: &PathPanel, shocks: &[Vec<f64>]) -> Value {
    let paths = simulate(case, panel.seed, PATH_STREAMS, true);
    let [legs, times, n] = paths.validate().unwrap();
    assert_eq!(legs, 128);
    assert_eq!(panel.terminal.len(), legs);
    assert_eq!(shocks.len(), legs);
    assert_eq!(case.frozen.len(), times - 1);
    let process = LmmProcess::new(case.params.clone()).expect("valid LMM");
    let disc = LmmPredictorCorrector::new();
    let grid = TimeGrid::from_times(case.times.clone()).unwrap();
    process.validate_time_grid(&grid).unwrap();
    let mut moments = vec![OnlineStats::new(); times * n];
    let mut errors = Errors::new();
    let mut hash = Fingerprint::new();
    for (leg, (path, inputs)) in paths.values.chunks_exact(times * n).zip(shocks).enumerate() {
        hash.values(path);
        let mut state = case.params.initial_forwards.clone();
        let mut work = vec![0.0; disc.work_size(&process)];
        let mut drift = vec![0.0; n];
        assert_eq!(&path[..n], state.as_slice());
        // Every point enters a production statistics accumulator, checked
        // against the full independent sample at every time and forward.
        for (stats, &value) in moments.iter_mut().zip(path) {
            stats.update(value).unwrap();
        }
        // Independent full paths for the first pair, including initial states.
        if leg < 2 {
            assert_eq!(panel.first_pair[leg].len(), times);
            for (i, expected) in panel.first_pair[leg].iter().enumerate() {
                assert_eq!(expected.len(), n);
                for (j, &value) in expected.iter().enumerate() {
                    errors.observe(
                        path[i * n + j],
                        value,
                        PATH_TOL,
                        json!({"leg":leg,"step":i,"forward":j}),
                    );
                }
            }
        }
        let mut innovations = inputs.chunks_exact(case.params.num_factors);
        for (step, &frozen) in case.frozen.iter().enumerate() {
            let t = grid.get_time(step).unwrap();
            let z = innovations.next().expect("independent innovation");
            let before = state[..frozen].to_vec();
            disc.step(
                &process,
                t,
                grid.get_dt(step).unwrap(),
                &mut state,
                z,
                &mut work,
            )
            .unwrap();
            let row = &path[(step + 1) * n..(step + 2) * n];
            for (i, (&actual, &direct)) in row.iter().zip(&state).enumerate() {
                assert!(
                    (actual - direct).abs() <= PATH_TOL,
                    "{} leg {leg} interval {step} forward {i}",
                    case.id
                );
                // Displacement 0.005, unit accrual and no near-pole paths.
                assert!(actual > -0.005);
                if i < frozen {
                    assert_eq!(direct.to_bits(), before[i].to_bits());
                    assert_eq!(actual.to_bits(), path[step * n + i].to_bits());
                }
            }
            process.drift(t, row, &mut drift).expect("valid drift");
            assert_eq!(drift[n - 1].to_bits(), 0.0_f64.to_bits());
        }
        // Independent fixing and terminal-forward observations for every leg.
        for (i, expected) in [2, n - 1].into_iter().zip(panel.terminal[leg]) {
            errors.observe(
                path[(times - 1) * n + i],
                expected,
                PATH_TOL,
                json!({"leg":leg,"forward":i}),
            );
        }
    }
    assert_eq!(panel.means.len(), times);
    assert_eq!(panel.variance.len(), times);
    for (i, stats) in moments.chunks_exact(n).enumerate() {
        assert_eq!(panel.means[i].len(), n);
        assert_eq!(panel.variance[i].len(), n);
        for (j, moment) in stats.iter().enumerate() {
            assert!((moment.get_mean().unwrap().unwrap() - panel.means[i][j]).abs() <= PATH_TOL);
            assert!(
                (moment.get_variance().unwrap().unwrap() - panel.variance[i][j]).abs() <= PATH_TOL
            );
        }
    }
    json!({"fixture":case.id,"parameters_fingerprint":json_fingerprint(&case.params),
        "grid_fingerprint":json_fingerprint(&case.times),"seed":panel.seed,"streams":PATH_STREAMS,
        "legs":legs,"components":paths.values.len(),"observed_paths":hash.finish(),"errors":errors.record()})
}

fn path_panel(cases: &[Case]) -> Vec<Value> {
    let innovations: Vec<Vec<f64>> = serde_json::from_str(INNOVATIONS).unwrap();
    assert_eq!(innovations.len(), 384);
    let panels: Vec<PathPanel> = PATHS
        .into_iter()
        .flat_map(|fixture| serde_json::from_str::<Vec<PathPanel>>(fixture).unwrap())
        .collect();
    assert_eq!(panels.len(), 27);
    let mut records = Vec::new();
    for (i, set) in panels.as_chunks::<3>().0.iter().enumerate() {
        for ((panel, seed), draws) in set.iter().zip(SEEDS).zip(innovations.as_chunks::<128>().0) {
            assert_eq!(panel.case, i);
            assert_eq!(panel.seed, seed);
            records.push(compare_paths(&cases[i], panel, draws));
        }
    }
    records
}

// The simulator owns the forward fixing and P(T2,T40). Exercise amounts
// are a separate check of the scalar option contract. The rates product
// owns settlement and payment-measure conversion. Neither the sample
// mean nor the shifted Black quote below is a pathwise caplet valuation.
fn fixing_panel(cases: &[Case]) -> Vec<Value> {
    // QuantLib 1.43 shifted Black, 2y fixing, K=F=3%, displacement 50 bp,
    // loading vector [0.146, 0.05]. Premium is per accrual and notional.
    let premium =
        black_shifted_price(0.03, 0.03, 0.1543243337908834, 2.0, 0.005, OptionType::Call).unwrap();
    assert!((premium - 0.0030413490980477566).abs() < 1e-14);
    let rows: Vec<[f64; 3]> = serde_json::from_str(FIXINGS).unwrap();
    let mut targets = rows.into_iter();
    let mut records = Vec::new();
    // Each independent NumPy row contains a fixing, a terminal numeraire
    // and the undiscounted call amount. Exercise the production unit
    // intrinsic directly on the observed decimal fixing. No volatility,
    // displacement or pricing clock enters the exercise contract.
    for (id, seed, count, mean, stderr) in [
        (2, 7, 2048, 0.0022588112701666246, 9.920413555384265e-5),
        (2, 42, 2048, 0.0021216321656484143, 9.083660707501146e-5),
        (
            2,
            20261107,
            2048,
            0.002123497200976837,
            9.160191312107114e-5,
        ),
        (14, 7, 64, 0.0, 0.0),
    ] {
        let case = &cases[id];
        let paths = simulate(case, seed, count, false);
        let process = LmmProcess::new(case.params.clone()).expect("valid LMM");
        let initial = case
            .params
            .bond_ratio(&case.params.initial_forwards, 0., 0, 40)
            .unwrap();
        assert!((initial - 0.3065568407738063).abs() < 1e-14);
        let mut stats = OnlineStats::new();
        let mut observed = Fingerprint::new();
        assert_eq!(paths.validate().unwrap(), [count, 9, 40]);
        for path in paths.values.as_chunks::<360>().0 {
            let [rate, numeraire, unit] = targets.next().unwrap();
            let mut state = PathState::new(8, 2.0);
            process
                .populate_path_state(&path[320..], &mut state)
                .unwrap();
            let f2 = state.indexed_spot(2).unwrap();
            let discount = case.params.bond_ratio(&path[320..], 2., 2, 40).unwrap();
            assert!((f2 - rate).abs() <= PATH_TOL);
            assert!((discount - numeraire).abs() < 1e-14);
            let cash = OptionType::Call.intrinsic(f2, 0.03);
            assert!((cash - unit).abs() <= PATH_TOL);
            stats.update(cash).unwrap();
            observed.values(&[f2, discount, cash]);
        }
        let actual = stats.get_mean().unwrap().unwrap();
        let se = stats.get_stderr().unwrap().unwrap();
        assert!((actual - mean).abs() <= PATH_TOL);
        assert!((se - stderr).abs() <= PATH_TOL);
        if id == 14 {
            assert_eq!((actual, se), (0.0, 0.0));
        }
        records.push(json!({"seed":seed,"streams":count,"scenario":case.id,"components":observed.finish(),"unit_mean":actual,"unit_stderr":se}));
    }
    assert!(targets.next().is_none());
    records
}

fn assert_validation(result: Result<()>) {
    assert!(matches!(result, Err(Error::Validation(_))));
}

fn validation_panel(cases: &[Case]) {
    let base = cases[12].params.clone();
    for factors in [1, 4] {
        let mut invalid = base.clone();
        invalid.num_factors = factors;
        assert_validation(invalid.validate());
    }
    let mut invalid = base.clone();
    invalid.initial_forwards[1] = f64::NAN;
    assert_validation(invalid.validate());
    invalid = base.clone();
    invalid.initial_forwards[1] = -0.005;
    assert_validation(invalid.validate());
    invalid = base.clone();
    invalid.vol_values[0].pop();
    assert_validation(invalid.validate());
    invalid = base.clone();
    invalid.vol_values[0][1][0] = f64::INFINITY;
    assert_validation(invalid.validate());
    let process = LmmProcess::new(base.clone()).expect("valid LMM");
    let missing_fixing = TimeGrid::from_times(vec![0.0, 0.5, 1.5, 2.0]).expect("valid time grid");
    assert_validation(process.validate_time_grid(&missing_fixing));
    let knot = cases[13].params.clone();
    let knot_process = LmmProcess::new(knot.clone()).expect("valid LMM");
    let missing_vol =
        TimeGrid::from_times(vec![0.0, 0.5, 1.0, 1.25, 2.0]).expect("valid time grid");
    assert_validation(knot_process.validate_time_grid(&missing_vol));
    let scheme = LmmPredictorCorrector::new();
    for (params, t, dt) in [(&base, 0.0, 1.25), (&knot, 0.5, 0.5)] {
        let process = LmmProcess::new(params.clone()).expect("valid LMM");
        let mut state = params.initial_forwards.clone();
        let mut work = vec![0.0; scheme.work_size(&process)];
        assert_validation(scheme.step(&process, t, dt, &mut state, &[0.4, -0.2], &mut work));
        assert_eq!(state, params.initial_forwards);
    }
    // At the displaced boundary the full step fails atomically (MC 10).
    let mut state = [0.03, 0.03, -0.005, 0.03];
    let mut work = vec![0.; scheme.work_size(&process)];
    assert_validation(scheme.step(&process, 0., 0.25, &mut state, &[0.4, -0.2], &mut work));
    assert_eq!(state, [0.03, 0.03, -0.005, 0.03]);
}

#[test]
fn lmm_scalar_drift_and_denominator_probes() {
    scalar_panel(&cases());
}

#[test]
fn lmm_validation_and_support() {
    validation_panel(&cases());
}

#[test]
fn lmm_seeded_paths_and_terminal_measure_fixings() {
    let cases = cases();
    let paths = path_panel(&cases);
    let fixings = fixing_panel(&cases);
    if let Some(path) = std::env::var_os("CCM_MODEL_NUMERICS_OUTPUT") {
        let mut source = Fingerprint::new();
        for fixture in [CASES, DRIFTS, INNOVATIONS, PATHS[0], PATHS[1], FIXINGS] {
            source.bytes(fixture.as_bytes());
        }
        let record = json!({
            "schema":"finstack.ccm.lmm_numerics.v2",
            "reference":"NumPy triangular covariance and Random123 Philox4x32-10",
            "reference_source_fingerprint":source.finish(),
            "fingerprint_algorithm":"FNV-1a-64 over declared bytes and little-endian f64 bits",
            "seeds":SEEDS,"path_streams_per_seed":PATH_STREAMS,
            "scalar":scalar_panel(&cases),"paths":paths,"fixings":fixings,
            "bounds":{"drift_abs":1e-18,"drift_rel":1e-14,"path_abs":PATH_TOL},
        });
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("new LMM numerical record");
        serde_json::to_writer_pretty(file, &record).expect("write requested LMM numerical record");
    }
}
