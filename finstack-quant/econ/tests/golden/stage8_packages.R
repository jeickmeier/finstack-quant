# Run from the workspace root. The fixed controls also drive the Rust integration tests.
source("finstack-quant/econ/tests/golden/package_checks.R")

conditional <- function() {
    # panel_choice.R, exact conditional likelihood. The last pair has no switch.
    id <- rep(1:5, each = 2)
    x <- rep(0:1, 5)
    y <- c(0, 1, 0, 1, 0, 1, 1, 0, 0, 0)
    fit <- clogit(y ~ x + strata(id), method = "exact")
    check(coef(fit), 1.0986122886681098, 1e-6)
    check(summary(fit)$coefficients[1, "se(coef)"], 1.1547005383792515, 1e-5)
    check(as.numeric(logLik(fit)), -2.249340578475233, 1e-8)
}

systems <- function() {
    # systems.R, shared row order and structural residuals with divisor n.
    data <- data.frame(
        x = -3:4, w = c(1,-1,2,4,3,0,2,5),
        y = c(1,3,5,4,7,4,8,9), v = c(3,1,4,6,5,1,8,8),
        a = c(-4,-1,-2,1,3,1,3,5), b = c(0,1,2,3,5,1,0,4), d = c(2,-1,0,4,2,0,1,6)
    )
    fit <- function(method, iterations = 1L, ...) {
        controls <- systemfit.control(methodResidCov = "noDfCor", method3sls = "GLS",
                                     residCovRestricted = FALSE, maxiter = iterations, tol = 1e-12)
        systemfit(list(demand = y ~ x, supply = v ~ w), method = method,
                  data = data, control = controls, ...)
    }
    sur <- fit("SUR")
    check(coef(sur), c(4.673413687429754, 0.9031726251404899, 2.317942284674457, 1.091028857662771), 2e-10)
    check(as.matrix(vcov(sur))[2, ], c(-0.016569872551449007, 0.033139745102898015,
                                       -0.013488626135814858, 0.006744313067907427), 2e-10)
    check(coef(fit("SUR", 100L)),
          c(4.6934094300868985, 0.8631811398262005, 2.4316359375634895, 1.0341820312182548), 2e-10)
    check(coef(fit("3SLS", inst = ~ a + b)),
          c(4.677877862900075, 0.8942442741998521, 2.823790181255424, 0.8381049093722878), 2e-10)
    check(coef(fit("3SLS", inst = list(~ a + b, ~ b + d))),
          c(4.677532158607211, 0.8949356827855798, 2.6209690253054005, 0.9395154873472998), 2e-10)
}

dynamic <- function() {
    # system_gmm.R, 12 entities in five periods. Retain all observed zeros.
    data <- expand.grid(period = 1:5, issuer = 1:12)
    data$y <- c(2,3,7,5,8, 4,7,9,6,1, 9,4,1,8,5, 3,3,0,1,4, 1,5,2,3,2, 7,1,4,9,8,
                2,5,2,3,8, 1,9,7,8,2, 5,7,3,8,0, 3,4,2,6,8, 0,2,3,5,1, 9,3,5,0,7)
    compare <- function(method, pooled, count, slope) {
        model <- pgmm(y ~ lag(y, 1) | lag(y, 2:4), data = data, index = c("issuer", "period"),
                      effect = "individual", model = "twosteps", collapse = pooled,
                      transformation = method, fsm = if (method == "d") "G" else "GI")
        check(ncol(model$W[[1]]), count, 0)
        check(coef(model), slope, 1e-10)
    }
    compare("d", FALSE, 6, -0.04725196370365916)
    compare("d", TRUE, 3, -0.008790104888134493)
    compare("ld", FALSE, 9, 0.2765367918608591)
    compare("ld", TRUE, 4, 0.1267776099043551)
}

if (sys.nframe() == 0L) {
    main(list(survival = conditional, systemfit = systems, plm = dynamic), commandArgs(TRUE))
}
