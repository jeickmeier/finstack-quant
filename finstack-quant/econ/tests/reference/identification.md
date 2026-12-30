# Structural identification and posterior summaries

Stage 9.6 covers D059 and D062–D066, E060 and the identification side of E012
and E061. The shocks module uses the same identification code for the accounting
and resampling parts of D059–D061, E012, E061 and E062. The operations are
`identify` and `summarize_shocks`. Stage 10 supplies posterior draws.

## Independent controls

The fixed numerical targets in `tests/identification.rs` use exact two-variable
algebra and offline base R 4.6.1 linear algebra, adaptive quadrature and
polynomial roots. Replay with
`Rscript --vanilla finstack-quant/econ/tests/reference/identification.R`. These controls do not require the Julia package or any
reference calculation at test time. Absolute tolerance 1e−8 allows for
iteration, quadrature and eigensolver error in these well-conditioned
examples with widely separated leading eigenvalues. Discrete outcomes,
recursive integer structural factors and the finite posterior sample have
exact controls.

The lag matrix has rows (0.4, 0.2), (0, 0.5). The covariance S has rows
(4, 2), (2, 2). Its ordered Cholesky factor C has rows (2, 0), (1, 1). The
one-step response rows are (1, 0.2), (0.5, 0.5). All effects are measured in
series units for one structural standard deviation. These also fix the
orientation of the supplied-factor test after reversing columns and negating
the original first column.

* A-only solves to inverse C with rows (0.5, 0), (−0.5, 1). B-only gives C.
  Unit lower triangular A and diagonal B give A21 = −0.5 and diagonal (2, 1).
  The solver targets the exact lower triangle of A S A′ − B B′, with free
  diagonal entries initialized positive. Zero starting rows and columns
  receive positive free anchors. Reversing the B columns alone yields rows
  (0, 2), (1, 1). A local rank check at relative
  cutoff 1e−10 supplements the order condition. Inconsistent overidentified
  systems fail. The method requires an exact covariance factor and makes no
  claim of global uniqueness among observationally equivalent normalizations.
* For Blanchard–Quah, base R `solve` gives the cumulative multiplier T with
  rows (5/3, 2/3), (0, 2). Solving T B = t(chol(T S T′)) gives impact rows
  (1.972787847664287, −0.3287979746107146) and
  (1.150792911137501, 0.8219949365267865). The long-run upper-right zero
  plus positive diagonal impact signs identifies this same solution. Unit
  roots allow finite-horizon responses but invalidate stationary long-run
  and spectral calculations.

## Restrictions

