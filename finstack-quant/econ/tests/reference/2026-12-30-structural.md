# Structural macroeconomics and policy · 30 December 2026

The [monetary study](../../../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/monetary_policy.ipynb)
starts from equations. The [other structural examples](../../../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/structural_methods.ipynb)
start from the published inputs. Both run against an installed Python
package. [Contract names](../../../../docs/CONTRACTS.md#structural-models)
map the 25 calls to Rust, Python and the WASM facade. The
[method references](../../../../docs/REFERENCES.md#structural-macroeconomics-and-policy)
and [model register](structural_presets.md) distinguish a check of a
reference economy from replicating a published calibration in Quant.

## What does a binding floor change?

The natural rate follows an AR(1) with coefficient 0.5 and shock loading
0.01. The spending equation has unit sensitivity to the expected real rate.
The Phillips slope is 0.13 and the discount factor is 0.96. The central bank
responds to inflation with coefficient φ, the output gap with coefficient
0.25 and a unit policy innovation with loading 0.0025. Units are quarterly
decimals. See the [original inputs](../data/structural_controls.rs) and
the [separate Julia declaration](../../../../goldens/data/econ/julia/structural_check.jl).

Under a negative unit demand innovation, the following levels are deviations
from the zero steady state. Each row changes one feature of the baseline.

| Experiment | φ | Output gap | Inflation | Policy rate |
| --- | ---: | ---: | ---: | ---: |
| Benchmark | 1.5 | −0.01 | −0.0025 | −0.00625 |
| Stronger response | 2 | −0.008888888888889 | −0.002222222222222 | −0.006666666666667 |
| Floor at −0.005 | 1.5 | −0.01125 | −0.0026625 | −0.005 |

Only the first date binds. Under the floor the impact gap is 0.125 percentage
points more negative. From the second date the paths coincide with the
benchmark. A separate [projection](counterfactual.md) allows only a single
policy surprise. That instrument cannot undo future demand innovations
or implement a change in the entire reaction function.

The [household exercise](household.md) compares the same two paths as
real deposit shocks with one-for-one pass-through. This holds the earnings
process fixed. The [bank economy](hank.md) instead re-solves for loans,
deposits, consumption and goods clearing after a monetary shock and loan
loss. Compare its two rules within that calibration. Subtracting its levels
from the representative-agent deviations would mix units, shocks and models.

## Independent likelihood and estimate

Measure the natural rate and policy rate with independent standard errors
of 0.001. The three readings below use a **positive** demand impulse. The
stationary Gaussian likelihood integrates over both shocks. The observation
rank for the one unknown parameter is one. Substitution in the spending
and pricing equations gives a policy-rate loading b on the natural rate
and a loading r on the independent policy innovation. This offline R 4.6.1
calculation constructs the entire six-dimensional density in series order.

```r
L <- function(phi) {
  t <- 1:3
  C <- .0001 * .5^abs(outer(t,t,"-")) / .75
  b <- (.25*phi+.25) / (.625+.25*phi)
  r <- .0025 / (1.25+.13*phi)
  V <- kronecker(tcrossprod(c(1,b)),C) +
       diag(c(rep(.000001,3),rep(.000001+r^2,3)))
  y <- c(.01,.005,.0025,.00625,.003125,.0015625)
  -.5*(6*log(2*pi)+log(det(V))+sum(y*solve(V,y)))
}
L(1.5)
optimize(L,c(1.05,3),maximum=TRUE,tol=1e-12)
```

The benchmark log likelihood is 26.277231963729104. Brent search gives
φ = 2.312095222330813 and log likelihood 26.33122470617059. The fixed
controls allow 1e−10 on the direct likelihood, 1e−8 at the maximum and
1e−4 on the optimizer location because the objective is flat near its peak.
Three quarters of synthetic data illustrate the calculation only.

## Evidence by method

Each link gives the tested model, its units, numerical references and limits.
A case covers part of the corresponding [inventory](INVENTORY.md) row.

| Lead and inventory IDs | Independent checks and boundaries |
| --- | --- |
| S12.1 D122–D123 E017 E019 E021 E026 E124 | [Dated operations, agents, analytic and numerical equilibria](model.md) and [preset controls](structural_presets.md). Only validated operations execute. |
| S12.2 D124–D125 E029 E031 E032 | [Ordered pencils and determinacy](policy.md), [moments, transmission zeros and VAR projections](dynamics.md). Singular projections can be absent. |
| S12.3 D126–D127 E020 | [Pruned third-order paths](perturb.md) and [recursive utility](utility.md) with bounded volatility. |
| S12.4 D128–D129 E033 | [Regimes, perfect foresight, complementarity and bounded minima](constraints.md). Check terminal slack and KKT residuals. |
| S12.5 D130–D132 E025 | [Enumerated policies](../../../../goldens/data/econ/structural.R), [collocation and sovereign default](defaults.md). The shock law and debt interpolation determine the reference price. |
| S12.6 D133–D136 E027 E030 E034 E058 | [Measurement, scores, estimation and evidence](estimation.md), [nonlinear filtering](particles.md), [target matching and DSGE-VAR](matching.md). Monte Carlo accuracy depends on the population and observation model. |
| S12.7 D137–D140 E022 E024 E028 E035 | [Savings, search and dated derivatives](household.md), [credit and goods markets](hank.md), [density and forecast laws](distribution.md) and [state realization](realization.md). The bank model has one household asset. |
| S12.8 D141–D143 E036 | [Cohorts and upwind continuous-time solutions](generations.md). The continuous-time controls use log utility. |
| S12.9 D144–D148 E018 E023 E038 | [Attention, sticky and dispersed signals](information.md). Check the remaining fixed-point and moving-average errors. |
| S12.10 D149–D151 E037 | [Rules, perturbations, model weights and revisions](counterfactual.md). The bank integrates over discrete model and parameter support. |

## Reproduction

- Verify the [84 fixture and study hashes](2026-12-30-stages11-12.sha256)
  with `shasum -a 256 -c finstack-quant/econ/tests/reference/2026-12-30-stages11-12.sha256`
  from the repository root. The manifest includes test source files
  when the inputs and expected values are declared inline.
- `mise run rust-test-crate -- finstack-quant-econ` includes the [structural tests](../structural/).
- `mise run econ-r-test --stage 12` runs the [R controls](structural_r.md).
- `mise run econ-julia-test --stage 12` runs the [Julia controls](../../../../goldens/data/econ/julia/structural.md).
  The final process checks the [preset register](structural_presets.md).
- The [benchmark protocol](structural_bench.md) records dimensions, work,
  equation checks and memory accounting for the scalar, monetary and savings studies.

## Host checks

On 30 December the Econ Rust run passed 1,449 tests, including the
structural strategy and numerical regression cases, with five tests skipped.
Node passed 352 Econ tests. The [browser suite](../../../../finstack-quant-wasm/tests/browser/econ.html)
passed 206 facade cases in Chrome plus the ZIP and workbook checks. The
facade section took 610.7 ms including draw preflight. Its WASM capacity
grew from 14,221,312 to 18,087,936 bytes. The worker section separately
took 128.2 ms in the single worker with 15,007,744 bytes of linear memory.
The single and concurrent workers returned identical monetary paths,
particle results and vintage summaries. A request for 100 million response
dates failed before WASM memory grew. These measurements describe this
run and include other Econ models. They are independent of the native
[Criterion timings](structural_bench.md).

The 52 Python monetary and structural tests took 0.79 seconds inside
pytest. The process including startup took 2.32 seconds, peaking at
182,140,928 resident bytes on arm64 macOS. The Node worker test took
1.17 seconds and peaked at 1,167,147,008 resident bytes with the dev
package, including concurrent workers. Python rejected the same
100-million-date horizon as the workers. The shared Rust checks limit
numerical workspaces to 512,000,000 bytes and individual work estimates
to one billion element steps. Process measurements include the runtime
and test framework. WASM capacity measures linear memory only.

The [full replay](host_check.py) compared 2,193 calls across 264
operations. The maximum absolute difference across Econ was 6.70552e−8
under the scale-aware comparison. The 45 calls across 25 structural
operations differed by at most 5.27e−17. All fields of the monetary
estimate agreed exactly, including 63 iterations, φ = 2.3120950677098397
and log likelihood 26.3312247061706. The [policy solver](policy.md)
checks its exogenous transition columns against the ordered Schur
graph before estimation. The hosts share that solver. The separate
R density calculation above supplies the independent numerical target.

| Milestone | Replayed operations and counts |
| --- | --- |
| 12.1 | `steady_state` 3 |
| 12.2 | `solve_policy` 7, `dynamics` 2, `recoverability` 3 |
| 12.3 | `perturbation` 1, `recursive_utility` 1 |
| 12.4 | `transition_path` 3, `constrained_minimum` 1 |
| 12.5 | `sovereign_default` 1, `collocation` 1 |
| 12.6 | `estimate_model` 3, `match_model` 1, `dsge_var` 1, `particle_filter` 2, `smc_squared` 2, `tempered_smc` 2 |
| 12.7 | `household` 2, `household_choices` 1, `hank` 1, `aggregate_law` 1, `realize` 1 |
| 12.8 | `cohorts` 1, `continuous_economy` 1 |
| 12.9 | `information` 1 |
| 12.10 | `counterfactual` 2 |

This count covers successful calls to the 25 structural operations.
The existing `bellman` operation also has [iteration controls](defaults.md).
Each host tests invalid inputs locally.

The replay used Quant 0.11.0 development builds on arm64 macOS.
Replaying with the Python extension rebuilt by the workspace gate
gave the same comparison counts and maximum errors for both stages.
The binary hashes identify this run. Rebuilding with other debug paths
or toolchains can change them.

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `finstack_quant.abi3.so` (initial replay) | 349,196,056 | `c44206fcc2674775208bb5a228209b53dde43766676d654b1e3ec9f11a96e19b` |
| `finstack_quant.abi3.so` (gate replay) | 349,196,056 | `9f992448ffc609e4d3cee732c8a41e5758479cbaf254594d579ea623ef0057b4` |
| `finstack_quant_wasm_bg.wasm` | 219,371,891 | `088b23a090392b19ed365e53fe5f152d9ba607dc149eba5564ec08099d63ee91` |

```sh
uv run --no-sync /usr/bin/time -l python -m pytest -q finstack-quant-py/tests/test_econ_monetary_policy.py finstack-quant-py/tests/test_econ_structural.py
/usr/bin/time -l node --test finstack-quant-wasm/tests/facade/econ_workers.test.mjs
node finstack-quant-wasm/tests/facade/econ_export.mjs --full | uv run --no-sync python finstack-quant/econ/tests/reference/host_check.py
```

The wire declarations use `StructuralModelSpec` for Rust `ModelSpec` and
`ShockRecoverySpec` for Rust `RecoverySpec` to keep their fields distinct
from curve-fitting and credit-recovery types. The filenames remain
`model_spec.schema.json` and `recovery_spec.schema.json`. A dated bank
shock can include `default`, the fraction of inherited loans written off.
Both generated languages preserve this field when removing schema annotations.

## Workspace verification

On 30 December the PR gate (`mise run all`) passed through Rust.
The first Python run flagged a missing entry for the public Rust
`structural` module in the [binding contract](../../../../finstack-quant-py/parity_contract.toml).
Its operations are exported directly by `finstack_quant.econ`.
After recording that mapping, all 196 topology cases passed and
`mise run all --from python-test` completed the gate.

| Suite | Result |
| --- | --- |
| WASM Rust unit and integration tests | 5 and 242 passed |
| Node | 2,509 passed |
| Workspace Rust | 20,211 passed, 204 skipped |
| Python | 9,574 passed |
| Notebooks | 152 passed, including production networks, monetary policy and structural methods |

The separate Julia and R studies qualify the examples described above.
The [reference exceptions](structural_presets.md#unresolved-reference-results)
and [markup curvature comparison](../../../../goldens/data/econ/julia/io.md) remain relevant when
interpreting the [inventory](INVENTORY.md). The PR gate does not test
every calibration and solver combination in that inventory.
