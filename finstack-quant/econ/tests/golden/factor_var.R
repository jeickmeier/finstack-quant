# Offline independent controls. No Rust data or results are read.
path <- "finstack-quant/econ/tests/golden/factor_var.R"
x <- c(1, -1, 2, 2, -2, 3, -1, 1, -3, 2, 0, 2)
z <- c(3, 2, 1, -1, 1, 2, 0, 3, -2, 1, 0, 0)
v <- c(1.7, -.3, -1, 1.6, 2.1, -.7, .6, -1.2, .3, .4, -1.1, .8)
w <- c(-.4, .5, 2.3, 1.3, -.4, .5, -.6, 1.6, .2, -1.7, -.2, .5)
Y <- cbind(x + .5 * v, 2 * x + z, 3 * x - z + w, 1.2 * x + w - 1.1 * v, .9 * x - .6 * w + .3 * z)
Y <- unname(Y)
Tn <- nrow(Y)
N <- ncol(Y)
panel <- list(values = Y, names = letters[1:N], rank = 1)
cases <- list()
# Solve check-loss regressions by enumerating all bases. Smooth single-variable
# fits instead invert the scalar gradient on a bracket.
rq <- function(a, y, q, solver, h) {
  if (solver == "exact") {
    fits <- combn(length(y), ncol(a), function(i) {
      A <- a[i, , drop = FALSE]
      if (abs(det(A)) < 1e-11) {
        return(rep(NA_real_, ncol(a)))
      }
      solve(A, y[i])
    })
    fits <- matrix(fits, ncol(a))
    u <- y - a %*% fits
    loss <- colSums(pmax(q * u, (q - 1) * u))
    return(fits[, which.min(loss)])
  }
  root <- function(b) {
    u <- (y - b * a) / h
    p <- switch(solver,
      gaussian = pnorm(u),
      logistic = plogis(u),
      epanechnikov = 0.5 + .75 * pmin(1, pmax(u, -1)) - .25 * pmin(1, pmax(u, -1))^3
    )
    sum(a * (p + q - 1))
  }
  uniroot(root, c(-200, 200), tol = 1e-13)$root
}
orient <- function(x) {
  s <- svd(x)
  sign <- sign(s$v[which.max(abs(s$v[, 1])), 1])
  list(f = s$u[, 1] * sign * sqrt(nrow(x)), l = s$v[, 1] * sign * s$d[1] / sqrt(nrow(x)))
}
pc <- function(x) {
  s <- prcomp(x)
  s$x[, 1] * sign(s$rotation[which.max(abs(s$rotation[, 1])), 1])
}
h <- 6
target <- c(-.619, -.458, -1.011, -.083, .036, -1.529, .502, -1.619, -.029, -.656, .062, -.145)
for (solver in c("gaussian", "logistic", "epanechnikov", "exact")) {
  qs <- c(.32, .71)
  spec <- list(panel = panel, quantiles = qs, solver = if (solver == "exact") solver else list(smooth = list(kernel = solver)), iterations = 2, tolerance = 1e-12, bandwidth = h, hac_lags = 1, growth = list(target = target, horizon = 1, alpha = .45, rearrange = TRUE))
  fits <- list()
  growth <- numeric()
  for (q in qs) {
    F <- matrix(pc(Y))
    for (i in 1:2) {
      L <- matrix(apply(Y, 2, function(y) rq(F, y, q, solver, h)))
      F <- matrix(apply(Y, 1, function(y) rq(L, y, q, solver, h)))
    }
    fitted <- tcrossprod(F, L)
    part <- orient(fitted)
    e <- Y - fitted
    loss <- mean(pmax(e * q, e * (q - 1)))
    estimates <- list(scores = part$f, loadings = part$l, fitted = fitted, loss = loss, r2 = cor(part$f, pc(Y))^2)
    if (solver != "exact") {
      W <- pmax(1 - abs(outer(1:Tn, 1:Tn, "-")) / 2, 0)
      estimates$errors <- apply(e, 2, function(r) {
        u <- r / h
        p <- switch(solver,
          gaussian = pnorm(u),
          logistic = plogis(u),
          epanechnikov = .5 + .75 * pmin(1, pmax(u, -1)) - .25 * pmin(1, pmax(u, -1))^3
        )
        density <- switch(solver,
          gaussian = dnorm(u),
          logistic = dlogis(u),
          epanechnikov = .75 * pmax(1 - u * u, 0)
        ) / h
        gradient <- (q - 1 + p) * part$f
        drop(sqrt(t(gradient) %*% W %*% gradient)) / sum(density * part$f^2)
      })
    }
    g <- rq(cbind(1, part$f[-Tn]), target[-1], q, "exact", h)
    growth <- c(growth, drop(g %*% c(1, part$f[Tn])))
    fits[[length(fits) + 1L]] <- estimates
  }
  pred <- sort(growth)
  gar <- approx(qs, pred, .45)$y
  es <- (.32 * pred[1] + .13 * mean(c(pred[1], gar))) / .45
  crossings <- sum(fits[[1]]$fitted > fits[[2]]$fitted + 1e-7)
  print(list(solver = solver, growth = growth, crossings = crossings))
  cases[[length(cases) + 1L]] <- list(op = "factors", spec = spec, fits = fits, growth = growth, gar = gar, es = es, crossings = crossings)
}

