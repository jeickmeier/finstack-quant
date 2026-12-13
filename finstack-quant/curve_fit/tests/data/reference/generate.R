# Reference fixtures for the curve-fit crate.
#
# Run from this directory:  Rscript generate.R
#
# Writes spline_fit.json, categorical_fit.json, huber_fit.json and
# serving_curve.json beside this script. Every input is a closed-form sequence, so no random-number generator
# and no seed is involved. The expected values come from this script alone and
# are never edited to match the crate's output; see README.md for what each
# fixture is evidence of.

suppressPackageStartupMessages({
  library(mgcv)
  library(jsonlite)
})

provenance <- function(method) {
  list(
    generator = "generate.R in this directory",
    r_version = paste(R.version$major, R.version$minor, sep = "."),
    mgcv_version = as.character(packageVersion("mgcv")),
    method = method,
    valuation_date = "not applicable: synthetic numbers with no date",
    units = "the response and x are unitless synthetic numbers"
  )
}

write_fixture <- function(name, fixture) {
  text <- toJSON(fixture, digits = I(17), auto_unbox = TRUE, pretty = TRUE)
  writeLines(text, paste0(name, ".json"))
}

# The natural cubic regression spline of mgcv ("cr") at the given knots, in
# its unconstrained knot-value parameterization and with its penalty as the
# exact integral of the squared second derivative (no rescaling).
cr_smooth <- function(x, knots) {
  smoothCon(
    s(x, bs = "cr", k = length(knots)),
    data = data.frame(x = x),
    knots = list(x = knots),
    absorb.cons = FALSE,
    scale.penalty = FALSE
  )[[1]]
}

golden <- function(i) (i * 0.61803398875) %% 1

# --------------------------------------------------------------------------
# 1. Penalized weighted least squares on one cohort.
# --------------------------------------------------------------------------
local({
  n <- 40
  i <- seq_len(n)
  x <- 0.5 + 11.5 * golden(i)
  y <- 80 + 25 * log1p(x) + 6 * sin(1.7 * i)
  w <- 0.5 + ((i * 7) %% 5)
  knots <- c(1, 2, 3, 5, 7, 10)
  lambda <- 3

  sm <- cr_smooth(x, knots)
  X <- sm$X
  S <- sm$S[[1]]
  stopifnot(isTRUE(all.equal(sm$xp, knots, tolerance = 0)))

  # mgcv's own fitting engine, with the penalty supplied as a parametric
  # penalty so that the smoothing parameter multiplies S exactly as given.
  fit <- gam(y ~ X - 1, paraPen = list(X = list(S, sp = lambda)), weights = w)
  theta <- as.numeric(coef(fit))
  edf <- sum(fit$edf)

  # Cross-check inside the generator: the normal equations solved directly.
  direct <- solve(t(X) %*% (w * X) + lambda * S, t(X) %*% (w * y))
  stopifnot(max(abs(direct - theta)) < 1e-9 * max(abs(theta)))

  grid <- seq(min(x), max(x), length.out = 25)
  grid_values <- as.numeric(PredictMat(sm, data.frame(x = grid)) %*% theta)

  write_fixture("spline_fit", list(
    provenance = provenance(paste(
      "mgcv::smoothCon builds the cr basis and its penalty at the given knots",
      "(absorb.cons = FALSE, scale.penalty = FALSE); mgcv::gam fits",
      "y ~ X - 1 with paraPen = list(X = list(S, sp = lambda)) and prior",
      "weights w, which minimizes sum w (y - X theta)^2 + lambda theta' S theta.",
      "edf is sum(fit$edf), the trace of (X'WX + lambda S)^-1 X'WX."
    )),
    tolerance = list(
      relative = 1e-8,
      rationale = paste(
        "Both sides solve a well-conditioned 6 by 6 system in double",
        "precision by different routes (mgcv by pivoted QR of the augmented",
        "system, the crate by Cholesky of the scaled normal equations). The",
        "generator's own cross-check of the two routes holds at 1e-9."
      )
    ),
    inputs = list(x = x, y = y, weight = w, knots = knots, lambda = lambda),
    expected = list(
      knot_values = theta,
      degrees_of_freedom = edf,
      grid = grid,
      grid_values = grid_values
    )
  ))
})

