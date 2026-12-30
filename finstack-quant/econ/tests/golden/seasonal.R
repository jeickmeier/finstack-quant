# Offline reference only. No runtime test imports this file.
options(digits=16)
y <- c(12,15,17,14,14,17,20,16,15,19,22,18,17,20,24,19,18,23,26,21,20,25,28,23)
x11 <- function(x) {
    z <- c(rep(head(x,4),10), x, rep(tail(x,4),10))
    annual <- function(a) filter(a,c(1,2,2,2,1)/8)
    h <- function(a) filter(a,c(-21,84,160,84,-21)/286)
    seasonal <- function(a, k) {
        seasons <- matrix(a,4)
        for (j in 1:4) seasons[j,] <- filter(filter(seasons[j,],rep(1/3,3)),rep(1/k,k))
        b <- as.vector(seasons)
        b-annual(b)
    }
    s1 <- seasonal(z-annual(z),3)
    s2 <- seasonal(z-h(z-s1),5)
    t <- h(z-s2)
    cbind(trend=t,season=s2,irregular=z-s2-t,adjusted=z-s2)[40+seq_along(x),]
}
print(x11(y)[c(1,9,20,24),])
print(exp(x11(log(y))[c(1,9,20,24),]))
print(x11(y)[17:20,4]-x11(y[1:20])[17:20,4])
for (z in list(y,log(y))) {
    d <- diff(z,4)
    print(sum(dnorm(d,sd=sqrt(mean(d^2)),log=TRUE)))
    print(sum(z[-(1:4)]))
}
# Independent frequency-grid spectral fit and stacked level equations.
airline <- function(y,s=4,m=-0.5,M=-0.6) {
    at <- c(1,-2,1)
    aS <- rep(1,s)
    a <- c(1,-1,rep(0,s-2),-1,1)
    ma <- c(1,m,rep(0,s-2),M,m*M)
    power <- function(x,w) Mod(exp(1i*outer(w,seq_along(x))) %*% x)^2
    basis <- function(k,w) cbind(1,2*cos(outer(w,1:(k-1))))
    w <- seq(0,pi,length.out=200)
    C <- cbind(as.vector(power(aS,w))*basis(2,w),as.vector(power(at,w))*basis(s-1,w),power(a,w))
    b <- qr.solve(C,power(ma,w))
    canonical <- function(u,p) {
        ratio <- function(w) (basis(length(u),w)%*%u)/power(p,w)
        grid <- seq(1e-7,pi,length.out=16384)
        id <- which.min(ratio(grid))
        minimum <- min(ratio(grid),optimize(ratio,grid[c(max(1,id-1),min(length(grid),id+1))],tol=1e-12)$objective)
        list(value=minimum,cov=c(u,0)-minimum*acf(p,type="covariance",demean=FALSE,plot=FALSE,lag.max=length(p)-1)$acf[,1,1]*length(p))
    }
    t <- canonical(b[1:2],at)
    S <- canonical(b[3:(s+1)],aS)
    vi <- b[s+2]+t$value+S$value
    print(c(t$value,S$value,vi))
    n <- length(y)
    difference <- function(p) {
        rows <- n+1-length(p)
        do.call(rbind,lapply(seq_len(rows),function(i)c(rep(0,i-1),rev(p),rep(0,rows-i))))
    }
    V <- function(g,k) toeplitz(c(g,rep(0,k-length(g))))
    A <- difference(a)
    T <- difference(at)
    H <- difference(aS)
    L <- difference(ma)
    w <- solve(tcrossprod(L),A%*%y)
    u <- V(t$cov,nrow(T))%*%t(H[,1:nrow(T)])[,1:nrow(A)]%*%w
    v <- V(S$cov,nrow(H))%*%t(T[,1:nrow(H)])[,1:nrow(A)]%*%w
    i <- vi*crossprod(A,w)
    tr <- qr.solve(rbind(T,H),rbind(u,H%*%(y-i)-v))
    cbind(tr,y-tr-i,i,tr+i)
}
print(airline(y)[c(1,9,20,24),])
# Automatic airline subset search under exact Gaussian likelihood.
annual <- c(20, 25, 28, 23, 20, 24.04, 26.94, 22.57, 17.48, 21.72, 23.62,
19.04, 14.91, 18.12, 19.76, 14.62, 10.69, 15.22, 16.78, 10.91,
5.57, 10.21, 12.59, 7.61, 2.36, 6.94, 11.35, 5.25, -0.02,
4.54, 6.75, 2.34, -2.44, 0.8, 4.01, -1.1, -7.52,
-4.28, -1.45, -7.7, -13.01, -9.23, -8.24, -12.84, -19.29)
for(q in 0:1) for(Q in 0:1) {
    fit <- arima(annual,order=c(0,1,q),seasonal=list(order=c(0,1,Q),period=4),
                 include.mean=FALSE, method="ML", optim.control=list(reltol=1e-13))
    print(c(q=q,Q=Q,coef(fit),fit$sigma2,score=-2*fit$loglik+2*(q+Q+1)))
}
# Separate pulse, step and decay controls with noise remaining after selection.
noise <- c(-1,0,0,1,1,0,-1,0,0,1,0,-1,0,1,-1,0,1,0,0,-1,0,-1,0,1)
for(x in list(c(rep(0,8),1,rep(0,15)),c(rep(0,8),rep(1,16)),c(rep(0,8),0.5^(0:15)))){
    obs <- noise+32*x
    dput(obs)
    print(coef(lm(obs~x-1)))
}
# Monthly airline fit, fixed positive-sign MA coefficients.
monthly <- c(24,21,25,30,28,29,32,35,26,24,19,27,
             25,23,26,32,28,30,33,34,29,26,21,30,
             27,25,27,34,31,33,36,38,32,28,23,31,
             28,26,30,35,31,35,38,39,34,29,25,32)
