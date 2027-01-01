# Strong structural VARMA · 2026-12-29

Quant 0.11.0 development. Stage 9.7, D069 and E091. The pinned
MacroEconometricModels.jl 2.1.0 revision is
`6df1a43128650bef96b84d5391a6262bd93b30b9`.

## Controls specified before implementation

For y(t) = e(t) + 0.5 e(t−1), unit variance gives γ(0)=1.25
and γ(1)=0.5. The reciprocal model has coefficient 2 and variance
0.25, with the same autocovariances. Verify two regimes, conjugate-pair
preservation, mixed roots, conditional shock recovery, near-boundary
rejection and an explicit regime cap. Check numerical results at 1e−9
for direct computations and fixed reference examples, and 1e−6 for
iterative optimizers. Include invalid lag counts, singular inputs and
nonconvergence. Compute the diagnostics separately in R before executing
tests, using Gaussian integrated kernels and linear factor regressions.

## Scope and conventions

The [frozen rows](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv)
and [rendered Julia manual](https://api.friedman.jp/MacroEconometricModels.jl/stable/multivariate/svarma/)
establish scope only. The current rendered page can change independently
of the pin. No upstream implementation, examples or data were used.

| Public Julia operation | Quant entry point on Rust, Python and WASM |
| --- | --- |
| `estimate_svarma` | `svarma`, with explicit estimation method and starting system |
| `ssvarma_filter_shocks` | `svarma` with `method.kind = "filter"`, first regime |
| `fundamentalness_regime` | Each regime's `regime`, `unstable` and `companion_moduli` |
| `blaschke_representations` | `svarma` returns all real root-block subsets, including the empty one |
| `test_fundamentalness` | `fundamentalness` using the generalized spectrum of supplied Wold innovations |
| `test_sufficient_information` | `fundamentalness` with supplied factors and positive lag order |

Use centered observations with time in rows, variables in columns, and
matrix lags from one upwards. The first p observations condition the AR
recursion. The equation uses positive signs for AR and MA terms and a
nonsingular loading H on independent structural shocks of unit variance.
H fixes the starting orientation. Signs and permutations have no unique
economic interpretation. Centering and extracting external factors are
caller responsibilities. No fit implicitly deletes observations.

### Two-sided filter and real root flips

[Gouriéroux, Monfort and Renne](https://www.tse-fr.eu/sites/default/files/TSE/documents/sem2017/gourieroux-gmr_varma_7.pdf)
give the strong non-Gaussian identification argument and two-sided
truncated likelihood in section 4. Quant computes a real Schur form of
the MA inverse companion. Reordering uses a small Sylvester solve and
orthogonal QR change of basis for each adjacent 1×1 or 2×2 block swap.
The stable coordinates start at zero and the explosive coordinates end
at zero. The forward recursion includes the effect of the backward
coordinates. Dropping `trim` rows at both ends gives a common scoring
window for all regimes. Inverse eigenvalues within the specified
tolerance of the unit circle are rejected, as are unstable AR dynamics.

For the real all-pass construction, write A = F + EC, where F shifts
the lagged innovation stack down, E injects the first block, and C is
the horizontal concatenation of the negated MA coefficients. If AQ = QT
is the selected invariant subspace and Σ = HHᵀ, the symmetric Stein
equation is TᵀWT − W = (CQ)ᵀΣ⁻¹(CQ). Put P = QW⁻¹Qᵀ, Ω = Σ + CPCᵀ,
and K = (EΣ − FPCᵀ)Ω⁻¹. Then the new lag j coefficient is −CFʲ⁻¹K.
This follows by equating prediction-error covariances in the two
innovation realizations. The new loading uses the Cholesky factor of
Ω with the original whitened impact orientation. The operation checks
every lag covariance from 0 through q before accepting the transform.
Zero roots are left unchanged. Inseparable selected blocks, singular
Stein systems and a search exceeding either cap fail explicitly.
Conjugates share a mask bit. No claim is made that a repeated eigenvalue
defines a unique invariant subspace. Searches retain the first exact
minimum, without treating that tie break as identification.

For the scalar reciprocal check the first fitted shock after trimming is
−0.5 forward and −0.8125 backward. The hand sample has no implicit
estimated mean. The [Rust cases](../svarma.rs) also use a planted scalar
ARMA(1,1) with loading 2, a mixed triangular VMA, a paired rotation,
a coupled real and conjugate block, and a scalar VMA(2) with two real
zeros. A stable-only forward filter would fail the planted mixed checks.

### Estimation

Full parametric ML uses the specified unit-variance Student law. The
pseudo-likelihood is a unit-variance logistic working density, chosen
because a Gaussian objective cannot separate the observationally
equivalent population spectra. Both use the summed log density less
the retained row count times the log absolute impact determinant and
the sum of the log explosive moduli. This is the GMR truncated objective,
without integration over unobserved endpoint states. Coefficients and
impact are freely estimated inside each pilot root regime. One BFGS
start is used per mask, with the workspace optimizer's 32-parameter
and 300-iteration limits. Failed starts are errors.

For GMM the lag orders of the supplied matrices specify the model.
Estimate a long autoregression by least squares and lag its residuals
as innovation proxies. Instrument all AR and proxy lags with the
specified history of observed outcomes using the existing two-stage
linear GMM solver. Orient the pilot residual covariance with H. In
each spectral basin, minimize the squared norm of the shock moment
means. These include zero means and unit second moments. For
contemporaneous distinct components and ordered component pairs at
lags 1 through p + q use cross-products of powers (1,1), (1,2), (2,1),
(2,2), (1,3) and (3,1), using x²−1 and x³−x for powers two and three.
No second-order-only discrimination is claimed. Moment estimates are
local and the criterion is unweighted. A ranking is not a significance
test.

The [independent R script](svarma.R) uses base R 4.6.1, seed 12132026
for a fixed 40-row scalar simulation, and a trim of three rows per side.
Tests store explicit inputs and never draw this series. For both
likelihoods R profiles the scale by solving the score and uses bounded
scalar optimization on each side of unity. For GMM R uses projected
regressors, cross-products of transformed shock matrices and `nlminb`
with reciprocal parameterization for the explosive branch. This tests
both optimization direction and objective normalization.

| Method | Fundamental MA coefficient | Explosive MA coefficient | Reference objective on each branch |
| --- | ---: | ---: | --- |
| Student ML, ν = 6 | 0.6769406052 | 1.6291903877 | Total log likelihood −50.78431496 and −53.61604682 |
| Logistic pseudo-ML | 0.6731090627 | 1.6284680853 | Total log likelihood −50.61316248 and −53.50053572 |
| 2SLS and shock GMM, three pilot lags | 0.6386814566 | 1.8969491162 | Moment norms squared 0.14107766 and 0.07033039 |

### Fundamentalness

[Chen, Choi and Escanciano (2017)](https://www.econstor.eu/bitstream/10419/195536/1/1015407218.pdf)
equation (3.10) and Appendix A.1 define the integrated generalized
spectral test. The implementation uses a Gaussian integration measure,
an explicit integer Bartlett bandwidth and an upper-tail asymptotic
normal calibration. For each lag pair, center both Gaussian Gram
matrices on the common available time window. The squared products
of contemporaneous innovation inner products supply the variance
weights. Innovation units affect Gaussian kernel distances. The R check
uses dense projection matrices on 12 two-variable rows at bandwidth
four, obtaining distance 4.0008709761, null mean 2.4214625082, variance
2.0294762649, standardized statistic 1.1086704543 and p = 0.1337861861.
Serial misspecification or failure of the independent non-Gaussian shock
assumption can undermine the interpretation.

[Forni and Gambetti (2014)](https://www.sciencedirect.com/science/article/abs/pii/S0304393214000634)
motivate the orthogonality check. Test all supplied lagged factors jointly
in each shock regression with an intercept, using a classical F tail.
The two-lag control compares to base R nested-model ANOVA with (2, 7)
degrees of freedom and p-values 0.8580900409 and 0.9223338830.
These are individual tests without multiplicity correction. They do
not test for all possible omitted information.

### Reproduction and remaining evidence

Run `Rscript --vanilla finstack-quant/econ/tests/reference/svarma.R`.
SHA-256 digests

| File | Digest |
| --- | --- |
| `svarma.R` | `8e5bd528fe1d5dbf28b619ae9b6477c0b0127be6fc70179a63fd4ed064ed618f` |
| `../svarma.rs` | `e919bcb586439687a5e0698f4ac95e7eddd77f4ff810fb654c8de2c691f04b04` |

The [installed Python cases](../../../../finstack-quant-py/tests/test_econ_empirical.py)
and [Node and browser cases](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs)
exercise scalar reciprocal filtering, explicit caps, spectral bandwidth and
sample length. The [shared ordered Schur check](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs)
compares all 18 coupled shock entries to planted values. The [pinned Julia checks](../../../../goldens/data/econ/julia/series.md)
cover the two-variable mixed case, root flips, reciprocal filtering
and individual sufficient-information tests.
The rendered manual's finite-order skew and kurtosis bootstrap is distinct
from the primary paper's generalized spectrum. Embedded PCA extraction,
extra marginal families, stochastic multistarts, intercept estimation,
asymptotic parameter covariance and Julia-specific defaults are outside
these comparisons. D069 and E091 are not a claim of exhaustive parity.

### Execution record

All nine `svarma` cases passed in the native Econ crate run on
29 December 2026. This includes the 3×3 Schur swap, all three iterative
estimators, complementary root covariances and both diagnostics. The
reported comparisons concern these cases only.

The Node public WASM facade passed all three selected cases on the
regenerated package, including the coupled Schur swap. From
`finstack-quant-wasm/` run
`node --test --test-name-pattern='^econ: (svarma|fundamentalness|ordered Schur.*)$' tests/facade/econ.test.mjs`.
The same assertions are available on the shared browser page. Node
execution alone does not establish browser execution.
