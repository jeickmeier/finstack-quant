# Offline controls, base R 4.6.1. No production output enters these calculations.
options(digits=16)
# Joint policy evaluation by direct solution for all feasible stationary policies.
for(a in c(1,2)) for(b in c(1,2)) {
  p <- rbind(list(c(.95,.05),c(.15,.85))[[a]],list(c(.1,.9),c(.8,.2))[[b]])
  print(c(a,b,solve(diag(2)-.9*p,c(c(0,-.5)[a],c(.5,2)[b]))))
}

# Fixed repayment policies on each discrete price iteration. Evaluate the
# access and exclusion chain in one stacked system until the policy stabilizes.
discrete <- function(risk,maturity) {
  income <- c(.7,1.3)
  loss <- c(.65,.90)
  P <- rbind(c(.8,.2),c(.3,.7))
  b <- c(0,.15,.45,.75)
  beta <- .8
  service <- maturity+(1-maturity)*.04
  kernel <- t(apply(P,1,function(row) {w <- row*income^(-risk); w/sum(w)/1.04}))
  q <- matrix(service/(.04+maturity),2,4)
  for(iter in 1:500) {
    value <- rep(0,10)
    for(j in 1:100) {
      markov <- matrix(0,10,10)
      reward <- numeric(10)
      payment <- choice <- matrix(0,2,4)
      for(i in 1:2) {
        autarky <- numeric(10)
        autarky[1:2] <- .25*P[i,]
        autarky[9:10] <- .75*P[i,]
        reward[i+8] <- log(loss[i])
        markov[i+8,] <- autarky
        for(k in 1:4) {
          idx <- i+2*(k-1)
          resources <- income[i]-service*b[k]+q[i,]*(b-(1-maturity)*b[k])
          r <- rep(-Inf,5)
          r[1] <- reward[i+8]
          r[1+which(resources>0)] <- log(resources[resources>0])
          transitions <- rbind(autarky,cbind(kronecker(diag(4),matrix(P[i,],1)),matrix(0,4,2)))
          chosen <- which.max(r+beta*transitions%*%value)
          reward[idx] <- r[chosen]
          markov[idx,] <- transitions[chosen,]
          choice[i,k] <- chosen-1
          payment[i,k] <- if(chosen==1) .2*service else service+(1-maturity)*q[i,chosen-1]
        }
      }
      nextvalue <- solve(diag(10)-beta*markov,reward)
      if(max(abs(nextvalue-value))<1e-13)break
      value <- nextvalue
    }
    qnext <- kernel%*%payment
    if(max(abs(qnext-q))<1e-13)break
    q <- (q+qnext)/2
  }
  print(c(risk,maturity,iter))
  print(q)
  print(choice)
  print(matrix(value,2))
}
discrete(0,1)
discrete(1,.5)
# Continuous debt, linear value interpolation. R optimize uses Brent search.
b <- c(0,.4)
v <- c(0,0)
for(i in 1:2000) {
  opt <- lapply(b,function(face) optimize(function(issue) {
    log(1-face+issue/1.04)+.95*approx(b,v,issue)$y
  },range(b),maximum=TRUE,tol=1e-12))
  v <- sapply(opt,function(z)z$objective)
}
print(v)
print(sapply(opt,function(z)z$maximum))

# Logit and uniform repayment shocks. Integrate the upper envelope using
# piecewise numerical quadrature, splitting at every pairwise crossing.
smooth <- function(method,width=.12) {
  b <- c(0,.2,.5)
  beta <- .65
  q <- rep(1/1.04,3)
  v <- rep(0,3)
  d <- 0
  for(iter in 1:700) {
    d <- log(if(method=="taste") .8 else .85)+beta*(.25*v[1]+.75*d)
    values <- prob <- policy <- numeric(3)
    for(j in 1:3) {
      c0 <- 1-b[j]+q*b
      if(method=="taste") {
        w <- exp((log(c0)+beta*v)/.075)
        inclusive <- .075*log(sum(w))
        values[j] <- .09*log(exp(inclusive/.09)+exp(d/.09))
        prob[j] <- exp((d-values[j])/.09)
        policy[j] <- weighted.mean(b,w)
      } else {
        fun <- function(m) c(d,log(c0+m)+beta*v)
        cuts <- c(-width,width)
        for(pair in combn(1:4,2,simplify=FALSE)) {
          gap <- function(m) diff(fun(m)[pair])
          if(gap(-width)*gap(width)<0)cuts <- c(cuts,uniroot(gap,c(-width,width),tol=1e-14)$root)
        }
        cuts <- sort(cuts)
        for(h in 2:length(cuts)) {
          choice <- which.max(fun(mean(cuts[(h-1):h])))
          mass <- (cuts[h]-cuts[h-1])/(2*width)
          values[j] <- values[j]+integrate(Vectorize(function(m)fun(m)[choice]),cuts[h-1],cuts[h])$value/(2*width)
          if(choice==1)prob[j] <- prob[j]+mass else policy[j] <- policy[j]+b[choice-1]*mass
        }
        policy[j] <- policy[j]/(1-prob[j])
      }
    }
    nextq <- (1-.8*prob)/1.04
    if(max(abs(c(nextq-q,values-v)))<1e-13)break
    q <- .8*q+.2*nextq
    v <- values
  }
  print(method)
  print(iter)
  print(rbind(q,values,prob,policy))
}
smooth("taste")
smooth("uniform",.2)
# Prohibitive debt means perpetual consumption of the uniform endowment.
print(5*integrate(log,.8,1.2)$value/.4)
print(5*integrate(function(x) 1-1/x,.8,1.2)$value/.4)
