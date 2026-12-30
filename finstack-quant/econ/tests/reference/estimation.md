# Linear structural estimation controls

References were generated in base R 4.6.1 using a direct joint Gaussian
distribution. No production filtering, policy solution, simulation or
optimizer was used to generate the controls. The Rust tests consume fixed
values and do not execute this calculation.

## Missing date and conditional decomposition

The equation is x(t) = a x(t−1) + 0.3 e(t), standard normal e, with
independent reading noise of standard deviation 0.1. The stationary
covariance at lag h is 0.09 a^|h| / (1−a²). Keep readings 0.2, −0.1, 0.4
at dates 1, 3, 4 and remove date 2 from the joint density. The following
offline calculation defines the reference at a = 0.5.

```r
t <- c(1,3,4)
y <- c(.2,-.1,.4)
K <- function(a) .09*a^abs(outer(t,t,"-"))/(1-a^2)+diag(.01,3)
ll <- function(a) -.5*(3*log(2*pi)+log(det(K(a)))+sum(y*solve(K(a),y)))
a <- .5
u <- solve(K(a),y)
C <- .09*a^abs(outer(1:4,t,"-"))/(1-a^2)
E <- .3*a^outer(t,1:4,"-")
E[outer(t,1:4,"-")<0] <- 0
levels <- C%*%u
shocks <- t(E)%*%u
history <- (.3*lower.tri(diag(4),diag=TRUE)*a^outer(1:4,1:4,"-"))%*%shocks
initial <- levels-history
errors <- solve(t(chol(K(a))),y)
```

This gives log density −0.7537390281629566 and joint squared distance
2.40888956774095. The natural uniform density on (−1,1) is 1/2 and
the inverse logit derivative at 0.5 is 0.375. Replacing the measurement
variance with zero gives −0.7919766651858722. Centering the three readings
about 1/6 gives −0.4771492414922167. Symmetric perturbations of 1e−5
give score −1.295363070075162 and negative Hessian 2.508206975448956.
An additive intercept moves the steady state by 1/(1−a) and the score
is sum(u)/(1−a) = 5.86222697418665. Two coefficients entering only
through their sum give identical measurement derivatives and rank one.

For the lag and survey check use the stationary joint covariance of
x(0) through x(3). Rows of the reading operator in observation order are
(0,1,0,0), (1,−a,0,0), (0,1,−a,0), (0,0,0,1) and (0,0,1,−a).
The second channel subtracts the one-period forecast from the lag.
Its known offset 2 and trend 0.1 per period leave the stacked readings
(0.2,0.1,0.2,0.4,−0.3). Add diagonal error variances
(0.01,0.04,0.04,0.01,0.04) after projection. Joint log density is
−0.1787664373254951. A symmetric perturbation of 1e−4 gives 0.1027462937241985.

Gaussian comparisons allow 1e−10 absolute, well above roundoff for these
small systems. The score and curvature allow 1e−7 and 2e−5 for centered
difference truncation, cancellation and equilibrium solve error.

## Modes, evidence and predictive checks

R optimize with tolerance 1e−12 on (−1,1) gives maximum likelihood at
−0.2002475975056774. Adding the log density of N(0.2,0.25²) normalized
between the two bounds gives the natural posterior mode 0.160292544763557.
A central second difference with step 1e−4 gives negative curvature
17.71421010432483. Adding half log(2π/curvature) to the log posterior
gives Laplace log evidence −0.4955749294455492. Mode and Laplace checks
allow 1e−6 and 2e−6 respectively for the different search coordinates
and finite-difference curvature.

For a uniform prior use adaptive quadrature over the whole interval.
Evaluate the posterior variance from the second centered moment. The
replicated Gaussian innovation distance has a chi-square distribution
with three degrees of freedom given the parameters and the observed mask.

```r
avg <- function(f) integrate(Vectorize(f),-1,1,rel.tol=1e-10)$value
m <- avg(function(a) exp(ll(a))*.5)
mu <- avg(function(a) a*exp(ll(a))*.5)/m
variance <- avg(function(a) (a-mu)^2*exp(ll(a))*.5)/m
tail <- function(a) pchisq(sum(y*solve(K(a),y)),3,lower.tail=FALSE)
prior <- avg(function(a) .5*tail(a))
posterior <- avg(function(a) .5*tail(a)*exp(ll(a)))/m
overlap <- 2*m*m/avg(function(a)exp(2*ll(a)))
```

| Quantity | Reference | Absolute Monte Carlo tolerance |
|---|---:|---:|
| Posterior mean | −0.07706620608402619 | 0.16 random walk, 0.35 short Hamiltonian runs |
| Posterior variance | 0.229228408639701 | 0.10 |
| Prior ESS fraction | 0.8840686079168028 | 0.07 |
| Prior predictive tail | 0.5646410934343904 | 0.03 |
| Posterior predictive tail | 0.5716894558098885 | 0.07 |
| Log marginal density | −0.6581185567971559 | 0.15 bridge, 0.45 held-out Geweke |

The 1,024-draw controls budget about four standard errors at 150 effective
posterior draws for the mean. The 128-draw runs budget 30 effective draws.
The prior checks use independent proposals and the truncated reciprocal
estimate uses only the second half for integration, with approximately half
that mass inside its proposal ellipsoid. These are regression tolerances
for the stated small sample and seed. They do not certify convergence
or evidence reliability for arbitrary models.

## Forward-looking policy

With lag coefficient 0.45, lead coefficient 0.2 and innovation standard
deviation 0.27, the stable root of 0.2 q² − q + 0.45 = 0 is 0.5.
The standardized impact is 0.27/(1−0.2 q) = 0.3. Differentiation with
respect to the lag coefficient gives 1.25 for persistence and 1/12 for
impact. Replacing a and 0.09 in the joint covariance with the smaller
quadratic root and squared standardized impact gives the same density.
Symmetric shifts of 1e−5 to 0.45 give score −1.794557601020319.

The continuous-prior tempering check starts with 512 uniform particles,
a target ESS of 496.64 per stage, and a Gaussian mutation of width 1.1
in transformed units. The population overlap 0.88407 is less than the
requested fraction 0.97, so a single jump to full power is insufficient.
The same quadrature controls allow 0.15 for the posterior mean and 0.11
for log evidence, allowing for dependence after systematic resampling.

## Positive scale

Replacing 0.09 by the squared innovation coefficient and shifting 0.3 by
±1e−5 gives score −2.104245150169604. The half-normal density at 0.3 with
underlying standard deviation 0.5 has log density 0.287355827915218. The
inverse log transformation contributes log(0.3) = −1.203972804325936.
