# Independent five-state Markov benchmark for survival/facility.rs.
# State order is open, default, maturity, refinancing, prepayment.
options(digits = 17)
project <- function(d, conditional, age, term) {
    states <- matrix(0, length(d) + 1, 5)
    states[1, 1] <- 1
    for (t in seq_along(d)) {
        step <- diag(5)
        step[1, ] <- 0
        step[1, 2] <- d[t]
        if (age[t] >= term) {
            step[1, 3] <- 1 - d[t]
        } else {
            step[1, c(1, 4, 5)] <- (1 - d[t]) * conditional[t, ]
        }
        states[t + 1, ] <- states[t, ] %*% step
    }
    stopifnot(all(states >= 0), max(abs(rowSums(states) - 1)) < 1e-14)
    states[-1, ]
}
example <- project(c(.1, .2, .3), matrix(rep(c(.6, .25, .15), each = 3), 3), 2:4, 3)
print(example)
stopifnot(max(abs(example[2, ] - c(0, .208, .432, .225, .135))) < 1e-14,
          all(example[2, ] == example[3, ]))

# Frozen old 240-name 2025 Q3 example, BoxCo, projected loan ages 2 and 3.
# Reproduce the fitted marginal contradiction at the original cutoff. This
# control isolates the composition change by holding the surviving exit odds
# fixed. The revised linked example refits them on survivor intervals at Q2.
x <- c(1.3409335, 1.3589575226021913)
borrower <- c(-5.318808698835652, -0.240570182381089, 0.12884260808462616)
loan <- rbind(c(-4.4891792759285005, -0.1979347277657615, -0.3246454618091027),
              c(-3.6736709247851316, 0.4246709482612745, -0.012034539822988207),
              c(-3.3384518416419904, -0.2267034164995575, -0.04584481742609845))
d <- drop(plogis(cbind(1, x, log(32:33)) %*% borrower))
pd <- 1 - cumprod(1 - d)
odds <- cbind(1, exp(cbind(1, x, log(2:3)) %*% t(loan)))
marginal <- odds / rowSums(odds)
old <- cumsum(c(1, marginal[1, 1]) * marginal[, 2])
survivors <- odds[, -2]
joint <- project(d, survivors / rowSums(survivors), 2:3, 16)
print(cbind(old, pd, joint))
stopifnot(max(abs(old - c(.006386589075923495, .011574291406409021))) < 1e-14,
          all(old > pd), abs(joint[1, 2] - pd[1]) < 1e-14, joint[2, 2] < pd[2])
