# Labelled samples and dated transformations

The [preparation tests](../shared/preparation.rs) use explicit release
records and the public Rust operations. The inputs are synthetic.
Reference calculations below were evaluated separately in R 4.6.1.
No external software runs during the tests.

## Calendar and vintage

Use one common period for a cross section, one entity for a series or
several entities and periods for a panel. Supply adjacent period ordinals
on one declared frequency. Calendar days for period ends and release
availability are signed integers since 1970-01-01. Different release
schedules need separate samples. For mixed frequencies first apply the
explicit aggregation or observation schedule of the mixed-frequency
model.

Columns are keyed by source name. An empty selection uses lexical order.
Select before renaming. Floats must be finite even when masked. Integers
must be in the shared safe range ±9,007,199,254,740,991. Boolean indicators
become zero and one. False entries of the optional presence mask hide
placeholders. A true entry on a null is inconsistent.

The monthly test has A at periods 1, 2, 3, 5 with levels 10, missing, 14,
20 and B at periods 1, 2, 3 with levels 100, 102, 104. A second release
of A3 on day 8 changes the level to 98. At day 5, the selected original
positions in sorted order are 4, 2, 6, 1, 3, 5, 0. Input position 7 has
no selected index. The exact lag at A5 is absent because A4 has no row.
An absent month stays absent through all repair methods.

A2 has no right donor on day 3. On day 4 interpolation first becomes
possible and gives 12. The day-8 vintage gives 54. Only A's releases
contribute. Group means also use only observed values of the same
entity and variable. The day-5 checks use the following R calculations.

```r
approx(c(1,3), c(10,14), xout=2)$y
mean(c(10,14,20))
mean(c(10,12,14,20))
median(c(10,12,14,20))
sd(c(10,12,14,20))
```

These give 12, 14.666666666666666, 14, 13 and 4.320493798938574.
The sample standard deviation uses the observed count less one.
A balanced grid means that every peer has the same nonempty consecutive
periods. Cell missingness is reported separately. A group without any
eligible releases remains in the cohort with zero counts.

The level calendar preserves each release day and source ID. Each repair
records its source row and selected column, method, value, last donor
period and first usable day. The transformed matrix also carries a usable
day for every non-null result. Leads remain descriptive within the
vintage. Rebuild at each forecast origin to avoid future information.

## Stationarity transformations

The two input histories through period 3 are 100, 110, 121 and 4, 8,
16. Hold out period 4 levels 133.1 and 32. R computes the following
controls with ordinary operations on each complete path.

```r
options(digits=17)
for (x in list(c(100,110,121,133.1), c(4,8,16,32))) {
    print(rbind(x[3:4], diff(x)[2:3], diff(x,differences=2),
                log(x)[3:4], diff(log(x))[2:3], diff(log(x),differences=2),
                diff(diff(x)/head(x,-1))))
}
```

| Code | Transformation | A3 | A4 | B3 | B4 |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | Original level | 121 | 133.1 | 16 | 32 |
| 2 | First difference | 11 | 12.1 | 8 | 16 |
| 3 | Second difference | 1 | 1.1 | 4 | 8 |
| 4 | Natural log | 4.795790545596741 | 4.891100725401066 | 2.772588722239781 | 3.4657359027997265 |
| 5 | First log difference | 0.09531017980432477 | 0.09531017980432477 | ln(2) | ln(2) |
| 6 | Second log difference | 0 | 0 | 0 | 0 |
| 7 | Difference of decimal growth rates | 0 | 0 | 0 | 0 |

Tiny roundoff in R's second differences is below 3e−16. The production
transform and inverse use Core's stable ratios. Codes 4 through 7 require
positive levels. The inverse takes no anchors for 1 and 4, one original
level for 2 and 5, and two for 3, 6 and 7. With code 7, original anchors
100 and 110 and a growth change of zero recover 121.
The [R reference study](../../../../goldens/data/econ/stage13_packages.R) also checks the accelerating
path from these anchors. Growth increments of 0.1 twice give gross
growth factors 1.2 and 1.3 and restored levels 132 and 171.6.

Each entity, missing cell or calendar gap starts a new spell. The first
one or two periods of a differenced spell retain their original levels
in the calendar. Only spells with at least one transformed observation
produce an inversion path. Send these paths to `restore_sample`, optionally
appending forecast observations or starting a new path with the last
observed original levels. Returned periods exclude the anchors.
The transformed matrix preserves nulls for state-space consumers. The
dense view drops rows only on explicit common-sample selection. With
unresolved nulls and deletion disabled the dense view is absent.

## Components and factor completion

Selected historical HP filters operate on regular level spells with at
least three observations. For B levels 1, 4, 2 and penalty one, direct R
solution of the three-by-three penalized normal equations gives trend
1.7142857142857142, 2.5714285714285712 and 2.7142857142857140.

```r
solve(diag(3) + crossprod(matrix(c(1,-2,1), nrow=1)), c(1,4,2))
```

The factor control has one entity with first series 1 through 6 and
second series 2, missing, 6, 8, 10, 12. The observed points fix the
rank-one line at twice the first series, giving a missing value of 4.
The initial observed mean of 7.6 differs from that target. A later
revision to the final pair lies outside the vintage. The solver uses
the static factor engine on centered, unscaled columns of each entity,
starting from observed means. Only missing entries change. It rejects
rows with fewer observations than the rank and columns with no more
observations than the rank. The largest absolute update divided by one
plus the absolute new level must be at most 1e−11 within 500 passes.
Convergence alone does not establish that an incomplete panel uniquely
identifies a low-rank completion.

Fixed absolute tolerances allow 1e−12 for scalar statistics, transforms
and filter values, 1e−10 for the recursive forecast levels and 1e−8 for
iterative factor completion. Table and cell masks are checked exactly.
