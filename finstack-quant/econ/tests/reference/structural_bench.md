# Structural benchmark protocol

Run the independent cases with
`mise run rust-bench-crate -- finstack-quant-econ econ --filter '^structural/'`.
Criterion uses 20 samples per case, 300 ms of warm-up and a one-second
measurement target. Inputs and reference checks precede timing. Model
declarations are cloned in Criterion setup before timing the consuming
`build()` call. The equilibrium, policy and history cases measure the complete
corresponding public operations, each with its own compilation. History
uses a single policy solve to propagate 512 consecutive unit innovations
and produce 32 forecast and impulse horizons. News applies 24 announced
transfers after a household equilibrium solve. Comparisons should use the
same validation, horizons and outputs.

The scalar economy is x = 0.8 x(−1) + 0.3 e. The three-equation New
Keynesian model adds a natural-rate process and a 1.5 inflation reaction.
For the independent response controls see [policy.md](policy.md).
The household economy has two Markov states, both paying a unit endowment.
With log utility, discount factor 0.9, net return zero and a zero borrowing
limit, invariant savings are zero and consumption equals one. An additional
0.01 transfer each period of a 24-date path is consumed on receipt since
marginal utility 1/1.01 exceeds the discounted marginal utility at the
first date without the transfer. Grids all span [0,4]. Stationary and path
aggregate controls allow 1e−8 absolute error, matching the production Euler
inequality criterion. The benchmark also reports actual policy, histogram,
Euler and budget residuals.

## Storage accounting

For reduced pencil order d and k shocks, the policy solve reserves
8(64d² + 24dk) bytes in addition to the equilibrium reservation. This
is 2,432 bytes for the scalar economy and 14,720 for the New Keynesian
model. The dynamics reservations for these histories are 104,960 and
561,152 bytes respectively.

For the two-state household benchmark, N asset nodes and D dates including
the terminal point require a reservation of 8[2N(96 + 16D) + 136D] bytes.
This includes sparse transitions, the reverse graph for closed classes
and the transition matrix at every date. Both experiments omit market
clearing and Jacobians. Their reservations therefore grow linearly with
the horizon.

| Asset nodes | Stationary reservation in bytes | Reservation with 24 transfers in bytes |
| ---: | ---: | ---: |
| 33 | 60,224 | 289,088 |
| 129 | 232,256 | 1,050,944 |
| 513 | 920,384 | 4,098,368 |

These are conservative numerical workspace estimates. Process RSS also
includes the executable, runtime, Criterion and setup for other groups
in the benchmark target.

## Native run on 2026-12-30

Measured with rustc 1.100.1, optimized bench profile, arm64 macOS 27.0.
The scalar and household rows come from the full run. The New Keynesian
rows come from a fresh `--filter '^structural/nk/'` run after adding
the exogenous-state refinement for forward-looking equations.
The intervals are the lower bound, point estimate and upper bound printed
by Criterion. Each row also has a separate correctness-mode run of the
same executable with `--test '^structural/<case>$'`. Darwin's
`wait4` reported each child's peak resident set in bytes. All 14 cases
passed in both modes. Reporting process high-water marks alongside the
reservations avoids interpreting small changes in process footprint as
changes in the solver's allocation pattern.

| Case | Wall time in µs, lower / estimate / upper | Peak process RSS in bytes |
| --- | ---: | ---: |
| scalar/compile | 0.47935 / 0.48781 / 0.49745 | 53,428,224 |
| scalar/equilibrium | 0.81702 / 0.84201 / 0.87959 | 56,066,048 |
| scalar/policy | 2.5913 / 2.6338 / 2.6709 | 56,836,096 |
| scalar/history_512 | 95.098 / 96.624 / 98.462 | 56,360,960 |
| nk/compile | 1.8566 / 1.9113 / 2.0064 | 55,279,616 |
| nk/equilibrium | 2.7123 / 2.7429 / 2.7672 | 55,525,376 |
| nk/policy | 9.9025 / 10.177 / 10.507 | 53,952,512 |
| nk/history_512 | 169.92 / 172.31 / 174.75 | 53,559,296 |
| household/solve_33 | 129.12 / 134.66 / 141.92 | 56,393,728 |
| household/news_24_33 | 197.16 / 199.23 / 202.88 | 57,737,216 |
| household/solve_129 | 464.12 / 466.29 / 469.26 | 54,411,264 |
| household/news_24_129 | 761.52 / 770.63 / 787.91 | 55,836,672 |
| household/solve_513 | 1830.7 / 1843.5 / 1856.8 | 54,132,736 |
| household/news_24_513 | 3152.1 / 3167.6 / 3190.6 | 54,738,944 |

Both linear models compiled successfully. Their equilibrium reservations
were 10,912 and 60,136 bytes. Both initial points satisfied every equation
exactly, requiring zero Newton updates. For pencil orders two and five,
normalized Schur errors were 4.84e−16 and 1.71e−15 and policy residuals
were 1.28e−16 and 3.00e−17. The Schur library exposes convergence but
does not report its internal iteration count. Both 512-date histories had
zero reconstruction discrepancy.

### New Keynesian regression check

The earlier New Keynesian run used the Schur graph directly. Its policy
residual was 5.97e−16. Refinement solves the policy column again using
the persistence specified by the natural-rate equation and checks that
it agrees with the Schur graph. The refined run overlapped the workspace
validation gate. Criterion reported a regression for both operations.

| Operation | Before refinement in µs | With refinement during the gate in µs | Criterion estimated change |
| --- | ---: | ---: | ---: |
| Policy solve | 8.2132 | 10.177 | +22.1% |
| History of 512 dates | 144.27 | 172.31 | +23.3% |

The change column uses Criterion's sample comparison. To check for
contention, two repeats used the same refined executable and settings.
The first ran alongside parallel Python tests. The second ran while the
workspace gate was paused, with neither Rust compilation nor Python
testing in progress.

| Operation | During parallel Python tests in µs | Gate paused in µs, lower / estimate / upper |
| --- | ---: | ---: |
| Compile | 3.0878 | 1.8713 / 1.9014 / 1.9415 |
| Equilibrium | 9.1217 | 2.7103 / 2.7372 / 2.7602 |
| Policy solve | 23.474 | 8.5449 / 8.5653 / 8.5825 |
| History of 512 dates | 240.71 | 142.07 / 142.52 / 143.09 |

All repeats returned the same refined policy residual and zero history
reconstruction error. With the gate paused the policy estimate remained
about 4.3% above the earlier estimate. The history estimate was about
1.2% lower. The history calls the policy solver once. The larger regressions
measured during the gate did not persist in this repeat. These separate
runs cannot isolate the exact cost of the additional linear solve.

### Household convergence

| Household nodes | Policy updates | Histogram updates | Policy error | Histogram error | Euler violation | Budget error |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 33 | 15 | 276 | 3.86e−14 | 9.40e−14 | 9.99e−16 | 0 |
| 129 | 9 | 276 | 0 | 9.40e−14 | 4.44e−16 | 0 |
| 513 | 9 | 276 | 0 | 9.40e−14 | 2.11e−15 | 0 |

The convergence diagnostics held in both the stationary and news runs.