# --------------------------------------------------------------------------
# 2. A spline plus a categorical effect coded to sum to zero over the
#    weighted mix, with a ridge on every level effect.
# --------------------------------------------------------------------------
local({
  n <- 60
  i <- seq_len(n)
  x <- 0.8 + 9.7 * golden(i + 11)
  levels <- c("EUR", "GBP", "USD")
  # An uneven mix: USD half the rows, EUR a third, GBP the rest.
  level <- levels[c(3, 1, 3, 2, 3, 1)[((i - 1) %% 6) + 1]]
  effect <- c(EUR = -4, GBP = 9, USD = 1)
  y <- 60 + 8 * sqrt(x) + effect[level] + 3 * cos(2.3 * i)
  w <- 1 + ((i * 3) %% 4) / 2
  knots <- c(1, 3, 5, 10)
  lambda_s <- 2
  lambda_a <- 0.5

  sm <- cr_smooth(x, knots)
  B <- sm$X
  K <- sm$S[[1]]
  A <- outer(level, levels, "==") * 1
  share <- as.numeric(tapply(w, factor(level, levels), sum)) / sum(w)

  # Minimize  sum w (y - B theta - A alpha)^2 + lambda_s theta' K theta
  #           + lambda_a alpha' alpha   subject to   sum_l share_l alpha_l = 0,
  # by solving its Karush-Kuhn-Tucker system directly.
  M <- cbind(B, A)
  p <- ncol(M)
  P <- matrix(0, p, p)
  P[1:4, 1:4] <- lambda_s * K
  P[5:7, 5:7] <- lambda_a * diag(3)
  constraint <- c(rep(0, 4), share)
  kkt <- rbind(
    cbind(2 * (t(M) %*% (w * M) + P), constraint),
    c(constraint, 0)
  )
  rhs <- c(2 * t(M) %*% (w * y), 0)
  solution <- solve(kkt, rhs)
  theta <- solution[1:4]
  alpha <- solution[5:7]
  stopifnot(abs(sum(share * alpha)) < 1e-12)

  fitted <- as.numeric(M %*% solution[1:p])
  grid <- seq(min(x), max(x), length.out = 21)
  base_grid_values <- as.numeric(PredictMat(sm, data.frame(x = grid)) %*% theta)

  write_fixture("categorical_fit", list(
    provenance = provenance(paste(
      "mgcv::smoothCon builds the cr basis B and penalty K. The fit minimizes",
      "sum w (y - B theta - A alpha)^2 + lambda_s theta' K theta",
      "+ lambda_a alpha' alpha subject to sum_l share_l alpha_l = 0, with A",
      "the level indicators and share the weighted share of each level, by a",
      "direct solve of the Karush-Kuhn-Tucker system with base R's solve().",
      "The constraint is carried by a Lagrange multiplier, not by a",
      "reparameterization, so the route differs from the crate's."
    )),
    tolerance = list(
      relative = 1e-8,
      rationale = paste(
        "A well-conditioned 8 by 8 linear system on one side and a 6 by 6",
        "Cholesky solve on the other, both in double precision."
      )
    ),
    inputs = list(
      x = x, y = y, weight = w, level = level, knots = knots,
      lambda_spline = lambda_s, lambda_ridge = lambda_a
    ),
    expected = list(
      knot_values = theta,
      levels = levels,
      shares = share,
      effects = alpha,
      fitted = fitted,
      grid = grid,
      base_grid_values = base_grid_values
    )
  ))
})

