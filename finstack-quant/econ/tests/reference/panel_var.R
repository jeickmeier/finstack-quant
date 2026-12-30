# Offline dense controls for panel and quantile VARs.
# Rscript --vanilla finstack-quant/econ/tests/reference/panel_var.R
options(digits = 16)
panel <- jsonlite::read_json("finstack-quant/econ/tests/data/panel_var.json", simplifyVector = TRUE)
units <- lapply(split(seq_along(panel$entities), panel$entities), function(i) panel$values[i, ])
dh <- function(g) {
  res <- lm(g[-1, 2] ~ g[-nrow(g), 2] + g[-nrow(g), 1])
  summary(res)$coef[3, 3]^2
}
W <- sapply(units, dh)
print(W)
print(c(wbar = mean(W), zbar = sqrt(4) * (mean(W) - 1), ztilde = sqrt(4 * 2 / 5) * (4 / 6 * mean(W) - 1)))
reference <- function(system = TRUE, fod = FALSE, two = TRUE, p = 1L, dates = 3:10, sample = units) {
  # Transform entire calendar runs with an explicit dense operator.
  D <- diff(diag(10))[dates - 1, , drop = FALSE]
  A <- if (fod) {
    t(sapply(dates, function(t) {
      v <- numeric(10)
      v[t - 1] <- 1
      v[t:10] <- -1 / (11 - t)
      v / sqrt(sum(v * v))
    }))
  } else {
    D
  }
  H <- tcrossprod(A)
  if (system) H <- as.matrix(Matrix::bdiag(H, diag(length(dates))))
  blocks <- lapply(sample, function(y) {
    Z <- cbind(y[dates - 2, ], rbind(c(0, 0), y)[dates - 2, ])
    if (system) Z <- as.matrix(Matrix::bdiag(Z, diff(y)[dates - 2, ]))
    level <- do.call(cbind, lapply(0:p, function(h) rbind(matrix(0, h, 2), y[1:(10 - h), ])))
    terms <- A %*% level
    if (system) terms <- rbind(terms, level[dates, ])
    list(z = Z, diff = D %*% level, terms = terms)
  })
  print(head(blocks[[1]]$z, 3))
  S <- Reduce("+", lapply(blocks, function(b) crossprod(b$z, H %*% b$z)))
  M <- Reduce("+", lapply(blocks, function(b) crossprod(b$z, b$terms)))
  X <- M[, -(1:2)]
  map <- function(S) solve(crossprod(X, solve(S, X)), t(X) %*% solve(S))
  slopes <- sapply(1:2, function(j) {
    Y <- M[, j]
    b1 <- drop(map(S) %*% Y)
    g <- function(beta) sapply(blocks, function(b) drop(crossprod(b$z, b$terms[, j] - b$terms[, -(1:2)] %*% beta)))
    wt <- function(beta) tcrossprod(g(beta))
    second <- function(beta) drop(map(wt(beta)) %*% Y)
    b2 <- second(b1)
    V1 <- map(S) %*% wt(b1) %*% t(map(S))
    V2 <- solve(crossprod(X, solve(wt(b1), X)))
    D <- apply(diag(2 * p) * 1e-5, 2, function(h) (second(b1 + h) - second(b1 - h)) / (2e-5))
    V <- V2 + D %*% V2 + V2 %*% t(D) + D %*% V1 %*% t(D)
    J <- drop(crossprod(Y - X %*% b2, solve(wt(b1), Y - X %*% b2)))
    serial <- function(lag) {
      ix <- (lag + 1):length(dates)
      moments <- lapply(blocks, function(block) {
        dx <- block$diff[, -(1:2)]
        err <- block$diff[, j] - dx %*% b2
        e <- err[ix - lag]
        c(sum(e * err[ix]), crossprod(dx[ix, ], e))
      })
      raw <- do.call(rbind, moments)
      a <- raw[, 1]
      d <- colSums(raw[, -1])
      var <- sum(a^2) - 2 * crossprod(d, map(wt(b1)) %*% g(b2) %*% a) + crossprod(d, V %*% d)
      sum(a) / sqrt(drop(var))
    }
    print(list(
      first = b1, second = b2, se = sqrt(diag(V)), J = J,
      ar = c(serial(1), serial(2)), W = b2[3 - j]^2 / V[3 - j, 3 - j]
    ))
    if (two) b2 else b1
  })
  d <- do.call(rbind, lapply(blocks, function(b) b$diff))
  u <- d[, 1:2] - d[, -(1:2)] %*% slopes
  covariance <- crossprod(u) / (2 * nrow(u))
  P <- t(chol(covariance))
  print(slopes)
  print(covariance)
  if (p == 1) {
    response <- t(slopes) %*% P
    print(P)
    print(response)
    squares <- P^2 + response^2
    print(squares / rowSums(squares))
  }
}
reference()
reference(FALSE, FALSE, FALSE)
reference(FALSE, TRUE, FALSE)
reference(TRUE, TRUE, TRUE)
reference(dates = 4:10)
reference(p = 2L, dates = 4:10)
reference(sample = units[c(1, 1, 3:8)])
# Quantile loss minimization by enumerating all full-rank vertices.
qr1 <- function(X, y, tau) {
  vertices <- combn(seq_along(y), ncol(X), simplify = FALSE)
  valid <- Filter(function(v) qr(X[v, ])$rank == ncol(X), vertices)
  beta <- sapply(valid, function(v) solve(X[v, ], y[v]))
  loss <- apply(beta, 2, function(b) {
    r <- y - X %*% b
    sum(r * (tau - (r < 0)))
  })
  best <- beta[, abs(loss - min(loss)) < 1e-9, drop = FALSE]
  if (max(abs(best - best[, 1])) > 1e-8) print("multiple optima")
  best[, 1]
}
recursive <- function(y, tau) {
  X <- cbind(1, y[-10, ])
  b <- qr1(X, y[-1, 1], tau)
  c <- qr1(cbind(X, y[-1, 1]), y[-1, 2], tau)
  L <- solve(rbind(c(1, 0), c(-c[4], 1)))
  B <- L %*% rbind(b, c[1:3])
  print(list(tau = tau, impact = L, step1 = B[, 2:3] %*% L, path1 = B %*% c(1, y[10, ])))
  c(X %*% b, cbind(X, y[-1, 1]) %*% c)
}
pred <- sapply(c(.25, .5, .75), function(tau) recursive(units[[1]], tau))
print(sum(pred[, 1:2] - pred[, 2:3] > 1e-8))
invisible(recursive(units[[1]][, 2:1], .5))
if ("--panelvar" %in% commandArgs(TRUE)) {
  library(panelvar)
  d <- data.frame(id = panel$entities, period = panel$periods, a = panel$values[, 1], b = panel$values[, 2])
  print(packageVersion("panelvar"))
  print(coef(pvargmm(
    dependent_vars = c("a", "b"), lags = 1L, transformation = "fd",
    data = d, panel_identifier = c("id", "period"), steps = "onestep",
    system_instruments = FALSE, collapse = TRUE,
    min_instr_dependent_vars = 2L, max_instr_dependent_vars = 3L
  )))
}

# Explicit uncollapsed two-date difference instrument blocks.
blocks <- lapply(units, function(y) {
  z <- rbind(c(y[1, ], 0, 0, 0, 0), c(0, 0, y[2, ], y[1, ]))
  d <- diff(y[1:4, ])
  list(z = z, dx = d[1:2, ], dy = d[2:3, ])
})
S <- Reduce("+", lapply(blocks, function(i) crossprod(i$z, matrix(c(2,-1,-1,2),2) %*% i$z)))
M <- Reduce("+", lapply(blocks, function(i) crossprod(i$z, i$dx)))
V <- Reduce("+", lapply(blocks, function(i) crossprod(i$z, i$dy)))
print(solve(crossprod(M,solve(S,M)),crossprod(M,solve(S,V))))
