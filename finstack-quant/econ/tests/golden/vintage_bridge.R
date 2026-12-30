# Independent controls for the synthetic 18-month archive in schema/forecast.rs.
# Read the five quarter-end observations directly, with survey one month earlier.
options(digits = 17)
output <- c(15, 9, 13, 13, 12)
orders <- c(5, 1, 2, 4, 0)
survey <- c(1, 2, -5, 4, -3)
for (penalty in c(1, 0)) {
    for (x in list(orders, survey)) {
        print(solve(crossprod(cbind(1, x)) + diag(c(0, penalty)), crossprod(cbind(1, x), output)))
    }
    close <- function(x) solve(crossprod(cbind(1, x)) + diag(c(0, penalty)), crossprod(cbind(1, x), output))
    # Before day 510, the final orders observation is carried from month 16.
    for (last in c(1, 3)) {
        forecasts <- c(c(1, last) %*% close(orders), c(1, 0) %*% close(survey))
        print(c(forecasts, median(forecasts)))
    }
}
# First release is 12.5, scored against the two frozen pairs of forecasts.
print(abs(12.5 - c(11.885856079404467, 12.611130804679192, 12.182972401499283, 12.269156045961045)))