# --------------------------------------------------------------------------
# 3. Huber loss with an adaptive scale frozen after a burn-in.
# --------------------------------------------------------------------------
local({
  n <- 50
  i <- seq_len(n)
  x <- 0.6 + 9.4 * golden(i + 5)
  y <- 40 + 12 * log1p(x) + 2 * sin(2.9 * i)
  outliers <- c(7, 19, 33, 44)
  y[outliers] <- y[outliers] + c(60, -45, 80, 55)
  w <- 0.75 + ((i * 5) %% 3) / 2
  knots <- c(1, 2.5, 5, 7.5, 10)
  lambda <- 1.5
  multiple <- 1.345
  floor_value <- 0.01
  burn_in <- 3
  tolerance <- 1e-10
  max_iterations <- 200

  sm <- cr_smooth(x, knots)
  X <- sm$X
  K <- sm$S[[1]]

  # Smallest value at which the cumulative weight, ascending with ties in
  # row order, reaches half the total.
  weighted_median <- function(values, weights) {
    order_index <- order(values)
    cumulative <- cumsum(weights[order_index])
    half <- cumulative[length(cumulative)] / 2
    values[order_index][which(cumulative >= half)[1]]
  }
  scale_of <- function(residuals) {
    centre <- weighted_median(residuals, w)
    1.4826 * weighted_median(abs(residuals - centre), w)
  }
  solve_at <- function(omega) {
    as.numeric(solve(t(X) %*% (w * omega * X) + lambda * K, t(X) %*% (w * omega * y)))
  }

  theta <- solve_at(rep(1, n))
  sigma <- scale_of(y - X %*% theta)
  iterations <- NA
  for (k in seq_len(max_iterations)) {
    r <- as.numeric(y - X %*% theta)
    delta <- max(floor_value, multiple * sigma)
    omega <- pmin(1, delta / abs(r))
    theta_new <- solve_at(omega)
    if (k <= burn_in) {
      sigma <- scale_of(y - X %*% theta_new)
    } else if (max(abs(theta_new - theta)) <= tolerance * max(abs(theta_new))) {
      theta <- theta_new
      iterations <- k
      break
    }
    theta <- theta_new
  }
  stopifnot(!is.na(iterations))
  delta <- max(floor_value, multiple * sigma)

  # Independent route to the same fixed point: with the scale frozen, the
  # loop minimizes one convex function. Minimize it with a quasi-Newton
  # method that knows nothing of reweighting.
  huber <- function(r) ifelse(abs(r) <= delta, r^2 / 2, delta * (abs(r) - delta / 2))
  objective <- function(theta) {
    r <- as.numeric(y - X %*% theta)
    sum(w * huber(r)) + lambda / 2 * as.numeric(t(theta) %*% K %*% theta)
  }
  gradient <- function(theta) {
    r <- as.numeric(y - X %*% theta)
    as.numeric(-t(X) %*% (w * pmax(-delta, pmin(delta, r))) + lambda * K %*% theta)
  }
  minimized <- optim(
    solve_at(rep(1, n)), objective, gradient,
    method = "BFGS", control = list(reltol = 1e-15, maxit = 5000)
  )
  stopifnot(minimized$convergence == 0)
  stopifnot(max(abs(gradient(theta))) < 1e-6)
  stopifnot(max(abs(minimized$par - theta)) < 1e-5 * max(abs(theta)))

  grid <- seq(min(x), max(x), length.out = 21)
  grid_basis <- PredictMat(sm, data.frame(x = grid))
  grid_values <- as.numeric(grid_basis %*% theta)
  minimizer_grid_values <- as.numeric(grid_basis %*% minimized$par)

  write_fixture("huber_fit", list(
    provenance = provenance(paste(
      "mgcv::smoothCon builds the cr basis and penalty. knot_values, scale",
      "and threshold come from a reimplementation in R of the reweighting",
      "loop: a squared-loss start, the scale 1.4826 times the weighted median",
      "absolute deviation about the weighted median (prior weights),",
      "threshold max(floor, multiple * scale), the scale re-estimated for the",
      "first burn_in reweighted solves and frozen after, and the stop test",
      "only after the freeze. minimizer_knot_values is an independent route:",
      "stats::optim (BFGS, analytic gradient) minimizing",
      "sum w rho(y - X theta) + lambda/2 theta' K theta at the frozen",
      "threshold, with rho the Huber function."
    )),
    tolerance = list(
      relative = 1e-7,
      minimizer_relative = 1e-4,
      rationale = paste(
        "The loop stops when coefficients move by less than 1e-10 relative,",
        "and each step contracts, so two double-precision implementations of",
        "the same loop agree well inside 1e-7. The quasi-Newton minimizer",
        "stops on a function-value criterion; the generator requires it",
        "within 1e-5 of the loop's fixed point and the test allows 1e-4."
      ),
      iterations = paste(
        "Recorded for information. The stop test compares a rounded",
        "quantity with the tolerance, so an implementation may differ by one",
        "iteration; the test does not assert the count."
      )
    ),
    inputs = list(
      x = x, y = y, weight = w, knots = knots, lambda = lambda,
      multiple = multiple, floor = floor_value, burn_in = burn_in,
      tolerance = tolerance, max_iterations = max_iterations
    ),
    expected = list(
      knot_values = theta,
      scale = sigma,
      threshold = delta,
      iterations = iterations,
      minimizer_knot_values = minimized$par,
      grid = grid,
      grid_values = grid_values,
      minimizer_grid_values = minimizer_grid_values
    )
  ))
})

