# Independent, offline base R 4.6.1 controls. Use only to prepare targets.
options(digits = 16)
y <- c(1,2,3,5,8,4,2,7)
n <- length(y)
# Conditional Gaussian decomposition via stacked joint observation moments.
# Trend is a random walk. The AR(1) cycle carries one extra inert lag.
A <- lower.tri(diag(n), diag=TRUE)*1
B <- A * 0.5^(row(A) - col(A))
covariance <- diag(c(0, rep(-0.5, n-1)))
trend_cov <- tcrossprod(A)
cross <- A %*% covariance %*% t(B)
V <- trend_cov + tcrossprod(B) + cross + t(cross)
mean_path <- function(k) (trend_cov + cross)[k,1:k] %*% solve(V[1:k,1:k,drop=FALSE],y[1:k])
print(drop((trend_cov + cross) %*% solve(V,y)))
print(sapply(seq_len(n), mean_path))
print(-0.5*(n*log(2*pi) + log(det(V)) + crossprod(y, solve(V,y))))

# Hamilton target at t + 2 with predictors at t, t - 1.
ham <- lm(y[4:n] ~ y[2:(n-2)] + y[1:(n-3)])
print(coef(ham))
print(resid(ham))
print(coef(lm(y[3:n] ~ y[1:(n-2)])))

# Discretize the ideal band-pass by numerical quadrature, then remove the
# sample mean of the weights to force a zero response to a constant.
bk <- function(low, high, k) {
    raw <- sapply((-k):k, function(j)
        integrate(function(x) cos(j*x)/pi, lower=2*pi/high, upper=2*pi/low)$value)
    w <- raw - mean(raw)
    print(w)
    print(as.numeric(filter(y,w)))
}
bk(2,4,1)
bk(3,8,2)

# Long-horizon corrections by direct 100-step forecasting.
x <- diff(y)
fit <- lm(x[-1] ~ x[-length(x)])
c0 <- unname(coef(fit)[1])
phi <- unname(coef(fit)[2])
mu <- c0/(1-phi)
print(c(drift=mu, loading=sum(phi^(0:100))))
print(sapply(x[-1], function(x0) {
    forecast <- x0
    increments <- numeric(100)
    for (i in 1:100) {
        forecast <- c0 + phi*forecast
        increments[i] <- forecast-mu
    }
    -sum(increments)
}))

# MA(1) with no intercept and conditional zero presample innovations.
# Optimize over the admissible coefficient, retaining the small interior root.
eps <- function(theta) filter(x, -theta, method="recursive", init=0)
theta <- optimize(function(b) sum(eps(b)^2), c(-1,1),tol=1e-12)$minimum
print(theta)
print(-theta*as.numeric(eps(theta)))

# HP stopping by direct dense smoother powers and standard lag-zero
# Dickey-Fuller regression of first differences on the prior level.
stopping <- function(y, lambda, passes) {
    n <- length(y)
    I <- diag(n)
    D <- diff(I,differences=2)
    H <- I - solve(I+lambda*crossprod(D))
    R <- I
    for (i in seq_len(passes)) {
        R <- H%*%R
        e <- drop(R%*%y)
        df <- sum(diag(I-R))
        bic <- sum(e^2)/sum((H%*%y)^2)+log(n)*df/sum(diag(H))
        tau <- summary(lm(diff(e)~e[-n]))$coefficients[2,3]
        print(c(pass=i,df=df,bic=bic,tau=tau))
    }
}
stopping(y,1,4)
stopping(c(4,1,2,8,3,7,9,2,1,7,3,5,1,1,6,9,4,7,12,20,26,27,26,25,28,27,30,27,26,27,25,28),1600,5)
stopping(c(4,1,2,8,3,7,9,2,1,7,3,5,1,1,6,9,4,7,12,20,26,27,26,25,28,27,30,27,26,27,25,28),100,5)

# AR(2) cycle with a random prior lag, nonzero drift and unequal shock scales.
L <- diag(n)[c(n,seq_len(n-1)),]
L[1,] <- 0
system <- diag(n)-0.6*L+0.5*(L%*%L)
B <- solve(system)
trend_mu <- 2 + 0.25*(seq_len(n)-1)
cycle_mu <- B %*% c(0.25,0.25,rep(0,n-2))
trend_cov <- A %*% diag(c(0.2,rep(0.25,n-1))) %*% t(A)
cycle_cov <- B %*% diag(c(0.5,1+0.25*0.1,rep(1,n-2))) %*% t(B)
cross <- A %*% diag(c(0,rep(0.2,n-1))) %*% t(B)
V <- trend_cov + cycle_cov + cross + t(cross)
z <- y-trend_mu-cycle_mu
print(drop(cycle_mu + (cycle_cov+t(cross)) %*% solve(V,z)))
print(sapply(seq_len(n),function(k)
    cycle_mu[k] + (cycle_cov+t(cross))[k,1:k] %*% solve(V[1:k,1:k,drop=FALSE],z[1:k])))

# Exact BN with fixed MA(1) coefficient +0.5. Condition next growth on its
# full observed prefix using the stationary Toeplitz covariance. Later growth
# has zero covariance with the entire prefix and hence zero projection.
growth <- diff(c(1,2,3,5,8,4,2,7))
print(sapply(seq_along(growth),function(k) {
    V <- toeplitz(c(1.25,rep(0.5,min(1,k-1)),numeric(max(0,k-2))))
    -0.5*solve(V,growth[1:k])[k]
}))
