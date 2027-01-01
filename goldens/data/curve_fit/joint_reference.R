# Offline reference for CURVE-FIT-007. Run from the repository root.
library(mgcv)
library(Matrix)
stopifnot(getRversion() == "4.6.1", packageVersion("mgcv") == "1.9.4",
          packageVersion("MASS") == "7.3.65", packageVersion("Matrix") == "1.7.5",
          packageVersion("jsonlite") == "2.0.0")

# Potvin, Lechowicz and Tardif (1990), doi:10.2307/1938276.
d <- as.data.frame(datasets::CO2)
plant <- as.character(d$Plant)
group <- factor(substr(plant, 1, 2), levels = c("Qn", "Qc", "Mn", "Mc"))
y <- d$uptake
knots <- c(95, 250, 435, 675, 1000)
ridge <- 0.5
lambda <- 1e6
multiple <- 1.345

# Helmert contrasts keep the plant effects centered within each group.
# The blocks are orthonormal, so the full-effect ridge here is diagonal.
U <- qr.Q(qr(contr.helmert(3)))
Z <- kronecker(diag(4), U)
plant_rows <- match(plant, unique(plant))
sm <- smoothCon(s(conc, bs = "cr", k = 5), data = d, knots = list(conc = knots),
                scale.penalty = FALSE)[[1]]
X <- cbind(Z[plant_rows, ], sm$X)
P <- as.matrix(bdiag(diag(ridge, 8), lambda * sm$S[[1]]))
model <- function(w) magic(y, X, sp = numeric(), S = list(), off = integer(),
                           H = P, w = sqrt(w))
ols <- model(rep(1, nrow(X)))
residual <- function(b) y - drop(X %*% b)
scales <- function(b) as.numeric(tapply(residual(b), group, mad))
gate <- function(b) multiple * scales(b)[group]

# One adapting step using MASS and mgcv. All four sample sizes are odd
# and all weights are one, so stats::mad implements both required medians.
warm <- model(MASS::psi.huber(residual(ols$b), k = gate(ols$b)))
delta <- gate(warm$b)
stopifnot(min(delta) > 0.01)

# Find the zero of the penalized Huber score by BFGS on its squared norm.
# No reweighting loop or production stop test is used for this minimum.
score <- function(b) {
    r <- residual(b)
    drop(crossprod(X, r * MASS::psi.huber(r, k = delta)) - P %*% b)
}
objective <- function(b) sum(score(b)^2)
gradient <- function(b) {
    active <- MASS::psi.huber(residual(b), k = delta, deriv = 1)
    -2 * drop((crossprod(X, active * X) + P) %*% score(b))
}
robust <- optim(warm$b, objective, gradient, method = "BFGS",
                control = list(maxit = 1000, reltol = 1e-15, abstol = 1e-26))
stopifnot(robust$convergence == 0, max(abs(score(robust$par))) < 1e-10)
final_w <- MASS::psi.huber(residual(robust$par), k = delta)

# Independent off-sample predictions. One probe per plant in row order.
probe_x <- rep(c(150, 375, 800), 4)
probe <- cbind(Z, PredictMat(sm, data.frame(conc = probe_x)))
reference <- function(b, weights) {
    edf <- magic.post.proc(X, model(weights), w = weights)$edf
    list(predictions = drop(probe %*% b),
         df = colSums(matrix(edf[1:8], 2)),
         shared_df = sum(edf[9:13]))
}
squared <- reference(ols$b, rep(1, 84))
huber <- reference(robust$par, final_w)
huber$scale <- as.numeric(scales(warm$b))
huber$threshold <- multiple * huber$scale

