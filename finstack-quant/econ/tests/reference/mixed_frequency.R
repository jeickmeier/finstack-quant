# Offline only. Run Rscript --vanilla tests/reference/mixed_frequency.R
# Dense Gaussian conditioning and scalar numerical quadrature in base R.
options(digits = 16)
S <- matrix(c(1, .5, .5, 1), 2, 2)
V <- kronecker(diag(2), S)
H <- rbind(c(1, 0, 0, 0), c(0, 1, 0, 1))
G <- V %*% t(H) %*% solve(H %*% V %*% t(H))
cat("Monthly observation and quarterly subtotal, prior and revised release\n")
print(G %*% c(0, 14))
print(G %*% c(0, 21))
print(qnorm(c(.05, .5, .95), 4, sqrt((V - G %*% H %*% V)[3, 3])))
cat("Scalar quarterly growth observed on consecutive quarter ends\n")
# Monthly innovation SD 0.03, autoregression 0.4, intercept 0.01,
# x_0 fixed at 0.02. Observe growth at months 5 and 8.
T <- diag(8)
T[cbind(2:8, 1:7)] <- -.4
U <- solve(T)
mu <- as.vector(U %*% c(.018, rep(.01, 7)))
V <- tcrossprod(U * .03)
w <- c(1, 2, 3, 2, 1) / 3
H <- rbind(c(w, 0, 0, 0), c(0, 0, 0, w))
G <- V %*% t(H) %*% solve(H %*% V %*% t(H))
conditional <- as.vector(mu + G %*% (c(.05, -.01) - H %*% mu))
print(conditional)
print(.01 + .4 * conditional[8])
responses <- .03 * .4^(0:5)
print(responses)
print(sum(w * c(0, 0, responses[1:3])))
print(sum(w * responses[2:6]))
cat("Stock, total, average and mapped ordered responses\n")
x <- c(3, 6, 9)
print(c(tail(x, 1), sum(x), mean(x)))
r <- 2 * .5^(0:2)
print(c(tail(r, 1), sum(r), mean(r)))
cat("Fixed slope 0.5 and innovation variance 3/8 from stage 9.4\n")
print(.5^(1:2))
print(sqrt(3 / 8) * .5^(0:2))
cat("Scalar exact posterior integrated over the autoregressive slope\n")
# Fixed x_0,...,x_3 = 0,1,-1,1. The released sum x3+x4+x5=3.
# Given slope b, x4+x5 has mean b+b^2 and variance D*sigma^2.
# Integrate the inverse-chi-squared variance analytically. Under conjugacy
# the conditional slope prior also contributes one degree of freedom.
for (joint in c(TRUE, FALSE)) {
  D <- function(b) (1 + b)^2 + 1
  surprise <- function(b) 2 - b - b^2
  S <- function(b) 2 + 2 * (1 + b)^2 + surprise(b)^2 / D(b) + joint * 4 * (b - .5)^2
  df <- 3 + 4 + joint
  weight <- function(b) {
    prior <- if (joint) 1 else dnorm(b, .5, .5)
    1e4 * prior / (sqrt(D(b)) * S(b)^(df / 2))
  }
  E4 <- function(b) b + (1 + b) * surprise(b) / D(b)
  integral <- function(f) integrate(function(b) f(b) * weight(b), -Inf, Inf, rel.tol = 1e-11)$value
  mass <- integral(function(b) 1)
  moments <- list(
    slope = function(b) b, sigma2 = function(b) S(b) / (df - 2),
    fourth = E4, forecast = function(b) b * (2 - E4(b))
  )
  print(joint)
  print(sapply(moments, integral) / mass)
}
cat("Future quarterly sum under a fixed monthly AR(1)\n")
A <- diag(3)
A[cbind(2:3, 1:2)] <- -.5
B <- solve(A)
print(sum(B %*% c(4.5, 0, 0)))
print(sum(tcrossprod(2 * B)))
cat("Conjugate one-step variance given the first four fixed dates\n")
X <- c(0, 1, -1)
Y <- c(1, -1, 1)
precision <- sum(X^2) + 4
slope <- (sum(X * Y) + 2) / precision
S <- 1 + sum(Y^2) + 4 * .5^2 - precision * slope^2
print(c(slope, S / (3 + length(Y) - 2) * (1 + 1 / precision)))
cat("Forecast paths and quarterly uncertainty through three publication cutoffs\n")
# Gaussian AR(1), common fixed history, uncertain months 40 and 41.
# No intercept. A second vintage revises the same quarter-end observation.
history <- c(
  -.5, -.4, 0, .5, .8, .3, -.2, -.7, -.6, -.1,
  .35, .8, .85, .4, .1, -.35, -.85, -.65, -.1, .15,
  .65, .7, .4, -.1, -.6, -.35, .1, .55, .7, .3,
  .25, -.35, -.45, -.7, -.1, .05, .4, .9, .35, .6
)
x <- head(history, -1)
y <- tail(history, -1)
end <- tail(history, 1)
origin <- .45
tightness <- .15
scale <- .5
sampling_errors <- list()
for (joint in c(TRUE, FALSE)) {
  for (day in c(90, 100, 120)) {
    visible <- day >= 100
    total <- if (day == 120) -.2 else 2.1
    df <- 3 + length(y) + visible + joint
    D <- function(b) (1 + b)^2 + 1
    delta <- function(b) total - end * (1 + b + b^2)
    S <- function(b) {
      base <- scale^2 + sum(y^2) - 2 * b * sum(x * y) + b^2 * sum(x^2)
      base + joint * ((b - origin) * scale / tightness)^2 + visible * delta(b)^2 / D(b)
    }
    weight <- function(b) {
      prior <- if (joint) 1 else dnorm(b, origin, tightness)
      prior * (5 / S(b))^(df / 2) / (if (visible) sqrt(D(b)) else 1)
    }
    integrate_slope <- function(f) integrate(function(b) weight(b) * f(b), -Inf, Inf, rel.tol = 1e-10, abs.tol = 1e-12)$value
    mass <- integrate_slope(function(b) 1)
    average <- function(f) integrate_slope(f) / mass
    mu41 <- function(b) {
      if (visible) total - end - b * end - (1 + b) * delta(b) / D(b) else b^2 * end
    }
    var41 <- function(b) if (visible) 1 / D(b) else 1 + b^2
    monthly <- sapply(1:12, function(h) average(function(b) b^h * mu41(b)))
    # IID standard errors set the scale for simulation tolerances only.
    month_se <- sapply(1:12, function(h) {
      sqrt(average(function(b) (b^h * mu41(b) - monthly[h])^2) / 2048)
    })
    quarters <- lapply(c(3, 6, 9, 12), function(h) {
      load <- function(b) b^(h - 2) * (1 + b + b^2)
      loc <- function(b) load(b) * mu41(b)
      noise <- function(b) {
        # The penultimate and final innovations enter only two or one month.
        other <- Reduce("+", lapply(0:(h - 3), function(j) b^(2 * j)))
        load(b)^2 * var41(b) + (1 + b + b^2)^2 * other + (1 + b)^2 + 1
      }
      value <- average(loc)
      variance <- average(function(b) (loc(b) - value)^2 + noise(b) * S(b) / (df - 2))
      cdf <- function(q) average(function(b) pt((q - loc(b)) / sqrt(noise(b) * S(b) / df), df))
      cuts <- sapply(c(.05, .5, .95), function(p) uniroot(function(q) cdf(q) - p, c(-8, 8), tol = 1e-10)$root)
      mean_se <- sqrt(average(function(b) (loc(b) - value)^2) / 2048)
      density <- sapply(cuts, function(q) {
        average(function(b) {
          width <- sqrt(noise(b) * S(b) / df)
          dt((q - loc(b)) / width, df) / width
        })
      })
      p <- c(.05, .5, .95)
      c(value, variance, cuts, mean_se, sqrt(p * (1 - p) / 2048) / density)
    })
    cat("joint", joint, "day", day, "slope", average(function(b) b), "\n")
    print(monthly)
    estimates <- do.call(rbind, quarters)
    print(estimates[, 1:5])
    sampling_errors[[length(sampling_errors) + 1]] <- c(max(month_se), apply(estimates[, 6:9], 2, max))
  }
}
cat("Maximum IID standard errors for monthly and quarterly means and the three quantiles\n")
print(apply(do.call(rbind, sampling_errors), 2, max))
