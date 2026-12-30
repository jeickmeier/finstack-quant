# Offline reference: solve all prices and wages simultaneously using a
# finite-difference Newton Jacobian with R's dense LAPACK linear solver.
options(digits = 16)
z <- rbind(c(20, 5), c(20, 0))
mu <- c(1.1, 1.2)
cost <- c(100, 50) / mu
primary <- cost - colSums(z)
payments <- cbind(c(30, 10), primary - c(30, 10))
supply <- colSums(payments) * exp(c(.03, -.04))
gross <- mu * exp(c(-.01, .02))
technology <- exp(c(.1, -.05))
weights <- cbind(t(z), payments) / cost
unit <- function(w, p, e) {
  v <- w * p^(1 - e)
  list(cost = sum(v)^(1 / (1 - e)), s = v / sum(v))
}
run <- function(inner) {
  equations <- function(x, report = FALSE) {
    p <- exp(x[1:2])
    wages <- exp(x[3:4])
    s <- matrix(0, 2, 4)
    price <- numeric(2)
    for (j in 1:2) {
      w <- weights[j, ]
      outer <- c(.6, 1.4)[j]
      if (inner) {
        a <- sum(w[1:2])
        bundle <- unit(w[1:2] / a, p, c(1.8, .5)[j])
        total <- unit(c(a, w[3:4]), c(bundle$cost, wages), outer)
        s[j, ] <- c(total$s[1] * bundle$s, total$s[2:3])
      } else {
        total <- unit(w, c(p, wages), outer)
        s[j, ] <- total$s
      }
      price[j] <- total$cost * gross[j] / (mu[j] * technology[j])
    }
    household <- unit(c(75, 30) / 105, p, 1.5)
    sales <- solve(diag(2) - t(s[, 1:2] / gross), 105 * household$s)
    pay <- crossprod(s[, 3:4], sales / gross)
    if (report) {
      return(list(p = p, wages = wages, s = s, sales = sales, profit = sales - sales / gross, quantity = sales / p, pay = pay, real = 105 / household$cost))
    }
    c(price - p, (pay - wages * supply) / 105)
  }
  x <- rep(0, 4)
  for (i in 1:20) {
    e <- equations(x)
    if (max(abs(e)) < 1e-14) break
    J <- sapply(1:4, function(j) {
      h <- diag(4)[j, ] * 1e-5
      (equations(x + h) - equations(x - h)) / 2e-5
    })
    x <- x - solve(J, e)
  }
  stopifnot(max(abs(equations(x))) < 1e-13)
  print(equations(x, TRUE))
}
run(FALSE)
run(TRUE)
print(payments)
