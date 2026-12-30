# Few clusters and exact calendar lags · 2026-12-29

Quant 0.11.0 development against MacroEconometricModels.jl 2.1.0
(`6df1a43128650bef96b84d5391a6262bd93b30b9`). This increment targets
S8.1 D001/E110 and S9.1 D037/E078/E097 with E077 regression HAC.
The grouped rows remain open.

## Controls specified before implementation

- One-way, unweighted OLS with a constant. Test the named slope on an ordered
  grid, studentizing original and resampled fits with CR1. Check restricted
  and unrestricted pilots with all 16 sign vectors and with explicit
  Rademacher and Webb schedules. Use inclusive absolute tails, no added
  pseudocount, count numerical ties within 64 machine epsilons on the
  larger of unit and statistic scale. Keep grid points with p > 1 − level.
  Preserve the mask without joining separated points. Invalid schedules,
  undefined studentization and oversized work must fail the whole request.
- Contrast the same sorted observations as consecutive rows and with
  period six absent. Verify pair support, ACF, both kernel covariances,
  and the availability of the Ljung–Box test. Separately check chronological
  regression HAC and rejection of duplicate dates.
- Compare fixed R targets with absolute tolerance 2e−12 for these small,
  well-conditioned samples. Check counts, ordering, masks and errors exactly.

## Findings by variant

