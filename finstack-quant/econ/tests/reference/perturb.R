# Rscript --vanilla finstack-quant/econ/tests/reference/perturb.R
local({
  # Offline scalar reference. Extract Taylor coefficients using values on a
  # complex circle. No differentiated equations, tensors or pruning recursions.
  report <- function(value) print(value, digits = 16)
  z <- exp(2i * pi * (0:31) / 32)
  coefficient <- function(value, degree) Re(mean(value / z^degree))
  policy <- function(v, s, p) v + p[1] * v^2 + p[2] * v^3 + p[3] * s^2 + p[4] * s^2 * v
  residual <- function(p) {
    evaluate <- function(d, s) {
      y <- policy(d * z, s * z, p)
      future <- function(u) {
        f <- policy(y / 2 + s * z * u, s * z, p)
        1.125 * y - d * z - 0.25 * f - 0.1 * f^2 - 0.05 * f^3
      }
      (future(-1) + future(1)) / 2
    }
    exact <- evaluate(1, 0)
    c(
      coefficient(exact, 2), coefficient(exact, 3), coefficient(evaluate(0, 1), 2),
      coefficient(evaluate(1, 1) - exact, 3)
    )
  }
  p <- numeric(4)
  for (i in 1:6) {
    j <- apply(diag(4) * 1e-4, 2, function(h) (residual(p + h) - residual(p - h)) / 2e-4)
    p <- p - solve(j, residual(p))
  }
  report(p)
  report(residual(p))
  report(p[1] * c(1 / 4, 1, 1))
  report(p[2] * c(1 / 8, 3 / 4, 1.5, 1))
  report(p[3] * 0.25)
  report(p[4] * 0.25 * c(0.5, 1))
  report(2 * 0.25 * (p[3] + p[1] * 4 / 3))
  simulate <- function(draws) {
    path <- Reduce(
      function(l, u) policy(l / 2 + 0.5 * z * u, 0.5 * z, p),
      draws, init = 0.25 * z, accumulate = TRUE
    )[-1]
    t(vapply(path, function(y) vapply(1:3, function(j) coefficient(y, j), 0.), numeric(3)))
  }
  base <- simulate(c(1, 0, -0.5))
  other <- simulate(c(-1, 2, 0.5))
  paired <- rowSums((simulate(c(2, 0, -0.5)) - base + simulate(c(0, 2, 0.5)) - other) / 2)
  report(base)
  report(rowSums(base))
  report(paired)
  # Independent symmetric directional controls on a backward cubic.
  g <- function(t) {
    lag <- 2 * t
    e <- 3 * t
    0.5 * lag + e + 0.25 * lag^2 + 0.125 * lag^3 + lag^2 * e + 3 * lag * e^2
  }
  h <- 1 / 16
  directions <- c(
    (g(h) - 2 * g(0) + g(-h)) / h^2,
    (g(2 * h) - 2 * g(h) + 2 * g(-h) - g(-2 * h)) / (2 * h^3)
  )
  report(directions)
  stopifnot(
    all(directions == c(2, 402)),
    max(abs(paired - c(0.5307463026967059, 0.2861572140616999, 0.1504116453786376))) < 1e-12,
    max(abs(residual(p))) < 1e-12,
    max(abs(p - c(0.02666666666666666, 0.0086078853046595, 0.14222222222222222, 0.12346898788189109))) < 1e-12,
    max(abs(rowSums(base) - c(0.6923657860769756, 0.39463442360311057, -0.01994661930863573))) < 1e-12
  )
})
