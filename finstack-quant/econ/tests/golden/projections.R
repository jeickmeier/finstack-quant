# Independent offline controls. Run from the workspace root with Rscript --vanilla.
path <- "finstack-quant/econ/tests/golden/projections.R"
cases <- list()
x <- c(-1, 2, 0, 1, -2, 3, -1, 2, 1, -3, 0, 1, -1, 2, 0, -2, 3, -1, 1, 2)
y <- c(2, 7, 3, 7, -1, 6, 2, 8, 4, -1, 3, 4, 1, 6, 2, -2, 10, 2, 5, 8)
u <- c(0.4, 1, -2, -0.1, 0.2, 1, -1, 2, 0, 1, -1, 0.1, 1, 2, -2, -1, 0, 0.1, 0.3, 0.2)
z <- x + 0.25 * u
n <- length(x)
tw <- function(d, L) pmax(1 - abs(outer(d, d, "-")) / (1 + L), 0)
rows <- function(x = x, y = y, t = seq_along(x), instrument = NULL, w = NULL) {
  lapply(seq_along(x), function(i) {
    r <- list(period = t[i], outcome = y[i], shock = x[i])
    if (!is.null(instrument)) r$instrument <- instrument[i]
    if (!is.null(w)) r$controls <- I(w[i])
    r
  })
}
inputs <- function(observations, method, leads, lag = 0, L = 1) {
  list(
    rows = observations, horizons = I(leads), lags = lag, cumulative = FALSE,
    level = 0.95, inference = if (L == 0) "white" else list(hac = list(bandwidth = L)), method = method
  )
}
save_lp <- function(id, spec, origins, effects, V, ...) {
  cases[[length(cases) + 1L]] <<- list(
    op = "study", id = id, spec = spec, rows = lapply(origins, function(i) I(i - 1L)),
    effects = unname(as.matrix(effects)), covariance = unname(as.matrix(V)), ...
  )
}
# Standalone regression at each lead, using a dense covariance matrix in calendar time.
d <- c(1:7, 9:21)
for (L in c(0, 2)) {
  leads <- c(2, 0)
  origins <- list()
  b <- numeric()
  S <- matrix(0, n, 2)
  for (j in 1:2) {
    h <- leads[j]
    i <- which((d + h) %in% d & (d - 1) %in% d)
    previous <- match(d[i] - 1, d)
    Y <- y[match(d[i] + h, d)]
    X <- cbind(1, y[previous], x[previous], x[i])
    fit <- lm.fit(X, Y)
    origins[[j]] <- i
    b[j] <- coef(fit)[4]
    S[i, j] <- qr.solve(X, diag(length(i)))[4, ] * resid(fit)
  }
  save_lp(paste0("linear", L), inputs(rows(x, y, d), "linear", leads, 1, L), origins, b, t(S) %*% tw(d, L) %*% S)
}

# Separate entity intercepts in R give a reference for the within-estimator.
entity <- rep(1:4, each = 5)
period <- rep(1:5, 4)
i <- which(period < 5)
X <- cbind(model.matrix(~ factor(entity[i]) - 1), x[i])
fit <- lm.fit(X, y[i + 1])
S <- qr.solve(X, diag(length(i)))[5, ] * resid(fit)
spec <- inputs(rows(x, y, period), "linear", 1)
spec$entities <- entity
spec$inference <- list(driscoll_kraay = list(bandwidth = 1L))
save_lp("panel", spec, list(i), coef(fit)[5], t(S) %*% tw(period[i], 1) %*% S)

# Logistic state weights are lagged by one exact date. Fit low and high
# slopes directly rather than recovering the high coefficient by contrast.
i <- 2:n
p <- plogis(1.4 * (u[i - 1] - 0.2))
X <- cbind(1, p, (1 - p) * x[i], p * x[i])
fit <- lm.fit(X, y[i])
S <- t(qr.solve(X, diag(length(i)))[3:4, ]) * resid(fit)
method <- list(logistic = list(states = u, midpoint = 0.2, slope = 1.4))
save_lp("state", inputs(rows(x, y), method, 0), list(i), matrix(coef(fit)[3:4], 1),
  t(S) %*% tw(i, 1) %*% S,
  probabilities = p
)