# --------------------------------------------------------------------------
# 4. Serving: the fit of section 2 tabulated at nodes and read back by an
#    interpolation routine that shares nothing with the fit.
# --------------------------------------------------------------------------
local({
  # The inputs and the fit are those of section 2, repeated so that this
  # section stands on its own.
  n <- 60
  i <- seq_len(n)
  x <- 0.8 + 9.7 * golden(i + 11)
  levels <- c("EUR", "GBP", "USD")
  level <- levels[c(3, 1, 3, 2, 3, 1)[((i - 1) %% 6) + 1]]
  effect <- c(EUR = -4, GBP = 9, USD = 1)
  y <- 60 + 8 * sqrt(x) + effect[level] + 3 * cos(2.3 * i)
  w <- 1 + ((i * 3) %% 4) / 2
  knots <- c(1, 3, 5, 10)
  lambda_s <- 2
  lambda_a <- 0.5

  sm <- cr_smooth(x, knots)
  B <- sm$X
  K <- sm$S[[1]]
  A <- outer(level, levels, "==") * 1
  share <- as.numeric(tapply(w, factor(level, levels), sum)) / sum(w)
  M <- cbind(B, A)
  p <- ncol(M)
  P <- matrix(0, p, p)
  P[1:4, 1:4] <- lambda_s * K
  P[5:7, 5:7] <- lambda_a * diag(3)
  constraint <- c(rep(0, 4), share)
  kkt <- rbind(
    cbind(2 * (t(M) %*% (w * M) + P), constraint),
    c(constraint, 0)
  )
  solution <- solve(kkt, c(2 * t(M) %*% (w * y), 0))
  theta <- solution[1:4]
  alpha <- solution[5:7]

  # The nodes: every knot plus the two ends of the range of x. Here both
  # ends lie beyond the boundary knots, on the spline's linear tails.
  x_min <- min(x)
  x_max <- max(x)
  stopifnot(x_min < knots[1], x_max > knots[length(knots)])
  node_x <- sort(c(knots, x_min, x_max))
  fitted_at <- function(at) as.numeric(PredictMat(sm, data.frame(x = at)) %*% theta)
  node_values <- fitted_at(node_x)

  # The served curve: base R's natural cubic interpolation through the node
  # values (stats::splinefun, its own tridiagonal solve in C), read at x
  # clamped to the range.
  interpolant <- splinefun(node_x, node_values, method = "natural")
  served_at <- function(at) interpolant(pmin(pmax(at, x_min), x_max))

  # Cross-check inside the generator: the interpolant through the nodes is
  # the fitted curve itself over the whole range, not an approximation.
  dense <- seq(x_min, x_max, length.out = 2001)
  tabulation_error <- max(abs(served_at(dense) - fitted_at(dense)))
  stopifnot(tabulation_error < 1e-11 * max(abs(node_values)))

  # Queries run two units past the range on both sides.
  query_x <- seq(x_min - 2, x_max + 2, length.out = 61)
  base_values <- served_at(query_x)
  stopifnot(base_values[1] == base_values[2], base_values[61] == base_values[60])

  write_fixture("serving_curve", list(
    provenance = provenance(paste(
      "The fit is that of categorical_fit.json: mgcv::smoothCon builds the cr",
      "basis and penalty, and base R's solve() solves the Karush-Kuhn-Tucker",
      "system. node_values are mgcv::PredictMat times the knot values at the",
      "nodes (the knots and the two ends of the range of x). base_values are",
      "stats::splinefun(method = 'natural') through the node values, read at",
      "the query clamped to the range; level_values add each level's effect.",
      "The generator requires the interpolant to equal PredictMat on 2001",
      "points across the range to 1e-11 relative."
    )),
    tolerance = list(
      interpolation_relative = 1e-12,
      fit_relative = 1e-8,
      rationale = paste(
        "interpolation_relative compares two double-precision natural cubic",
        "interpolations of the same six node values, by different routes",
        "(a tridiagonal solve in R, a dense knot-value basis in the crate).",
        "fit_relative compares values served from the crate's own fit with",
        "values served from the reference fit, and is the tolerance of",
        "categorical_fit.json."
      )
    ),
    inputs = list(
      x = x, y = y, weight = w, level = level, knots = knots,
      lambda_spline = lambda_s, lambda_ridge = lambda_a,
      query_x = query_x
    ),
    expected = list(
      x_min = x_min,
      x_max = x_max,
      node_x = node_x,
      node_values = node_values,
      levels = levels,
      effects = alpha,
      base_values = base_values,
      level_values = setNames(lapply(alpha, function(a) base_values + a), levels),
      tabulation_error = tabulation_error
    )
  ))
})