# Reduced law and recursive responses by direct forward simulation.
Z <- cbind(1, z)
spec <- list(panel = panel, observed_names = I("policy"), observed = matrix(z), lags = 1, horizon = 2)
f0 <- pc(resid(lm(Y ~ z)))
dynamic <- function(states, intercept, loadings, B = NULL, S = NULL) {
  prev <- cbind(1, states[-Tn, ])
  if (is.null(B)) {
    fit <- lm.fit(prev, states[-1, ])
    B <- coef(fit)
    S <- crossprod(resid(fit)) / (Tn - 1)
  }
  forecast <- matrix(NA, 2, ncol(states))
  end <- states[Tn, ]
  for (i in 1:2) {
    end <- c(1, end) %*% B
    forecast[i, ] <- end
  }
  response <- list(t(chol(S)))
  for (i in 2:3) response[[i]] <- t(B[-1, ]) %*% response[[i - 1]]
  projections <- lapply(seq_along(intercept), function(i) {
    list(
      forecast = sweep(forecast %*% t(loadings[[i]]), 2, intercept[[i]], "+"),
      response = lapply(response, function(r) loadings[[i]] %*% r)
    )
  })
  list(states = states, forecast = forecast, response = response, panel = projections)
}
spec$method <- "two_step"
A <- cbind(f0, z)
B <- coef(lm(Y ~ A))
cases[[length(cases) + 1L]] <- list(op = "system", spec = spec, paths = list(dynamic(A, list(B[1, ]), list(t(B[-1, ])))))
# Quantile-augmented dynamics. Enumerate exact regression vertices or do
# scalar-factor Gaussian mean-field updates via expected squared residuals.
for (vb in c(FALSE, TRUE)) {
  settings <- list(quantiles = qs, iterations = 2, tolerance = 1e-12)
  if (vb) settings$scale <- .45
  spec$method <- if (vb) list(variational = settings) else list(quantile = settings)
  states <- matrix(NA, Tn, 3)
  states[, 3] <- z
  intercept <- list()
  loadings <- list()
  errors <- list()
  for (a in 1:2) {
    q <- qs[a]
    f <- f0
    if (!vb) {
      for (i in 1:2) {
        b <- apply(Y, 2, function(y) rq(cbind(f, 1, z), y, q, "exact", 1))
        e <- Y - Z %*% b[-1, ]
        f <- apply(e, 1, function(y) rq(matrix(b[1, ]), y, q, "exact", 1))
      }
      means <- cbind(f, 1, z) %*% b
    } else {
      b <- coef(lm(Y ~ cbind(f, 1, z) - 1))
      C <- rep(list(diag(3)), N)
      vf <- rep(1, Tn)
      uncertainty <- function() {
        outer(seq_len(Tn), seq_len(N), Vectorize(function(i, j) {
          u <- c(f[i], 1, z[i])
          drop(t(u) %*% C[[j]] %*% u + vf[i] * (C[[j]][1, 1] + b[1, j]^2))
        }))
      }
      for (iteration in 1:2) {
        design <- cbind(f, 1, z)
        wgt <- .5 / settings$scale / sqrt((Y - design %*% b)^2 + uncertainty())
        tilt <- (.5 - q) / settings$scale
        for (j in 1:N) {
          A <- crossprod(design, wgt[, j] * design) + diag(3)
          A[1, 1] <- A[1, 1] + sum(vf * wgt[, j])
          C[[j]] <- solve(A)
          b[, j] <- solve(A, crossprod(design, Y[, j] * wgt[, j] - tilt))
        }
        vv <- b[1, ]^2 + sapply(C, function(V) V[1, 1])
        vf <- 1 / (1 + drop(wgt %*% vv))
        covariances <- sapply(C, function(V) V[1, -1])
        bias <- (Y - Z %*% b[-1, ]) * wgt - tilt
        f <- vf * (drop(bias %*% b[1, ]) - rowSums(wgt * (Z %*% covariances)))
      }
      means <- cbind(f, 1, z) %*% b
      errors[[a]] <- sqrt(uncertainty())
    }
    loc <- lm.fit(Z, means)
    part <- orient(resid(loc))
    states[, a] <- part$f
    intercept[[a]] <- coef(loc)[1, ]
    map <- matrix(0, N, 3)
    map[, a] <- part$l
    map[, 3] <- coef(loc)[2, ]
    loadings[[a]] <- map
  }
  cases[[length(cases) + 1L]] <- list(op = "system", spec = spec, paths = list(dynamic(states, intercept, loadings)), errors = if (vb) errors else NULL)
}

