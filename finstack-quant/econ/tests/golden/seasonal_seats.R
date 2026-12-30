# Offline controls using frequency-domain least squares, midpoint integration
# of the stationary spectra and simultaneous equations for diffuse levels.
options(digits=16)
y <- c(12,15,17,14,14,17,20,16,15,19,22,18,17,20,24,19,18,23,26,21,20,25,28,23)
conv <- function(a,b) as.numeric(convolve(a,rev(b),type="open"))
power <- function(p,w) Mod(exp(-1i*outer(w,seq_along(p)-1))%*%p)^2
harmonics <- function(m,w) {
 if(!m) return(matrix(numeric(),length(w),0))
 x <- 2*cos(outer(w,seq_len(m)-1)); x[,1] <- 1; x
}
Z <- function(p) {
 m <- length(y)-length(p)+1
 t(sapply(1:m,function(i)c(rep(0,i-1),rev(p),rep(0,m-i))))
}
extract <- function(tar=1,sar=1,car=1,ma=conv(c(1,-.5),c(1,0,0,0,-.6)),d=1,D=1,mu=0,period=4){
  dt <- c(1)
  for(i in seq_len(d+D)) dt <- conv(dt,c(1,-1))
  ds <- if(D) rep(1,period) else 1
  del <- list(dt,ds,1)
  ar <- list(tar,sar,car)
  poles <- Map(conv,del,ar)
  m <- lengths(poles)-1
  deg <- max(1,length(ma)-sum(m))
  w <- seq(0,pi,length.out=257)
  X <- function(i) harmonics(m[i],w)*as.vector(power(Reduce(conv,poles[-i]),w))
  matrix <- cbind(X(1),X(2),X(3),harmonics(deg,w)*as.vector(power(Reduce(conv,poles),w)))
  weights <- qr.solve(matrix,power(ma,w))
  w <- (seq_len(32768)-.5)*pi/32768
  G <- function(v) toeplitz(as.vector(crossprod(cos(outer(w,0:(length(y)-1))),v))/length(w))
  cov <- list()
  r <- as.vector(harmonics(deg,w)%*%tail(weights,deg))
  for(i in 1:3){
    if(!m[i]) {cov[[i]] <- diag(0,length(y)); next}
    a <- weights[seq_len(m[i])]
    weights <- weights[-seq_len(m[i])]
    sp <- function(u) as.vector((harmonics(m[i],u)%*%a)/power(poles[[i]],u))
    u <- seq(0,pi,length.out=4097)
    values <- sp(u)
    sel <- which(diff(sign(diff(values)))>0)+1
    low <- min(values[c(1,length(values))],vapply(sel,function(j)optimize(sp,u[c(j-1,j+1)],tol=1e-13)$objective,numeric(1)),na.rm=TRUE)
    cov[[i]] <- G((harmonics(m[i],w)%*%a-low*power(poles[[i]],w))/power(ar[[i]],w))
    r <- r+low
  }
  print(min(r))
  if(min(r)< -1e-8) return(invisible(NULL))
  g <- G(power(ma,w)/power(Reduce(conv,ar),w))
  A <- Z(conv(dt,ds))
  T <- Z(dt); S <- Z(ds)
  B <- function(M) M[seq_len(nrow(A)),seq_len(nrow(A))]
  v <- t(A)%*%solve(B(g),A%*%y-mu)
  irregular <- (cov[[3]]+G(r))%*%v
  ef <- function(M,V) V[seq_len(nrow(M)),seq_len(nrow(M))]%*%solve(tcrossprod(M),M%*%v)
  n <- length(y)
  H <- rbind(cbind(T,0*T),cbind(0*S,S),cbind(diag(n),diag(n)))
  fit <- qr.solve(H,rbind(ef(T,cov[[1]])+mu/sum(ds),ef(S,cov[[2]]),y-irregular))
  trend <- fit[1:n]; seasonal <- fit[n+1:n]
  print(c(trend[1],seasonal[9],irregular[20],y[24]-seasonal[24],trend[24]))
}
extract()
extract(tar=c(1,-.65))
extract(car=c(1,-.3))
extract(tar=c(1,-.8),sar=.8^(0:3))
extract(tar=c(1,-.8),sar=.8^(0:3),d=0,D=0,ma=1,mu=18)
extract(tar=c(1,-.65),d=0,mu=.4)
extract(ma=conv(c(1,-.5,.05),c(1,0,0,0,-.6)))
extract(sar=c(1,.84))
extract(sar=c(1,0,.81))
extract(car=c(1,0,0,0,.25))
extract(tar=c(1,-.65),sar=c(1,.84))
extract(tar=conv(c(1,-.65),c(1,-.8)),sar=.8^(0:3))
extract(tar=c(1,-.65),ma=conv(c(1,-.4),c(1,0,0,0,.8)))
y <- c(24,21,25,30,28,29,32,35,26,24,19,27,25,23,26,32,28,30,33,34,29,26,21,30,
       27,25,27,34,31,33,36,38,32,28,23,31,28,26,30,35,31,35,38,39,34,29,25,32)
extract(tar=c(1,-.65),ma=conv(c(1,-.5),c(1,rep(0,11),-.6)),period=12)
