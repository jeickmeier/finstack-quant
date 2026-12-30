# Time series · 29 December 2026

Stage 9.1, Quant 0.11.0 development, compared with the scope of
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
These are individual cases in the [inventory](INVENTORY.md).

## D037, E078, E097 · Long-run covariance

Extend the [dated controls](2026-12-29-inference.md) to two more lag windows
from [Andrews (1991)](https://doi.org/10.2307/2938229).
The [R sandwich manual](https://sandwich.r-forge.r-project.org/reference/weightsAndrews.html)
distinguishes prewhitening, finite-sample correction and kernel scale. Here
there is no prewhitening or finite-sample correction. Use consecutive dates
1–7 and then omit date 6 and extend through 8 with the same seven observations.
Center both columns and divide the matrix of lag products by seven.

With positive integer bandwidth b, evaluate weights at u = |t−s|/(b+1)
in calendar periods. Tukey–Hanning uses (1+cos(πu))/2 for u below one
and zero elsewhere. Quadratic spectral uses 3(sin(v)/v−cos(v))/v² with
v = 6πu/5 and limit one at zero. Include all available pairs, even
outside b, for the latter. Zero bandwidth selects only contemporaneous
pairs for every kernel, reproducing HC0 on uncentered OLS influences.
The existing bandwidth convention therefore corresponds to scale b+1
for positive b in a comparison using continuous kernel scale.

The [offline base R worksheet](hac_windows.R) forms dense weight matrices.
With b = 3 the consecutive and gapped cross-covariances are respectively
2.352776671759101 and 2.400720394308438 for Tukey–Hanning and
2.523487117570883 and 2.840716638522222 for quadratic spectral.
With b = 2 on the gapped eight-row regression, uncentered influence
sums give slope variances 0.00860349749782756 and 0.007111914623317875.
At zero bandwidth the independent HC0 target is 0.01655801209372641.
Compare the small dense products to 1e−13 relative to max(1, magnitude)
and regression and binding results to 2e−12 absolute for solve and reduction
roundoff. Require exact calendar pair counts and absent Ljung–Box inference
on the gapped sample. The [VAR(1) controls](frequency.md) cover prewhitening
on complete rows and rejection of gaps.

## D036, E097, E098, E100 · Historical trends

The [HP controls](hp.md) exercise ordinary and fixed-pass boosted smoothing.
The [Rust tests](../series/hp.rs) include affine data, a one-row shock,
quarterly penalty, invalid dates and both endpoints. Read trend and cycle
directly from the fit. The [additional filter cases](filters.md)
cover BIC and ADF stopping, Hamilton, Baxter–King, Beveridge–Nelson
and conditional component decomposition.

## D038, D039, E097 · Frequency analysis

The [spectral controls](spectrum.md) exercise the one-sided periodogram,
tapering, Welch averaging, circular Daniell smoothing and paired series.
The [Rust tests](../series/spectrum.rs) include four cycles in 32 periods,
swapped-series phase, zero power, discarded tails and a missing date.
The frequency axis uses cycles per observation. Power is per bin.
The [frequency controls](frequency.md) extend this to AR spectra,
frequency-domain filtering and periodogram tests.

## Host controls

The [Python tests](../../../../finstack-quant-py/tests/test_econ.py) and
[shared Node and browser cases](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs)
exercise the impulse trend with one and two passes, calendar support,
cross phase, undefined ratios, overlapping segments, Daniell averaging and
dates with a gap. Compare the impulse trend and paired
periodogram bins within 2e−12 absolute and check discrete outputs exactly.
The [regression](../hac.rs) and [correlogram](../series/correlogram.rs)
cases share the independent window controls above.

The [credit relative value notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/portfolio_managers/credit_relative_value.ipynb)
applies HP smoothing only after freezing the hedge and observing the holdout.
It compares raw and cycle power on seven complete 52-week segments.

### Verification on the development packages

- The Econ suite passed 798 tests with five skipped. Core passed 2,546
  with one skipped. The original coherence calculation rounded two square
  roots separately. Factoring the squared ratio preserved the unit result
  on the quadrature pair with no change to the expected value.
- An installed CPython development wheel passed 1,413 Econ, runtime
  documentation and parity checks plus 20 Econ doctests. The notebook ran
  top to bottom with that wheel.
- The WASM task passed 247 Rust checks, 2,359 Node facade tests and the
  TypeScript declaration tests. All 853 workspace schemas regenerated
  byte for byte.
- The packed npm facade and installed wheel matched on 1,946 calls across
  149 operations in the [full replay](host_check.py), including both new
  operations. The maximum absolute difference across the replay was
  6.70552e−8. Floating comparisons use 1e−10 plus 1e−8 times the target
  magnitude. Keys, lengths, integer results and strings must match exactly.
- The [pinned Julia cases](../../../../goldens/data/econ/julia/series.md) compared both kernels on the
  complete calendar, rectangular spectral density and phase in both input
  orders, fixed HP endpoints, Hamilton and Baxter–King. Tapered spectra,
  automated stopping and prewhitened estimates need separate matching.
- [Chrome passed the shared suite](2026-12-29-stage8-10.md#host-replay)
  with bundled workers. Release resource measurements remain open.

### Additional inputs

SHA-256 of the shared controls and calendar worksheet. The two method
records above identify their own independent references and Rust cases.

| File | SHA-256 |
| --- | --- |
| [hac_windows.R](hac_windows.R) | `64adcad89f60f32b6381513222322c7d8d3b00572000f55693ea788bed3dbb7d` |
| [hac.rs](../hac.rs) | `6253648f8b69d2a049ffc2ba6d309460bbfa8580e98433ecf1e687acd80fc0bd` |
| [correlogram.rs](../series/correlogram.rs) | `29a95eed7bc88be1ebb190350a0932d3adbcd37fc18dbb5185bedd0d034ac5f8` |
| [test_econ.py](../../../../finstack-quant-py/tests/test_econ.py) | `3ac0e19872c5ea9fac30f31b2f9f516cc5c3193ad394715d18bd85dcc358a3ae` |
| [econ_cases.mjs](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs) | `f141eeb1cec03895f6cc5825c65e84e9d1a23be3319640ade05d142edb225846` |
| [host_check.py](host_check.py) | `0ee7ac44560a09ab35479bb791ae109658f5e3ddc82e6ca8f0f67057cdcfefe7` |
| [econ_export.mjs](../../../../finstack-quant-wasm/tests/facade/econ_export.mjs) | `6590da52bc5e7192cab36d94b992fc78d358090bcc3079d9ec7fcabdc8d4bf92` |
