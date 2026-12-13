# Reference fixtures for the fit

Three fixtures written by [`generate.R`](generate.R) with R 4.6.1 and
`mgcv` 1.9.4. They give the fit an expected result that this crate did not
compute. [`../../reference.rs`](../../reference.rs) reads the inputs from each
fixture, fits them through `fit` and `predict`, and compares at the tolerance
the fixture states.

Provenance follows
[ADR 0048](../../../../../docs/decisions/project/0048-reference-provenance-and-version-pinning.md):
each file carries its generator, the R and `mgcv` versions, the method, its
inputs, its tolerance with the reason for it, and its units. There is no
valuation date and no market convention: the numbers are synthetic and
unitless, and every input is a closed-form sequence, so no random generator
and no seed is involved.

| Fixture | Reference method | Evidence for | Tolerance |
| --- | --- | --- | --- |
| `spline_fit.json` | `mgcv::gam` on the `cr` basis and penalty of `mgcv::smoothCon`, with prior weights and a fixed smoothing parameter | The natural cubic basis, the curvature penalty, the penalized weighted solve and the effective degrees of freedom | 1e-8 relative |
| `categorical_fit.json` | A direct solve of the Karush-Kuhn-Tucker system in base R, with the sum-to-zero constraint carried by a Lagrange multiplier | The weighted sum-to-zero coding, the ridge on level effects and the base curve of a fit with a categorical term | 1e-8 relative |
| `huber_fit.json` | The reweighting loop written again in R, and `stats::optim` (BFGS with an analytic gradient) minimizing the Huber objective at the frozen threshold | The scale, the threshold and the fixed point of the Huber loop | 1e-7 relative for the loop, 1e-4 for the minimizer |

## What each comparison shows, and what it does not

- **Spline fit.** `mgcv` builds its own basis and penalty and solves by
  pivoted QR of the augmented system; the crate solves the scaled normal
  equations by Cholesky. Agreement is evidence for the basis, the penalty,
  the solve and the degrees of freedom together. The generator checks the two
  routes against each other at 1e-9 before it writes the file.
- **Categorical fit.** The reference never forms the crate's contrast matrix.
  It keeps one effect per level and enforces the weighted constraint with a
  multiplier, so agreement is evidence that the coding spans the constrained
  space and that the ridge acts on the level effects.
- **Huber fit.** The loop in R follows the same written procedure as the
  crate (the scale as 1.4826 times the weighted median absolute deviation,
  re-estimated for the first `burn_in` solves and frozen after), so on its
  own it shows two implementations of one procedure agree; it is not
  independent evidence that the procedure is right. The minimizer is the
  independent part: it never reweights, and it reaches the same fixed point
  from the Huber objective. It takes the frozen threshold from the loop, so
  it is evidence for the fixed point, not for the scale.

The iteration count in `huber_fit.json` is recorded for information and is
not asserted: the stop test compares a rounded quantity with the tolerance,
so two implementations may differ by one solve.

The Python and WASM tests fit `categorical_fit.json` through each binding.
That shows the hosts reach the Rust fit unchanged. It is one reference
calculation run from three hosts, not three.

## Regenerating

```sh
Rscript generate.R
```

Run it from this directory. It needs `mgcv` and `jsonlite`. The script stops
if one of its own cross-checks fails. Expected values come from the script
alone: a difference from the crate is a finding to investigate, never a
reason to edit a fixture.
