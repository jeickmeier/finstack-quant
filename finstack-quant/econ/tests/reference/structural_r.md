# Structural reference checks in R

The [Stage 12 R runner](../../../../goldens/data/econ/stage12_packages.R) executes eleven fixed statistical
and linear-system controls followed by [the perturbation study](perturb.R).
On 30 December 2026 the local run passed with R 4.6.1 and its bundled
`stats` package. Reproduce from the workspace root with
`mise run econ-r-test --stage 12`. The [manual workflow](../../../../.github/workflows/econ-r.yml)
selects the same study on macOS with `--install`.

The eleven controls use absolute tolerance 1e−12 for short recursions and
well-conditioned systems of at most three rows. The R study and Rust
tests have separate fixed inputs and targets. Run the Rust tests with
`mise run rust-test-filter -- finstack-quant-econ structural_`.

| Control | Independent input and interpretation | Target |
| --- | --- | --- |
| AR response | `stats::filter` with impact 0.3 and persistence 0.8 | 0.3, 0.24, 0.192 |
| AR projection | `stats::ARMAacf` through lag two | 1, 0.8, 0.64 |
| Noninvertible MA projection | MA coefficient 2, first population autoregression at lag one | 0.4 |
| Differenced AR | `stats::ARMAtoMA` with AR 0.8 and MA −1, unit impulse | −0.2, −0.16 after impact |
| AR variance | Scalar Lyapunov equation 0.36 V = 0.09 | 0.25 |
| Sovereign prices | One-period debt, certain repayment, gross safe rate 1.04, zero recovery, debt grid 0 and 0.1. Both lender equations have unit face value. | 0.9615384615384616 per unit at both choices |
| Risky debt | At face 0.75 the low state defaults. Low-state probabilities 0.8 and 0.3 and recovery 0.2 give conditional cash flows 0.36 and 0.76 before discounting. | 0.3461538461538462 and 0.7307692307692307 |
| Cohort population | Annual survival of one half, constant births, one retired age | 2/3 and 1/3 |
| Perpetual youth | Jacobian rows (1, −1) and (−1.5, 0.5) in capital and consumption order | Eigenvalues −0.5 and 2 |
| Continuous income | Rectangular QR solve of both flow balances and total probability one | 1/3 and 2/3 |
| Temporary productivity | Implicit utility equation at the liquid floor with log consumption 0.1823215567939546, discount rate 2 and time step one | Value 0.06077385226465153 in each state |

See [dynamics](../structural/dynamics.rs), [recovery](../structural/recovery.rs)
and [generation controls](generations.md). These lender systems check
prices conditional on repayment decisions. The separate [offline default
study](defaults.R) determines the decisions by simultaneous policy evaluation.

The separate perturbation study extracts scalar Taylor coefficients on
a complex circle and checks residuals, four coefficients and a three-date
pruned path. Its largest absolute equation residual here was below 9e−18.
The checks apply to these calibrations only. Neither the R runner nor the
manual workflow grants coverage of untested presets or host builds.
