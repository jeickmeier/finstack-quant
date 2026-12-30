# Offline reference only, using a dense solve in observation space.
options(digits = 16)
decompose_hp <- function(y, lambda, passes) {
    I <- diag(length(y))
    D <- diff(I, differences = 2)
    S <- solve(I + lambda * crossprod(D))
    cycle <- y
    for (i in seq_len(passes)) cycle <- drop((I - S) %*% cycle)
    print(cbind(trend = y - cycle, cycle = cycle))
}
decompose_hp(c(1, 2, 10, 4, 5), 1, 1)
decompose_hp(c(1, 2, 10, 4, 5), 1, 2)
decompose_hp(c(4, 1, 2, 8, 3, 7, 9, 2), 1600, 1)
decompose_hp(c(0, 7, 0), 1, 1)
