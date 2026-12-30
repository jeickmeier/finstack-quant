# Offline references only. Run Rscript --vanilla finstack-quant/econ/tests/golden/choice.R
source_path <- "finstack-quant/econ/tests/golden/choice.R"
sample <- data.frame(x=rep(c(-2,-1,0,1,2),each=6),
                     y=c(0,0,0,0,1,2, 0,0,0,1,1,2, 0,0,1,1,1,2,
                         0,1,1,1,2,2, 0,1,2,2,2,2))
split_logit <- function(code) {
    glm(I(y>code)~x, data=sample, family=binomial, control=glm.control(epsilon=1e-14))
}
a <- split_logit(0)
b <- split_logit(1)
X <- model.matrix(a)
C <- vcov(a) %*% crossprod(X,X*(fitted(b)*(1-fitted(a)))) %*% vcov(b)
brant <- unname((coef(a)[2]-coef(b)[2])^2/(vcov(a)+vcov(b)-C-t(C))[2,2])
pooled <- function(model, effects="average") {
    binary <- startsWith(model,"binary")
    ordered_model <- startsWith(model,"ordered")
    spec <- list(model=model, names=I("x"), x=as.matrix(sample["x"]),
                 categories=if (binary) c("no","yes") else c("low","medium","high"),
                 y=if(binary) as.integer(sample$y>0) else sample$y, effects=effects)
    new_data <- if(is.list(effects)) data.frame(x=effects$profile) else if(effects=="means") {
        data.frame(x=mean(sample$x))
    } else sample
    test <- NULL
    se <- NULL
    if(binary) {
        link <- if(model=="binary_probit") "probit" else "logit"
        fit <- glm(I(y>0)~x, data=sample, family=binomial(link),
                   control=glm.control(epsilon=1e-14))
        stopifnot(fit$converged)
        beta <- unname(coef(fit))
        probabilities <- cbind(1-fitted(fit),fitted(fit))
        spec$threshold <- 0.60
        classes <- as.integer(probabilities[,2]>=spec$threshold)
        effect <- function(beta) {
            mu <- fit$family$mu.eta(beta[1]+beta[2]*new_data$x)
            c(-1,1)*mean(mu)*beta[2]
        }
        h <- diag(1e-5,length(beta))
        jac <- apply(h,2,function(v) (effect(beta+v)-effect(beta-v))/2e-5)
        se <- sqrt(diag(jac %*% vcov(fit) %*% t(jac)))
        slopes <- effect(beta)
    } else {
        if(ordered_model) {
            link <- if(model=="ordered_probit") "probit" else "logistic"
            fit <- MASS::polr(ordered(y)~x, data=sample, method=link, Hess=TRUE,
                              control=list(reltol=1e-15))
            beta <- unname(c(coef(fit),fit$zeta))
            if (link=="logistic") {
                spec$brant <- TRUE
                test <- list(name="brant", df=1, statistic=brant,
                             probability=pchisq(brant,1,lower.tail=FALSE))
            }
        } else {
            fit <- nnet::multinom(factor(y)~x, data=sample, trace=FALSE,
                                  reltol=1e-15, maxit=1000)
            beta <- as.numeric(t(coef(fit)))
            sub <- glm(I(y!=0)~x, data=sample, subset=y!=2, family=binomial,
                       control=glm.control(epsilon=1e-14))
            delta <- coef(sub)-coef(fit)[1,]
            V <- vcov(sub)-vcov(fit)[1:2,1:2]
            stat <- drop(t(delta) %*% solve(V,delta))
            spec$omit <- 2
            test <- list(name="hausman_mcfadden", df=2, statistic=stat,
                         probability=pchisq(stat,2,lower.tail=FALSE))
        }
        stopifnot(fit$convergence==0)
        probabilities <- fitted(fit)
        classes <- max.col(probabilities,ties.method="first")-1L
        # Independent differences of package predictions on the predictor scale.
        probabilities_at <- function(offset) {
            out <- predict(fit,data.frame(x=new_data$x+offset),type="probs")
            if(is.matrix(out)) colMeans(out) else out
        }
        slopes <- as.numeric((probabilities_at(1e-5)-probabilities_at(-1e-5))/2e-5)
    }
    list(spec=spec, coefficients=beta, log_likelihood=as.numeric(logLik(fit)),
         probabilities=unname(probabilities), classification=classes,
         marginal_effects=slopes, effect_std_errors=se, diagnostic=test)
}
cases <- list(pooled("binary_logit"), pooled("binary_probit","means"),
              pooled("binary_logit",list(profile=I(1.5))),
              pooled("ordered_logit"), pooled("ordered_probit","means"),
              pooled("multinomial_logit"))
version_of <- function(pkg) as.character(packageVersion(pkg))
meta <- list(
    suite_id="econ_choice", description="Pooled binary, ordered and unordered choice",
    reference_source=list(name="R stats, MASS and nnet",version=version_of("stats")),
    generated=list(at="2026-12-29",by=basename(source_path),
                   command=paste("Rscript --vanilla",source_path),
                   environment=list(R=R.version.string,platform=R.version$platform,
                                    jsonlite=version_of("jsonlite"),
                                    MASS=version_of("MASS"),nnet=version_of("nnet"))),
    status="provisional",schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               binary_abs_tolerance=2e-7,multiclass_abs_tolerance=2e-5))
jsonlite::write_json(list(meta=meta,cases=cases),sub("[.]R$",".json",source_path),
                     pretty=TRUE,auto_unbox=TRUE,digits=16,null="null")
