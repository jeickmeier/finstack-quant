# Stochastic perturbation controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/perturb.R` from
the workspace root. The recorded run used base R 4.6.1. The Rust tests read
fixed constants. Their absolute tolerance of 2e−10 allows roundoff in the
first-order Schur solution, repeated symmetric powers and the independent
Fourier reconstruction. No Monte Carlo tolerance enters these cases.

## Nonlinear forward equation

Let `v = lag / 2 + e` where e has standard deviation s. Solve

```text
1.125 y = v + E[0.25 lead + 0.1 lead² + 0.05 lead³].
```

The stable linear solution is y = v. The offline reference evaluates a
candidate polynomial `v + a v² + b v³ + q s² + c v s²` directly at complex
arguments. The residual has degree at most 27 after composition. Averaging
over 32 roots of unity extracts each degree exactly in exact arithmetic.
Two equal-weight future nodes +1 and −1 reproduce Gaussian moments through
degree three. Centered differences and a four-dimensional Newton solve
give the following coefficients with maximum residual below 1e−16.

| a | b | q | c |
| --- | --- | --- | --- |
| 0.02666666666666666 | 0.00860788530465950 | 0.14222222222222222 | 0.12346898788189109 |

At s = 0.5, the stationary variance through degree three is 1/3 from the
linear AR law. Odd Gaussian terms integrate to zero. The mean is
`2 s² (q + 4a/3) = 0.08888888888888888`. The path reference composes the
full polynomial for three dates and extracts degrees one to three only
after composition. Starting at 0.25 with standard draws (1, 0, −0.5) and
(−1, 2, 0.5), the average paired response to one extra standard deviation
on impact is (0.5307463026967059, 0.2861572140616999, 0.1504116453786376).
At zero scale both stochastic corrections and the paired response vanish.

## Directional derivatives and independent analytic controls

- The backward cubic `0.5 l + e + 0.25 l² + 0.125 l³ + l² e + 3 l e²`
  along direction (2, 3) gives centered second and third differences of
  2 and 402 at a binary step of 1/16. Dividing by the Taylor factorials
  gives 1 and 67. Its first-order term is 4, so the level is 72.
- For `x = 0.5 lag(x) + e`, conditioning on x gives
  `E[lead(x)² + lead(x)³] = x²/4 + 1 + x³/8 + 1.5 x` for unit Gaussian
  shocks. Adding `lag(x) e u` with an independent second shock u supplies
  three distinct axes with unit coefficient. Starting at x = 2 with
  (e, u) = (1, −1), then (0, 0), the forecast variable takes values
  4 and 2.875. Its stationary mean is 4/3.
- The linear law `x = 0.8 lag(x) + 0.3 e` has variance 0.25 and responses
  0.3, 0.24, 0.192 for every path pair. The slope and constant risk
  corrections and all higher derivatives vanish.
- The New Keynesian system in [policy.md](policy.md) gives impact
  (0.01, 0.01, 0.0025, 0.00625) to a unit demand innovation under the
  1.5 policy rule. Only the natural-rate process carries persistence,
  so all four responses halve each subsequent period.
- A driftless unit random walk adds the impulse permanently and has no
  finite stationary variance. All three horizon responses equal one.

## Feasible paths

The initial deviation and every baseline and paired draw are checked in
levels against the declared open intervals. The same checks apply to
particle propagation. A nonlinear expression is checked once its dated
inputs are observed. Lead expressions use the next realization on the
same path. There is no extrapolation beyond the last draw. Approximation
and expectational errors may leave nonzero realized equation residuals.

- For the exact linear policy x = 1 + e with 0 < x < 2, initial deviation
  −1 places x on the lower boundary. Draw −2 gives −1, and impulse 1 on a
  zero baseline gives 2. All three cases violate the interval.
- For log x = e, expansion of exp(e) through order three gives 1/3 at −1
  and −1/3 at −2. Only the former admits a logarithm. These cases impose
  no explicit bounds, exercising the operation domain itself.
- With x = 1 + e and forecast equal to the expected log of next x, the
  second-order forecast is −1/2 at unit innovation variance. A draw of −2
  violates the log domain when it supplies the continuation of a prior
  observation in the same path. A new path has no such prior observation.
