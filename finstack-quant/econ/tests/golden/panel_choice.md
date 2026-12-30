# Panel choice and finite rational inattention · 2026-12-29

Stage 8.6, Quant 0.11 development against MacroEconometricModels.jl
v2.1.0 at 6df1a43128650bef96b84d5391a6262bd93b30b9. Scope references
are [panel choice](https://api.friedman.jp/MacroEconometricModels.jl/stable/regression/panel_binary_choice/)
and the [public choice API](https://api.friedman.jp/MacroEconometricModels.jl/stable/api/regression/).
Live manuals can differ from the pinned release.

## Predeclared fixed controls

- D018/E105. Pooling three successes in four gives intercept log(3) or
  qnorm(.75). With four switching pairs, x = (0,1), and success on
  the second date in three pairs, conditioning on pair totals gives a
  binomial slope log(3), SE sqrt(4/3), log likelihood −2.249340578475233.
  A constant-outcome pair contributes no slope information. Compare labels,
  dropped entities and counts exactly, coefficients to 1e−6, and numeric
  information standard errors to 1e−5. Reject duplicate dates and conditional
  probit. See [Chamberlain 1980](https://doi.org/10.2307/2297110) and
  [Mundlak 1978](https://doi.org/10.2307/1913646).
- Repeated binary pairs (three 00, three 11, one 10, one 01) attain
  P(11) = P(00) = 3/8 at intercept zero. Independent R 4.6.1 generated a
  20-node standard-normal rule by diagonalizing the symmetric Jacobi matrix
  with zero diagonal and off-diagonal sqrt(1:19). Weights are squares of
  the first eigenvector row. Solving E[F(sigma Z)^2] = 3/8 by uniroot
  gives 2.666677840621628 (logit) and 1.553414659746276 (probit). Compare
  scales to 1e−5 at the same quadrature order, log likelihood to 1e−8.
- E106. Under equally probable states, values log(3) for the matching
  choice and zero otherwise, and unit price per nat, symmetry gives
  equal marginal shares, conditional hit probability .75 and information
  .130812035941137 nat. The capacity inversion must recover price one.
  The same conditional frequencies in two environments identify the
  coefficient log(3) on a unit match indicator. Compare fixed points to
  1e−9, likelihood estimates to 1e−6. See [Matějka and McKay 2015](https://doi.org/10.1257/aer.20130047).

## Further fixed controls

- In the two-success triples with x = (0, 0, 1), two of three entities
  select the last date. Each two-date subset has probability 1/3 at
  zero slope. The conditional log likelihood is −3 log(3), with score
  zero at its maximum. Use the same slope and likelihood tolerances.
- Duplicating the eight binary pairs at x = (−1.5, −0.5) and again at
  x = (0.5, 1.5) gives the same response frequencies for the two Mundlak
  means. Both within and mean slopes are zero. Each block contributes
  6 log(3/8) + 2 log(1/8) = −10.043858601430028.
- A three-state matching menu with utility log(4) on the diagonal and
  prior (2/5, 7/20, 1/4) has optimum marginal shares (14, 11, 5)/30.
  The first-order conditions make 1 + 3q proportional to state masses.
  Removing the third action leaves shares (5, 4)/9 by the same rule.
  The absolute shift in log odds is |log(5/4) − log(14/11)| or
  0.01801850550267828. Compare to 1e−9. For the two-environment match
  sample the binomial information is 3, giving slope SE 0.5773502691896257
  and conditional log likelihood −8.997362313900933.
- The [offline R controls](panel_choice.R) independently solve bivariate
  Bernoulli moment equations for a Mundlak example with nonzero coefficients.
  The first block has x = (−1, 1) and response pattern counts (3, 2, 1, 2)
  in order (00, 01, 10, 11). The second block has x = (0, 2) with counts
  (2, 2, 1, 3). Their fitted indices are (μ, 0) and (0, −μ) by symmetry.
  Slope and mean slope both equal −μ/2, with opposite intercept. At order 20,
  logit gives slope 0.34657359027997475 and scale 1.3783849490336646.
  Probit gives slope 0.20614113728227529 and scale 0.8210572400154297.
  Both attain log likelihood −21.134213490389154.
- With prior (2/5, 3/5), two-state matching at utility log(3) yields
  marginal shares (.3, .7) and hit probabilities (9/16, 7/8). Treat
  counts ((9, 7), (1, 7)) as conditional on their state, independently
  of the subjective prior. The log likelihood is −13.979188606474825.
  Use the same likelihood, slope and scale tolerances as above.
- Holding entity means fixed in the nonzero Mundlak case, R independently
  differentiates the fitted cell law and uses multinomial information
  for delta-method uncertainty. Logit has mean partial effect
  0.061946487705883735 and SE 0.07293687464578114. Probit gives
  0.06198631132817759 and 0.07308106794243663. Compare effects to 1e−6
  and their errors to 1e−5 to allow numerical differentiation.

## Scope and conventions

Conditional fits factor out unrestricted entity intercepts and exclude
constant-outcome entities before scaling. Use sorted unique signed 32-bit
entity and period keys. A control at both identifier limits retains the
same conditional slope under an entity offset of 10¹² and a discarded
constant-outcome entity with predictors at 10⁹⁹.

Pooled standard errors assume independent observations. Gaussian intercept
fits assume independent entities and use a common integration node within
each entity. Mundlak fits add every entity mean and require full rank.
The integrated probabilities and mean partial effects use the population
distribution of the intercept. All likelihood standard errors use local
observed information. Inference assumes regular optima.

The attention policy uses natural logs, so one bit equals log(2) nats.
The prior is over states and the marginal distribution over actions is
endogenous. Fixed-point iteration starts from uniform shares. Choices
below 10⁻¹⁵ marginal mass can be dropped only when the first-order
inequalities hold to 10⁻¹². A capacity must bind at an interior price.
For the conditional frequency likelihood the price fixes the utility
scale and the optimizer starts from the supplied slopes. Information
standard errors assume a locally stable active set.

The numerical controls above use analytic examples and R. Direct Julia
comparison and installed-host checks are outside this reference script.
