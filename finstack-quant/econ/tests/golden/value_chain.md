# Global value chains

Stage 11.4 (D117 and E005) uses the nine terms of [Koopman, Wang and Wei, equation
(36)](https://www.nber.org/system/files/working_papers/w18579/w18579.pdf)
and the specialization measures in the
[pinned GVC workflow](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/io/gvc_decomposition.md).
The calculation takes the supplier-by-purchaser orientation of the shared
regional accounts. All values retain the table's unit and price basis.

## Interpretation and reconciliation

For exporter s, let B be the global Leontief inverse, L the local inverse
using only domestic purchases, v the row of direct value-added rates and
E gross cross-border sales by industry. The subscript f denotes all foreign
sectors, with E for each foreign producer including exports to **every**
other destination.

| Terms | Flow |
| --- | --- |
| 1, 2, 3 | Domestic value in final exports, inputs absorbed in the importing economy, and onward sales to third economies |
| 4, 5 | Domestic value returned in final imports and in imported inputs used for domestic absorption |
| 6 | Repeated domestic value in intermediate trade |
| 7, 8 | Foreign value added in final and intermediate exports |
| 9 | Repeated foreign content in intermediate trade |

Domestic content includes terms 1 through 6. Backward specialization
includes terms 7 through 9. Forward specialization is `v_s B_sf E_f`.
Participation is the sum of backward and forward specialization divided by
the selected region's exports. The value-added export ratio counts only
terms 1 through 3 in its numerator. Undefined ratios are absent even if
other regions trade.

A domestic input producer may have no direct exports. Charging the
domestic component to its industry of origin would give that industry
a positive contribution despite zero cross-border sales. Sector rows
therefore follow the **first exporting industry** for terms 1 through 5
and forward specialization. The block equation
`B_sf = L_ss A_sf B_ff` separates the domestic requirements before that
crossing. For a final export, term 1 includes both direct first crossings
and paths that already passed abroad and returned. The latter use
`B_ss = L_ss + L_ss A_sf B_fs`. Term 5 counts paths returning to satisfy
domestic demand, using `B_fs = B_ff A_fs L_ss`.

The repeated component in term 6 uses the current exporting industry
and the returned-content coefficient `v_s B_sf A_fs L_ss`. Terms 7–9
likewise use the current exporter and its foreign content coefficient
`v_f B_fs`. This keeps all nine totals at the national KWW definitions
while each industry row sums to its own exports. Both content subtotals,
sector and aggregate export identities and forward specialization are
checked at relative tolerance 1e−9. Domestic blocks reuse the productive
national solver with sales outside the region as exogenous uses.
Inactive rows stay zero. Dense solves are subject to the shared work and
workspace limits, with a cubic work charge for global and domestic systems.

## Independent controls

- A component worth 4 from A is assembled with 6 units of B's own value.
  B's sale to C of 10 gives a foreign share of 0.4, A's onward exports
  of 4, and world trade of 14. C's separate domestic output contributes
  no exports. The closed economy with one inactive industry tests zero
  world trade separately.
- The two-country benchmark in the pinned workflow has 20 in direct final
  exports and 50 of domestic inputs returning as final imports. The second
  economy adds zero value. No pure double counting occurs in this example.
- A separate symmetric return chain has each country selling 2 in
  intermediate inputs to the other and 8 to domestic households. Both
  input coefficients are 1/5, so the two global value content rates are
  5/6 at home and 1/6 abroad by the geometric series. Each repeat term
  equals 1/15, while terms 5 and 8 each equal 4/15. Term 2 gives 4/3.
- For a purely domestic supply chain worth 10 that crosses the border only
  at its final stage, all 10 belong to the exporting industry.
- A separate four-industry network interleaves both A industries with B
  and C, splits A's final uses into two categories and has positive entries
  in all nine terms. The direct national calculation below gives 17 of A
  exports and 39 worldwide. An independent layer-by-layer propagation
  tags domestic value when it first leaves A. After 80 layers the omitted
  tail is negligible because the largest column sum of A is below 0.42.
  This checks both industry vectors without the production block identities.

The following offline calculation uses base R 4.6.1. The Rust integration
tests store its outputs as fixed constants. An absolute tolerance of 1e−11
covers rounding of the controls, different LU implementations and repeated
matrix products on these small, well-conditioned systems.

```r
options(digits=16)
z <- rbind(c(2,3,1,2),c(4,1,2,1),c(1,2,2,1),c(2,1,1,3))
y <- rbind(c(1,8,2,3),c(2,2,13,1),c(2,6,4,2),c(9,3,2,1))
x <- rowSums(z)+rowSums(y)
a <- sweep(z,2,x,"/")
b <- solve(diag(4)-a)
v <- 1-colSums(a)
s <- c(1,3)
f <- c(2,4)
l <- solve(diag(2)-a[s,s])
es <- c(8,9)
ef <- c(12,10)
final <- c(3,6)
h <- v[s]%*%b[s,s]
r <- v[s]%*%b[s,f]
w <- v[f]%*%b[f,s]
u <- r%*%a[f,s]%*%l
t <- c(h%*%final,r%*%c(13,9),r%*%c(2,2),r%*%c(3,4),
       u%*%c(11,8),u%*%es,w%*%final,
       w%*%a[s,f]%*%(c(13,9)/(1-diag(a)[f])),
       w%*%a[s,f]%*%(ef/(1-diag(a)[f])))
print(t)
print(c(sum(t[1:3]),sum(t[4:5]),sum(t[7:8]),sum(t[c(6,9)])))
print(c(h%*%es,w%*%es,r%*%ef,(w%*%es+r%*%ef)/17,sum(t[1:3])/17))
print(c(w)*es)
# Independent sector allocation by enumerating production layers. Carry a
# source tag until the first international transaction and then retain it.
m <- matrix(0,2,4)
dom <- v[s]
crossed <- m
for (step in 1:80) {
  crossed <- crossed%*%a
  crossed[,f] <- crossed[,f]+diag(c(dom))%*%a[s,f]
  m <- m+crossed
  dom <- dom%*%a[s,s]
}
sector <- cbind((m[,s]+diag(c(h-colSums(m[,s]))))%*%final,
                 m[,f]%*%c(13,9),m[,f]%*%c(2,2),m[,f]%*%c(3,4),
                 m[,s]%*%c(11,8),colSums(m[,s])*es,c(w)*final,
                 c(w)*drop(a[s,f]%*%(c(13,9)/(1-diag(a)[f]))),
                 c(w)*drop(a[s,f]%*%(ef/(1-diag(a)[f]))))
print(sector)
print(rowSums(sector))
print(m[,f]%*%ef)
```
