# Offline Gaussian conditioning and standardized Student-t quadrature.
# Rscript --vanilla finstack-quant/econ/tests/reference/posterior.R
options(digits = 16)
# Joint primitive vector is (x1,w1,v1,v2), including measurement regularization.
S <- diag(c(.8, .3, .6, .6))
S[2,3] <- S[3,2] <- .18
X <- rbind(c(1,0,0,0), c(.6,1,0,0))
Y <- rbind(c(1,0,1,0), c(-.45,-.75,0,1))
mx <- c(1.5,1.15)
my <- c(1,-1.3625)
gain <- X %*% S %*% t(Y) %*% solve(Y %*% S %*% t(Y))
print(mx + gain %*% (c(1.2,-1.5) - my))
print(X %*% S %*% t(X) - gain %*% Y %*% S %*% t(X))

# Fixed Student model. The second integral over the chi-square variable
# uses the conditional precision given h and y, not a simulation sampler.
mu <- -.3
phi <- .45
sigma <- .45
rho <- -.5
nu <- 8
y <- .7
density <- function(h) {
    sc <- exp(h/2) * sqrt((nu-2)/nu)
    dnorm(h, mu, sigma / sqrt(1-phi^2)) * dt(y/sc, nu) / sc
}
second <- function(h) {
    z <- y * exp(-h/2) / sqrt(nu-2 + y^2 * exp(-h))
    f <- function(v) exp(sigma * rho * z * sqrt(v)) * dchisq(v, nu+1)
    exp(mu+phi*(h-mu)+sigma^2*(1-rho^2)/2) *
        integrate(f, 0, Inf, rel.tol=1e-11)$value
}
integral <- function(f) integrate(f, -8, 8, rel.tol=1e-10)$value
mass <- integral(density)
print(integral(function(h) h*density(h)) / mass)
print(integral(function(h) exp(h)*density(h)) / mass)
print(integral(function(h) y*exp(-h/2)*density(h)) / mass)
print(integral(function(h) Vectorize(second)(h)*density(h)) / mass)

# Eight-date independent log-variance model used as the stage 9.7 instrument.
# Four zero readings then four of absolute size two. Orthogonal sign patterns
# within each group leave only the two diagonal volatility moments.
g <- function(h) dnorm(h,0,.7)*dnorm(2,0,exp(h/2))
high <- integral(function(h) h*g(h))/integral(g)
print(high)
print(.3*(high+.245))

# Static regression with an exactly flat intercept, finite slope prior and
# the second date missing. Compute by direct normal equations.
design <- cbind(1,c(0,2,3))
precision <- diag(c(0,2))
covariance <- solve(precision + crossprod(design)/.4)
print(covariance)
print(covariance %*% (c(0,.5) + crossprod(design,c(1.5,4.1,6.3))/.4))

# Fully diffuse local linear trend. Work in x1 through x4 coordinates
# and condition by directly stacking observed and transition equations.
# Each two-coordinate transition error is paired with that date's observed
# measurement error, including the contemporaneous covariance.
T <- matrix(c(1,0,1,1),2)
S <- matrix(c(.1,0,.02,0,.03,-.01,.02,-.01,.5),3)
Q <- matrix(0,8,8)
b <- numeric(8)
obs <- c(2,NA,4,5.25)
for (i in 1:4) {
    M <- matrix(0,3,8)
    ix <- (2*i-1):(2*i)
    # Errors are state balances x[t+1] - T x[t], and y[t] - x[t,1].
    M[1:2,ix] <- -T
    if (i < 4) M[1:2,ix+2] <- diag(2)
    M[3,ix[1]] <- -1
    keep <- c(i<4,i<4,!is.na(obs[i]))
    design <- M[keep,,drop=FALSE]
    weight <- solve(S[keep,keep,drop=FALSE])
    Q <- Q + crossprod(design,weight %*% design)
    b <- b + crossprod(design,weight %*% c(0,0,-obs[i])[keep])
}
print(solve(Q,b))
print(solve(Q))