# Single-instrument Anderson-Rubin nonrejection using separate null-adjusted regressions.
i <- 1:n
grid <- c(-4, -1, 0, 1, 1.5, 2, 3, 8)
for (weak in c(FALSE, TRUE)) {
  Z <- if (weak) u else z
  X <- cbind(1, Z)
  a <- qr.solve(X, diag(n))[2, ]
  first <- lm(x ~ Z)
  reduced <- lm(y ~ Z)
  b <- coef(reduced)[2] / coef(first)[2]
  W <- tw(i, 1)
  first_wald <- coef(first)[2]^2 / drop(t(a * resid(first)) %*% W %*% (a * resid(first)))
  S <- a * resid(lm(I(y - b * x) ~ Z)) / coef(first)[2]
  accepted <- sapply(grid, function(theta) {
    f <- lm(I(y - theta * x) ~ Z)
    se <- sqrt(drop(t(a * resid(f)) %*% W %*% (a * resid(f))))
    abs(coef(f)[2] / se) <= qnorm(0.975)
  })
  stopifnot((first_wald < 10) == weak)
  save_lp(if (weak) "weak" else "strong", inputs(rows(x, y, instrument = Z), list(iv = list(grid = grid)), 0),
    list(i), b, if (weak) matrix(numeric(), 0, 0) else t(S) %*% W %*% S,
    ar_accepted = unname(accepted), first_stage_wald = unname(first_wald)
  )
}

# Exact inverse-probability functional. Differentiate by perturbing the
# estimation weights and refitting every nuisance by R GLM/OLS.
treat <- c(0, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 0, 0, 0, 1, 0, 1)
for (augmented in c(FALSE, TRUE)) {
  known <- if (augmented) NULL else rep(c(.4, .6), 10)
  effect <- function(w) {
    prob <- if (augmented) {
      fitted(glm(treat ~ u,
        weights = w, family = quasibinomial(),
        control = glm.control(epsilon = 1e-14)
      ))
    } else {
      known
    }
    pred <- function(k) {
      if (!augmented) {
        return(0)
      }
      fit <- lm(y ~ u, weights = w, subset = treat == k)
      predict(fit, newdata = data.frame(u = u))
    }
    m1 <- pred(1)
    m0 <- pred(0)
    weighted.mean(m1 - m0 + treat * (y - m1) / prob - (1 - treat) * (y - m0) / (1 - prob), w)
  }
  step <- 1e-4
  S <- apply(diag(step, n), 2, function(change) (effect(1 + change) - effect(1 - change)) / (2 * step))
  prob <- if (augmented) unname(fitted(glm(treat ~ u, family = binomial(), control = glm.control(epsilon = 1e-14)))) else known
  method <- list(propensity = list(augmented = augmented, probabilities = known))
  save_lp(if (augmented) "aipw" else "ipw", inputs(rows(treat, y, w = u), method, 0), list(i), effect(rep(1, n)),
    t(S) %*% tw(i, 1) %*% S,
    probabilities = prob
  )
}

# Spline estimator with unrestricted horizon intercepts and joint penalty.
leads <- 0:4
B <- splines::bs(leads, degree = 3, knots = 2, intercept = TRUE)
D <- cbind(matrix(0, 3, 5), diff(diag(5), differences = 2))
origins <- lapply(leads, function(h) seq_len(n - h))
stack <- do.call(rbind, lapply(leads, function(h) {
  i <- origins[[h + 1]]
  cbind(i, y[i + h], diag(5)[rep(h + 1, length(i)), ], x[i] %o% B[h + 1, ])
}))
X <- stack[, -(1:2)]
A <- solve(crossprod(X) + 0.7 * crossprod(D), t(X))
coef <- A %*% stack[, 2]
fit <- drop(X %*% coef)
b <- B %*% tail(coef, 5)
S <- t(B %*% tail(A, 5)) * (stack[, 2] - fit)
save_lp(
  "smooth", inputs(rows(x, y), list(smooth = list(knots = I(2), penalty = 0.7)), leads),
  origins, b, t(S) %*% tw(stack[, 1], 1) %*% S
)