[MacKinnon, Nielsen and Webb, sections 3–4](https://pure.au.dk/ws/portalfiles/portal/391370322/1-s2.0-S0304407622000781-main.pdf)
describe the one-way procedures. [Roodman et al.](https://doi.org/10.1177/1536867X19830877)
discuss test inversion. The [Julia API](https://api.friedman.jp/MacroEconometricModels.jl/stable/api/regression/)
informed scope only. Its live documentation can move independently of the pin.

### D001 and E110 · OLS coefficient inference

`wild_cluster` in Rust and Python and `econ.wildCluster` in JS use one
cluster code per row. `exact` enumerates all signs with
the smallest group ID changing fastest. Explicit rows are repeated with
their original multiplicities. The four draw columns in [wild.json](../../../../goldens/data/econ/wild.json)
are ordered −1, 0, 3, 4. The six-row schedules deliberately test replay
and ordering. Their tail fractions carry no simulation accuracy claim.

Each cell below counts absolute exceedances including ties, for one
slope in outcome units per unit of x. The denominator is the draw count.
The fitted slope is 1.547619047619048 with CR1 error 0.219144863958472.
The four-cluster warning is expected.

| Pilot | Multipliers | Draws | 0 | 1 | 1.5 | 1.7 | 2 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Restricted | All signs | 16 | 2 | 2 | 14 | 8 | 2 |
| Unrestricted | All signs | 16 | 0 | 2 | 12 | 10 | 2 |
| Restricted | Fixed signs | 6 | 1 | 1 | 6 | 3 | 1 |
| Unrestricted | Fixed signs | 6 | 0 | 1 | 5 | 4 | 1 |
| Restricted | Fixed Webb | 6 | 0 | 0 | 5 | 2 | 0 |
| Unrestricted | Fixed Webb | 6 | 0 | 2 | 5 | 4 | 2 |
| Restricted | Seeded signs | 31 | 2 | 2 | 27 | 14 | 2 |
| Unrestricted | Seeded signs | 31 | 0 | 0 | 25 | 23 | 0 |
| Restricted | Seeded Webb | 31 | 3 | 1 | 24 | 15 | 3 |
| Unrestricted | Seeded Webb | 31 | 1 | 4 | 25 | 15 | 5 |

For the last four rows, seed 42 on stream zero supplies the same 31
replications at every null. The following offline reference uses NumPy
2.5.5 PCG64 initialized at the raw post-seed state and the R 4.6.1
offset study. Each group consumes one word in ascending ID order.
The assertion confirms that no word falls into the rejection region.

```python
import pathlib
import subprocess

import numpy as np

ref = pathlib.Path("goldens/data/econ/wild.R").read_text().split("cases <- list()")[0]
for codes, mode in [([-1, 1], "rademacher"), ([-3, -2, -1, 1, 2, 3], "webb")]:
    pcg = np.random.PCG64(0)
    pcg.state = {**pcg.state, "state": {"state": 42 + 1, "inc": 1}}
    pcg.advance(1)
    words = pcg.random_raw(124)
    assert all(int(w) < 2**64 - 2**64 % len(codes) for w in words)
    data = ",".join(str(codes[int(w) % len(codes)]) for w in words)
    ref += f'\nfor (r in c(TRUE,FALSE)) print(study(r,"{mode}",matrix(c({data}),ncol=4,byrow=TRUE))$exceedances)'
subprocess.run(["Rscript", "--vanilla", "-"], input=ref, text=True, check=True)
```

[Base R 4.6.1](../../../../goldens/data/econ/wild.R) uses an offset, fits each pseudo-response, and
forms a dense sandwich with group indicators and correction
G/(G−1) × (N−1)/(N−K). Rust instead residualizes the tested column
against the other columns once, adds its product with the coefficient
gap to unrestricted residuals for WCR, and regresses the multiplied
errors. WCU centers each draw on the unrestricted estimate. All pilots
use the same observations. Only the original signed t and tail counts
enter the grid decision.

Hand check for an intercept with three singleton groups and outcomes
1, 2, 3 under a zero null gives mean 2, CR1 standard error 1/√3 and
absolute t of 2√3. Of eight sign vectors only the two constant ones
tie it. At 75% coverage, p = 0.25 lies on the rejection boundary.
For −1, 1, 1 a draw becomes constant, so the full request fails.
The Rust tests also compare an intercept conditional on two slopes,
a slope conditional on another, and through-origin fits to R offset
regressions. The six main cases passed on all three tested surfaces.

### Julia enumeration and inversion

The [Julia 1.13.5 replay](../../../../goldens/data/econ/julia/wild_check.jl) checks both pilots against
the same five R nulls. The estimate, CR1 slope standard error and
observed t statistics agree
within 2e−12. All 16 draws are finite. Julia enumerates clusters in order
of appearance, so the sign vectors have a different ordering. Its
[inclusive tail](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/linear/wildboot.jl)
uses a tolerance of 1e−9 times the larger of one and the absolute
observed statistic. Both conventions give the R exceedance counts above.
For count c, Quant reports c/16. Julia reports (c+1)/17 even with full
enumeration. The replay compares these Julia probabilities exactly to
fixed fractions tabulated offline from the R counts. Julia filters
nonfinite draws whereas Quant rejects a failed studentization.

At 90% Julia accepts p ≥ 0.10, searching 25 points within six standard
errors of the estimate and bisecting boundary crossings. The restricted
search reaches both edges without a crossing and reports two NaNs.
Unrestricted bounds are 0.38439100189 and 2.71084709335. Quant's
75% grid retains only 1.5 and 1.7 for both exact pilots. It reports no
interpolated endpoints. Julia rejects forced enumeration with 15 draws
or Webb weights. Seed 42 reproduces the 31 Julia Webb draws exactly
within Julia. The API accepts no explicit schedule for replaying the
six fixed Webb rows or Quant's stream.

### D037, E078, E097 and E077 · Identical values, different time indices

The sorted y and x in [series.json](../../../../goldens/data/econ/series.json) have seven observations.
For exact lags use dates 1, 2, 3, 4, 5, 7, 8. For the row-order control
omit dates. The missing 6 removes the pair from 5 to 7 at lag one and
makes it a lag-two pair. Use full-sample means and divisor 7. With
bandwidth 3, the dense R check was ZᵀWZ/7 on centered columns, with
W evaluated at absolute time differences divided by 4. The regular
ACF and portmanteau target use R stats, order 3, one fitted parameter.

| Time axis | Pairs at 0–3 | Lag-one ACF | Bartlett cross covariance | Parzen cross covariance | Ljung–Box |
| --- | --- | ---: | ---: | ---: | --- |
| Row | 7, 6, 5, 4 | −0.30395137 | 1.97448980 | 1.78380102 | 1.66842670 |
| Calendar | 7, 5, 4, 4 | −0.09194529 | 1.93367347 | 1.36926020 | Unavailable |

The [pinned Julia replay](../../../../goldens/data/econ/julia/correlogram_check.jl) reproduces the
row-order ACF, Bartlett and Parzen cross covariances and Ljung–Box
statistic at the reported precision. The caller supplies sorted values,
so the missing date does not remove any row pairs in Julia. For the
separate eight-row regression with chronological dates −2, −1, 1, 4,
5, 6, 7, 8, the bandwidth-two Bartlett slope variance is
0.00834204776644849. Duplicate dates fail validation.

## Verification and open cases

The original runs below cover exact and fixed schedules. The seeded
extension has separate Rust comparisons for all four cases above, plus
a restricted Webb example for Python and the shared JavaScript facade.

| Surface | Evidence and disposition |
| --- | --- |
| Rust | [Wild tests](../regression/wild.rs), [calendar controls](../series/correlogram.rs) and [regression HAC](../hac.rs) passed. Full Econ run passed 631 with five skipped. |
| Python | [Econ tests](../../../../finstack-quant-py/tests/test_econ.py) passed 68. Reran the focused cases against an isolated development wheel. |
| Node | [Shared facade](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs) passed locally and through the packed development web build. [Full replay](host_check.py) matched 1,900 calls across 110 operations against the wheel using the existing cross-host tolerances. |
| Browser | [Shared page](../../../../finstack-quant-wasm/tests/browser/econ.html) passed in [Chrome with bundled workers](2026-12-29-stage8-10.md#host-replay). |
| Julia | [Wild cluster controls](../../../../goldens/data/econ/julia/wild_check.jl) passed 56 checks with `mise run --tool julia@1.13.5 econ-julia-test --stage 8`. The [enumeration and inversion comparison](#julia-enumeration-and-inversion) records the different corrections, search rules and Webb replay limits. |

This is grid inversion only. Continuous endpoints, additional resampling
laws, weighted or panel models and
installed release builds remain outside this evidence. No grouped row
is certified.

### Resource check

On an Apple M5 Max, arm64 macOS, the shared
[12-group input](../data/bootstrap.json) named `bootstrap_scale/groups12`
has 144 rows, two slopes and an intercept. For growth = 0, WCR on
4,096 draws gave 2 exceedances. An independent R fit with margin as
the nuisance slope and the dense CR1 calculation above gave growth
0.6581524841472340 and standard error 0.0936453349667582.

- `mise run rust-bench-crate -- finstack-quant-econ econ --filter wild_cluster`
  measured 59.224 ms (Criterion estimate, 10 samples, 58.835–59.947 ms).
- `node finstack-quant-wasm/benchmarks/econ.mjs wild_cluster` measured a
  153.22 ms median and 213.17 ms p95 over ten calls in Node 24.14.0.
  Development WASM was 190,255,529 bytes. Numeric buffers accounted for
  3,456 input bytes before the spec. Linear memory grew by 65,536 bytes
  and process peak RSS was 516,480 KiB. These include runtime overhead.
  No native versus WASM speed comparison is warranted across build profiles.

The draw loop is serial and stores counts per candidate without retaining
draw results. The 64-group enumeration guard was exercised. Direct scratch,
copy and retained-byte profiling, isolated browser benchmarks, release budgets and
parallel qualification remain open.

### SHA-256 inputs and offline references

| File | Digest |
| --- | --- |
| wild.R | `378654d644176ee53c38d0fd22f728b126d043971d8f13b27b4834f115502137` |
| wild.json | `7d08529f8177f98069423334956f6e2951cf3644fcecd066e5452ac1fbd1f7ea` |
| series.R | `16918f225affd9e8d57194dfbe212f7c77a511a51b618406221b56f1b23efeb3` |
| series.json | `f32b9f7141e8f346927438a64f34feb499c4a2a07c9715299a0c10e07b72f3f6` |
| bootstrap.json | `43451c6f8e38bd2a7b5788ce5ba5e045bb1adcc402168b402a9d6e42f9c87b4f` |
