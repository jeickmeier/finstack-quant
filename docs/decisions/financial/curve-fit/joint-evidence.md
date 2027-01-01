# Joint fits across cohorts

[CURVE-FIT-007](07-joint-fits-and-shared-terms.md) assigns one matrix to
the joint fit and one residual scale to each admitted cohort. The
[external controls](../../../../goldens/data/curve_fit/joint_reference.md)
exercise both rules on the 84 measurements of the R `CO2` dataset. They
supplement the original two-cohort synthetic comparison.

## What the public comparisons distinguish

- Four cohorts share one penalized five-knot spline. Their own terms use
  two plant contrasts each. Twelve off-sample values and the five parts
  of the smoother trace distinguish local and shared ownership. The Huber
  comparison adds all four scales and thresholds after one adapting solve.
  The external calculation uses mgcv, R's median absolute deviation and
  a BFGS solve of the frozen score equation. The squared-loss shared trace
  is 4.7414654743. The robust trace is 4.6239340150, with different degrees
  of freedom in every local block.
- Twelve cohorts each have a seven-knot spline, with one shared treatment
  contrast. In this 85-column system treatment is confounded with the
  plant-specific levels. At zero ridge the matrix is singular. With ridge
  `1e-9` its last pivot is positive but below the illustrative `1e-10` gate.
  Both cases must reject all twelve cohorts. At `6e-9` the smallest
  eigenvalue is about `7.14e-11`, but the last pivot is about `1.43e-10`.
  The gate admits all twelve. Further controls at `1e-8` and 1 exercise
  larger pivots. The admitted probes use independent natural interpolation.

The [layout](../../../../finstack-quant/curve_fit/src/index.rs) assigns
shared positions once. The [solver](../../../../finstack-quant/curve_fit/src/solve/system.rs)
sums cohort blocks before factorization and splits the influence trace by
owner. The [loop](../../../../finstack-quant/curve_fit/src/solve/irls.rs)
takes the MAD separately in each block. Tests reach these owners through
`fit`, `predict` and the diagnostics in each host.

The pivot panel characterizes one family of shared-term dependence.
It does not establish a universal eigenvalue cutoff or a production
`min_pivot` setting. In a separate Python observation on 2027-01-01,
`fit` and `publish` on this panel gave the following magnitudes for
the Qn1 nonchilled effect. The exact effect is zero at every positive
ridge because each plant spline already interpolates its own observations.

| Ridge | Absolute error in published effect (µmol/m²/s) |
|---:|---:|
| 6e-9 | 1.81e-6 |
| 1e-8 | 6.72e-7 |
| 1 | 1.55e-14 |

The base level moves in the opposite direction. For the observed
treatment the two errors cancel. Accurate interpolation alone cannot
certify accurate effects in a nearly singular fit. These observations
set no new acceptance threshold. The probe used the `shared_treatment`
inputs and the publication date 2027-01-01 with CPython 3.14.9 on macOS
arm64. The loaded `finstack_quant.abi3.so` was an intermediate development
build of the worktree based on `54cce58c98`, timestamped 2027-01-01
17:06:15 UTC, with SHA-256
`5b7ce48decc7e5af0a39c0bb4d2835a336800cfc861df9192099ce6af902f074`.

The scale control uses equal weights and odd counts.
[Separate controls](scale-evidence.md) address unequal weights and median
ties.

## Cost observations, 2027-01-01

[CURVE-FIT-005](05-penalized-solve-and-identifiability.md) describes the
2026-12-13 trace optimization. Since commit `5600cbdf2a`, the solver
still requests all right-hand sides together but
[`cholesky_solve_many`](../../../../finstack-quant/core/src/math/linalg/cholesky.rs)
solves one column at a time. Each of the `p` solves validates the lower
triangle and traverses both triangles with scaled substitution, including
zero coefficients. This is cubic work in `p` even if most factor entries
are zero. The [core decision](../core-numerics/matrix-factorization.md)
requires checked scaled arithmetic. The earlier timings describe the
earlier implementation.

The [Criterion workload](../../../../finstack-quant/curve_fit/benches/curve_fit_fit.rs)
uses 500 interleaved rows per cohort. Independent fits have eleven
coefficients each. Joint fits share a four-level effect, with a total of
`8 × cohorts + 3` coefficients. The command was
`mise run rust-bench-crate -- finstack-quant-curve_fit curve_fit_fit --filter '^fit_joint_cohorts/'`
in the worktree based on `54cce58c98`, Rust 1.100.1 bench profile, macOS
arm64 on Apple M5 Max. The benchmark and core substitution code were
unchanged from that revision. The executable SHA-256 was
`7d856cf687dffbafcef8473076770570f593bd121bf6107e6e16be03462d1d96`.
The run used 20 samples per case, one second of warmup and a one-second
measurement target which Criterion extended for slow cases.

| Cohorts | Joint coefficients | Independent squared (ms) | Joint squared (ms) | Independent Huber (ms) | Joint Huber (ms) |
|---:|---:|---:|---:|---:|---:|
| 5 | 43 | 1.85 | 4.43 | 4.44 | 7.46 |
| 20 | 163 | 6.36 | 114 | 31.5 | 162 |
| 40 | 323 | 25.7 | 1,540 | 77.0 | 1,449 |

The table gives point estimates on a machine running concurrent builds
under memory pressure. At 40 cohorts the reported intervals for joint
squared loss (1.432–1.657 s) and Huber loss (1.381–1.510 s) overlap.
These wall times establish neither a ranking of the losses nor a
regression ratio against the December run. No latency threshold is
inferred.

A separate [heap profile](../../../../finstack-quant/curve_fit/benches/memory.rs)
ran with `mise run rust-bench-memory -- finstack-quant-curve_fit` on the
same host and branch, with two Cargo build jobs. Its executable SHA-256
was `475af0f5fcbc31dd4ed7a55fada86de029d74bc4196abd6b002876d7b46bb7c8`.
After warmup, dhat measured the 40-cohort joint Huber fit at **9,340,864
peak bytes and 5,277 allocations**. The 20-cohort constrained Huber fit
used 12,696,847 peak bytes and 35,172 allocations. These numbers include
the result but exclude constructing the spec and table. Both measurements
describe intermediate builds of this worktree, with no timing or memory
assertion in the test suite.