[Arias, Rubio-Ramírez and Waggoner](https://www.federalreserve.gov/pubs/ifdp/2014/1100/default.htm)
motivate successive Gaussian draws in nullspaces. The implementation orders
columns by decreasing rank of imposed zero rows and projects twice, including
earlier orthonormal columns. It requires feasible sequential nullspaces.
Strict response signs require a signed effect above 1e−10 marginal innovation
standard deviations. Magnitude bounds are closed in series units. Elasticity
bounds constrain signed ratios at the same lag, with log series supplied by
the caller. Unresolved denominators reject the proposal. The seed selects
PCG64 stream zero. The output records all retained impact factors, rotations,
first-failure counts in restriction order and the finite-sample response
envelope. Budget exhaustion is an error. These samples do not establish
sharp analytic bounds or posterior weights.

For the [narrative restrictions](https://ideas.repec.org/a/aea/aecrev/v108y2018i10p2802-29.html)
the two innovations in 2024 and 2025 are precisely the two columns of C.
The impact zero, the one-step magnitude in [0.9, 1.1], the impact ratio in
[0.49, 0.51] and a positive second shock in 2025 orient both columns.
The first shock contributes +1 to the second series in 2024 and the other
contributes zero. Contribution restrictions use the history from the first
innovation through the specified date and compare absolute contributions to
each competitor or their absolute sum. Missing periods, incompatible signs,
an empty nullspace and exhausted budgets have explicit failure controls.

The [Uhlig penalty](https://home.uchicago.edu/huhlig/papers/uhlig.jme.2005.pdf)
uses marginal innovation standard deviations and a slope ratio of 100 for the
wrong sign. All other constraints remain hard. The best feasible proposal
over 32 trials scores −1 for positive impact 2 at standard deviation 2. The
search is finite and can retain soft-sign violations.

## Maximum share

The objective is a principal direction in whitened innovation coordinates
as in the [maximum-share survey](https://www.richmondfed.org/-/media/RichmondFedOrg/publications/research/working_papers/2025/wp25-02.pdf).
For output at forecast horizon two, base R `eigen` applied to the cross-product
of rows (2, 0), (1, 0.2) divided by 5.04 gives share 0.9936610012725074
and signed impact (1.998381322476691, 1.039415311567186). Imposing zero
impact leaves the second direction with share 0.007936507936507938. A range
of horizons averages the separately normalized objectives.

For the band [0, π/2] radians per observation, base R `integrate` with relative
tolerance 1e−12 integrated each real cross-product of the output row of the
complex transfer matrix times C. Dividing the integrated matrix by its trace
and using `eigen` gives share 0.9883010801199057 and signed impact
(1.991066658171612, 1.089944084189939). Production uses composite
trapezoids with 8192 intervals for this control. A tied or zero leading
direction fails identification. Only the target column has economic content.
The remaining directions use an orthogonal Householder completion.

## Proxy inference

The single-instrument specification uses contemporaneous centered proxy
and innovation products. It assumes exclusion of other shocks. Pointwise
Fieller inversion follows the weak-instrument principle of
[Montiel Olea, Stock and Watson](https://www.princeton.edu/~mwatson/papers/JOE_Publication_SVARIV.pdf).
The calculation conditions on fixed lag matrices and uses HC0 covariance
for serially uncorrelated scores. For lag-estimation uncertainty and paired
resampling see shocks. The impact column is normalized to one standard
deviation with positive target impact. The sets instead express responses
per unit target impact. Constant proxies and unresolved normalization fail.

For the eight rows in the tests, write g for the column means of the score
matrix and V for its centered cross-product divided by 64. The strong proxy
gives g = (3, 2) and V with rows (0.125, 0.25), (0.25, 0.5), before any
common rescaling. The squared target t statistic is 72. The impact vector is
(1.897366596101028, 1.264911064067352). Base R `polyroot` with
D = g g′ − qchisq(0.95, 1) V gives the endpoints of the solution of
D11 x² − 2 D12 x + D22 ≤ 0 for the second impact. The strong set is
[0.266182650847658, 0.916855649592162]. The two weak controls give all
real numbers and the two tails ending at 0.6193342261017782 and starting
at 2.594956394042235. Infinite endpoints are absent in the wire result.

## Posterior sample

The [robust posterior mean bounds](https://www.econstor.eu/bitstream/10419/189807/1/CWP611818.pdf)
average the within-group extrema across equally weighted reduced-form
draws. The [Fry–Pagan target](https://www.quantargo.com/help/r/latest/packages/VARsignR/0.1.3/fp.target)
uses standardized distance to the coordinatewise median. The
[Inoue–Kilian joint summary](https://www.sciencedirect.com/science/article/pii/S0304407613001310)
requires comparable joint structural log densities, including any change
of variables, from the posterior model. Equal-sized groups each hold two
paths, (1, 2) and (2, 1), then (3, 4) and (4, 3). Mean bounds are (2, 2)
and (3, 3). All four standardized distances to (2.5, 2.5) tie so input order
selects (1, 2). Densities on the log scale 0, −1, −2, −3 select (1, 2) as
the mode. The highest-density half of the draws spans (1, 1) to (2, 2).
These summaries are conditional on supplied admissible sets and densities.
