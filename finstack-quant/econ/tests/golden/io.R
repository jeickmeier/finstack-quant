# Run from the workspace root with Rscript --vanilla finstack-quant/econ/tests/golden/io.R.
# Synthetic accounts. Base R handles all calculations. jsonlite writes the suite.
labels <- c("food", "utilities", "services")
Z <- rbind(c(7, 10, 4), c(5, 3, 9), c(2, 7, 6))
Y <- rbind(c(17, 8), c(9, 16), c(31, 7))
Z1 <- rbind(c(5, 12, 5), c(8, 2, 6), c(4, 9, 8))
Y1 <- rbind(c(14, 10), c(19, 17), c(28, 12))
account <- function(z, y, order = 1:3) {
    list(sectors = labels[order], transactions = z[order, order],
         final_demand = rowSums(y)[order])
}
base <- account(Z, Y)
x <- rowSums(Z) + rowSums(Y)
A <- Z %*% diag(1/x)
B <- diag(1/x) %*% Z
L <- solve(diag(3) - A)
G <- solve(diag(3) - B)
stopifnot(max(abs(L %*% rowSums(Y) - x)) < 1e-12)
spec <- c(base, list(demand_shock = c(1.5, -3, 5),
                     cost_shock = c(.06, -.03, .01), tax_shock = c(-.01, .015, .02),
                     income = c(15, 13, 18), employment = c(24, 11, 44),
                     household_consumption = c(13, 8, 16)))
price <- spec$cost_shock + spec$tax_shock
# Close the table by explicitly adding a fourth industry for households.
H <- rbind(cbind(A, spec$household_consumption / sum(spec$income)), c(spec$income/x, 0))
C <- solve(diag(4) - H)[1:3, 1:3]
multipliers <- function(M) {
    list(output = colSums(M), income = drop(crossprod(M, spec$income/x)),
         employment = drop(crossprod(M, spec$employment/x)))
}
io <- list(spec = spec, output = x, value_added = x - colSums(Z),
           leontief_inverse = L, ghosh_inverse = G,
           output_change = solve(diag(3) - A, rowSums(Y) + spec$demand_shock) - x,
           leontief_price_change = solve(diag(3) - t(A), price),
           ghosh_value_change = solve(diag(3) - t(B), x * price),
           open = multipliers(L), closed = multipliers(C))

# Independent simultaneous Newton solve for the signed entropy optimum.
# Fix the last log column factor at zero to remove the scale ambiguity.
# The derivative of a cell with respect to either log factor is its magnitude.
balance_case <- function(prior, method) {
    rows <- c(8, 3, 6)
    cols <- c(4, 7, 6)
    theta <- numeric(5)
    for (step in 1:30) {
        shift <- outer(theta[1:3], c(theta[4:5], 0), "+")
        flow <- prior * exp(sign(prior) * shift)
        residual <- c(rowSums(flow) - rows, (colSums(flow) - cols)[1:2])
        if (max(abs(residual)) < 1e-13) break
        W <- abs(flow)
        jacobian <- rbind(cbind(diag(rowSums(W)), W[, 1:2]),
                          cbind(t(W[, 1:2]), diag(colSums(W)[1:2])))
        theta <- theta - solve(jacobian, residual)
    }
    stopifnot(max(abs(rowSums(flow) - rows), abs(colSums(flow) - cols)) < 1e-12,
              all(sign(prior) == sign(flow)))
    list(spec = list(sectors = labels, transactions = prior, method = method,
                     row_targets = rows, column_targets = cols, tolerance = 1e-14),
         transactions = flow)
}
prior <- rbind(c(8, -2, 0), c(2, 5, -1), c(-3, 1, 8))
balancing <- list(balance_case(abs(prior), "ras"), balance_case(prior, "gras"))

# Four direct polar identities for the order destination, technology, mix,
# level and its reverse. The second input table uses a different axis order.
x1 <- rowSums(Z1) + rowSums(Y1)
L1 <- solve(diag(3) - Z1 %*% diag(1/x1))
q <- sum(Y)
q1 <- sum(Y1)
w <- colSums(Y)/q
w1 <- colSums(Y1)/q1
M <- Y %*% diag(1/colSums(Y))
M1 <- Y1 %*% diag(1/colSums(Y1))
destination <- drop((q * L %*% M + q1 * L1 %*% M1) %*% (w1 - w)/2)
technology <- drop((L1 - L) %*% (q * M %*% w1 + q1 * M1 %*% w)/2)
mix <- drop((q * L1 %*% (M1 - M) %*% w1 + q1 * L %*% (M1 - M) %*% w)/2)
level <- drop((q1 - q) * (L1 %*% M1 %*% w1 + L %*% M %*% w)/2)
stopifnot(max(abs(technology + level + mix + destination - (x1 - x))) < 1e-12)
perm <- c(3, 1, 2)
split <- list(destinations = c("households", "other"), base = Y, current = Y1[perm, ])
sda <- list(spec = list(base = base, current = account(Z1, Y1, perm), breakdown = split,
                        factors = c("destination", "technology", "mix", "level")),
            change = x1 - x, technology = technology, level = level,
            mix = mix, destination = destination)
source_path <- "finstack-quant/econ/tests/golden/io.R"
meta <- list(suite_id = "econ_io",
             description = "Industry solves, explicit household, joint Newton margins and polar demand splits",
             reference_source = list(name = "Base R", version = as.character(getRversion())),
             generated = list(at = "2026-12-13", by = "io.R",
                              command = paste("Rscript --vanilla", source_path)),
             status = "provisional", schema_version = 1L,
             extra = list(source_md5 = unname(tools::md5sum(source_path)),
                          jsonlite_version = as.character(packageVersion("jsonlite")),
                          abs_tolerance = 1e-12, rel_tolerance = 1e-12))
cases <- list(list(io = io, balancing = balancing, sda = sda))
jsonlite::write_json(list(meta = meta, cases = cases),
                     "finstack-quant/econ/tests/golden/io.json",
                     auto_unbox = TRUE, pretty = TRUE, digits = 16)
