# Numerical oracle for bayesian.rs, using the sequential multivariate Student
# predictive density and rank-one updates instead of batch QR or determinants.
# Run Rscript --vanilla finstack-quant/econ/tests/reference/bayesian.R.
options(digits = 16)
x <- matrix(c(1,6, 2,0, 3,17, 3,17, 5,5, 6,22, 7,16, 8,11, 9,13), ncol = 2, byrow = TRUE)
for (lambda in c(0.2, 0.5)) {
    V <- diag(c(10000, (lambda / c(2, 5))^2))
    B <- matrix(0, 3, 2)
    B[3, 2] <- 1
    S <- diag(c(4, 25))
    nu <- 4
    ll <- numeric()
    for (t in 2:nrow(x)) {
        z <- c(1, x[t-1, ])
        e <- x[t, ] - drop(z %*% B)
        d <- 1 + drop(t(z) %*% V %*% z)
        f <- nu - 1
        scale <- S * d / f
        ll <- c(ll, lgamma((f+2)/2) - lgamma(f/2) - log(f*pi) -
            log(det(scale))/2 - ((f+2)/2) * log1p(drop(t(e) %*% solve(scale,e))/f))
        gain <- V %*% z / d
        B <- B + gain %*% t(e)
        V <- V - gain %*% t(z) %*% V
        S <- S + tcrossprod(e) / d
        nu <- nu + 1
        if (t == 7) print(list(B = c(B), V = V, covariance = S / (nu-3)))
    }
    print(c(lambda = lambda, log_evidence = sum(ll[1:6]), log_score = sum(ll[7:8])))
}

# Scalar AR(1) through the origin with unit scale and tightness. One-step
# predictive mean, and 1.96 standard errors of an average of 100,000
# independent draws. More than 5 of 20 such intervals miss with probability p.
y <- c(1, -1, 2, 1, -2, 1, 3, 2)
V <- 1 / (1 + sum(head(y, -1)^2))
b <- V * sum(head(y, -1) * tail(y, -1))
variance <- (1 + sum(tail(y, -1)^2) - b^2 / V) / (3 + 7 - 2)
print(c(center = b * 2, band = 1.96 * sqrt(variance * (1 + V * 2^2) / 1e5),
    p = pbinom(5, 20, 0.05, lower.tail = FALSE)))

# The posterior coordinate moments use the marginal inverse-chi-square law
# of each diagonal covariance. Its denominator has df - k + 1 degrees of
# freedom. Degree h requires the inverse moment of order h/2, which can
# be checked separately by direct integration on (0, 1] and [1, infinity).
supported <- function(k, df, h) {
    shape <- (df - k + 1) / 2
    if (shape <= h / 2) return(FALSE) # Nonintegrable density at zero.
    integrand <- function(z) exp(dgamma(z, shape, log=TRUE) - h/2*log(z))
    lhs <- integrate(integrand, 0, 1, rel.tol=1e-9)$value +
        integrate(integrand, 1, Inf, rel.tol=1e-9)$value
    stopifnot(abs(lhs / exp(lgamma(shape - h/2) - lgamma(shape)) - 1) < 1e-7)
    TRUE
}
stopifnot(identical(which(vapply(1:6, function(h) supported(1, 4, h), logical(1))), 1:3))
stopifnot(identical(which(vapply(1:10, function(h) supported(2, 10, h), logical(1))), 1:8))

# For the September review the October forecast is one or two transitions
# forward. Integrate the second-step coefficient product explicitly.
market <- jsonlite::fromJSON("finstack-quant/econ/examples/investment.json")$market
for (cutoff in c("2025-09-30", "2025-09-29")) {
    d <- as.integer(as.Date(cutoff))
    known <- which(cumprod(market$end <= d & market$available <= d) == 1)
    h <- 2025 * 12 + 9 - market$period[max(known)]
    y <- do.call(rbind,market$returns[known])[,1:4]
    k <- ncol(y)
    n <- nrow(y)-1
    stopifnot(supported(k, k + 2 + n, h), h == if (cutoff == "2025-09-30") 1 else 2)
    scales <- apply(y, 2, function(r) sqrt(mean(residuals(lm(tail(r,-1) ~ head(r,-1)))^2)))
    X <- cbind(1, head(y, -1))
    Y <- tail(y, -1)
    fit <- function(lambda) {
        prior <- diag(c(1e-4, (scales/lambda)^2))
        V <- solve(crossprod(X) + prior)
        B <- V %*% crossprod(X, Y)
        S <- diag(scales^2) + crossprod(Y - X%*%B) + crossprod(B,prior%*%B)
        objective <- (k*log(det(V%*%prior)) - (k+2+n)*log(det(S))) / 2
        z <- c(1, tail(y,1))
        one <- drop(z%*%B)
        two <- drop(c(1,one)%*%B + t(S%*%(V%*%z)[-1])/(n+1))
        c(objective,lambda,if (h == 1) one else two)
    }
    grid <- sapply(c(0.1,0.2,0.5), fit)
    print(grid[,which.max(grid[1,])])
}
