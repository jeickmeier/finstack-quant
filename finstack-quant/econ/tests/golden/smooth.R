# Offline independent references. Run Rscript --vanilla finstack-quant/econ/tests/golden/smooth.R
path <- "finstack-quant/econ/tests/golden/smooth.R"
cases <- list()
add <- function(op, spec, ...) {
    cases[[length(cases)+1L]] <<- list(op=op, spec=spec, ...)
}

x <- c(1,3,4,6,8,9,10,15)
y <- c(2,3,6,8,7,12,11,14)
g <- c(1,1,1,1,2,2,2,2)
z <- c(3,1,2,0,0,3,2,1)
axes <- residuals(lm(cbind(x,y) ~ factor(g) + z))
axes <- sweep(axes,2,c(mean(x),mean(y)),"+")
group <- as.integer((rank(axes[,1])-1) %/% 2)
add("binscatter",list(x=x,y=y,groups=g,controls=as.matrix(z),bins=4L),
    membership=group,x=as.numeric(tapply(axes[,1],group,mean)),y=as.numeric(tapply(axes[,2],group,mean)))

# Direct plug-in using Gaussian derivatives on unscaled observations.
sample <- c(-3,-1,0,0.5,2,4)
n <- length(sample)
s <- min(sd(sample),IQR(sample)/1.34)
delta <- outer(sample,sample,"-")
g6 <- (30*dnorm(0)/(n*105/(32*sqrt(pi)*s^9)))^(1/9)
u <- delta/g6
psi6 <- mean(dnorm(u)*(u^6-15*u^4+45*u^2-15))/g6^7
g4 <- (-6*dnorm(0)/(n*psi6))^(1/7)
u <- delta/g4
psi4 <- mean(dnorm(u)*(u^4-6*u^2+3))/g4^5
dpi <- (1/(2*sqrt(pi)*n*psi4))^(1/5)
grid <- c(-1,0,2)
for (method in c("silverman","sheather_jones")) {
    h <- if (method=="silverman") bw.nrd0(sample) else dpi
    add("density",list(x=sample,grid=grid,kernel="gaussian",bandwidth=method),bandwidth=h,
        density=sapply(grid,function(t) mean(dnorm(t,sample,h))),
        cdf=sapply(grid,function(t) mean(pnorm(t,sample,h))))
}

# A non-affine sample and an outlier for robust LOWESS.
x <- 0:9
y <- c(1,2,2,4,5,25,9,10,9,12)
add("local_smooth",list(x=x,y=y,grid=x,method=list(lowess=list(span=0.8,iterations=2))),
    fitted=lowess(x,y,f=0.8,iter=2,delta=0)$y,cv_scores=numeric())
hs <- c(3.5,5.5,9.5)
local <- function(t,h,skip=0) {
    w <- pmax(0,1-((x-t)/h)^2)
    if (skip>0) w[skip] <- 0
    unname(predict(lm(y~x,weights=w),newdata=data.frame(x=t)))
}
loss <- sapply(hs,function(h) mean((y-sapply(seq_along(x),function(i) local(x[i],h,i)))^2))
grid <- c(0,3.5,9)
h <- hs[which.min(loss)]
add("local_smooth",list(x=x,y=y,grid=grid,method=list(polynomial=list(degree=1,kernel="epanechnikov",bandwidths=hs))),
    bandwidth=h,fitted=sapply(grid,local,h=h),cv_scores=loss)

# The basis comes from splines, coefficients from direct penalized normal equations.
basis <- splines::bs(x,knots=c(2,6),degree=3,intercept=TRUE)
pred <- predict(basis,grid)
stopifnot(max(abs(rowSums(pred)-1))<1e-14)
controls <- as.matrix(c(1,0,1,1,0,0,1,1,0,1))
grid_controls <- as.matrix(c(1,1,0))
design <- cbind(basis,controls)
for (kind in c("ridge","roughness")) {
    D <- diag(ncol(basis))
    if (kind=="roughness") D <- diff(D,differences=2)
    beta <- solve(crossprod(design)+0.3*crossprod(cbind(D,0)),crossprod(design,y))
    add("spline",list(x=x,y=y,degree=3,knots=c(2,6),grid=grid,penalty=setNames(list(0.3),kind),
                      controls=controls,grid_controls=grid_controls),
        coefficients=as.numeric(beta),fitted=as.numeric(cbind(pred,grid_controls)%*%beta),basis=unname(pred))
}