# Two-step joint GMM, stacking two excluded instruments by two horizons.
leads <- c(0, 2)
origins <- lapply(leads, function(h) seq_len(n - h))
X <- matrix(0, 4, 2)
Y <- numeric(4)
Z <- matrix(0, n, 4)
M <- matrix(0, n, 4)
for (j in 1:2) {
  i <- origins[[j]]
  index <- (2 * j - 1):(2 * j)
  Z[i, index] <- scale(cbind(z, u)[i, ], scale = FALSE)
  d <- x[i] - mean(x[i])
  r <- y[i + leads[j]] - mean(y[i + leads[j]])
  X[index, j] <- crossprod(Z[i, index], d)
  Y[index] <- crossprod(Z[i, index], r)
  predicted <- fitted(lm.fit(Z[i, index], d))
  pilot <- sum(predicted * r) / sum(predicted * d)
  M[i, index] <- Z[i, index] * (r - pilot * d)
}
W <- solve(t(M) %*% tw(1:n, 1) %*% M)
A <- solve(t(X) %*% W %*% X, t(X) %*% W)
b <- A %*% Y
for (j in 1:2) {
  i <- origins[[j]]
  index <- (2 * j - 1):(2 * j)
  residual <- y[i + leads[j]] - x[i] * b[j]
  M[i, index] <- Z[i, index] * (residual - mean(residual))
}
S <- M %*% t(A)
save_lp("joint", inputs(rows(x, y), list(joint_gmm = list(instruments = cbind(z, u))), leads),
  origins, b, t(S) %*% tw(1:n, 1) %*% S,
  hansen = drop(t(Y - X %*% b) %*% W %*% (Y - X %*% b)),
  instruments = Z[, 1:2]
)

# Structural system, recursive and externally supplied shocks.
data <- cbind(y, x)
scenario <- rbind(c(1, -0.25), c(0, 1), c(-0.5, 0.1))
lags <- cbind(1, data[-n, ])
aux <- lm.fit(lags, data[-1, ])
innov <- resid(aux)
orthogonal <- innov %*% solve(chol(crossprod(innov) / (n - 1)))
for (recursive in c(TRUE, FALSE)) {
  shocks <- if (recursive) orthogonal else cbind(u[-1], z[-1])
  responses <- forecasts <- raw <- corrected <- errors <- list()
  for (h in 0:2) {
    i <- 1:(n - h - 1)
    X <- cbind(lags[i, ], shocks[i, ])
    Y <- data[i + h + 1, ]
    f <- lm.fit(X, Y)
    responses[[h + 1]] <- t(coef(f)[4:5, ])
    forecasts[[h + 1]] <- drop(c(1, data[n, ]) %*% coef(f)[1:3, ])
    A <- qr.solve(X, diag(length(i)))[4:5, ]
    errors[[h + 1]] <- t(sapply(1:2, function(s) {
      S <- t(A) * resid(f)[, s]
      sqrt(diag(t(S) %*% tw(i, 1) %*% S))
    }))
    fevd <- function(rows) {
      e <- resid(lm.fit(lags[rows, ], Y[rows, ]))
      sapply(1:2, function(j) {
        path <- sapply(0:h, function(t) shocks[rows + t, j])
        errors <- resid(lm.fit(cbind(1, path), e))
        1 - colSums(errors^2) / colSums(e^2)
      })
    }
    raw[[h + 1]] <- fevd(i)
    deletes <- lapply(i, function(j) fevd(i[-j]))
    corrected[[h + 1]] <- length(i) * raw[[h + 1]] - (length(i) - 1) * Reduce("+", deletes) / length(i)
  }
  adjusted <- lapply(1:3, function(step) {
    forecasts[[step]] +
      drop(Reduce("+", lapply(1:step, function(j) responses[[j]] %*% scenario[step - j + 1, ])))
  })
  history <- lapply(1:(n - 1), function(t) {
    Reduce("+", lapply(
      1:min(t, 3),
      function(j) responses[[j]] %*% diag(shocks[t - j + 1, ])
    ))
  })
  remainder <- data[-1, ] - do.call(rbind, lapply(history, rowSums))
  spec <- list(
    data = data, names = c("output", "shock"), lags = 1, max_horizon = 2, bandwidth = 1,
    level = .95, scenario = scenario, shocks = if (!recursive) shocks else NULL
  )
  cases[[length(cases) + 1L]] <- list(
    op = "structural", spec = spec, shocks = shocks, response = responses, forecasts = forecasts,
    scenario = adjusted, history = history, remainder = remainder, fevd = raw, corrected = corrected, errors = errors
  )
}

meta <- list(
  suite_id = "econ_projections", description = "Dated local projection systems",
  reference_source = list(name = "R stats and splines", version = as.character(getRversion())),
  generated = list(
    at = "2026-12-29", by = basename(path), command = paste("Rscript --vanilla", path),
    environment = list(R = R.version.string, platform = R.version$platform, jsonlite = as.character(packageVersion("jsonlite")))
  ),
  status = "provisional", schema_version = 1L, extra = list(source_md5 = unname(tools::md5sum(path)), abs_tolerance = 2e-9)
)
jsonlite::write_json(list(meta = meta, cases = cases), sub("[.]R$", ".json", path), auto_unbox = TRUE, digits = 16, pretty = TRUE, null = "null")
