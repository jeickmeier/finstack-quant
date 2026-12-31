# Numerical models methodology audit

The original audit covered 37 Rust files on **2026-11-05** at
`7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. The 17 decisions were
accepted on **2026-11-11**. Sections describing observed choices in
the individual records refer to that audit. Dated amendments and
implementation evidence describe subsequent changes.

The [coverage ledger](coverage.json) inventories **53 Rust files** on
**2026-12-30**. It includes 31 algorithm files, 16 support files and
6 test-only files under `finstack-quant/models/src`. The scope covers
`trees/`, `pde/`, the shared crate and type definitions, `schema/` and
`bin/`. The [simulation inventory](../models-monte-carlo/README.md)
covers the shared capture module. The original audit date and source
revision are retained. The inventory base identifies the checkout
before these changes, and each SHA-256 identifies the content reviewed.

## Methodology inventory

| Decision | Calculation | Current method | Evidence and limits |
|---|---|---|---|
| [001](equity-binomial-construction.md#accepted-decision-for-checked-crr-and-leisenreimer-lattices) | Equity, commodity and convertible trees | Strict CRR support and paired probabilities. Leisen–Reimer uses Peizer–Pratt method 2 at odd counts and binomial inversion at even counts. | Expiry, zero volatility, work limits, both parities and small premiums. |
| [002](dividends-and-lattice-exercise.md#accepted-decision-for-checked-escrowed-dividends-and-lattice-exercise) | Dated dividends and lattice exercise | Ex-date claims use payment-date discounts, one reserve horizon and exact ACT/365F nodes. Cum and ex exercise can differ at one node. | Delayed payments and phase-specific exercise. The equity date and amount input expresses same-day cash only. |
| [003](tree-discounting-and-induction.md#accepted-decision-for-checked-tree-discounting-and-rollback) | Discounting and induction | Departures carry a signed rate, base discount, original spread quote and applied factor. Maturity carries the centered state without a synthetic rate. | Independent discounts, spread conversions and finite-tree cash and callback panels. |
| [004](ho-lee-curve-fit.md#accepted-decision-for-checked-holee-curve-fitting) | Ho–Lee | Binary normal shifts fit origin-relative targets. Continuous drift uses a log-space fit. Other conventions use bounded quote solves. | Two-step quotes, deterministic limit, compounding domains and failed recalibration. |
| [005](bdt-lognormal-curve-fit.md#accepted-decision-for-checked-bdt-curve-fitting) | Black–Derman–Toy | Strictly decreasing targets and an unclamped positive log-rate fit with one stored-lattice replay gate. | The 50- and 200-step panels include final departing quotes and centered terminal factors. |
| [006](black-karasinski-trinomial.md#accepted-decision-for-checked-bk-trinomial-fitting) | Black–Karasinski | Conditional OU moments determine spacing and inward branches at the active cap. Positive rates share the log-center fit. | Dense three-moment transition references and independent departure and terminal panels. |
| [007](hull-white-event-grid-and-affine-bonds.md#accepted-decision-for-checked-hullwhite-event-lattices-and-node-bonds) | Hull–White | Exact event knots, OU transitions and continuous base fitting. Deterministic intervals contract existing states. Affine bonds use integrated covariance. | State prices and exact anchors. Curve checks cover sampled points and origin. |
| [008](rates-credit-marginal-calibration.md#accepted-decision-for-checked-rates-credit-marginal-calibration) | Rates and credit marginals | Centered binary support, one state on a deterministic axis, variance retention and hazard floor limits, local integrated-hazard fit and replay. | Signed rates, tiny and zero losses, floor mass and variance diagnostics. |
| [009](rates-credit-coupling-and-sampling.md#accepted-decision-for-checked-rates-credit-coupling-and-path-sampling) | Coupling and sampling | Stochastic pairs require a feasible Pearson correlation. Degenerate pairs require absence. Rollback and indexed Philox sampling share the Bernoulli law. | Independent bounds, half-open cuts, antithetic draws and checkpoint replay. |
| [010](rates-credit-coupon-folding.md#accepted-decision-for-checked-joint-credit-rollback-and-coupon-folding) | Joint credit cashflows | Rate-only conditional bonds project the index. Joint unit claims fold a full eligible payment to fixing. The product applies fixing-interval survival once. | Independent correlated coupon and joint claim values. Intervening exercise makes the term-loan fold ineligible. |
| [011](pde-grids-interpolation-and-greeks.md#accepted-decision-for-checked-pde-grids-interpolation-and-coordinate-greeks) | PDE grids and Greeks | Closed-domain interpolation and interpolated quadratic nodal derivatives. The barrier adapter queries its actual interior axis. | Affine and quadratic fields, extreme spans, signed equity positions and barrier monitoring. |
| [012](pde-spatial-stencils.md#accepted-decision-for-checked-directional-and-mixed-pde-stencils) | PDE spatial operators | Exact diffusion admissibility and inclusive central-to-upwind switch. The mixed derivative uses the tensor product of nonuniform first derivatives. | Cone and switch boundaries, asymmetric mixed field and drift-dominated examples. |
| [013](pde-boundary-elimination.md#accepted-decision-for-checked-pde-boundary-elimination-and-reconstruction) | PDE edges | Shared affine elimination and reconstruction, explicit x ownership at corners and a solved lower variance edge for Heston. | Affine and exponential closures, changing forms and monitoring phases. |
| [014](theta-time-march-and-thomas.md#accepted-decision-for-checked-theta-marching-and-tridiagonal-solves) | Theta time stepping and tridiagonal solves | Theta from ½ to 1, full implicit startup intervals and one checked Thomas kernel. Edge data follow the applicable endpoint and observation phase. | Tiny nonzero pivots, componentwise residual rejection, vanilla premiums and eight continuous barrier prices. |
| [015](pde-exercise-projection.md#accepted-decision-for-checked-grid-based-pde-exercise) | American and Bermudan projection | American solves at N, 2N and 4N project at every receiving knot. The combined field and eligible literal spot retain the payoff floor. Bermudan uses one grid with exact exercise knots. | Continuous-exercise price and Greek references, joint space-time refinement and two-date quadrature. |
| [016](mcs-adi-time-march.md#accepted-decision-for-checked-modified-craigsneyd-adi) | Modified Craig–Sneyd ADI | Theta ⅓, four directional sweeps and two factorized implicit substeps per damped parent. Publication waits for both substeps. | Stage behavior, independent heat solutions and Heston price and Greek refinement. |
| [017](black-scholes-and-heston-pde-bridges.md#accepted-decision-for-checked-pde-coefficient-bridges) | Black–Scholes and Heston bridges | Immutable inputs, log-spot coefficients, checked diffusion products and deterministic limits. Heston solves the limiting equation at zero variance. | QuantLib and independent Fourier values, both correlation signs and zero variance starts on either side of the Feller boundary. |

## Production choices and cost

The [American equity solver](../../../../finstack-quant/valuations/equity/src/equity_option/pricing/pde.rs)
uses 200 spatial nodes and 100 base intervals. The 2026-12-30
[exercise amendment](pde-exercise-projection.md#reconciliation-on-2026-12-30)
requires 700 projected intervals in total and three interior fields.
Each grid starts with four full backward-Euler steps. Exercise brackets
come from the finest grid. European and Bermudan solves use a single grid.

The [European Heston solver](../../../../finstack-quant/valuations/equity/src/equity_option/pricing/pde2d.rs)
uses 200 × 80 spatial nodes and 100 parent intervals. Splitting the
first two parents gives 102 executed intervals. The 2026-12-30
[zero-variance amendment](black-scholes-and-heston-pde-bridges.md#reconciliation-on-2026-12-30)
retains spot transport, inward variance drift and reaction at the
degenerate edge. The upper variance closure stays linear.

## Evidence limits

The records report independent reference values, controls and validation
limits. Scoped Rust checks cover the pricing cases identified in each
record. Product owners select clocks, quotes, exercise and recovery rights.
Rates-only bond and swaption paths apply level corrections near exercise
crossings. The joint lattice decides node by node. See the
[bond exercise record](../valuations-bonds/04-rates-tree-exercise.md)
for the distinction.

The independent checks establish accuracy only for the stated products,
meshes and regimes. In particular, a marginal replay cannot establish joint
option accuracy. Full curve snapshot identity, identified dividends through
the equity adapter and wider external price, risk and host comparisons
remain separate qualification questions. The [Thomas residual](theta-time-march-and-thomas.md#reconciliation-on-2026-12-30)
for a scaled subnormal tail applies before conversion to binary64 grid
storage. The ADI solver rescales the time width and both directional operators
together when a standalone fractional weight would be subnormal.

See the [reference catalogue](../../../REFERENCES.md) for
method sources.
