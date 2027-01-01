# Econ stage 12 · Structural macroeconomics and policy

Historical stage plan · [Remaining validation](../todo/ECON-2026-12-31-VALIDATION.md) ·
[Verified comparisons](../complete/ECON-2026-12-13-PARITY-CLOSEOUT.md) ·
[Statistical and numerical audit](../complete/ECON-2026-12-13-NUMERICAL-AUDIT.md)

Planned for `finstack-quant-econ`. The scope follows the 30
[structural guides](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/v2.1.0/docs/src/structural)
and the [public API inventory](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/structural.md)
at v2.1.0. Derive equations and algorithms from published methods. Author
original calibrations, examples and expected values. Keep a model register
matching each documented preset to its paper, variables, timing, units,
calibration, applicable solvers and independent replication.

## Delivery contract

Start with a researcher specifying, solving and shocking one linear economy
in all three hosts. Grow `econ::structural` around that working example.
Ship each method with typed inputs, results, diagnostics and examples.
Use a Rust `ModelSpec` builder and a checked `Solution` with labelled state,
control, shock, observable and date axes. Expose the same operations through
PyO3 and typed stubs, and through the WASM facade and generated TypeScript.
For example, `impulse_response` becomes `impulseResponse`. Keep parsing,
derivatives, solvers, validation and random streams in Rust. Persist
declarations and results through 13.6. Recompile execution plans on load.

Run the sparse and dense numerical qualification in 13.3 alongside the
first corresponding economic example. Benchmark a scalar autoregression,
a three-equation New Keynesian system and a growing household grid. Log
wall time, peak storage, iterations and equation errors separately for
compilation, solution and repeated shocks. A faster solver must satisfy
the same residual and economic feasibility criteria.

Before allocating, check dimensions and estimate peak bytes for sparse
fill, derivative tensors, grids, stacked horizons, particle populations and
host copies. Publish measured limits per host. Offer bounded batches and
summary outputs with reproducible indexing from 13.4. Exercise the smallest
scientifically meaningful case in a browser worker, Node, Python and Rust.
Reject oversized jobs before allocation. Never shorten horizons, thin draws
or reduce approximation order implicitly. A native-only numerical dependency
leaves that method open until a portable implementation passes the same cases.

## Milestones

### 12.1 Specify an economy and find its steady state

Requires stage 7 contracts and 13.3 for nonlinear roots. Cover the public
`@block`, `@model` and `@agent` workflows with typed declarations. Combine
parameter restrictions, dated variables, shock processes, conditional
expectations, information sets, market clearing, calibration targets and
agent objectives. Derive first-order conditions and timing shifts. Lower to
a checked intermediate representation with symbol identities, dependency
order, source locations, sparsity, residuals and derivatives. Execute only
validated operations. Keep observation and prior declarations separate.

Support custom blocks, processes, grids, information costs and agent laws
by composition. Allow Rust extensions to transform the representation,
then revalidate it. Demonstrate a custom block from all hosts without
executing host code inside the solver.

Accept analytic steady states after residual checks. Cover NonlinearSolve
use cases with scaled Newton and trust-region methods. Require residual
and feasibility tests even if the step is tiny. For `x² = 4` with `x > 0`
recover 2 and derivative 4. Reject unknown names, timing conflicts,
underdetermined systems and infeasible calibration with equation labels.

### 12.2 Solve linear models and test shock recoverability

