# Offline references from R and published sampleSelection package output.
source_path <- "finstack-quant/econ/tests/golden/limited.R"
library(survival)
x <- rep(c(-1,0,1),each=5)
y <- c(-2,-1,0,1,-1, 0,1,-2,0,2, 2,0,1,2,-1)
censor <- function(model, lower, upper) {
    l <- if(is.null(lower)) -Inf else lower
    u <- if(is.null(upper)) Inf else upper
    spec <- list(model=model,y=y,x=matrix(x,ncol=1),names=I("x"),lower=lower,upper=upper)
    if (model == "truncated_normal") {
        nll <- function(p) {
            mu <- p[1]+p[2]*x
            -sum(dnorm(y,mu,p[3],log=TRUE)-log(pnorm(u,mu,p[3])-pnorm(l,mu,p[3])))
        }
        gradient <- function(p) {
            mu <- p[1]+p[2]*x
            a <- (l-mu)/p[3]
            b <- (u-mu)/p[3]
            mass <- pnorm(b)-pnorm(a)
            z <- (y-mu)/p[3]
            location <- ((dnorm(a)-dnorm(b))/mass-z)/p[3]
            scale <- ((a*dnorm(a)-b*dnorm(b))/mass+1-z*z)/p[3]
            c(sum(location),sum(x*location),sum(scale))
        }
        fit <- optim(c(0,0,1),nll,gr=gradient,method="L-BFGS-B",lower=c(-Inf,-Inf,1e-4),
                     control=list(factr=10,pgtol=1e-10))
        stopifnot(fit$convergence==0)
        beta <- fit$par[1:2]
        scale <- fit$par[3]
        ll <- -fit$value
        covariance <- NULL
    } else {
        response <- Surv(ifelse(y==l,NA,y),ifelse(y==u,NA,y),type="interval2")
        fit <- survreg(response~x,dist=switch(model,normal="gaussian",logistic="logistic",extreme_value="extreme"),
                       control=survreg.control(rel.tolerance=1e-12))
        beta <- unname(coef(fit))
        scale <- fit$scale
        ll <- as.numeric(logLik(fit))
        covariance <- unname(vcov(fit)[1:2,1:2])
    }
    density <- switch(model,logistic=dlogis,extreme_value=function(z) exp(z-exp(z)),dnorm)
    cdf <- switch(model,logistic=plogis,extreme_value=function(z) -expm1(-exp(z)),pnorm)
    moments <- function(v) {
        mu <- beta[1]+beta[2]*v
        a <- (l-mu)/scale
        b <- (u-mu)/scale
        p <- cdf(b)-cdf(a)
        partial <- integrate(function(z) (mu+scale*z)*density(z),a,b,
                             rel.tol=1e-12)$value
        mean <- partial
        if(is.finite(l)) mean <- mean+l*cdf(a)
        if(is.finite(u)) mean <- mean+u*(1-cdf(b))
        if(model=="truncated_normal") mean <- partial/p
        c(prob=p,conditional=partial/p,observed=mean)
    }
    m <- sapply(x,moments)
    d <- (sapply(x+1e-5,moments)-sapply(x-1e-5,moments))/2e-5
    # Hold the conditional mean fixed as the two endpoint masses move.
    tail_mean <- function(v) {
        mu <- beta[1]+beta[2]*v
        below <- cdf((l-mu)/scale)
        above <- 1-cdf((u-mu)/scale)
        result <- m[2,]*(1-below-above)
        if(is.finite(l)) result <- result+l*below
        if(is.finite(u)) result <- result+u*above
        result
    }
    extensive <- mean(tail_mean(x+1e-5)-tail_mean(x-1e-5))/2e-5
    list(spec=spec,beta=beta,scale=scale,ll=ll,fitted=m[3,],effects=rowMeans(d),
         intensive=mean(m[1,]*d[2,]),extensive=extensive,covariance=covariance)
}
censored <- list()
for (law in c("normal","logistic","extreme_value")) {
    censored <- c(censored,list(censor(law,-2,2),censor(law,-2,NULL),censor(law,NULL,2)))
}
censored <- c(censored,list(censor("truncated_normal",-3,3)))
counts <- function(model,times=1) {
    y <- c(0,1,4,0,1, 5,0,9,0,2, 3,18,0,1,5)
    exposure <- rep(c(1,2,1,2,1),3)*times
    known <- rep(c(-.1,.1,0,.2,0),3)
    spec <- list(model=model,y=y,x=matrix(x,ncol=1),names=I("x"),offset=known,exposure=exposure)
    formula <- y~x+offset(known+log(exposure))
    ctrl <- glm.control(epsilon=1e-12,maxit=100)
    pois <- glm(formula,family=poisson,control=ctrl)
    if(model=="poisson") {
        fit <- pois
        mu <- fitted(fit)
        test <- coef(summary(lm(I(((y-mu)^2-y)/mu)~mu-1)))[1,3]
        alpha <- NULL
    } else {
        fit <- MASS::glm.nb(formula,control=ctrl)
        test <- as.numeric(2*(logLik(fit)-logLik(pois)))
        alpha <- 1/fit$theta
    }
    stopifnot(fit$converged)
    list(spec=spec,beta=unname(coef(fit)),alpha=alpha,test=test,p=pnorm(if(is.null(alpha)) -test else -sqrt(test)),
         ll=as.numeric(logLik(fit)),fitted=unname(fitted(fit)),ratio=unname(exp(coef(fit)[2])))
}
count <- list(counts("poisson"),counts("poisson",2),counts("nb2"))
# Reproduce the design used by Toomet and Henningsen section 4.1.
set.seed(0)
S <- matrix(c(1,-.7,-.7,1),2,2)
E <- eigen(S)
A <- E$vectors %*% diag(sqrt(E$values)) %*% t(E$vectors)
eps <- matrix(rnorm(1000),ncol=2,byrow=TRUE) %*% A
xs <- runif(500)
ys <- xs+eps[,1]>0
xo <- runif(500)
yo <- ifelse(ys,xo+eps[,2],NA)
stopifnot(sum(ys)==328)
spec <- list(method="joint",selection=matrix(xs,ncol=1),selection_names=I("xs"),
             x=matrix(xo,ncol=1),names=I("xo"),y=yo)
