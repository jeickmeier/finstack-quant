# Offline controls. Only R 4.6.1 stats and base are needed.
options(digits = 17)
# Conditional AR(2) via lm, then evaluate the fitted linear filter independently.
y <- c(-2, 0, 2, 1, -1, -2, 1, 0, 2, 1, -1, 0)
frame <- as.data.frame(embed(y, 3))
reg <- lm(V1 ~ V2 + V3, frame)
print(coef(reg))
v <- mean(residuals(reg)^2)
print(v)
freq <- c(0, .125, .25, .5)
z <- exp(-2i * pi * freq)
response <- 1 / (1 - coef(reg)[2] * z - coef(reg)[3] * z^2)
print(data.frame(freq, response, density = v * Mod(response)^2))
h <- (1 - .5*z + z^2) / (1 - .25*z)
print(data.frame(freq, h, Mod(h), Arg(h), density = 2 * Mod(h)^2))

# Independent R FFT for odd length, nonzero mean and both conjugate bins.
a <- c(1, 3, -1, 2, -2, 0, 4, 1, 3)
f <- fft(a)
n <- length(a)
index <- (0:(n - 1)) / n
pass <- pmin(index, 1-index) >= .2 & pmin(index, 1-index) <= .4
print(Re(fft(f * pass, inverse = TRUE)) / n)

# Gaussian white-noise tests. Fisher's alternating formula on small samples.
# R 4.6.1 stats:::pkolmogorov_two_asymp fixes series tolerance at 1e-6.
# Keep that observation. Generate precision controls using the same registered
# stats routine with an accuracy budget below the 2e-12 comparison threshold.
bridge <- function(distance, count) {
    .Call(stats:::C_pkolmogorov_two_limit, sqrt(count)*distance, FALSE, 1e-15)
}
for (obs in list(c(1,0.2,rep(0,11)), a, c(1,0,0,0,-1,0,0,0), c(1,0,0,0,1,0,0,0,0,0,0,0))) {
    m <- floor((length(obs) - 1) / 2)
    ordinate <- Mod(fft(obs)[1 + seq_len(m)])^2
    g <- max(ordinate) / sum(ordinate)
    j <- seq_len(m)
    p <- sum((-1)^(j-1) * choose(m,j) * pmax(1-j*g,0)^(m-1))
    cumulative <- cumsum(ordinate)/sum(ordinate)
    kt <- suppressWarnings(ks.test(cumulative[-m], "punif", exact=FALSE))
    print(cumulative)
    grid <- max(abs(cumulative - j/m))
    print(c(g = g, tail = p, kt$statistic, ks_default = kt$p.value,
            jump_bridge = bridge(kt$statistic, m-1), grid = grid, grid_bridge = bridge(grid, m)))
}

# Exact period weights, explicit Var(1) via R lm.fit and solve for recolouring.
u <- cbind(a = c(2, -1, 4, 3, 1, -2, 3, 1, 0, 2, -3, -1),
           b = c(0, 3, 1, -2, 1, 1, 4, 0, -3, 0, 1, -2))
u <- scale(u, scale = FALSE)
fit <- lm.fit(u[-nrow(u), ], u[-1, ])
A <- t(fit$coefficients)
M <- solve(diag(2)-A)
print(A)
print(max(Mod(eigen(A)$values)))
omega <- function(e, periods, divisor) {
    w <- pmax(1-abs(outer(periods, periods, "-"))/3, 0)
    crossprod(e, w %*% e) / divisor
}
print(M %*% omega(fit$residuals, 2:12, 11) %*% t(M))
print(omega(u, c(1:5, 7:13), 11))

# Burg recursion via the R implementation with recursive variance (method 1).
for (auto in c(FALSE,TRUE)) {
    b <- ar.burg(y, order.max=4, aic=auto, var.method=1)
    print(b$ar)
    print(b$var.pred)
    print(b$aic)
    print(spec.ar(b, n.freq=3, plot=FALSE)$spec)
}
# Alternative grid statistic at m=3, d=1/6.
# Uniform sample with the same distance and size for ks.test.
print(ks.test(c(1/6, 1/2, 5/6), "punif", exact=FALSE)$p.value)
# Named responses from difference operators and a symmetric finite window.
freq <- c(0, 0.25, 0.5)
z <- exp(-2i*pi*freq)
trend <- 1/(1+Mod((1-z)^2)^2)
print(cbind(trend,cycle=1-trend, difference=1-z))
bk <- c(-1/pi, 0.5, -1/pi)
bk <- bk-mean(bk)
print(bk[1]/z + bk[2] + bk[3]*z)
