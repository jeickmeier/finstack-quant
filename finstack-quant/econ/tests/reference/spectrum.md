# S9.1 · Power and cross spectra · 29 December 2026

D038, D039, E097 are partial. Quant 0.11.0 development targets
MacroEconometricModels.jl 2.1.0 at 6df1a43128650bef96b84d5391a6262bd93b30b9.
Compare the following cases with independent references at absolute
tolerance 2e−12 for short, well-conditioned sums with bounded inputs.
Check dates, lengths, unavailable entries and failures exactly.

* [R stats](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/spec.pgram.html)
  supplies the independent FFT, taper and circular kernel checks in
  [spectrum.R](spectrum.R). Compare bins 1–4 of the length-eight periodogram
  after converting density to power per bin by dividing by eight and doubling
  only the interior bins. At taper .25 the discrete window energy equals
  R's correction times eight. Use neither padding nor linear detrending.
  R interpolates DC and omits it in the returned result. Quant keeps the
  actual tapered DC ordinate. For a single tapered observation per end
  R's analytical correction can differ from discrete window energy.
* [Welch (1967)](https://doi.org/10.1109/TAU.1967.1161901)
  motivates averaging complete overlapping segments. Base R's mvfft and
  ordinary circular Daniell kernel give the independent controls on two
  length-seven segments with two shared rows, omitting row 13. Smooth
  complex cross products on the full grid before one-sided folding.
  Compare phase of Y times conjugate X, gain from X to Y and magnitude
  squared coherence. Raw single-segment unsmoothed coherence equals one
  wherever both coefficients are resolved. It is not a dependence test.
* A unit sine at four cycles over 32 observations has unit-amplitude
  sinusoidal components of absolute Fourier amplitude 16 at bins 4 and 28.
  Together those bins contribute 0.5. A sine against a cosine at their
  shared positive frequency gives phase −π/2. Swapping them gives π/2.
  A constant has no demeaned power. Reject interior gaps and duplicates
  instead of treating adjacent stored rows as equally spaced observations.

## Reproduction and limits

Use `Rscript finstack-quant/econ/tests/reference/spectrum.R` with base R
4.6.1. The [Rust cases](../series/spectrum.rs) retain the fixed inputs and
targets inline. SHA-256 for the inputs and worksheet follows.

| Input | SHA-256 |
| --- | --- |
| spectrum.rs | `040ba72b7021fb21e7c7178b0fb7fc6831c4c371d2e60082c8e614ed9928a034` |
| spectrum.R | `7737c78333a0d0cae2ae74f3cae9427b9a964d59c4112216b410d1736ca4e5dc` |

The direct transform tabulates one cycle of complex roots for reuse.
Work grows quadratically with segment length for each segment. The shared
work limit applies before allocating the grid. Coefficients with magnitude
at most eight machine epsilons times the absolute sum of the tapered sample
are treated as unresolved zeros. This avoids assigning a direction to
roundoff after cancellation. The power and cross-power estimates use
segment length times the discrete taper energy as divisor. Bins at zero
and at the Nyquist frequency for even lengths are not doubled.
The estimate includes no linear detrending or missing-value interpolation.

The [pinned Julia comparison](../../../../goldens/data/econ/julia/series.md) checks rectangular
density including DC and both phase directions. The taper and Daniell
kernel conventions require separate comparison.
AR spectra, frequency-domain band-pass reconstruction and periodogram
tests are separate variants.
