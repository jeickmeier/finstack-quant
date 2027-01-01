# Run in this directory with Rscript --vanilla ladder_reference.R.
# Independent programs for CURVE-FIT-009, never run as part of the tests.
suppressPackageStartupMessages(library(mgcv))
stopifnot(
  getRversion() == "4.6.1", packageVersion("mgcv") == "1.9.4",
  packageVersion("MASS") == "7.3.65"
)
a <- subset(datasets::airquality, !is.na(Ozone))
labels <- month.abb[5:9]
months <- month.abb[a$Month]
temp <- ifelse(a$Temp >= 80, "hot", "cool")
column <- function(name, type, values) list(name = name, data = list(type = type, values = values))
data <- list(row_count = nrow(a), columns = list(
  column("month", "string", months), column("wind", "float64", a$Wind),
  column("temp", "string", temp), column("ozone", "float64", a$Ozone),
  column("w", "float64", rep(1, nrow(a)))
))
knots <- c(3, 6, 9.300001, 14, 18)
spec <- list(
  schema = "finstack_quant.curve_fit_spec/1",
  cohort = list(mode = "joint", column = "month", levels = labels),
  response = list(column = "ozone", transform = "identity", unit = "ppb"),
  weights = list(kind = "raw", column = "w"),
  terms = list(
    list(
      kind = "spline", name = "base", x = "wind", basis = "natural_cubic",
      knots = list(kind = "fixed", values = knots), scope = "per_cohort",
      penalties = list(list(kind = "curvature", weight = "lambda"))
    ),
    list(
      kind = "categorical", name = "temp", column = "temp", unseen = "error",
      scope = "shared", penalties = list(list(kind = "ridge", weight = "ridge"))
    )
  ),
  search = list(kind = "fixed", values = list(lambda = list(scalar = 5), ridge = list(scalar = 1))),
  control = list(tolerance = 1e-10, max_iterations = 200, min_pivot = 1e-10, feasibility_tolerance = 1e-9),
  loss = list(kind = "squared")
)
grid <- function(points) list(column = "wind", pairing = "same", points = points)
hot <- list(kind = "level", term = "temp", level = "hot")
mix <- list(kind = "mix", term = "temp", shares = list(cool = 0.5, hot = 0.5))
side <- function(month, effect) list(kind = "row", cohort = month, effects = list(effect))
order <- list(
  kind = "ordered_ladder", name = "order", across = labels, within = NULL,
  others = list(mix), gap = 1, grid = grid(list(kind = "stepped", over = "union", step = 3.6))
)
premium <- list(
  kind = "compare", name = "premium", high = side("May", hot), low = side("May", mix),
  relation = "ge", gap = 25, grid = grid(list(kind = "fixed", values = I(10)))
)
pins <- list(
  kind = "compare", name = "pins", high = side("Jul", hot), low = side("Jun", mix),
  relation = "eq", gap = 12, grid = grid(list(kind = "stepped", over = "overlap", step = 0.2))
)

# The external design has 25 mgcv spline columns and two explicit indicators.
# R constrains their pooled weighted sum directly, without eliminating a level.
sm <- smoothCon(s(wind, bs = "cr", k = 5), data.frame(wind = a$Wind),
                knots = list(wind = knots), absorb.cons = FALSE, scale.penalty = FALSE)[[1]]
X <- cbind(as.matrix(Matrix::bdiag(split(as.data.frame(sm$X), factor(months, levels = labels)) |>
                                    lapply(as.matrix))), model.matrix(~ temp - 1))