# NumPy 2.5.5 PCG64, set-sequence state 41, increment one after warmup.
# The fixed uniform controls are generated before any estimation.
uniforms <- c(0.46269091869265366, 0.9110201490659147, 0.43057238559216704, 0.37847207689555695, 0.5291172991847608, 0.7967162339624828, 0.5224718517145912, 0.728912567511051, 0.08948985439585111, 0.7078982336827025, 0.03244150542888535, 0.9312761887581474, 0.9208255706783699, 0.05650368263882066, 0.3545727219368413, 0.7144601339826969, 0.952967130343765, 0.8509215784055824, 0.9570806877769769, 0.6715322631894536, 0.060661584775602684, 0.39698514414734065, 0.43983576798723845, 0.7230807412301401, 0.06722638927239577, 0.22734620760449242, 0.620357150594113, 0.6237338732759798, 0.6060651107597466, 0.41896078561136607, 0.953087117705607, 0.04012244910225926, 0.15747251118399408, 0.34700051116821584, 0.27024434276431486, 0.7910077060205953, 0.48417038521699973, 0.30525975362514557, 0.14863168949615557, 0.41192762016237106, 0.5165356648525823, 0.29595690358831916, 0.6703062456469877, 0.25914819492169494, 0.3681231199362429, 0.4305373155057137, 0.6862070369025289, 0.5485363646275901, 0.9640052302713489, 0.6343031284188567, 0.7267664834535119, 0.290738747881813, 0.6839674850640179, 0.8795283582160791, 0.36540152670536263, 0.8654978735939853, 0.6154469987961108, 0.8614175757852388, 0.4126485049728914, 0.5647321195628057, 0.42173591869895133, 0.7077184720558883, 0.370096550572362, 0.3823026824486898, 0.9455682972009603, 0.9174713758163453, 0.6137457908753058, 0.9398727877680274, 0.1478985317958178, 0.5385421058678167, 0.96256251168899, 0.3215474692447984, 0.2000927417297702, 0.6800998837846708, 0.6364025858470362, 0.009171295185154915, 0.927475965511744, 0.05512548749694812, 0.09940545796473821, 0.9011072087209276, 0.2606420594807376, 0.70515050917309, 0.24948928478345522, 0.4937921363774368, 0.5522562634709711, 0.6641229716203121, 0.611422518347721, 0.19421066376563445, 0.4312084836263035, 0.9899549679107676, 0.5268176487993295, 0.06838494451049182, 0.366309155273567, 0.22441418305557292, 0.7719380966789067, 0.4286349079476611, 0.5555446837512148, 0.32609516465006805, 0.7081526902614661, 0.3125562954602118, 0.6737111826395983, 0.48169434815789536, 0.11885884861369878, 0.4373884244153683, 0.3063165265189235, 0.2497369287256762, 0.9299068526960831, 0.9939270372770592, 0.7560341475949955, 0.022170210674119617, 0.7130540040936281, 0.8370886070703832, 0.5744150861808969, 0.9262715047944092, 0.2548918553583499, 0.9402872854853687, 0.854034712235284, 0.5136626760913178, 0.9346941903732487, 0.7722231979157167, 0.7284051290167529, 0.42860685558723177, 0.022012114097395008, 0.2222016352204509, 0.6116822711727262, 0.9206827676627023, 0.13856989598875158, 0.5156040636552048, 0.6004160567387862, 0.684854694465851, 0.022215112567343764, 0.43097983405444784, 0.5270865082053492, 0.46691149320955283, 0.8833560030010161, 0.587963842122014, 0.6201171245648233, 0.83476863319917, 0.9413078831047803, 0.9615925606439635, 0.8432385693448821, 0.04574255899950341, 0.11862976068883735, 0.61007363412924, 0.6221796855882619, 0.21968217802223688, 0.09637909843958559, 0.8545509583719559, 0.813503962942701, 0.12346999125249247, 0.723193147540131, 0.44918959401893843, 0.5480153962093209, 0.3696199549956283, 0.624282874853093, 0.6087734344781089, 0.09907925209893165, 0.3111335205640212, 0.7190090432250207, 0.11543581531485703)
offset <- 0
unif <- function() {
  offset <<- offset + 1L
  uniforms[offset]
}
spare <- NULL
gauss <- function() {
  if (!is.null(spare)) {
    value <- spare
    spare <<- NULL
    return(value)
  }
  r <- sqrt(-2 * log1p(-unif()))
  theta <- 2 * pi * unif()
  spare <<- r * sin(theta)
  r * cos(theta)
}
normals <- function(n) replicate(n, gauss())
spec$method <- list(gibbs = list(seed = 41, burn = 1, draws = 2, tightness = .5))
paths <- list()
states <- cbind(Y[, 1], z)
for (iteration in 1:3) {
  H <- cbind(1, states)
  measurement <- matrix(0, 3, N)
  precision <- numeric(N)
  for (j in 1:N) {
    posterior <- diag(3) + crossprod(H)
    mu <- if (j == 1) c(0, 1, 0) else solve(posterior, crossprod(H, Y[, j]))
    scale <- 2 + sum((Y[, j] - H %*% mu)^2) + if (j == 1) 0 else sum(mu^2)
    precision[j] <- qchisq(unif(), 4 + Tn) / scale
    measurement[, j] <- if (j == 1) mu else mu + backsolve(chol(posterior), normals(3)) / sqrt(precision[j])
  }
  lagged <- H[-Tn, ]
  future <- states[-1, ]
  G <- crossprod(lagged) + diag(c(.0001, 4, 4))
  M <- solve(G, crossprod(lagged, future))
  Q <- diag(2) + crossprod(future) - crossprod(M, G %*% M)
  A <- matrix(0, 2, 2)
  A[1, 1] <- sqrt(qchisq(unif(), Tn + 3))
  A[2, 1] <- gauss()
  A[2, 2] <- sqrt(qchisq(unif(), Tn + 2))
  S <- solve(A, chol(Q))
  Sigma <- crossprod(S)
  B <- M + backsolve(chol(G), matrix(normals(6), 3, 2)) %*% S
  # Build one dense, stacked likelihood including initial score, all
  # measurements and all transition equations, in whitened units.
  measurement_design <- kronecker(diag(Tn), matrix(sqrt(precision) * measurement[2, ]))
  measurement_target <- as.vector(sqrt(precision) * t(Y - Z %*% measurement[c(1, 3), ]))
  X <- matrix(0, (Tn - 1) * 2, Tn)
  R <- numeric(nrow(X))
  for (i in 2:Tn) {
    ix <- (i - 2) * 2 + 1:2
    X[ix, c(i - 1, i)] <- cbind(-B[2, ], c(1, 0))
    R[ix] <- B[1, ] + z[i - 1] * B[3, ] - c(0, z[i])
  }
  W <- kronecker(diag(Tn - 1), solve(t(chol(Sigma))))
  X <- rbind(diag(Tn)[1, ], measurement_design, W %*% X)
  R <- c(0, measurement_target, W %*% R)
  states[, 1] <- solve(crossprod(X), crossprod(X, R)) + backsolve(chol(crossprod(X)), normals(Tn))
  if (iteration > 1) paths[[iteration - 1]] <- dynamic(states, list(measurement[1, ]), list(t(measurement[-1, ])), B, Sigma)
}
cases[[length(cases) + 1L]] <- list(op = "system", spec = spec, paths = paths, posterior = Reduce("+", lapply(paths, function(p) p$panel[[1]]$forecast)) / 2)
# Loading comparison and shared slopes with circular blocks. Each start
# below is one plus NumPy PCG64's raw word modulo 12 on a split stream.
starts <- rbind(c(5, 4, 8, 8), c(11, 5, 2, 6), c(8, 8, 3, 2), c(5, 7, 7, 2))
C <- outer(v, c(1, .2, -1, .4, -.7)) + outer(w, c(.3, .6, .2, -.5, 1))
shared <- lapply(seq_len(Tn), function(i) lapply(seq_len(N), function(j) I(C[i, j])))
spec <- list(panel = panel, quantiles = qs, solver = list(smooth = list(kernel = "gaussian")), iterations = 120, tolerance = 1e-7, bandwidth = 6, hac_lags = 1, covariates = shared, block_test = list(seed = 41, replications = 4, block_length = 3))
contrast <- function(ids) {
  A <- Y[ids, ]
  D <- C[ids, ]
  estimate <- function(q) {
    F <- matrix(pc(A))
    X <- A
    old <- Inf
    for (i in 1:120) {
      L <- matrix(apply(X, 2, function(y) rq(F, y, q, "gaussian", 6)))
      F <- matrix(apply(X, 1, function(y) rq(L, y, q, "gaussian", 6)))
      signal <- tcrossprod(F, L)
      beta <- rq(matrix(D), matrix(A - signal), q, "gaussian", 6)
      X <- A - beta * D
      e <- X - signal
      loss <- mean((q - 1 + pnorm(e / 6)) * e + 6 * dnorm(e / 6))
      if (abs(loss - old) <= 1e-7 * (1 + loss)) break
      old <- loss
    }
    stopifnot(i < 120)
    list(P = tcrossprod(L) / sum(L^2), beta = beta)
  }
  lo <- estimate(qs[1])
  hi <- estimate(qs[2])
  list(delta = lo$P - hi$P, beta = c(lo$beta, hi$beta))
}
original <- contrast(1:Tn)
statistic <- sum(original$delta^2)
boot <- apply(starts, 1, function(s) {
  ids <- unlist(lapply(s, function(i) (i - 1 + 0:2) %% Tn + 1))
  sum((contrast(ids)$delta - original$delta)^2)
})
print(list(beta = original$beta, statistic = statistic, bootstrap = boot))
cases[[length(cases) + 1L]] <- list(op = "blocks", spec = spec, slopes = original$beta, statistic = statistic, bootstrap = boot, p_value = (1 + sum(boot >= statistic)) / 5)

meta <- list(
  suite_id = "econ_factor_var", description = "Quantile panels and factor-augmented forecasts",
  reference_source = list(name = "R stats and NumPy PCG64", version = "4.6.1 and 2.5.5"),
  generated = list(
    at = "2026-12-29", by = basename(path), command = paste("Rscript --vanilla", path),
    environment = list(R = R.version.string, platform = R.version$platform, jsonlite = as.character(packageVersion("jsonlite")))
  ),
  status = "provisional", schema_version = 1L, extra = list(source_md5 = unname(tools::md5sum(path)), abs_tolerance = 2e-6)
)
jsonlite::write_json(list(meta = meta, cases = cases), sub("[.]R$", ".json", path), auto_unbox = TRUE, digits = 16, pretty = TRUE, null = "null")