Requires 12.1 and a qualified ordered generalized Schur decomposition
from 13.3. Linearize around the checked equilibrium. Implement
[Sims](https://collaborate.princeton.edu/en/publications/solving-linear-rational-expectations-models/),
Klein and Blanchard–Kahn solutions with explicit state ordering. Validate
sparse reduction against dense solutions. Report root counts, rank,
existence, uniqueness and near-boundary sensitivity over parameter grids.
Treat infinite and coincident zero eigenvalue pairs separately.

Deliver simulation, responses, forecasts, moments, variance shares and
historical decomposition given shocks. With 10.1 construct the ABCD
state-space system, reduce redundant states, test Rosenbrock zeros,
compute Riccati innovations and rank observable subsets for recoverability.
Compare levels and differences. Use 9.4 and 9.6 to quantify finite-lag VAR
and structural VAR distortion.

For `x(t) = 0.8 x(t−1) + 0.3 e(t)` with unit white noise, require variance
0.25 and impulse values 0.3, 0.24 and 0.192 starting on impact. Removing
all informative observations must flag lost recoverability. Include
indeterminate and explosive examples. Suppress stationary moments at a
unit root.

### 12.3 Add higher orders and recursive utility

Requires 12.2, structured Sylvester solves from 13.3 and common shocks
from 13.4. Extend [second-order perturbation](https://faculty.wcas.northwestern.edu/lchrist/papers/perturbation.pdf)
through order three. Differentiate by equation, exploit tensor symmetry,
record factorial conventions and propagate pruned states by order. Return
risk corrections, moments and generalized responses using paired paths.
For Epstein–Zin preferences distinguish deterministic and risky steady
states. Add continuation values, pricing kernels, long-run risks, nominal
bond prices, yield curves and term premia via Gaussian quadrature.

Verify derivatives on cubic polynomials and against independent directional
differences. The linear fixture must have zero higher derivatives and
unchanged responses at every order. With constant discount factor 0.98,
a two-period zero-coupon claim costs 0.9604. Check zero-risk convergence,
recursion residuals and quadrature refinement. Fail on singular recursions
or invalid utility domains.

### 12.4 Solve constrained transitions

Requires 12.2 for [OccBin](https://www.federalreserve.gov/econres/feds/occbin-a-toolkit-for-solving-dynamic-models-with-occasionally-binding-constraints-easily.htm)
and 12.1 plus 13.3 for deterministic perfect foresight. Iterate binding
and slack regimes for one and multiple constraints. Support simultaneous
events, anticipated news, surprise shocks, initial histories and terminal
conditions. Solve stacked nonlinear paths with block or sparse Newton steps.
Cover PATHSolver mixed complementarity through projected semismooth solves
and JuMP/Ipopt and MadNLP constrained optimization through typed objectives,
bounds, nonlinear constraints and sparse interior-point steps. Qualify
these capabilities independently of the Julia packages.

Return active dates, multipliers, residuals and terminal errors. Check that
a never-binding path recovers the unconstrained solution. Enumerate regimes
on a short horizon. Minimizing `(x + 2)² / 2` subject to `x ≥ 0` gives
`x = 0` and lower-bound multiplier 2. Reject cycles, inconsistent bounds,
failed complementarity and truncation before the claimed return to slack.

### 12.5 Solve global decisions and endogenous default

Requires 12.1 and 13.3. Add Bellman declarations, value and policy iteration,
Howard improvement and Anderson acceleration. For spectral projection,
qualify tensor Chebyshev and anisotropic, adaptive
[Smolyak grids](https://www.nber.org/papers/w19326),
interpolation, normal quadrature and damped collocation. Report domain
escapes, refinement history and out-of-sample Euler and Bellman residuals.
Use 13.4 for common-path nonlinear impulses.

Build [sovereign default](https://pubs.aeaweb.org/doi/10.1257/aer.98.3.690)
examples with exclusion, re-entry, recovery, risk-sensitive lenders and
short or long debt. Solve policies and bond schedules jointly using discrete
search, continuous interpolation, Chatterjee–Eyigungor shock integration
and taste shocks. Deliver debt revenue curves, spreads and event studies.

Compare a small finite economy to exhaustive stationary-policy enumeration.
Recover unit variance under standard normal quadrature and price 25/26 for
a default-free unit payoff one period ahead at a risk-free rate of 0.04.
Require independent pricing and decision residuals. Reject singular bases
and false convergence from a stable price grid with changing policies.

### 12.6 Estimate, identify and validate structural models

Start with 12.2 and 10.1. Bind `@observe` and `@priors` equivalents by
label, including lags, survey expectations, offsets, trends, prefiltering,
measurement error, missing observations, transforms and prior Jacobians.
Use 13.3 for maximum likelihood and posterior modes. Differentiate implicit
solutions and the Kalman likelihood. Report identification rank, parameter
sensitivity, curvature, innovation diagnostics, smoothed states and shocks,
and historical contributions including initial conditions.

Add the following independently testable extensions.

- With 10.6 and 13.4 add random-walk Metropolis, HMC, NUTS and
  [tempered sequential Monte Carlo](https://www.federalreserve.gov/econres/feds/sequential-monte-carlo-sampling-for-dsge-models.htm).
  With 12.3 or 12.5 add nonlinear filtering, particle likelihoods,
  nested SMC², delayed acceptance and particle count adaptation. Report
  chain diagnostics, effective sample sizes, prior overlap, marginal
  likelihoods and prior and posterior predictive checks. Compare stored
  evidence with bridge sampling, Geweke and Laplace estimates where valid.
- Match impulse responses, autocovariances and simulated moments using
  9.6 or 9.8 targets, explicit weighting and shared draws. With 9.4 and
  10.7 add [DSGE-VAR](https://onlinelibrary.wiley.com/doi/full/10.1111/j.1468-2354.2004.00139.x)
  population moments, prior strength, marginal density, hierarchical
  estimation and structural rotations. Extend likelihoods to the realizations
  from 12.7 and 12.9 once available.

Compare a short Gaussian sample to its direct joint density with one date
missing. Check scores by finite differences, particle estimates against
Kalman within prespecified Monte Carlo error and exact response matching
on noiseless targets. Two parameters entering only through their sum
must fail the full-column-rank test.
Flag collapsed weights, incompatible shock scales and unreliable evidence.

### 12.7 Aggregate heterogeneous households, firms and labour markets

Requires 12.1 and 12.5. Start with consumption and saving under borrowing
limits, [endogenous grids](https://www.nber.org/papers/t0309),
discrete-continuous choices, adaptive histograms and invariant
distributions. Add bond and capital clearing, firms,
intermediaries, two assets, multiple populations and heterogeneous-agent
New Keynesian economies. Include search, matching, bargaining, vacancies,
employment flows and endogenous Markov transitions.

Implement [sequence-space Jacobians](https://www.nber.org/papers/w26123)
via the fake-news algorithm and block chain rules. Solve market-clearing
paths, nonlinear transitions after one-time shocks and second-order
responses. Include a search-and-matching economy with heterogeneous
households and test how vacancies react to a productivity shock under
alternative wage rules. Couple 12.2 and 10.1 for Ho–Kalman realization
and estimation.
Compare Reiter projection, Winberry parametric density dynamics and
[Krusell–Smith](https://www.journals.uchicago.edu/doi/10.1086/250034)
forecast laws with a Den Haan multistep forecast audit.

Validate the stationary histogram against direct transition-matrix
iteration. Check mass, nonnegativity, borrowing-limit inequalities and
aggregate resources under grid refinement. Independently perturb dated
prices and transition probabilities and recompute entire paths to check
Jacobian columns. With separation 0.02 and job finding 0.18, stationary
unemployment must be 0.10. Reject nonunique invariant laws without an
initial distribution or an explicit selection.

### 12.8 Add generations and continuous time

[Perpetual-youth models](https://www.nber.org/papers/w1389) require 12.2.
Add mortality, annuities, public debt, stationary root selection, saddle
paths and monetary extensions.
With 12.7 solve finite-age households backward and propagate cohort masses
forward with survival, retirement and pensions. Use 12.4 to shoot for a
clearing capital path after reform.

For [continuous time](https://www.nber.org/papers/w23732) use 12.7 and
13.3 sparse solves. Construct an upwind Hamilton–Jacobi–Bellman operator
with state constraints and the corresponding forward Kolmogorov equation.
Solve one-asset equilibria and transitions, then two-asset stationary
economies. Report grid weights, boundary flux and aggregate clearing.

Verify terminal consumption exhausts resources without bequests or a
terminal debt allowance. Reconcile pension flows and population weights.
The row generator `[[-2, 2], [1, -1]]` has invariant mass `[1/3, 2/3]`.
Reject negative transition intensities, escaping mass, unselected roots
and paths sensitive to unresolved terminal or grid boundaries.

### 12.9 Model attention and dispersed information

Requires 12.2 and 10.1. Solve multivariate linear-quadratic Gaussian
[rational inattention](https://pubs.aeaweb.org/doi/10.1257/jel.20211524)
with information prices or capacity constraints, whitening, water filling
and innovation accounting. Add forward-backward dynamic attention under
uncertainty and capacity shocks, coupled strategic attention across blocks
and consensus forecast-revision diagnostics. Combine with 12.7 for
anticipation effects, endogenous household gains and discrete choices.

Implement sticky-information cohorts, Meyer-Gohde moving-average recursion
and Whittle likelihood. For dispersed information, solve the moving-average
fixed point with separate common and private noise. Feed state-space
representations to 12.6 for estimation.

With scalar Gaussian prior variance 4 and one bit of information the
posterior variance is 1 under optimal quadratic loss. Check zero capacity,
full updating and identical public signals against limiting solutions.
Compare forecast-revision slopes to a long independent simulation. Flag
indefinite covariance matrices, infeasible information budgets, persistent
fixed-point residuals and moving-average truncation error.

### 12.10 Compare policy rules, perturbations and model banks

Start when 12.2 and 9.6 are usable. Build one dated projection with
explicit shock units, decision dates, information vintages, outcome and
instrument axes. Land all 19 counterfactual capabilities in five batches.

| Families | Deliverables and prerequisites |
| --- | --- |
| 1–5 | Shared projection kernel, rule and loss builders, model adapters from 12.2 and 12.7, empirical causal responses from 9.6 and 9.8, and forecast adapters with fixed or paired baselines |
| 6–9 | Stacked response targets with Christiano–Trabandt–Walentin covariance, policy news shocks from structural models, heterogeneous-agent sequence effects from 12.7 and behavioural expectation transformations |
| 10–12 | [McKay–Wolf](https://www.nber.org/papers/w30358) rule changes, optimal policy projections and Wold second moments including uncertainty about responses and innovations |
| 13–16 | [Optimal policy perturbations](https://pubs.aeaweb.org/doi/10.1257/aer.20220581), uncertainty propagation with signed interval endpoints, constrained choices via 13.3, and decision-by-decision revisions with time-consistency checks |
| 17–19 | [Caravello–McKay–Wolf](https://www.nber.org/papers/w32988) model-bank quasi-posteriors and averaging via 12.6, historical and conditional paths, spanning and forecast sufficiency diagnostics |

Construct observationally equivalent short-run responses in two economies
with different long-run effects. Quantify the sensitivity of policy paths
to news horizons, cognitive discounting and sticky expectations. Fit shock
loadings by restricted generalized least squares. Use quasi-posterior
sampling and marginal evidence to construct model weights.
Disclose covariance regularization and propagate model and parameter
uncertainty separately. Equal priors and equal evidence must imply equal
weights. Test horizon ordering by permuting labels and restoring them.

Test the unchanged rule against baseline paths. For outcomes `[1, 2]`,
direction `[1, 1]` and unweighted sum of squares, the optimal shift is
−1.5 with loss 0.5. A floor of −1 gives loss 1. Compare full-rank results
to a direct model re-solve. Report rank, implementation errors, active
bounds, uncertainty and model weights. Distinguish best approximations
from exact enforcement. Reject mismatched dates, incompatible bank members,
future data in decision sets and unsupported exact policy changes.

## Evidence to close stage 12

Ship one New Keynesian policy study from declared equations through
measurement, estimation and rate-rule comparison. Reproduce its linear
solution in an independent solver with a separately entered calibration.
Extend the study with an occasionally binding lower bound and a
heterogeneous household block. Attribute changes to each extension
individually. Run the study on installed Quant packages without reference
runtimes. Archive inputs, diagnostics, independent reference provenance
and approximation errors by method alongside the preset register.