print(airline(monthly,12)[c(1,12,37,48),])
# Inadmissible decomposition, evidenced by a negative canonical noise share.
invisible(airline(y,4,-0.4,0.8))

# Distinguish arima's approximate diffuse initialization on levels above
# from exact Gaussian likelihood conditional on the five initial levels.
z <- diff(diff(annual,4))
for(q in 0:1) for(Q in 0:1) {
    fit <- arima(z,order=c(0,0,q),seasonal=list(order=c(0,0,Q),period=4),
                 include.mean=FALSE, method="ML", optim.control=list(reltol=1e-13))
    print(c(q=q,Q=Q,coef(fit),score=fit$aic))
}
# Independent dense covariance likelihood for the winning seasonal MA.
information <- function(theta) {
    k <- length(z)
    S <- toeplitz(c(1+theta^2,0,0,0,theta,rep(0,k-5)))
    v <- sum(z*solve(S,z))/k
    4 + k*(1+log(2*pi*v))+as.numeric(determinant(S,logarithm=TRUE)$modulus)
}
print(optimize(information,c(-1,1),tol=1e-14))

# Asymmetric X-11 verification with ridge extrapolation, then ordinary
# convolution. Henderson weights come from fitting a local cubic.
edges <- function(x,w,ic,step=1) {
    h <- (length(w)-1)/2
    vapply(seq_along(x),function(i) {
        ids <- i+(-h:h)*step
        known <- ids>0 & ids<=length(x)
        z <- rep(NA_real_,length(ids))
        z[known] <- x[ids[known]]
        X <- cbind(1,(-h:h))
        fit <- solve(crossprod(X[known,])+diag(c(0,pi/4*ic^2)),crossprod(X[known,],z[known]))
        z[!known] <- (X%*%fit)[!known]
        weighted.mean(z,w)
    },numeric(1))
}
cubic <- function(x,k) {
    h <- (k-1)/2
    j <- -h:h
    W <- diag(apply(outer(j^2,(h+1:3)^2,function(u,v)v-u),1,prod))
    X <- cbind(1,j,j^2,j^3)
    w <- solve(t(X)%*%W%*%X,t(X)%*%W)[1,]
    edges(x,w,switch(as.character(k),"5"=.001,"7"=4.5,"9"=1,"13"=3.5,"23"=4.5))
}
asym <- function(x,p=4,k=5,h=p+1,robust=FALSE,provisional=FALSE) {
    year <- function(z) edges(z,c(.5,rep(1,p-1),.5),3.5)
    season <- function(si,k) {
        f <- edges(si,convolve(rep(1,3),rep(1,k),type="open"),9.5,p)
        f-year(f)
    }
    extreme <- function(i) {
        rows <- seq_along(i)
        low <- 1.5
        high <- 2.5
        ok <- rep(TRUE,length(i))
        for(iter in 1:2) {
            rms <- vapply(rows,function(t) {
                start <- max(0,min((ceiling(t/p)-3)*p,length(i)-5*p))
                win <- rows>start & rows<=start+5*p
                sqrt(mean(i[win&ok]^2))
            },numeric(1))
            w <- pmax(0,pmin(1,(high-abs(i)/rms)/(high-low)))
            ok <- w>0
        }
        w
    }
    replace_si <- function(z,w) {
        vapply(seq_along(z),function(t) {
            if (w[t]>=1) return(z[t])
            pool <- seq_along(z)[(seq_along(z)-t)%%p==0]
            eligible <- pool[w[pool]>=1]
            if (length(eligible)<4) return(mean(z[pool]))
            from <- min(length(eligible)-3,max(1,sum(eligible<t)-1))
            weighted.mean(c(z[t],z[eligible[from+0:3]]),c(w[t],rep(1,4)))
        },numeric(1))
    }
    if (robust && !provisional) {
        clean <- x
        for(pass in 1:2) {
            model <- asym(clean,p,5,p+1,TRUE,TRUE)
            resid <- x-rowSums(model)
            w <- extreme(resid)
            clean <- x-(1-w)*resid
        }
        res <- asym(clean,p,k,h,FALSE)
        res[,"irregular"] <- x-res[,"trend"]-res[,"seasonal"]
        res[,"adjusted"] <- x-res[,"seasonal"]
        res[,"weights"] <- w
        return(res)
    }
    si <- x-year(x)
    if (robust) si <- replace_si(si,extreme(si-season(si,3)))
    a <- year(x)+si-season(si,3)
    tr <- cubic(a,p+1)
    ratio <- sum(abs(diff(a-tr)))/sum(abs(diff(tr)))
    tr <- cubic(a,h)
    si <- x-tr
    w <- rep(1,length(x))
    if (robust) {
        w <- extreme(si-season(si,5))
        si <- replace_si(si,w)
    }
    msr <- function(z) {
        xs <- split(z,rep(1:p,length.out=length(z)))
        annual_changes <- sapply(xs,function(v) {
            padded <- c(rep(mean(head(v,3)),3),v,rep(mean(tail(v,3)),3))
            means <- as.vector(na.omit(filter(padded,rep(1/7,7))))
            length(v)*c(mean(abs(diff(v-means))),mean(abs(diff(means))))
        })
        sum(annual_changes[1,])/sum(annual_changes[2,])
    }
    if (!provisional) print(c(ic=ratio,msr=sapply(0:min(5,length(x)/p-4),function(j)msr(si[1:(length(si)-j*p)]))))
    S <- season(si,k)
    T <- cubic(tr+si-S,h)
    if(provisional) return(cbind(T,S))
    cbind(trend=T,seasonal=S,adjusted=x-S,irregular=x-S-T,weights=w)
}
print(asym(y))
spike <- c(y,22,26,28,26,21,25,31,29,24,28,32,26,24,27,37,28)
spike[18] <- 60
print(asym(spike,robust=TRUE))
kpss0 <- function(v) {
    u <- v-mean(v)
    sum(cumsum(u)^2)/(length(u)*sum(u^2))
}
print(kpss0(y))
print(asym(monthly,p=12,k=9,h=23)[c(1,12,37,48),])

