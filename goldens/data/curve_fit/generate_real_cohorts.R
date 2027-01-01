# Offline only. From the root: Rscript goldens/data/curve_fit/generate_real_cohorts.R
# Source, numerical methods, versions and error budgets are in real_cohorts.md.
suppressPackageStartupMessages(library(mgcv))
stopifnot(getRversion() == "4.6.1", packageVersion("mgcv") == "1.9.4",
          packageVersion("MASS") == "7.3.65", packageVersion("jsonlite") == "2.0.0")
panel <- as.matrix(tail(datasets::EuStockMarkets, 41))
markets <- colnames(panel)
grid <- c(-201, 0, 1, 1.0001, 2.5, 5, 9, 14.75, 21, 25, 30, 35.5, 37, 39, 40.9995, 41, 42, 242)
support <- list(kind = "support", candidates = seq(1, 49, 8), min_count = 5L)
distant <- list(kind = "fixed", values = c(-200, 1.0002, 9, 17, 25, 33, 40.999, 241))

# Nearest-neighbor classification, independent of interval arithmetic.
# R's which.min takes the first tie. Sort sites in descending order.
sites <- function(x) {
  points <- rev(support$candidates)
  nearest <- apply(abs(outer(points, x, "-")), 2, which.min)
  inside <- points >= min(x) & points <= max(x)
  sort(points[inside & tabulate(nearest, length(points)) >= support$min_count])
}

# At the freeze, minimize over knot values directly. BFGS locates the
# quadratic piece. One Newton step solves that piece, checked by the score.
huber_minimum <- function(X, y, P, start, delta) {
  objective <- function(b) {
    r <- abs(y - drop(X %*% b))
    sum(ifelse(r <= delta, r^2, delta * (2 * r - delta))) + drop(crossprod(b, P %*% b))
  }
  gradient <- function(b) {
    r <- y - drop(X %*% b)
    2 * drop(P %*% b - crossprod(X, r * MASS::psi.huber(r, k = delta)))
  }
  optimum <- optim(start, objective, gradient, method = "BFGS", control = list(reltol = 1e-14))
  stopifnot(optimum$convergence == 0)
  b <- optimum$par
  core <- MASS::psi.huber(y - drop(X %*% b), k = delta, deriv = 1)
  answer <- b - solve(2 * (crossprod(X[core, , drop = FALSE]) + P), gradient(b))
  stopifnot(max(abs(gradient(answer))) < 1e-8)
  answer
}

column <- function(name, type, values) list(name = name, data = list(type = type, values = values))