# Reference numbers captured directly from rdrobust 2.1.2 in Python. See smooth.md.
sample <- jsonlite::read_json(sub("smooth.R","rd.json",path),simplifyVector=TRUE)$meta$extra$sample
x <- sample$score
y <- sample$outcome
d <- sample$treatment
design <- function(kernel,fuzzy) {
    list(score=x,y=y,treatment=if(fuzzy) d else NULL,cutoff=0,level=0.95,degree=2,kernel=kernel)
}
fixed <- function(kernel,fuzzy,estimate,se,corrected,robust) {
    spec <- c(design(kernel,fuzzy),list(bandwidth=3.5,bias_bandwidth=4.5))
    rows <- if (kernel=="uniform") 2:14 else 3:13
    pilot <- if (kernel=="uniform") 0:16 else 1:15
    add("discontinuity",spec,automatic=FALSE,bandwidth=3.5,bias_bandwidth=4.5,
        estimate=estimate,std_error=se,bias_corrected=corrected,
        robust_std_error=robust,rows=rows,pilot_rows=pilot)
}
fixed("uniform",FALSE,2.3189667265508502,0.4436706607049402,2.0755479694074674,0.4988959406743308)
fixed("uniform",TRUE,2.659843513951408,1.1452112294445542,2.720868461622956,1.4624236038021767)
fixed("epanechnikov",FALSE,2.0697026642152894,0.34185326876515776,1.859713334927667,0.48727487500743627)
fixed("epanechnikov",TRUE,3.2716517910121956,2.017448434264955,1.9062855844525972,2.423324602038017)

# Evaluate the plug-in criterion using weighted QR in original distance units.
pilots <- function(z) lapply(split(seq_along(x),x>=0),function(i) lm(z[i]~poly(x[i],4,raw=TRUE)))
intercept_jump <- function(z) unname(diff(sapply(pilots(z),function(fit) coef(fit)[1])))
for (fuzzy in c(FALSE,TRUE)) {
    response <- if (fuzzy) y-d*intercept_jump(y)/intercept_jump(d) else y
    global <- pilots(response)
    select <- function(p,j) {
        loss <- function(h) {
            sum(sapply(c(FALSE,TRUE),function(right) {
                score <- x[(x>=0)==right]
                pilot <- global[[as.character(right)]]
                w <- pmax(0,1-abs(score)/h)
                if (sum(w>0)<=p+1) return(Inf)
                X <- cbind(1,poly(score,p,raw=TRUE))
                fit <- lm.wfit(X,cbind(score^(p+1),diag(length(score))),w)
                (coef(pilot)[p+2]*coef(fit)[j,1])^2 + sigma(pilot)^2 * sum(coef(fit)[j,-1]^2)
            }))
        }
        h <- (1:64)/63*max(abs(x))
        h[which.min(sapply(h,loss))]
    }
    # Independent rdrobust reruns at the radii selected by weighted QR.
    add("discontinuity",design("triangular",fuzzy),automatic=TRUE,
        bandwidth=select(2,1),bias_bandwidth=select(3,4),
        estimate=if (fuzzy) 1.5841145138023092 else 2.1093506891623495,
        std_error=if (fuzzy) 0.5067813244944362 else 0.2997978531051485,
        bias_corrected=if (fuzzy) 1.3616443336791613 else 1.9432472998808477,
        robust_std_error=if (fuzzy) 0.6647257735092216 else 0.417001539655824,
        rows=if (fuzzy) 4:13 else 3:13, pilot_rows=if (fuzzy) 2:14 else 0:16)
}

# Right-continuous ECDF, including a tie and observations outside the window.
scores <- c(x,0)
slopes <- function(x) {
    f <- ecdf(x)(x)
    w <- pmax(0,1-(x/4)^2)
    sapply(c(FALSE,TRUE),function(side){
        i <- (x>=0)==side
        unname(coef(lm(f[i]~x[i]+I(x[i]^2),weights=w[i]))[2])
    })
}
values <- slopes(scores)
draws <- sapply(seq_along(scores),function(i) diff(slopes(scores[-i])))
error <- sd(draws)*(length(draws)-1)/sqrt(length(draws))
add("density_jump",list(score=scores,degree=2,cutoff=0,kernel="epanechnikov",bandwidth=4),
    left=values[1],right=values[2],jump=diff(values),std_error=error,p_value=2*pnorm(-abs(diff(values))/error))

meta <- list(suite_id="econ_smooth",description="Local smoothers, density, bins and cutoff designs",
             reference_source=list(name="R stats and splines, Python rdrobust",version=as.character(getRversion())),
             generated=list(at="2026-12-29",by=basename(path),command=paste("Rscript --vanilla",path),
                            environment=list(R=R.version.string,platform=R.version$platform,
                                             jsonlite=as.character(packageVersion("jsonlite")),rdrobust="2.1.2")),
             status="provisional",schema_version=1L,
             extra=list(source_md5=unname(tools::md5sum(path)),abs_tolerance=2e-11))
jsonlite::write_json(list(meta=meta,cases=cases),sub("[.]R$",".json",path),
                     auto_unbox=TRUE,digits=16,pretty=TRUE,null="null")