# Independent level-trend control for the Census log-additive definition.
# The uncorrected geometric trends above remain useful intermediate controls.
# Use the local cubic and projected edges above, separately from Rust.
log_x11 <- function(levels,p) {
    x <- log(levels)
    z <- c(rep(head(x,p),8),x,rep(tail(x,p),8))
    rows <- 8*p+seq_along(x)
    year <- function(a) {
        raw <- as.numeric(filter(a,c(.5,rep(1,p-1),.5)/p))
        approx(seq_along(a),raw,seq_along(a),rule=2)$y
    }
    season <- function(si,k) {
        w <- convolve(rep(1,3),rep(1,k),type="open")
        a <- edges(si,w,9.5,p)
        a-year(a)
    }
    initial <- season(z-year(z),3)
    si <- z-cubic(z-initial,p+1)
    seasonal <- season(si,5)
    geometric <- exp(cubic(z-seasonal,p+1))
    correction <- cubic(exp(seasonal),2*p-1)*exp(mean((si-seasonal)^2)/2)
    trend <- geometric*correction
    adjusted <- exp(z-seasonal)
    cbind(trend,irregular=adjusted/trend,adjusted,correction)[rows,]
}
print(log_x11(y,4)[c(1,9,20,24),])
print(log_x11(monthly,12)[c(1,12,37,48),])