case <- function(id, n = 41, policy = support, lambda = 100, burn = NULL) {
  x <- seq_len(n)
  w <- c(rep(1, 15), rep(2, 14), rep(3, 12))[x]
  prices <- panel[x, ]
  knots <- if (policy$kind == "fixed") policy$values else sites(x)
  # The distant span is 441. Omit 1 (gap 0.0002) and include 41 (gap 0.001).
  nodes <- if (policy$kind == "fixed") sort(c(knots, 41)) else sort(unique(c(knots, range(x))))
  rows <- list(row_count = length(prices), columns = list(
    column("market", "string", rep(markets, each = n)),
    column("session", "float64", rep(x, length(markets))),
    column("close", "float64", as.numeric(prices)),
    column("weight", "float64", rep(w, length(markets)))
  ))
  loss <- if (is.null(burn)) list(kind = "squared") else
    list(kind = "huber", burn_in = burn, multiple = 1.345, floor = 0.01)
  spec <- list(
    schema = "finstack_quant.curve_fit_spec/1",
    cohort = list(mode = "independent", column = "market", levels = markets),
    response = list(column = "close", transform = "identity", unit = "index points"),
    weights = list(kind = "raw", column = "weight"),
    terms = list(list(kind = "spline", name = "trend", x = "session", basis = "natural_cubic",
                      knots = policy, scope = "per_cohort",
                      penalties = list(list(kind = "curvature", weight = "lambda")))),
    loss = loss, search = list(kind = "fixed", values = list(lambda = list(scalar = lambda))),
    control = list(tolerance = 1e-12, max_iterations = 500L, min_pivot = 1e-10,
                   feasibility_tolerance = 1e-9),
    constraints = list()
  )

  # Frequency expansion makes weighted MAD an ordinary R mad(), with no
  # weighted selection or cumulative summation. The total is odd in both windows.
  stopifnot(sum(w) %% 2 == 1)
  indices <- rep(x, w)
  sm <- smoothCon(s(x, bs = "cr", k = length(knots)), data = data.frame(x = x[indices]),
                  knots = list(x = knots), absorb.cons = FALSE, scale.penalty = FALSE)[[1]]
  stopifnot(identical(as.numeric(sm$xp), as.numeric(knots)))
  X <- sm$X
  P <- sm$S[[1]]
  A <- cov2cor(crossprod(X) + lambda * P)
  factor <- chol(A, pivot = TRUE)
  stopifnot(attr(factor, "rank") == ncol(X))
  pivot <- min(diag(factor)^2)
  smallest <- min(eigen(A, symmetric = TRUE, only.values = TRUE)$values)
  refused <- pivot < spec$control$min_pivot

  reference <- function(market) {
    y <- prices[indices, market]
    qr_fit <- function(weights) {
      gam(y ~ X - 1, weights = weights, paraPen = list(X = list(P, sp = lambda)))
    }
    fit <- qr_fit(rep(1, length(y)))
    b <- coef(fit)
    sigma <- NULL
    if (!is.null(burn)) {
      for (k in seq_len(burn)) {
        # Deviance residuals include the current weights. Keep the response units.
        r <- residuals(fit, type = "response")
        stopifnot(loss$multiple * mad(r) > loss$floor)
        fit <- qr_fit(MASS::psi.huber(r / mad(r), k = loss$multiple))
      }
      sigma <- mad(residuals(fit, type = "response"))
      delta <- max(loss$floor, loss$multiple * sigma)
      b <- huber_minimum(X, y, lambda * P, coef(fit), delta)
    }
    values <- drop(PredictMat(sm, data.frame(x = nodes)) %*% b)
    interpolate <- splinefun(nodes, values, method = "natural")
    list(cohort = market, scale = sigma, values = unname(values),
         served = interpolate(pmax(min(x), pmin(max(x), grid))))
  }

  tolerance <- if (lambda == 1e13) 0.1 else if (!is.null(burn)) 1e-5 else 1e-6
  list(id = id, inputs = list(spec = spec, data = rows, grid = grid),
       expected = list(knots = knots, initial_pivot = pivot, smallest_eigenvalue = smallest,
                       refused = refused, nodes = if (refused) NULL else nodes,
                       tolerance = tolerance, curves = if (refused) list() else lapply(markets, reference)))
}

suite <- list(
  meta = list(suite_id = "curve_fit_real_cohorts", schema_version = 1L, status = "provisional",
              reference_source = list(name = "Erste Bank AG via R datasets::EuStockMarkets",
                                      version = as.character(getRversion())),
              generated = list(at = as.character(Sys.Date()), by = "generate_real_cohorts.R",
                               command = "Rscript goldens/data/curve_fit/generate_real_cohorts.R",
                               environment = list(mgcv = as.character(packageVersion("mgcv")),
                                                  MASS = as.character(packageVersion("MASS"))))),
  cases = list(case("earlier", n = 37), case("latest"), case("distant", policy = distant),
               case("above_gate", lambda = 1e13), case("below_gate", lambda = 1e14),
               case("freeze_0", burn = 0L), case("freeze_5", burn = 5L), case("freeze_20", burn = 20L))
)
jsonlite::write_json(suite, "goldens/data/curve_fit/real_cohorts.json", digits = I(17),
                     auto_unbox = TRUE, pretty = TRUE, null = "null")
