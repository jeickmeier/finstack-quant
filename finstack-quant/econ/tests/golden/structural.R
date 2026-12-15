# From the workspace root run Rscript --vanilla finstack-quant/econ/tests/golden/structural.R.
# Synthetic data. Base R computes the reference results. jsonlite only serializes them.
flat <- function(x) as.vector(t(x))

# Demand, inflation and the policy rate with contemporaneous feedback.
economy <- function(B, initial, shocks, horizon) {
    A <- rbind(c(1, 0, .25), c(-.2, 1, 0), c(-.15, -.75, 1))
    D <- diag(3)[, 1:2]
    offset <- c(0, .01, .005)
    variables <- c("output_gap", "inflation", "rate")
    innovations <- c("demand", "cost")
    spec <- list(variables = variables, shocks = innovations, current = flat(A),
                 lagged = flat(B), constant = offset, loadings = flat(D),
                 initial = initial, innovations = flat(shocks), horizon = horizon)
    steady <- solve(A - B, offset)
    transition <- solve(A, B)
    radius <- max(Mod(eigen(transition, only.values = TRUE)$values))
    stopifnot(radius < 1)

    # Solve all dates together using the original equations, without iterating
    # the reduced transition. Use separate right sides for unit innovations.
    system <- function(periods) {
        lag <- diag(periods)[c(periods, seq_len(periods - 1L)), ]
        lag[1, ] <- 0
        kronecker(diag(periods), A) - kronecker(lag, B)
    }
    start <- if (is.null(initial)) steady else initial
    forcing <- t(shocks %*% t(D)) + offset
    forcing[, 1] <- forcing[, 1] + B %*% start
    levels <- solve(system(nrow(shocks)), as.vector(forcing))
    unit <- rbind(D, matrix(0, (horizon - 1L) * 3L, 2L))
    impulses <- solve(system(horizon), unit)
    stopifnot(max(abs(system(horizon) %*% impulses - unit)) < 1e-13,
              max(abs(system(nrow(shocks)) %*% levels - as.vector(forcing))) < 1e-13)
    list(model = "equilibrium", spec = spec, steady_state = steady,
         transition = flat(transition), impact = flat(solve(A, D)),
         responses = flat(impulses), simulation = levels, spectral_radius = radius)
}

# Enumerate the Cartesian product of feasible actions. The optimal policy
# must achieve the componentwise maximum over all stationary policies.
decision <- function(states, actions, reward, P, discount) {
    n <- length(states)
    k <- length(actions)
    choices <- lapply(seq_len(n), function(i) which(!is.na(reward[i, ])))
    policies <- as.matrix(expand.grid(choices, KEEP.OUT.ATTRS = FALSE))
    rows <- function(policy) (seq_len(n) - 1L) * k + policy
    values <- apply(policies, 1, function(policy) {
        selected <- rows(policy)
        solve(diag(n) - discount * P[selected, ], flat(reward)[selected])
    })
    best <- apply(values, 1, max)
    winners <- which(colSums(abs(values - best)) < 1e-11)
    stopifnot(length(winners) == 1L)
    policy <- unname(policies[winners, ])
    available <- !is.na(reward)
    reward[!available] <- 0
    q <- matrix(flat(reward) + discount * P %*% best, n, k, byrow = TRUE)
    q[!available] <- -Inf
    stopifnot(all(max.col(q, ties.method = "first") == policy),
              max(abs(apply(q, 1, max) - best)) < 1e-12)
    spec <- list(states = states, actions = actions, rewards = flat(reward),
                 feasible = flat(available), transitions = flat(P), discount = discount,
                 method = "policy_iteration", tolerance = 1e-12, max_iterations = 10000L)
    list(model = "bellman", spec = spec, policies = nrow(policies), policy = policy - 1L,
         values = best, transition = flat(P[rows(policy), ]))
}

cases <- list(
    economy(diag(c(.6, .5, .4)), NULL,
            rbind(c(.2, 0), c(0, .1), c(0, 0)), 2L),
    economy(rbind(c(.55, -.04, .08), c(.03, .4, -.02), c(.06, .1, .3)),
            c(.3, -.1, .04), rbind(c(-.3, .01), c(.2, .1), c(0, -.15), c(0, 0)), 7L),
    decision(c("dry", "wet"), c("wait", "irrigate", "harvest"),
             rbind(c(0, -.5, NA), c(.5, NA, 2)),
             rbind(c(.95, .05), c(.15, .85), c(0, 0),
                   c(.1, .9), c(0, 0), c(.8, .2)), .9),
    decision(c("new", "worn", "broken"), c("operate", "service", "replace"),
             rbind(c(5, NA, -1), c(2, 0, -1), c(NA, 0, -1)),
             rbind(c(.7, .3, 0), c(0, 0, 0), c(1, 0, 0),
                   c(0, .6, .4), c(.7, .3, 0), c(1, 0, 0),
                   c(0, 0, 0), c(0, .6, .4), c(1, 0, 0)), .995)
)

source_path <- "finstack-quant/econ/tests/golden/structural.R"
meta <- list(suite_id = "econ_structural",
             description = "Simultaneous equations across dates and exhaustive stationary policy evaluation",
             reference_source = list(name = "Base R", version = as.character(getRversion())),
             generated = list(at = "2026-12-13", by = "structural.R",
                              command = paste("Rscript --vanilla", source_path)),
             status = "provisional", schema_version = 1L,
             extra = list(source_md5 = unname(tools::md5sum(source_path)),
                          jsonlite_version = as.character(packageVersion("jsonlite")),
                          abs_tolerance = 2e-12, rel_tolerance = 2e-12))
jsonlite::write_json(list(meta = meta, cases = cases),
                     "finstack-quant/econ/tests/golden/structural.json",
                     auto_unbox = TRUE, pretty = TRUE, digits = 16, null = "null")
