# Reference fixtures for the curve-fit crate.
#
# Run from this directory:  Rscript generate.R
#
# Writes spline_fit.json, categorical_fit.json, huber_fit.json,
# serving_curve.json, joint_fit.json and constrained_fit.json beside this
# script. Every input is a closed-form sequence, so no random-number generator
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

# --------------------------------------------------------------------------
# 6. Fits held by constraint rows: three cohorts held in order, one curve
#    held rising, capped and pinned, the same on a grid denser than the
#    spline, and a Huber fit held rising. The minimum under rows is
#    mgcv::pcls, a quadratic programming routine this crate does not use.
# --------------------------------------------------------------------------
local({
  # `x` held to the range a cohort was fitted on, as every evaluation is.
  clamp <- function(x, range) pmin(pmax(x, range[1]), range[2])

  # The minimizer of sum w (y - X theta)^2 / 2 plus the penalties under
  # `rows %*% theta >= bound` and `pins %*% theta == pinned`, by mgcv::pcls.
  # `penalties` lists each block with its zero-based offset and its weight.
  # pcls takes the pinned values from `start`, which has to meet the pins and
  # clear every row.
  minimum_under <- function(X, y, w, penalties, rows, bound, start,
                            pins = NULL, pinned = numeric(0)) {
    stopifnot(all(rows %*% start > bound))
    if (!is.null(pins)) {
      stopifnot(max(abs(pins %*% start - pinned)) < 1e-12 * max(abs(pinned)))
    }
    pcls(list(
      y = y, w = w, X = X,
      C = if (is.null(pins)) matrix(0, 0, 0) else pins,
      S = lapply(penalties, function(penalty) penalty$S),
      off = sapply(penalties, function(penalty) penalty$off),
      sp = sapply(penalties, function(penalty) penalty$weight),
      p = start, Ain = rows, bin = bound
    ))
  }

  # `minimum_under`, checked by two routes that share nothing with pcls
  # before anything is returned: a direct solve with the rows pcls leaves at
  # their bound taken as equalities, and stats::constrOptim, a barrier
  # method that keeps no set of rows. Returns the coefficients, each row's
  # slack, which rows are at their bound, and the multipliers `mu` of
  # H theta - g = sum of each row times its multiplier, where those are
  # unique: when the rows at their bound do not depend on one another.
  held <- function(X, y, w, penalties, rows, bound, start,
                   pins = NULL, pinned = numeric(0)) {
    theta <- minimum_under(X, y, w, penalties, rows, bound, start, pins, pinned)
    q <- ncol(X)
    H <- t(X) %*% (w * X)
    for (penalty in penalties) {
      at <- penalty$off + seq_len(nrow(penalty$S))
      H[at, at] <- H[at, at] + penalty$weight * penalty$S
    }
    g <- as.numeric(t(X) %*% (w * y))
    size <- max(abs(theta))
    slack <- as.numeric(rows %*% theta - bound)
    binding <- abs(slack) < 1e-9
    # Something binds, nothing is broken, and no row sits close to its bound
    # without being at it: which rows bind does not hang on a tolerance.
    stopifnot(any(binding), all(slack > -1e-9), !any(slack >= 1e-9 & slack < 1e-6))

    # Route 1: the rows at their bound and the pins as equalities, solved in
    # the null space of their normals.
    active <- rbind(pins, rows[binding, , drop = FALSE])
    level <- c(pinned, bound[binding])
    parts <- svd(active, nv = q)
    rank <- sum(parts$d > 1e-10 * parts$d[1])
    kept <- seq_len(rank)
    direct <- as.numeric(
      parts$v[, kept, drop = FALSE] %*%
        ((t(parts$u[, kept, drop = FALSE]) %*% level) / parts$d[kept])
    )
    if (rank < q) {
      Z <- parts$v[, -kept, drop = FALSE]
      direct <- direct +
        as.numeric(Z %*% solve(t(Z) %*% H %*% Z, t(Z) %*% (g - H %*% direct)))
    }
    stopifnot(max(abs(direct - theta)) < 1e-9 * size)

    gradient <- as.numeric(H %*% theta - g)
    multipliers <- NULL
    if (rank == nrow(active)) {
      mu <- as.numeric(solve(active %*% t(active), active %*% gradient))
      stopifnot(max(abs(t(active) %*% mu - gradient)) < 1e-9 * max(abs(g)))
      of_rows <- numeric(nrow(rows))
      of_rows[binding] <- mu[length(pinned) + seq_len(sum(binding))]
      # A row at its bound pushes on the fit.
      stopifnot(all(of_rows[binding] > 0))
      multipliers <- list(pins = mu[seq_along(pinned)], rows = of_rows)
    }

    # Route 2: the barrier method, in the null space of the pins.
    base <- rep(0, q)
    span <- diag(q)
    if (!is.null(pins)) {
      parts <- svd(pins, nv = q)
      fixed <- seq_len(nrow(pins))
      base <- as.numeric(parts$v[, fixed, drop = FALSE] %*% ((t(parts$u) %*% pinned) / parts$d))
      span <- parts$v[, -fixed, drop = FALSE]
    }
    full <- function(u) base + as.numeric(span %*% u)
    barrier <- constrOptim(
      as.numeric(t(span) %*% (start - base)),
      function(u) as.numeric(full(u) %*% H %*% full(u) / 2 - g %*% full(u)),
      function(u) as.numeric(t(span) %*% (H %*% full(u) - g)),
      ui = rows %*% span, ci = bound - as.numeric(rows %*% base),
      method = "BFGS", outer.eps = 1e-14, outer.iterations = 500,
      control = list(reltol = 1e-15, maxit = 5000)
    )
    stopifnot(barrier$convergence == 0)
    # The barrier method is the looser route, and looser still where the
    # rows at their bound depend on one another. It is here to show that
    # no other set of rows gives a lower minimum, which would move the
    # answer by the size of a slack, not by 1e-5.
    stopifnot(max(abs(full(barrier$par) - theta)) < 1e-5 * size)

    list(
      theta = theta, slack = slack, binding = binding, multipliers = multipliers,
      rank = rank, at_bound = nrow(active),
      free = as.numeric(solve(H, g))
    )
  }

  # What a comparison's rows are expected to report. `I()` keeps a single
  # row an array in the file.
  report <- function(slack, binding, multiplier = NULL) {
    rows <- list(slack = I(slack), binding = I(binding))
    if (!is.null(multiplier)) rows$multiplier <- I(multiplier)
    rows
  }

  # ---- order: three cohorts fitted jointly, a spline each, held in order.
  order_case <- local({
    cohorts <- c("A", "B", "C")
    ranges <- list(A = c(0.5, 12), B = c(0.5, 11), C = c(1, 12))
    knots <- c(1, 3, 6, 10)
    lambda <- c(A = 2, B = 0.5, C = 1)
    per_cohort <- 36
    k <- length(knots)
    parts <- lapply(seq_along(cohorts), function(c) {
      j <- seq_len(per_cohort)
      range <- ranges[[c]]
      x <- range[1] + (range[2] - range[1]) * golden(j + 3 * c)
      x[1] <- range[1]
      x[2] <- range[2]
      # B starts below A and crosses it near x = 2.3; C lies five above B
      # but for a dip around x = 6 that brings it within two.
      curve <- switch(c,
        100 + 12 * log1p(x),
        97 + 14.5 * log1p(x),
        102 + 14.5 * log1p(x) - 5 * exp(-(x - 6)^2 / 2)
      )
      data.frame(
        cohort = cohorts[c], x = x,
        y = curve + 0.9 * sin(1.3 * (j + 40 * c)),
        w = 0.5 + ((j * 5 + c) %% 7) / 3,
        stringsAsFactors = FALSE
      )
    })
    # Interleaved, so the rows of a cohort are not contiguous in the table.
    data <- do.call(rbind, parts)[order(rep(seq_len(per_cohort), 3)), ]
    smooths <- lapply(cohorts, function(c) cr_smooth(data$x[data$cohort == c], knots))
    names(smooths) <- cohorts
    own <- lapply(seq_along(cohorts), function(c) (c - 1) * k + seq_len(k))
    names(own) <- cohorts
    X <- matrix(0, nrow(data), 3 * k)
    for (c in cohorts) X[data$cohort == c, own[[c]]] <- smooths[[c]]$X
    penalties <- lapply(cohorts, function(c) {
      list(S = smooths[[c]]$S[[1]], off = own[[c]][1] - 1, weight = lambda[[c]])
    })
    # A cohort's served curve at `at`, as a row over every coefficient.
    served_row <- function(c, at) {
      row <- matrix(0, length(at), 3 * k)
      row[, own[[c]]] <- PredictMat(smooths[[c]], data.frame(x = clamp(at, ranges[[c]])))
      row
    }
    # 0.7 lies below the range of C and 11.5 above that of B, where each is
    # served flat.
    grid <- c(0.7, 1, 2, 3, 4.5, 6, 8, 10, 11.5)
    comparisons <- list(
      list(name = "b_over_a", high = "B", low = "A", gap = 0),
      list(name = "c_over_b", high = "C", low = "B", gap = 3)
    )
    rows <- do.call(rbind, lapply(comparisons, function(comparison) {
      served_row(comparison$high, grid) - served_row(comparison$low, grid)
    }))
    bound <- rep(sapply(comparisons, function(comparison) comparison$gap), each = length(grid))
    result <- held(
      X, data$y, data$w, penalties, rows, bound,
      start = rep(c(0, 10, 20), each = k)
    )
    stopifnot(!is.null(result$multipliers))
    # Unheld, both orders are broken.
    free_slack <- matrix(rows %*% result$free - bound, ncol = 2)
    stopifnot(all(apply(free_slack, 2, min) < -0.5))

    curve_grid <- seq(0, 13, by = 0.5)
    reports <- lapply(seq_along(comparisons), function(index) {
      at <- (index - 1) * length(grid) + seq_along(grid)
      report(result$slack[at], result$binding[at], result$multipliers$rows[at])
    })
    list(
      inputs = list(
        cohorts = cohorts, knots = knots, lambda = as.list(lambda),
        cohort = data$cohort, x = data$x, y = data$y, weight = data$w,
        grid = grid, comparisons = comparisons
      ),
      expected = list(
        knot_values = lapply(own, function(at) result$theta[at]),
        fitted = as.numeric(X %*% result$theta),
        curve_grid = curve_grid,
        served = lapply(
          setNames(cohorts, cohorts),
          function(c) as.numeric(served_row(c, curve_grid) %*% result$theta)
        ),
        comparisons = reports,
        rows_at_bound = result$at_bound,
        rank_of_rows_at_bound = result$rank,
        least_free_slack = as.list(setNames(apply(free_slack, 2, min), c("b_over_a", "c_over_b")))
      )
    )
  })

  # ---- shape and dense: one curve held rising from each grid point to the
  # next, capped at its long end and pinned at its short end.
  shaped <- function(knots, lambda, depth, width, step) {
    n <- 60
    i <- seq_len(n)
    x <- 0.5 + 9.5 * golden(i + 2)
    x[1] <- 0.5
    x[2] <- 10
    y <- 40 + 12 * log1p(x) - depth * exp(-(x - 6)^2 / width) + 1.1 * sin(2.3 * i)
    w <- 0.75 + ((i * 5) %% 3) / 2
    sm <- cr_smooth(x, knots)
    at <- function(points) PredictMat(sm, data.frame(x = clamp(points, range(x))))
    rising <- seq(0.5, 10, by = step)
    cap <- list(x = 10, value = 66.5)
    pin <- list(x = 0.5, value = 46)
    # The cap is the high side, so its row is minus the curve's.
    rows <- rbind(at(rising[-1]) - at(rising[-length(rising)]), -at(cap$x))
    bound <- c(rep(0, length(rising) - 1), -cap$value)
    result <- held(
      sm$X, y, w, list(list(S = sm$S[[1]], off = 0, weight = lambda)), rows, bound,
      # A line through the pin that rises and stays under the cap.
      start = pin$value + 1.5 * (knots - pin$x),
      pins = at(pin$x), pinned = pin$value
    )
    steps <- seq_len(length(rising) - 1)
    # Unheld, the curve falls into the dip, ends above the cap and starts
    # off the pin.
    stopifnot(min(rows[steps, ] %*% result$free) < -0.1)
    stopifnot(at(cap$x) %*% result$free > cap$value + 1)
    stopifnot(abs(at(pin$x) %*% result$free - pin$value) > 0.5)

    curve_grid <- seq(0, 11, by = 0.25)
    multiplier <- result$multipliers
    list(
      inputs = list(
        x = x, y = y, weight = w, knots = knots, lambda = lambda,
        rising = rising, cap = cap, pin = pin
      ),
      expected = list(
        knot_values = result$theta,
        fitted = as.numeric(sm$X %*% result$theta),
        curve_grid = curve_grid,
        served = as.numeric(at(curve_grid) %*% result$theta),
        rising = report(result$slack[steps], result$binding[steps], multiplier$rows[steps]),
        cap = report(
          result$slack[-steps], result$binding[-steps],
          if (is.null(multiplier)) NULL else multiplier$rows[-steps]
        ),
        pinned = report(
          as.numeric(at(pin$x) %*% result$theta) - pin$value, TRUE, multiplier$pins
        ),
        rows_at_bound = result$at_bound,
        rank_of_rows_at_bound = result$rank
      )
    )
  }
  shape_case <- shaped(knots = c(1, 2.5, 5, 7.5, 9.5), lambda = 0.4, depth = 7, width = 1.5, step = 0.5)
  stopifnot(shape_case$expected$rank_of_rows_at_bound == shape_case$expected$rows_at_bound)
  # Nine knots and a grid twice as fine: the held curve is flat over more
  # grid points than a cubic piece can be without being constant, so the
  # rows at their bound depend on one another and the multipliers are not
  # unique. The coefficients and the slacks are.
  dense_case <- shaped(knots = c(1, 2, 3, 4, 5, 6, 7, 8, 9.5), lambda = 0.05, depth = 12, width = 3, step = 0.25)
  stopifnot(dense_case$expected$rank_of_rows_at_bound < dense_case$expected$rows_at_bound)

  # ---- huber: the loop of fixture 3 without rows, then under rows with the
  # threshold it froze.
  huber_case <- local({
    n <- 60
    i <- seq_len(n)
    x <- 0.5 + 9.5 * golden(i + 2)
    x[1] <- 0.5
    x[2] <- 10
    y <- 40 + 12 * log1p(x) - 7 * exp(-(x - 6)^2 / 1.5) + 1.1 * sin(2.3 * i)
    outliers <- c(9, 21, 34, 47, 55)
    y[outliers] <- y[outliers] + c(45, -60, 70, -35, 50)
    w <- 0.75 + ((i * 5) %% 3) / 2
    knots <- c(1, 2.5, 5, 7.5, 9.5)
    lambda <- 0.4
    multiple <- 1.345
    floor_value <- 0.01
    burn_in <- 4
    tolerance <- 1e-10
    max_iterations <- 200

    sm <- cr_smooth(x, knots)
    X <- sm$X
    K <- sm$S[[1]]
    at <- function(points) PredictMat(sm, data.frame(x = clamp(points, range(x))))
    rising <- seq(0.5, 10, by = 0.5)
    rows <- at(rising[-1]) - at(rising[-length(rising)])
    bound <- rep(0, nrow(rows))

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

    # Without rows, as in fixture 3.
    theta <- solve_at(rep(1, n))
    sigma <- scale_of(y - X %*% theta)
    free_iterations <- NA
    omega <- rep(1, n)
    for (k in seq_len(max_iterations)) {
      r <- as.numeric(y - X %*% theta)
      delta <- max(floor_value, multiple * sigma)
      omega <- pmin(1, delta / abs(r))
      theta_new <- solve_at(omega)
      if (k <= burn_in) {
        sigma <- scale_of(y - X %*% theta_new)
      } else if (max(abs(theta_new - theta)) <= tolerance * max(abs(theta_new))) {
        theta <- theta_new
        free_iterations <- k
        break
      }
      theta <- theta_new
    }
    stopifnot(!is.na(free_iterations))
    delta <- max(floor_value, multiple * sigma)
    # Unheld, the robust curve falls into the dip.
    stopifnot(min(rows %*% theta) < -0.1)

    # Under rows: the rows applied to the last solve, then reweighting at
    # the frozen threshold until the coefficients stop moving.
    under <- function(omega) {
      minimum_under(
        X, y, w * omega, list(list(S = K, off = 0, weight = lambda)), rows, bound,
        start = 46 + 1.5 * (knots - 0.5)
      )
    }
    theta_held <- under(omega)
    held_iterations <- NA
    for (k in seq_len(max_iterations)) {
      omega <- pmin(1, delta / abs(as.numeric(y - X %*% theta_held)))
      theta_new <- under(omega)
      done <- max(abs(theta_new - theta_held)) <= tolerance * max(abs(theta_new))
      theta_held <- theta_new
      if (done) {
        held_iterations <- k
        break
      }
    }
    stopifnot(!is.na(held_iterations))
    slack <- as.numeric(rows %*% theta_held)
    binding <- abs(slack) < 1e-9
    stopifnot(any(binding), all(slack > -1e-9), !any(slack >= 1e-9 & slack < 1e-6))

    # Independent route to the same point: with the threshold frozen the
    # loop minimizes one convex function under the rows. Minimize it with
    # a barrier method that knows nothing of reweighting or of sets of rows.
    huber <- function(r) ifelse(abs(r) <= delta, r^2 / 2, delta * (abs(r) - delta / 2))
    objective <- function(theta) {
      r <- as.numeric(y - X %*% theta)
      sum(w * huber(r)) + lambda / 2 * as.numeric(t(theta) %*% K %*% theta)
    }
    gradient <- function(theta) {
      r <- as.numeric(y - X %*% theta)
      as.numeric(-t(X) %*% (w * pmax(-delta, pmin(delta, r))) + lambda * K %*% theta)
    }
    minimized <- constrOptim(
      46 + 1.5 * (knots - 0.5), objective, gradient, ui = rows, ci = bound,
      method = "BFGS", outer.eps = 1e-14, outer.iterations = 1000,
      control = list(reltol = 1e-15, maxit = 5000)
    )
    stopifnot(minimized$convergence == 0)
    stopifnot(max(abs(minimized$par - theta_held)) < 1e-5 * max(abs(theta_held)))

    curve_grid <- seq(0, 11, by = 0.25)
    list(
      inputs = list(
        x = x, y = y, weight = w, knots = knots, lambda = lambda,
        multiple = multiple, floor = floor_value, burn_in = burn_in,
        tolerance = tolerance, max_iterations = max_iterations, rising = rising
      ),
      expected = list(
        scale = sigma,
        threshold = delta,
        iterations = list(without_rows = free_iterations, under_rows = held_iterations),
        knot_values = theta_held,
        minimizer_knot_values = minimized$par,
        curve_grid = curve_grid,
        served = as.numeric(at(curve_grid) %*% theta_held),
        minimizer_served = as.numeric(at(curve_grid) %*% minimized$par),
        rising = report(slack, binding)
      )
    )
  })

  write_fixture("constrained_fit", list(
    provenance = provenance(paste(
      "mgcv::smoothCon builds each cr basis and penalty; a served curve is",
      "the basis at x held to the range of the cohort's rows. Each constraint",
      "row is written from those served rows: the high side minus the low",
      "side at a listed point, at least the gap. mgcv::pcls minimizes the",
      "penalized weighted sum of squares under the rows (a pin as an",
      "equality), from a start that clears every row. Before a case is",
      "written the generator requires the answer within 1e-9 of a direct",
      "solve that takes the rows at their bound as equalities, and within",
      "1e-5 of stats::constrOptim, a barrier method. Multipliers are those",
      "of H theta - g = sum of each row times its multiplier, with H the",
      "penalized weighted cross-product and g the weighted cross-product",
      "with the response; they are written only where the rows at their",
      "bound do not depend on one another. The huber case repeats in R the",
      "reweighting loop of huber_fit.json without rows, then applies the",
      "rows to its last solve and reweights at the frozen threshold, with",
      "pcls as the minimum under rows; minimizer_knot_values is",
      "stats::constrOptim (BFGS, analytic gradient) minimizing",
      "sum w rho(y - X theta) + lambda/2 theta' K theta under the rows at",
      "that threshold, with rho the Huber function."
    )),
    tolerance = list(
      relative = 1e-8,
      multiplier_relative = 1e-6,
      huber_relative = 1e-7,
      minimizer_relative = 1e-4,
      rationale = paste(
        "Set before the crate was compared. pcls is an active-set method:",
        "its answer is the exact minimizer on the rows it holds, to rounding,",
        "and the generator requires 1e-9 against a direct solve. The crate's",
        "solver is an interior-point method run at 1e-3 times the spec's",
        "feasibility tolerance of 1e-9, relative to the size of the program,",
        "so 1e-8 relative, the tolerance of the other squared-loss fixtures,",
        "leaves room for both. A multiplier is a coordinate of the gradient,",
        "which the interior point resolves relative to cross-products in the",
        "thousands while a multiplier here is of order one to ten: 1e-6 of",
        "the largest multiplier. The Huber loops stop at 1e-10 relative and",
        "contract, as in huber_fit.json: 1e-7. The barrier minimizer stops",
        "on a function-value criterion; the generator requires it within",
        "1e-5 of the loop and the test allows 1e-4."
      ),
      iterations = paste(
        "Recorded for information and not asserted: the two",
        "implementations may stop one solve apart."
      )
    ),
    order = order_case,
    shape = shape_case,
    dense = dense_case,
    huber = huber_case
  ))
})