# Separate 85-column pivot panel. Each plant is observed at the seven
# knots. A shared treatment contrast lies in the span of these columns.
# The last column of the augmented design pays the two-level ridge.
treatment <- as.character(d$Treatment)
contrast <- contr.sum(2)[d$Treatment, 1]
pivot_case <- function(ridge) {
    augmented <- rbind(cbind(diag(84), contrast), c(rep(0, 84), sqrt(2 * ridge)))
    a <- cov2cor(crossprod(augmented))
    smallest <- min(eigen(a, symmetric = TRUE, only.values = TRUE)$values)
    # At zero ridge the null vector is exact. Do not request a Cholesky
    # factor of a singular matrix.
    pivot <- if (ridge == 0) 0 else min(diag(chol(a, pivot = TRUE))^2)
    list(smallest_eigenvalue = smallest, pivot = pivot)
}
ridges <- c(0, 1e-9, 6e-9, 1e-8, 1)
panel <- lapply(ridges, pivot_case)
# Each interpolating spline has its own seven observations. The shared
# offset is uniquely zero under positive ridge.
interpolants <- vapply(unique(plant), function(id) {
    rows <- plant == id
    splinefun(d$conc[rows], y[rows], method = "natural")(375)
}, numeric(1))

# Wire inputs are frozen alongside the external results.
wire <- function(...) {
    columns <- list(...)
    list(row_count = length(columns[[1]]), columns = lapply(names(columns), function(name) {
        values <- columns[[name]]
        type <- if (is.numeric(values)) "float64" else "string"
        list(name = name, data = list(type = type, values = values))
    }))
}
base <- list(schema = "finstack_quant.curve_fit_spec/1",
             cohort = list(mode = "joint", column = "group", levels = levels(group)),
             response = list(column = "y", unit = "umol/m2/s", transform = "identity"),
             weights = list(kind = "raw", column = "w"),
             terms = list(
                 list(kind = "spline", name = "uptake", x = "x", basis = "natural_cubic",
                      knots = list(kind = "fixed", values = knots), scope = "shared",
                      penalties = list(list(kind = "curvature", weight = "lambda"))),
                 list(kind = "categorical", name = "effect", column = "plant", unseen = "error",
                      scope = "per_cohort", penalties = list(list(kind = "ridge", weight = "ridge")))),
             search = list(kind = "fixed", values = list(lambda = list(scalar = lambda),
                                                         ridge = list(scalar = ridge))),
             control = list(tolerance = 1e-12, max_iterations = 2000, min_pivot = 1e-10,
                            feasibility_tolerance = 1e-9),
             constraints = list(), loss = list(kind = "squared"))
huber_spec <- base
huber_spec$loss <- list(kind = "huber", multiple = multiple, floor = 0.01, burn_in = 1)
large <- base
large$cohort <- list(mode = "joint", column = "plant", levels = unique(plant))
large$terms[[1]]$scope <- "per_cohort"
large$terms[[1]]$knots$values <- unique(d$conc)
large$terms[[1]]$penalties <- list()
large$terms[[2]]$column <- "treatment"
large$terms[[2]]$scope <- "shared"
large$search$values <- list(ridge = list(scalar = 1))

meta <- list(schema_version = 1, suite_id = "curve_fit_joint", status = "provisional",
             description = "CURVE-FIT-007, shared spline and 85-column pivot panel",
             reference_source = list(name = "R datasets::CO2, mgcv, MASS and LAPACK",
                                     version = "4.6.1, 1.9-4, 7.3-65, 3.12.1",
                                     url = "https://doi.org/10.2307/1938276"),
             generated = list(at = format(Sys.time(), "%Y-%m-%dT%H:%M:%SZ", tz = "UTC"),
                              by = "joint_reference.R",
                              command = "Rscript --vanilla goldens/data/curve_fit/joint_reference.R"))
cases <- list(
    list(id = "shared_spline",
         inputs = list(data = wire(group = as.character(group), plant = plant, x = d$conc,
                                   y = y, w = rep(1, 84)),
                       probe = wire(group = rep(levels(group), each = 3), plant = unique(plant), x = probe_x),
                       squared = base, huber = huber_spec),
         expected = list(squared = squared, huber = huber)),
    list(id = "shared_treatment",
         inputs = list(data = wire(plant = plant, treatment = treatment, x = d$conc,
                                   y = y, w = rep(1, 84)),
                       probe = wire(plant = unique(plant), treatment = treatment[!duplicated(plant)],
                                    x = rep(375, 12)), spec = large, ridges = ridges),
         expected = list(panel = panel, predictions = unname(interpolants),
                         df = 7, shared_df = 0)))
jsonlite::write_json(list(meta = meta, cases = cases),
                     "goldens/data/curve_fit/joint_reference.json",
                     pretty = TRUE, digits = NA, auto_unbox = TRUE)