# --------------------------------------------------------------------------
# 5. A joint fit of two cohorts: a spline per cohort and one categorical
#    effect shared by both, coded to sum to zero over the pooled weighted
#    mix. Under squared loss, and under the Huber loss with one residual
#    scale per cohort.
# --------------------------------------------------------------------------
local({
  n <- 84
  i <- seq_len(n)
  cohort_names <- c("A", "B")
  # Interleaved, so the rows of a cohort are not contiguous in the table.
  cohort <- c("A", "B", "B", "A", "B", "A", "A")[((i - 1) %% 7) + 1]
  rank_in <- ave(i, cohort, FUN = seq_along)
  levels <- c("EUR", "GBP", "USD")
  # GBP occurs in cohort B only.
  level <- ifelse(
    cohort == "A",
    c("USD", "EUR", "USD")[((rank_in - 1) %% 3) + 1],
    c("GBP", "USD", "EUR", "GBP", "USD")[((rank_in - 1) %% 5) + 1]
  )
  stopifnot(!any(level[cohort == "A"] == "GBP"), any(level[cohort == "B"] == "GBP"))
  x <- ifelse(cohort == "A", 0.8 + 8.4 * golden(i + 3), 1.6 + 9.9 * golden(i + 17))
  base <- ifelse(cohort == "A", 55 + 9 * sqrt(x), 95 + 14 * log1p(x))
  effect <- c(EUR = -5, GBP = 8, USD = 1.5)
  # Cohort B is five times as dispersed as cohort A.
  noise <- ifelse(cohort == "A", 1.2, 6) * sin(1.9 * i)
  y <- base + effect[level] + noise
  w <- 0.5 + ((i * 5) %% 7) / 3
  knots <- c(1, 3, 5, 10)
  lambda_s <- c(A = 2, B = 0.7)
  lambda_a <- 0.5

  sm <- cr_smooth(x, knots)
  K <- sm$S[[1]]
  k <- length(knots)
  in_a <- (cohort == "A") * 1
  A <- outer(level, levels, "==") * 1
  # Columns: cohort A's knot values, cohort B's knot values, the level effects.
  M <- cbind(sm$X * in_a, sm$X * (1 - in_a), A)
  p <- ncol(M)
  own <- list(A = 1:k, B = (k + 1):(2 * k))
  shared <- (2 * k + 1):p
  P <- matrix(0, p, p)
  P[own$A, own$A] <- lambda_s[["A"]] * K
  P[own$B, own$B] <- lambda_s[["B"]] * K
  P[shared, shared] <- lambda_a * diag(length(levels))
  # The share of each level in the weight of both cohorts together.
  share <- as.numeric(tapply(w, factor(level, levels), sum)) / sum(w)
  constraint <- c(rep(0, 2 * k), share)

  # Minimize  sum w omega (y - M beta)^2 + beta' P beta  subject to
  # sum_l share_l alpha_l = 0, by its Karush-Kuhn-Tucker system.
  solve_at <- function(response, omega) {
    kkt <- rbind(
      cbind(2 * (t(M) %*% (w * omega * M) + P), constraint),
      c(constraint, 0)
    )
    solve(kkt, c(2 * t(M) %*% (w * omega * response), 0))[1:p]
  }
  beta <- solve_at(y, rep(1, n))
  stopifnot(abs(sum(share * beta[shared])) < 1e-12)

  # Effective degrees of freedom by block. The constraint is removed with
  # an orthonormal basis Z of its null space, which changes coordinates
  # inside the shared block only, so the diagonal of
  # (Z'(M'WM + P)Z)^-1 Z'M'WMZ still sums by block to each block's part.
  null_basis <- qr.Q(qr(matrix(share)), complete = TRUE)[, -1]
  Z <- matrix(0, p, p - 1)
  Z[1:(2 * k), 1:(2 * k)] <- diag(2 * k)
  Z[shared, (2 * k + 1):(p - 1)] <- null_basis
  gram <- t(Z) %*% t(M) %*% (w * M) %*% Z
  influence <- diag(solve(gram + t(Z) %*% P %*% Z, gram))
  edf <- list(
    A = sum(influence[own$A]),
    B = sum(influence[own$B]),
    shared = sum(influence[(2 * k + 1):(p - 1)])
  )
  # Cross-check inside the generator: the reduced solve is the KKT solve.
  reduced <- Z %*% solve(gram + t(Z) %*% P %*% Z, t(Z) %*% t(M) %*% (w * y))
  stopifnot(max(abs(reduced - beta)) < 1e-9 * max(abs(beta)))

  # The level effects seen from each cohort's base curve at one point.
  grid <- seq(2, 9, length.out = 15)
  grid_basis <- PredictMat(sm, data.frame(x = grid))

  # ---- Huber loss, one residual scale per cohort ----
  outliers <- c(9, 26, 41, 58, 73)
  y_huber <- y
  y_huber[outliers] <- y_huber[outliers] + c(70, -55, 90, -60, 75)
  multiple <- 1.345
  floor_value <- 0.01
  burn_in <- 3
  tolerance <- 1e-10
  max_iterations <- 200

  weighted_median <- function(values, weights) {
    order_index <- order(values)
    cumulative <- cumsum(weights[order_index])
    half <- cumulative[length(cumulative)] / 2
    values[order_index][which(cumulative >= half)[1]]
  }
  # One scale per cohort, from that cohort's residuals and weights alone.
  scales_of <- function(residuals) {
    sapply(cohort_names, function(name) {
      rows <- cohort == name
      centre <- weighted_median(residuals[rows], w[rows])
      1.4826 * weighted_median(abs(residuals[rows] - centre), w[rows])
    })
  }
  # pmax() keeps the attributes of its first argument, so the names are
  # put back for indexing by cohort.
  thresholds_of <- function(sigma) {
    setNames(pmax(floor_value, multiple * sigma), names(sigma))
  }
  theta <- solve_at(y_huber, rep(1, n))
  sigma <- scales_of(as.numeric(y_huber - M %*% theta))
  iterations <- NA
  for (step in seq_len(max_iterations)) {
    r <- as.numeric(y_huber - M %*% theta)
    delta <- thresholds_of(sigma)[cohort]
    omega <- pmin(1, delta / abs(r))
    theta_new <- solve_at(y_huber, omega)
    if (step <= burn_in) {
      sigma <- scales_of(as.numeric(y_huber - M %*% theta_new))
    } else if (max(abs(theta_new - theta)) <= tolerance * max(abs(theta_new))) {
      theta <- theta_new
      iterations <- step
      break
    }
    theta <- theta_new
  }
  stopifnot(!is.na(iterations))
  thresholds <- thresholds_of(sigma)
  stopifnot(sigma[["B"]] > 2 * sigma[["A"]])

  # Independent of the loop: at the frozen thresholds the fixed point is a
  # stationary point of the penalized Huber objective on the constraint.
  delta <- thresholds[cohort]
  r <- as.numeric(y_huber - M %*% theta)
  gradient <- as.numeric(-t(M) %*% (w * pmax(-delta, pmin(delta, r))) + P %*% theta)
  stopifnot(max(abs(t(Z) %*% gradient)) < 1e-6)
  huber <- function(r) ifelse(abs(r) <= delta, r^2 / 2, delta * (abs(r) - delta / 2))
  objective <- function(gamma) {
    beta <- as.numeric(Z %*% gamma)
    sum(w * huber(as.numeric(y_huber - M %*% beta))) + as.numeric(t(beta) %*% P %*% beta) / 2
  }
  slope <- function(gamma) {
    beta <- as.numeric(Z %*% gamma)
    r <- as.numeric(y_huber - M %*% beta)
    as.numeric(t(Z) %*% (-t(M) %*% (w * pmax(-delta, pmin(delta, r))) + P %*% beta))
  }
  minimized <- optim(
    as.numeric(t(Z) %*% solve_at(y_huber, rep(1, n))), objective, slope,
    method = "BFGS", control = list(reltol = 1e-15, maxit = 5000)
  )
  stopifnot(minimized$convergence == 0)
  minimizer <- as.numeric(Z %*% minimized$par)
  stopifnot(max(abs(minimizer - theta)) < 1e-5 * max(abs(theta)))

  write_fixture("joint_fit", list(
    provenance = provenance(paste(
      "mgcv::smoothCon builds the cr basis and penalty K at the knots. The",
      "design has one block of knot values per cohort (zero on the other",
      "cohort's rows) and one block of level indicators for both. The",
      "squared-loss fit minimizes sum w (y - M beta)^2 + lambda_A theta_A' K",
      "theta_A + lambda_B theta_B' K theta_B + lambda_a alpha' alpha subject",
      "to sum_l share_l alpha_l = 0, with share the weighted share of each",
      "level over both cohorts, by a direct solve of the Karush-Kuhn-Tucker",
      "system with base R's solve(). degrees_of_freedom sums, by block, the",
      "diagonal of (Z'(M'WM + P)Z)^-1 Z'M'WMZ with Z an orthonormal basis of",
      "the constraint's null space inside the level block. The Huber values",
      "come from a reimplementation in R of the reweighting loop with one",
      "scale and one threshold per cohort, each from that cohort's residuals",
      "and weights, and one stop test over every coefficient; the generator",
      "requires stats::optim (BFGS) on the Huber objective at the frozen",
      "thresholds to reach the same point within 1e-5."
    )),
    tolerance = list(
      relative = 1e-8,
      huber_relative = 1e-7,
      rationale = paste(
        "relative: a well-conditioned 12 by 12 Karush-Kuhn-Tucker system on",
        "one side and a 10 by 10 Cholesky solve on the other, both in double",
        "precision. huber_relative: the loop stops when coefficients move by",
        "less than 1e-10 relative and each step contracts, so two",
        "implementations of the same loop agree well inside 1e-7; the two",
        "sides code the level effects differently, so their stop tests read",
        "different coefficients and may stop one iteration apart."
      )
    ),
    inputs = list(
      cohort = cohort, x = x, y = y, y_huber = y_huber, weight = w, level = level,
      cohorts = cohort_names, knots = knots,
      lambda_spline = as.list(lambda_s), lambda_ridge = lambda_a,
      multiple = multiple, floor = floor_value, burn_in = burn_in,
      tolerance = tolerance, max_iterations = max_iterations
    ),
    expected = list(
      levels = levels,
      shares = share,
      effects = beta[shared],
      fitted = as.numeric(M %*% beta),
      grid = grid,
      base_grid_values = list(
        A = as.numeric(grid_basis %*% beta[own$A]),
        B = as.numeric(grid_basis %*% beta[own$B])
      ),
      degrees_of_freedom = edf,
      huber = list(
        scale = as.list(sigma),
        threshold = as.list(thresholds),
        iterations = iterations,
        effects = theta[shared],
        fitted = as.numeric(M %*% theta),
        base_grid_values = list(
          A = as.numeric(grid_basis %*% theta[own$A]),
          B = as.numeric(grid_basis %*% theta[own$B])
        )
      )
    )
  ))
})
