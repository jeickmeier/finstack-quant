# Offline independent controls for D088 and D089. Tested with base R 4.6.1.
options(digits=16)

# Each threshold is fit as a single stacked lm with explicit regime indicators.
# The HC0 contrasts use linear-model residuals or the two-equation residuals.
setar <- function(series, delays, trim, B, bandwidth) {
  first <- max(delays)
  times <- (first+1):length(series)
  n <- length(times)
  y <- series[times]
  X <- cbind(1, series[times-1])
  e0 <- lm.fit(X, y)$residuals
  set.seed(449)
  u <- matrix(rnorm(B*n), nrow=n)
  best <- Inf
  rows <- list()
  lm_draws <- wald_draws <- rep(0,B)
  for(d in delays) {
    driver <- series[times-d]
    for (c in sort(unique(driver))) {
      lo <- as.numeric(driver<=c)
      if(min(sum(lo),n-sum(lo)) < max(3,n*trim)) next
      design <- cbind(X, X*lo)
      model <- lm.fit(design,y)
      if(model$rank < 4) next
      rss <- sum(model$residuals^2)
      contrast <- model$coefficients[3:4]
      score <- function(e) {
        A <- solve(crossprod(design), t(design*e))[3:4,]
        delta <- cbind(contrast,A%*%u)
        colSums(delta*solve(tcrossprod(A),delta))
      }
      LM <- score(e0)
      W <- score(model$residuals)
      lm_draws <- pmax(lm_draws,LM[-1])
      wald_draws <- pmax(wald_draws,W[-1])
      rows[[length(rows)+1]] <- c(d,c,rss,LM[1],W[1])
      if (rss<best) {
        best <- rss
        selected <- d
        cutoff <- c
        lower <- model$coefficients[1:2]+contrast
        upper <- model$coefficients[1:2]
        weights <- dnorm((driver-c)/bandwidth) * drop(X%*%contrast)^2
        ratio <- weighted.mean(model$residuals^2,weights)/(rss/n)
      }
    }
  }
  df <- do.call(rbind,rows)
  sup <- apply(df[,4:5],2,max)
  print(c(sup,mean(lm_draws>=sup[1]),mean(wald_draws>=sup[2]),sum(e0^2),ratio))
  print(cbind(df, n*(df[,3]-best)/best/ratio))
  print(c(lower,upper))
  for(i in 1:4) {
    b <- if(tail(series,selected)[1]<=cutoff) lower else upper
    series <- c(series,sum(b*c(1,tail(series,1))))
  }
  print(tail(series,4))
}

setar(c(-2,-1.4,-1.8,-2.1,1.4,1.9,2.3,1.7,-2.3,-1.8,-1.6,-1.9,2.3,1.8,1.6,2.1,1.7,-1.9),1:2,0.2,100000,0.45)

# Joint nonlinear least squares, starting near known population values.
star <- function(family,seed) {
  set.seed(seed)
  z <- rep(c(-2,-1,1,0,1.5,-0.5,2,0.5,-1.5),4)
  s <- sd(z)
  y <- 2
  for(i in seq_along(z)) {
    w <- switch(family,
      lstr1=plogis(3*(z[i]-0.2)/s),
      lstr2=plogis(3*(z[i]+1.1)*(z[i]-0.8)/s^2),
      estr=1-exp(-2*((z[i]-0.1)/s)^2))
    y <- c(y,round((-0.4+0.6*y[i])*(1-w)+w*(1.7-0.5*y[i])+0.02*rnorm(1),5))
  }
  print(family)
  dput(y)
  x <- head(y,-1)
  r <- tail(y,-1)
  fits <- list(lm(r~x),lm(r~x+I(z*x)),lm(r~x+I(z*x)+I(z^2*x)),lm(r~x+I(z*x)+I(z^2*x)+I(z^3*x)))
  lm3 <- length(r)*(1-deviance(fits[[4]])/deviance(fits[[1]]))
  print(c(lm3,pchisq(lm3,3,lower.tail=FALSE)))
  print(anova(fits[[1]],fits[[4]]))
  print(sapply(1:3,function(i) anova(fits[[i]],fits[[i+1]])[['Pr(>F)']][2]))
  w <- switch(family,lstr1="(1/(1+exp(-g*(z-c1)/s)))",lstr2="(1/(1+exp(-g*(z-c1)*(z-c2)/s^2)))",estr="(1-exp(-g*((z-c1)/s)^2))")
  equation <- as.formula(paste("r~a+b*x+(u+v*x-a-b*x)*",w))
  start <- c(list(a=-0.4,b=0.6,u=1.7,v=-0.5),switch(family,lstr1=list(g=3,c1=0.2),lstr2=list(g=3,c1=-1.1,c2=0.8),estr=list(g=2,c1=0.1)))
  fn <- deriv(equation[[3]],names(start),function.arg=TRUE)
  environment(fn) <- environment()
  joint <- as.formula(paste0("r~fn(",paste(names(start),collapse=","),")"))
  fit <- nls(joint,start=start,control=nls.control(tol=1e-7))
  print(c(deviance(fit),coef(fit)))
  print(sqrt(diag(vcov(fit))))
  # Future driver values stay in original units. Keep the training scale s.
  path <- tail(y,1)
  for (trigger in c(0.5,-2,1.5)) {
    path <- c(path, eval(equation[[3]], c(as.list(coef(fit)),list(x=tail(path,1),z=trigger,s=s))))
  }
  cat(family,"external path",format(tail(path,3),digits=16),"\n")
}
star('lstr1',184)
star('lstr2',185)
star('estr',186)