probit <- glm(ys~xs,family=binomial(link="probit"),control=glm.control(epsilon=1e-13))
eta <- predict(probit)
mills <- dnorm(eta)/pnorm(eta)
second <- lm(yo~xo+mills)
delta <- (mills*(eta+mills))[ys]
lambda <- unname(coef(second)[3])
sigma <- sqrt((deviance(second)+sum(delta)*lambda^2)/sum(ys))
rho <- lambda/sigma
X <- model.matrix(second)
Z <- model.matrix(probit)
inverse <- solve(crossprod(X))
D <- diag(delta)
# Observed probit information on all rows.
signs <- ifelse(ys,1,-1)
r <- dnorm(eta)/pnorm(eta*signs)
Vp <- solve(crossprod(Z,Z*(r*(r+eta*signs))))
B <- t(X)%*%D%*%Z[ys,]
Q <- rho^2*B%*%Vp%*%t(B)
V <- sigma^2*inverse%*%(t(X)%*%(diag(sum(ys))-rho^2*D)%*%X+Q)%*%inverse
selection <- list(spec=spec,probit=unname(coef(probit)),outcome=unname(coef(second)),sigma=sigma,rho=rho,
                  covariance=unname(V[1:2,1:2]))
version_of <- function(pkg) as.character(packageVersion(pkg))
meta <- list(
    suite_id="econ_limited", description="Censoring, truncation, sample selection and counts",
    reference_source=list(name="R stats, survival, MASS, sampleSelection vignette",version=version_of("stats")),
    generated=list(at="2026-12-29",by=basename(source_path),
                   command=paste("Rscript --vanilla",source_path),
                   environment=list(R=R.version.string,platform=R.version$platform,
                                    jsonlite=version_of("jsonlite"),
                                    MASS=version_of("MASS"),survival=version_of("survival"))),
    status="provisional",schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               abs_tolerance=2e-5,published_abs_tolerance=1e-4))
cases <- list(list(censored=censored,count=count,selection=selection))
jsonlite::write_json(list(meta=meta,cases=cases),sub("[.]R$",".json",source_path),
                     pretty=TRUE,auto_unbox=TRUE,digits=16,null="null",na="null")