C <- matrix(c(rep(0, 25), 59, 57), 1)
stopifnot(all(colSums(X[, 26:27]) == C[1, 26:27]), all(diff(a$Month) >= 0))
P <- as.matrix(Matrix::bdiag(c(rep(list(5 * sm$S[[1]]), 5), list(diag(2)))))
basis <- function(month, x) {
  span <- range(a$Wind[months == month])
  at <- pmax(span[1], pmin(span[2], x))
  PredictMat(sm, data.frame(wind = at))
}
# Enumerated separately from the stepped-grid algorithm. May/Jun has a
# 9.3 step within 0.000015 of a knot. The knot takes precedence.
grids <- list(
  c(5.7, 6, 8, 9.300001, 12.9, 14, 16.5, 18, 20.1, 20.7),
  c(4.1, 6, 7.7, 8, 9.300001, 11.3, 14, 14.9, 18, 18.5, 20.7),
  c(2.3, 3, 4.1, 5.9, 6, 9.300001, 9.5, 13.1, 14, 14.9, 15.5),
  c(2.3, 2.8, 3, 5.9, 6, 9.300001, 9.5, 13.1, 14, 15.5, 16.6),
  10
)
# At the same mix the two shared effects cancel. At the one premium
# point, hot minus half of each level is the contrast (-1/2, 1/2).
rows <- list(
  function(x) cbind(-basis("May", x), basis("Jun", x), matrix(0, length(x), 17)),
  function(x) cbind(matrix(0, length(x), 5), -basis("Jun", x), basis("Jul", x), matrix(0, length(x), 12)),
  function(x) cbind(matrix(0, length(x), 10), -basis("Jul", x), basis("Aug", x), matrix(0, length(x), 7)),
  function(x) cbind(matrix(0, length(x), 15), -basis("Aug", x), basis("Sep", x), 0, 0),
  function(x) matrix(c(rep(0, 25), -0.5, 0.5), 1)
)
A <- do.call(rbind, Map(function(f, x) f(x), rows, grids))
b <- c(rep(1, 43), 25)
theta <- pcls(list(
  X = X, y = a$Ozone, w = rep(1, nrow(a)), C = C,
  S = list(P), off = 0, sp = 1, Ain = A, bin = b,
  p = c(rep(c(10, 20, 30, 40, 50), each = 5), -57, 59)
))
# The external active-set basis is independent. Verify the supporting dual
# and retain only the unique temperature contrast multiplier.
H <- crossprod(X) + P
rhs <- crossprod(X, a$Ozone)
active <- attr(theta, "active")
B <- rbind(C, A[active, ])
dual <- qr.solve(t(B), H %*% theta - rhs)
stopifnot(
  all(dual[-1] > 0), all(A %*% theta >= b - 1e-9),
  max(abs(B %*% theta - c(0, b[active]))) < 1e-9,
  max(abs(t(B) %*% dual - (H %*% theta - rhs))) < 1e-9
)

# Dense equality: use the SVD of the full saddle-point system, including
# all redundant equality rows. No normal selection or whitening.
pin_grid <- sort(c(seq(8, 14.8, by = 0.2), 9.300001, 14.9))
D <- cbind(matrix(0, length(pin_grid), 5), -basis("Jun", pin_grid), basis("Jul", pin_grid),
           matrix(0, length(pin_grid), 10), -0.5, 0.5)
E <- rbind(C, D)
K <- rbind(cbind(H, t(E)), cbind(E, matrix(0, nrow(E), nrow(E))))
target <- c(rhs, 0, rep(12, nrow(D)))
solution <- MASS::ginv(K, tol = 1e-12) %*% target
stopifnot(max(abs(K %*% solution - target)) < 1e-9)
pinned <- solution[1:27]

# Record the full slack vectors, positions, active sets and violations.
report <- function(x, slack, violation) list(
  x = I(x), slack = I(as.numeric(slack)), binding = I(as.numeric(abs(slack)) <= 1e-9),
  max_violation = violation
)
orders <- Map(function(f, x, gap) {
  fine <- unlist(Map(function(l, r) seq(l, r, length.out = 9), head(x, -1), tail(x, -1)))
  report(x, f(x) %*% theta - gap, max(0, gap - f(fine) %*% theta))
}, rows[1:4], grids[1:4], rep(1, 4))
premium_slack <- drop(tail(A, 1) %*% theta - 25)
orders[[5]] <- report(10, premium_slack, max(0, -premium_slack))
orders[[5]]$multiplier <- dual[-1][active == 44]
equalities <- list(report(pin_grid, D %*% pinned - 12, max(abs(D %*% pinned - 12))))
case <- function(id, constraints, coefficients, comparisons) {
  spec$constraints <- constraints
  list(id = id, inputs = list(spec = spec, data = data),
       expected = list(predictions = drop(X %*% coefficients), constraints = comparisons,
                       binding_rows = sum(unlist(lapply(comparisons, "[[", "binding")))))
}
meta <- list(
  suite_id = "curve_fit_ladder", schema_version = 1, status = "provisional",
  description = "Five monthly ozone curves under a stepped ladder and a dense equality",
  reference_source = list(name = "R datasets::airquality, mgcv::pcls and MASS::ginv",
                          version = "R 4.6.1, mgcv 1.9.4, MASS 7.3-65"),
  generated = list(at = "2027-01-01T16:49:19Z", by = "ladder_reference.R",
                   command = "Rscript --vanilla ladder_reference.R"),
  extra = list(
    units = "Ozone ppb, wind mph. No valuation date for these 1973 measurements.",
    methodology = "CURVE-FIT-009 (2026-12-22), squared loss, raw unit weights.",
    tolerances = "1e-7 ppb absolute for solver differences on O(100) ppb scales, 1e-6 for the O(1000) dual, 1e-12 mph for binary64 step rounding. Exact binding flags at 1e-9 ppb feasibility."
  )
)
cases <- list(case("union", list(order, premium), theta, orders),
              case("overlap", list(pins), pinned, equalities))
writeLines(jsonlite::toJSON(list(meta = meta, cases = cases), digits = I(17), auto_unbox = TRUE,
                            pretty = TRUE, null = "null"), "ladder_reference.json")