# A self-exciting process with delay two. At horizon one every centered
# empirical innovation yields a distinct possible conditional realization.
set.seed(1312)
y <- c(-1,1)
for(i in 2:33) {
  g <- plogis(3*(y[i-1]-0.2))
  y <- c(y, round((-0.6+0.25*y[i])*(1-g)+(1.4-0.3*y[i])*g + 0.7*rnorm(1),5))
}
dput(y)
z <- y[1:32]
x <- y[2:33]
r <- y[3:34]
s <- sd(z)
fit <- nls(r~a+b*x+(u+v*x-a-b*x)*plogis(g*(z-c1)/s),start=list(a=-0.6,b=0.25,u=1.4,v=-0.3,g=3*s,c1=0.2),control=nls.control(tol=1e-7))
print(coef(fit))
print(deviance(fit))
for(i in 1:4) y <- c(y,predict(fit,newdata=list(z=tail(y,2)[1],x=tail(y,1))))
print(tail(y,4))
print(quantile(y[35]+residuals(fit)-mean(residuals(fit)),c(.025,.975),type=1))

# All least-squares plateaus from the two small confidence inversion controls.
for(data in list(
    list(y=c(1,2,1,2,9,8,9,8),z=rep(1:4,each=2),level=0.95),
    list(y=c(0,1,1,2,5,3,1,-2),z=1:8,level=0.6))) {
  y <- data$y
  z <- data$z
  rss <- sapply(z[2:6],function(c)deviance(lm(y~I(z>c))))
  lr <- length(y)*(rss-min(rss))/min(rss)
  critical <- -2*log1p(-sqrt(data$level))
  print(c(critical=critical,null=deviance(lm(y~1))))
  print(cbind(z[2:6],rss,lr,lr<=critical))
}

# The intercept-only tied-trigger model used in the host examples.
tied <- data.frame(y=c(1,2,1,2,9,8,9,8), z=rep(1:4,each=2))
print(predict(lm(y~I(z>2),data=tied),newdata=data.frame(z=c(2,3,1))))

# A static exogenous design with an inadmissible first three-row subsample.
x <- c(1,1,1,2,3,4,5,1,3,1,4,2)
y <- c(2.2,1.7,1.8,3.1,4.2,4.8,1.3,4.5,2.3,4.3,1.9,3.1)
z <- seq_along(x)
for (i in 3:9) {
  fit <- lm(y~x*I(z>i))
  if (fit$rank==4) print(c(i,deviance(fit),coef(lm(y~x,subset=z<=i)),coef(lm(y~x,subset=z>i))))
}

cat("threshold external path",format(predict(lm(y~x*I(z>6)),
    newdata=data.frame(x=c(1.5,4,2),z=c(6,7,3))),digits=16),"\n")

# Independent profile derivative controls. Refit linear coefficients by
# QR at each point of a five-point stencil on the unconstrained scale.
x <- c(2,1,3,5,4,2,1,2,4,6)
y <- c(1,3,5,4,2,1,2,4,6,3)
z <- c(-2,-1,0,1,2,-2,-1,0,1,2)
for (family in c("lstr1","lstr2","estr")) {
  profile_rss <- function(theta) {
    speed <- 100^(2*plogis(theta[1])-1)
    lo <- -2+4*plogis(theta[2])
    hi <- lo+(2-lo)*plogis(theta[3])
    w <- switch(family, lstr1=plogis(speed*(z-lo)),
      lstr2=plogis(speed*(z-lo)*(z-hi)), estr=1-exp(-speed*(z-lo)^2))
    deviance(lm(y~x*w))
  }
  theta <- if (family=="lstr2") c(0.2,-0.5,0.1) else c(0.2,-0.5)
  for (h in c(0.0003,0.0001,0.00005)) {
    print(apply(diag(length(theta)),2,function(d) {
      f <- function(a) profile_rss(theta+a*h*d)
      (f(-2)-8*f(-1)+8*f(1)-f(2))/(12*h)
    }),digits=14)
  }
}

# Delayed self-excitation with two external regression columns. Separate
# equations in base R establish the regressor order and history dependence.
set.seed(2109)
series <- c(-2,-1.4,-1.8,-2.1,1.4,1.9,2.3,1.7,-2.3,-1.8,-1.6,-1.9,2.3,1.8,1.6,2.1,1.7,-1.9)
inputs <- matrix(round(rnorm(36),2),ncol=2)
dput(as.vector(t(inputs)))
train <- data.frame(y=series[3:18], a=inputs[3:18,1], b=inputs[3:18,2], lag=series[2:17], z=series[1:16])
eligible <- Filter(function(c) min(sum(train$z<=c),sum(train$z>c))>=5,sort(unique(train$z)))
cost <- sapply(eligible,function(c) deviance(lm(y~(a+b+lag)*I(z>c),data=train)))
cut <- eligible[which.min(cost)]
print(c(cut,min(cost)))
low <- lm(y~a+b+lag,data=train,subset=z<=cut)
high <- lm(y~a+b+lag,data=train,subset=z>cut)
future <- data.frame(a=c(0.5,1,-2,2,0.5),b=c(-1,-4,3,1,-1))
for(i in seq_len(nrow(future))) {
  state <- if(tail(series,2)[1]<=cut) low else high
  point <- predict(state,newdata=transform(future[i,],lag=tail(series,1)))
  series <- c(series,point)
}
print(tail(series,5))
