# Base R reference for src/structural_change.rs. Run Rscript --vanilla
# finstack-quant/econ/tests/reference/structural_change.R. No Rust calls.
# Match the example's consecutive periods. Split s is the number of rows
# held in the first segment, so 100 + s is the first new regime period.
options(digits=16)
cat(R.version.string, "\n")
y <- c(rep(1:2, 3), rep(11:12, 3), rep(4:5, 3))
n <- length(y)
h <- 4
rss <- function(y) sum(lm(y ~ 1)$residuals^2)
split_rss <- function(s) rss(y[seq_len(s)]) + rss(y[-seq_len(s)])
ss <- sapply(h:(n-h), split_rss)
cat("Single split, sup-F:", which.min(ss)+h-1, (rss(y)-min(ss))*(n-2)/min(ss), "\n")
two <- expand.grid(first=h:(n-2*h), second=(2*h):(n-h))
two <- subset(two, second-first >= h)
two$rss <- apply(two, 1, function(s) {
  rss(y[seq_len(s[1])]) + rss(y[(s[1]+1):s[2]]) + rss(y[(s[2]+1):n])
})
print(two[which.min(two$rss),])
bic <- n*(log(2*pi)+1+log(c(rss(y),min(ss),min(two$rss))/n)) + c(2,4,6)*log(n)
cat("BIC:",bic,"\n")
for (e in (2*h):n) {
  scans <- h:(e-h)
  pe <- sapply(scans, function(s) {
    f <- factor(seq_len(e)>s)
    anova(lm(y[1:e]~1), lm(y[1:e]~f))[2, "Pr(>F)"]
  })
  j <- length(scans)
  if (min(pe)*j*j*(j+1) <= .05) {
    cat("First alarm:",e, scans[which.min(pe)], min(pe)*j*j*(j+1),"\n")
    break
  }
}

# Conditional signed distributed lag fit and two symmetry restrictions.
x <- c(2,4,3,6,2,3,4,3,1,4,3,5,3,4,7,5)
y <- c(3,5,4,6,4,3,5,4,2,4,4,6,4,4,7,5)
up <- cumsum(c(0,pmax(diff(x),0)))
down <- cumsum(c(0,pmin(diff(x),0)))
fit <- lm(y[-1] ~ y[-16] + up[-1] + down[-1] + up[-16] + down[-16])
b <- coef(fit)
print(b)
for (s in c(1,-1)) {
  slopes <- if (s>0) b[c(3,5)] else -b[c(4,6)]
  # Dynamic effect from conditional projections at horizons 0-4.
  path <- as.numeric(filter(c(slopes[1],rep(sum(slopes),4)), b[2], method="recursive"))
  cat("Step", s, path, "limit:",sum(slopes)/(1-b[2]),"\n")
}
R <- rbind(c(0,0,1,-1,0,0), c(0,0,0,0,1,-1))
cat("F on every lag:",t(R%*%b) %*% solve(R%*%vcov(fit)%*%t(R)) %*% R%*%b / 2,"\n")
cat("F on sum:",(sum(R %*% b))^2/sum(R %*% vcov(fit) %*% t(R)),"\n")
