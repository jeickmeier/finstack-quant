# Linear states and steady prediction · 29 December 2026

Quant 0.11.0 development, S10.1. D082, E072 and E086 in the
[frozen inventory](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv)
have case-level evidence here. The comparison target is
[MacroEconometricModels.jl v2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
These checks concern the fixed-parameter system. The component estimator
owns parameter mappings and fitted models.

## Timing and information

The [linear state request](../../src/linear_states/inference.rs) supplies
one regular observation block per date, with a separate availability mask.
Keep a finite placeholder in every absent cell. Only available measurements
and their corresponding loading, offset and covariance rows participate.
An empty date contributes zero log density and advances the dynamics.
All wire matrices are row-major. Date is the outer axis, including when
a path replaces fixed loadings through the last forecast date.

For a state x with predicted mean a and covariance P at date t, the
measurement is d + Zx + v and the next state is c + Tx + w. The joint
covariance of (w, v) has diagonal blocks Q and R and upper-right block
C. These inputs are already in state and measurement coordinates.
Disturbance pairs are independent across dates. Following the
[correlated-noise timing](https://www.imm.dtu.dk/courses/02421/lectures/2025/Lecture12.pdf),
on retained measurement rows write F = ZPZᵀ + R and e = y − d − Za.

- The current [Kalman update](https://cs-www.cs.yale.edu/homes/yry/readings/general/Kalman1960.pdf)
  uses K = PZᵀF⁻¹, filtered mean a + Ke and covariance P − KFKᵀ.
- The next prediction uses L = (TPZᵀ + C)F⁻¹. Its mean is c + Ta + Le
  and its covariance P₊ = TPTᵀ + Q − LFLᵀ. The two formulas differ
  because observing v also updates the shock driving the next state.
- The conditional cross moment between the two states is
  D = PTᵀ − KFLᵀ. The smoother adds DP₊⁺ times the next smoothed
  mean's departure from its prediction. Its covariance adds
  DP₊⁺(P₊ˢ − P₊)P₊⁺Dᵀ, using the supported coordinates of P₊.
  Smoothed signals include d and Zx on every in-sample date and exclude v.

The [joint construction](../../src/linear_states/system.rs) realizes these
identities by augmenting x with (w, v) whenever C is nonzero. The
[existing kernel](../../src/series/state_space.rs) then applies Joseph
updates and Rauch–Tung–Striebel smoothing on that joint state. Inverse
notation above denotes solves. The closed-loop map T − LZ must have
spectral radius below one with a numerical margin for a
[steady-state solution](../../src/linear_states/riccati.rs). We report
the maximum absolute entry of the covariance fixed-point residual after
scaling each axis by its larger standard deviation across the covariance
and its image. A coordinate with zero variance in both has zero residual.

## Initial conditions and likelihood

- Explicit and finite large-variance starts use the first measurement
  immediately. Large variance replaces the supplied covariance by a
  positive scalar times the identity. Stationary starts solve the mean
  equation and sum the Lyapunov series by doubling, requiring decay of
  transition powers even on coordinates with no innovations. Check the
  residual and positive semidefiniteness before filtering.
- The [flat-prior implementation](../../src/linear_states/diffuse.rs)
  follows the [augmented regression approach](https://www.econstor.eu/bitstream/10419/86977/1/08-040.pdf)
  with unknown initial coordinates in their stated units. Their supplied
  covariance rows and columns are replaced by diffuse directions. A unit
  auxiliary covariance keeps direct exact readings nonsingular. Integrating
  the initial effects against Lebesgue measure removes this auxiliary
  covariance, since convolving a flat measure with a proper normal leaves
  it unchanged. No large numerical prior approximates the flat case.
- With innovation design U and proper auxiliary covariance F, accumulate
  J = Σ UᵀF⁻¹U and b = Σ UᵀF⁻¹e. At each prefix the mean adjustment is
  A J⁺b for the corresponding sensitivity A. The finite covariance adjustment
  is A(J⁺ − N)Aᵀ where N projects onto the nullspace of J. The coefficient
  of infinite variance is ANAᵀ. The subtraction removes auxiliary variance
  still present on unidentified directions. Propagate A with the same
  filtering, smoothing and prediction maps as the auxiliary means.
- On the full sample all diffuse directions must be identified. Integrating
  r effects adds (r log(2π) − log det J + bᵀJ⁻¹b)/2 to the auxiliary log
  likelihood. The implementation updates the minimized sum of squares
  about its new optimum to avoid subtracting large raw squares. Dates with
  partial identification use the positive spectrum and rank of accumulated
  information. Report the number of observed cells less r. The normalization
  depends on the parameterization of the flat initial coordinates.
- Proper measurement updates require full innovation rank after selecting
  cells. The condition diagnostic is the largest over smallest eigenvalue
  of the innovation correlation. Smoothing uses independent coordinates of
  the predicted state. Any diagonal addition to R must be explicit. It
  cannot authorize an invalid original joint covariance. The kernel
  reconciles roundoff in computed covariance bounds as documented in its
  source. It never adds automatic measurement noise.

## Independent controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/linear_states.R`.
The [base R 4.6.1 worksheet](linear_states.R) forms full joint covariances
and uses direct Gaussian conditioning on each prefix and the entire
sample. The [Rust cases](../linear_states.rs) compare fixed values. The
absolute allowance of 2e−11 covers repeated matrix factorizations on small,
well-scaled examples and the separate 1e−13 Riccati stopping residual.
Masks, retained counts, factor ranks and failure decisions are exact.

- A scalar level starts with variance one and mean zero. Observing four
  with noise variance three gives gain 0.25, mean one and variance 0.75.
  With process variance 0.25, the next missing date retains mean one
  and has variance one. An explicit zero cross block gives the same result.
  With C = 0.5 the next prediction becomes 1.5 with variance 0.6875.
  Compare all four dates, the log likelihood and two forecasts.
- Two measurement rows with changing slopes, correlated measurement
  errors and complementary missing entries test submatrix selection.
  Two duplicate exact sensors fail. Adding 0.5 to each measurement
  variance gives eigenvalues 2.5 and 0.5, hence condition five.
- Two sensors of the same unit-variance state with independent unit-variance
  noise have correlation 0.5. The condition number stays at three when the
  second sensor changes units by a factor of one million. With only one
  sensor observed on the next date, the condition number is one.
- A scalar stable transition 0.5 with offset one and process variance
  three has stationary mean two and variance four. In a second system
  the first state equals one plus the previous second state, and the
  second equals two plus unit noise. These consecutive independent
  shocks give identity stationary covariance despite singular Q.
- A flat initial random walk observed twice after a missing date has
  one independent increment. Its variance is 3 + 3 + 0.25. The R sheet
  checks every smoothed level against direct generalized least squares.
  A second flat-prior case with two static coefficients uses ordinary
  regression of three levels on a constant and time. It identifies the
  two initial directions on successive dates.
- For the correlated scalar steady-state example the prediction
  equation reduces to P² + 0.75P − 0.5 = 0. Check the positive root,
  both gains and closed-loop radius. Also reject a zero-residual
  covariance under unstable unexcited dynamics.

The [Julia comparison](../../../../goldens/data/econ/julia/latent_extended.md) covers both scalar
steady states and a conditional Gaussian example. Singular
measurement densities, an unresolved diffuse subspace at the sample end,
and time-varying transition and shock covariance matrices are outside
these cases. For k states and m measurements the correlated implementation
uses 2k + m joint coordinates, with cubic dense work and quadratic stored
moments per date. The exact diffuse procedure also stores innovation
updates and, for full results, the smoothing sensitivities.

| File | SHA-256 |
| --- | --- |
| linear_states.R | `c77c5d9c4330f2d9ccaaef537c01619e1e67716625460d903a91c98cb8385d1d` |
| linear_states.rs (tests) | `5ea9c2973910a12bc22d5f0d689f7637e750fb46cc4004741b6ec96a78ecc1c8` |
