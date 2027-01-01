# Constrained fits on native Rust and WASM

Qualification on 2027-01-01 for [CURVE-FIT-008](08-constrained-minimum-and-solver-choice.md) and [CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md). The measurements below use Rust 1.100.1, aarch64-apple-darwin and wasm32-unknown-unknown under Node 26.7.0. The solver is Clarabel 0.11.1. Bit comparisons measure transport and arithmetic agreement. The [independent controls](../../../../goldens/data/curve_fit/README.md) address numerical correctness separately.

## The current 31 programs

Both builds used the private [QP unit cases](../../../../finstack-quant/curve_fit/src/solve/qp.rs) at their original absolute feasibility tolerance of `1e-9`. The controls remain the independent primal and dual values in [small_qp.json](../../../../finstack-quant/curve_fit/tests/data/checks/small_qp.json) and [spline_qp.json](../../../../finstack-quant/curve_fit/tests/data/checks/spline_qp.json) and the separately solved nearly collinear case.

| Programs | Solved | Refused | Difference between native and WASM |
| --- | ---: | ---: | --- |
| 24 small designs | 20 | 4 | None. The refused seeds 5, 6, 15 and 20 named zero-based rows 2, 4, 6 and 3 respectively. |
| Monotone and capped splines in all three row orders | 6 | 0 | None, including the non-unique multipliers in the monotone case. |
| Nearly collinear design | 1 | 0 | None. Both targets took 11 iterations. |

All 119 coefficients, 264 slacks and 264 multipliers matched by IEEE 754 bits. All iteration counts and solver call indicators matched. All captures, before and after checking the clock and after the normal-equation and QP scaling changes on both targets, had SHA-256 `12da77321ec224e5db93d59fe01c5bdeb502c177f33c1595ff817c7cba0c73da`.

To reproduce the capture, instrument the test module only, calling `constrain(&case.solution, &case.rows, TOLERANCE)` once for each of `small_cases()`, `spline_cases()` and then `hard_case()`, in that order. The temporary measurement harness used the production system, solver and case constructors. It ran in each target's debug profile with the native test harness and `wasm-bindgen-test-runner` 0.2.130. Each captured line begins with `HOST`, a space, the case name and one space. A solved program appends `Solved`, a space and the Rust debug representations of the iteration option, coefficient bits, slack bits and multiplier bits separated by single spaces. Each bit vector contains the unsigned decimal values of `f64::to_bits` in returned order. A refusal appends the debug representation of the program. The digest covers all 31 lines with LF terminators and excludes test runner output. It identifies this measurement only. Compiler, platform and factorization changes may move last digits, particularly the split across dependent rows.

## Public fit with equalities

The native and wasm32 builds of Rust `fit`, the Python binding and the public WASM facade each ran the same 13 cases on the 60 [pooled observations](../../../../finstack-quant/curve_fit/tests/data/pooled_rows.json), using the [Python test's](../../../../finstack-quant-py/tests/test_curve_fit_fit.py) `spec_dict()` with each set of constraints below. The December harness was temporary. These cases cover its reported categories and the newer distinction between contradictory and unresolved equalities. They do not reconstruct the original input files.

All constraints read the ALL cohort at its average currency mix. Values are in bp and gaps are zero. A pin sets the curve equal to a constant at one fixed point. Grids use the union with a 0.25 step unless specified. The common pin sets the curve to 70 at 5.

| Constraints | Outcome on both targets |
| --- | --- |
| Constant 10 on a grid with step 0.05 | Converged |
| Each value equal to the previous one on the grid | Converged |
| Common pin alone | Converged |
| Common pin and 71 at 5.001 | Converged |
| 60 at 1, common pin and 85 at 10 | Converged |
| Common pin plus a floor of 68, a cap of 90 or nondecreasing consecutive values, in three separate fits | All converged |
| Common pin and 71 at 5 | Contradiction naming the second pin |
| Common pin and a cap of zero | Infeasibility naming the cap at 5 |
| Zero at 5 and `1e9` at 5.001 | `row_outside_tolerance` |
| Common pin and either 70 or 71 at 5.0000001, in two separate fits | Both `stopped` |

Across all four runs the eight converged fits agreed by bits on 480 predictions at the input rows, 374 slacks, 374 multipliers and 14 values of `max_violation`. All 374 binding flags agreed. The two validation messages and the three failure outcomes also matched. The capture used the returned diagnostics and predictions directly. No prediction was used as a fit input.

## Missing JavaScript clock

Clarabel starts timers during solver construction even with logging disabled. [web-time 0.2.4](https://docs.rs/crate/web-time/0.2.4/source/src/time/js.rs) caches the host performance object. In a fresh instance with `globalThis.performance` deleted before the first solve, the first small program trapped at `web-time/src/time/js.rs:29` with the message “`Performance` object not found”. The same program now returns a computation error naming `performance.now()` before entering Clarabel. This is a host setup failure. A numerical stop during a solve remains a cohort outcome, and a contradictory constraint still follows the validation rules.

The [facade regression](../../../../finstack-quant-wasm/tests/facade/curve_fit_parity.test.mjs) removes the clock, calls the public API and restores the original property descriptor. It checks the joint predictions with and without an inactive floor while the clock is absent, then the active ladder predictions after recovery against the existing independent SciPy controls, including the original `1e-5` bp tolerance. The guard runs only when a solve reaches Clarabel. This regression passed in Node, including the recovery solve. A host must keep its monotonic clock operational throughout that solve. This experiment covers Node with a missing clock. It does not establish support for a runtime without JavaScript or for a clock that disappears mid-solve.

## Shared effects and local eligibility

The [shared host inputs](../../../../finstack-quant/curve_fit/tests/data/shared_support.json) duplicate the twelve observations of the Rust regression `a_shared_effect_is_served_but_cannot_supply_missing_local_support` for the [Python](../../../../finstack-quant-py/tests/test_curve_fit_wasm_parity.py) and [WASM](../../../../finstack-quant-wasm/tests/facade/curve_fit_parity.test.mjs) public APIs. A has four USD observations at 80 bp. BBB has USD at 100 bp and EUR at 120 bp at the same four knots. With zero ridge, the shared currency difference is exactly 20 bp. Constant base curves have zero curvature and fit every observation exactly. The interpolated A/EUR prediction at 4 is therefore 100 bp, with a `1e-10` bp allowance for the linear solve and interpolation.

Under both unseen-level policies, the EUR ladder and a mix that names EUR at zero weight skip for lack of EUR observations in A. The comparison on BBB/EUR has one enforced row. The shared premium is still available to both prediction and point serving. This separates the comparison rule in CURVE-FIT-009 item 3 from the shared coding in CURVE-FIT-007.
