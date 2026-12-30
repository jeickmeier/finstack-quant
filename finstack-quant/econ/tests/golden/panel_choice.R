# Independent offline references, R 4.6.1. Never sourced by production or tests.
options(digits = 17)
library(survival)
pair_id <- rep(1:5, each = 2)
pair_x <- rep(0:1, times = 5)
pair_y <- c(0,1,0,1,0,1,1,0,0,0)
fit <- clogit(pair_y ~ pair_x + strata(pair_id), method = "exact")
print(c(beta = coef(fit), se = sqrt(vcov(fit)[1,1]), ll = as.numeric(logLik(fit))))

# Golub–Welsch normal rule. Solve the joint and marginal moment equations
# of a bivariate Bernoulli law, independently of likelihood maximization.
n <- 20
jacobi <- matrix(0, n, n)
jacobi[cbind(1:19,2:20)] <- sqrt(1:19)
normal <- eigen(jacobi + t(jacobi), symmetric = TRUE)
weights <- normal$vectors[1,]^2
for (link in list(plogis, pnorm)) {
    moment <- function(mu, sd) link(mu + sd * normal$values)
    joint <- function(mu, sd) sum(weights * moment(mu, sd) * moment(0, sd))
    root <- function(f, lo, hi) uniroot(f, c(lo, hi), tol = 1e-13)$root
    random <- root(function(sd) joint(0,sd) - 3/8, 0, 8)
    print(c(sigma = random, ll = 6*log(3/8)+2*log(1/8)))

    # At x = (-1,1), mean = 0, counts (00,01,10,11) = (3,2,1,2).
    # At x = (0,2), mean = 1, counts (00,01,10,11) = (2,2,1,3).
    # The fitted indices are (mu,0) and (0,-mu), respectively.
    # The intercept is minus the slope and the mean slope equals the slope.
    mu <- function(sd) root(function(m) sum(weights * moment(m,sd)) - 3/8,-15,15)
    sd <- root(function(sd) joint(mu(sd), sd) - 2/8, 0, 8)
    slope <- -mu(sd)/2
    print(c(sigma = sd, slope = slope, ll = 2*sum(c(3,2,1,2)*log(c(3,2,1,2)/8))))
    # Average partial effect fixing each block mean. Differentiate the
    # fitted cell law, then use multinomial information and a delta map.
    block <- function(b, xm) {
        p <- moment(b[1] + (xm-1)*b[2] + xm*b[3], b[4])
        q <- moment(b[1] + (xm+1)*b[2] + xm*b[3], b[4])
        as.vector(weights %*% cbind((1-p)*(1-q),(1-p)*q,p*(1-q),p*q))
    }
    cells <- function(b) c(block(b,0),block(b,1))
    density <- if (identical(link, plogis)) dlogis else dnorm
    effect <- function(b) {
        xb <- b[1]+c(-1,1,0,2)*b[2]+c(0,0,1,1)*b[3]
        b[2]*mean(density(outer(xb,b[4]*normal$values,"+")) %*% weights)
    }
    b <- c(-slope,slope,slope,sd)
    d <- function(f) apply(diag(4),2,function(i) (f(b+i*1e-5)-f(b-i*1e-5))/2e-5)
    info <- 8 * crossprod(d(cells),d(cells)/cells(b))
    print(c(ame = effect(b), se = sqrt(d(effect) %*% solve(info, d(effect)))))
}

# Two-state matching with unequal prior and unit information price.
# Analytic choice shares from the interior Kuhn–Tucker equations.
beta <- log(3)
prior <- c(2/5,3/5)
share <- function(b) ((exp(b)+1)*prior-1)/(exp(b)-1)
ll <- function(b) {
    q <- share(b)
    pr <- exp(b)*q/(1+(exp(b)-1)*q)
    sum(c(9,7)*log(pr) + c(7,1)*log1p(-pr))
}
print(c(beta=beta, share=share(beta), ll=ll(beta)))
print(c(log_odds_change = abs(log(5/4)-log(14/11))))
