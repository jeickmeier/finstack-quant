# Selected sparse Leontief columns

Stage 11.3 checks the scale boundary of the supplier-by-purchaser system.
The [Rust study](../macro_econ/sparse_io.rs) compares the dense
`leontief` path and sparse solves at block widths one, two and three
against fixed independent targets. The second block of width two
has only one remaining column.

## Numerical controls

Base R 4.6.1 produced the four-sector targets offline using LAPACK.
The monetary table has gross output 100 in every sector. Final demand
equals 60, 60, 80 and 60. In common monetary units the technical
coefficients therefore give the following reproducible reference.

```r
options(digits = 17)
A <- rbind(c(.1,.2,.1,0), c(.2,.2,0,0), c(.1,0,0,.1), c(0,.1,.2,.1))
M <- diag(4) - A
for (system in list(M, t(M))) {
    response <- solve(system)
    print(response)
    print(rbind(colSums(response[c(1,3),]), colSums(response[c(2,4),])))
}
```

The West group combines A and C. East combines B and D. The selected
columns order shocks D, A and C. Tolerances of 2e−13 in absolute units
allow the pivoting and summation differences of two direct solves.
Analytic inverse residuals are zero. Production checks every solved
right-hand side using the original coefficients with an absolute
maximum of 1e−9 for unit shocks and group indicators.

For a nonnegative technology matrix A, the system I−A has nonpositive
off-diagonals. Positive leading principal minors characterize a
nonsingular M-matrix in this setting. See Berman and Plemmons,
*Nonnegative Matrices in the Mathematical Sciences*, chapter 6.
The implementation checks each natural-order LU pivot against
64 machine epsilons and rejects numerically unresolved systems.
Left-looking elimination visits nonzero entries including newly created
fill. The four-sector pattern contains 11 entries including diagonal
positions. Elimination adds the B–C and C–B entries. The price system
scatters through the same factors in transposed order. Group-only
requests with fewer groups than shocks use adjoint indicator solves,
so the number of equations checked equals the number of groups.

## Storage controls

The 8,001-sector example has the initial two-sector block from 11.1
and 7,999 independent sectors. The first demand column is
(50/39, 10/39) followed by zeros. The corresponding price column starts
with (50/39, 5/39). Every independent column is a unit vector.
A dense binary64 inverse alone needs 512,128,008 bytes, exceeding
Core's 512,000,000-byte ceiling. The sparse pattern stores 8,003 entries
including the diagonal, with zero fill. Its conservative LU charge is
3,585,216 bytes. The selected-column test also checks that the total
charge remains below 20 MB. The grouped price run obtains all 8,001
totals from a single adjoint solve.

The budget charges 64 bytes per row and 384 per stored entry for
ordered-tree storage and allocator overhead. New fill is charged
before insertion. Additional allowances include 1,024 per sector,
32 per label byte, 512 per supplied coefficient and selected column,
128 per published scalar response or group sum, 48 per block cell,
32 per group and 4,096 fixed bytes. These bounds include scratch and
room for serialized host copies. They exclude
application allocations outside the operation. The
1,900-sector star has a sparse input and fits its output reservation.
Eliminating its first hub connects all leaves, forcing the fill guard
to reject the request before forming a dense factor.

A productive two-sector cycle with coefficients 1.5 and 0.25 has
determinant 0.625 in the Leontief system. The second demand response is
(2.4, 1.6), with total 4. This checks that a large individual technical
coefficient alone does not trigger a productivity rejection.

## Timing scope

Run `mise run rust-bench-crate -- finstack-quant-econ econ --filter '^sparse_io/'`.
The [Criterion group](../../benches/econ/sparse_io.rs) repeats the
two-sector control in 64 or 4,001 independent pairs, with setup and
analytic checks outside each measured loop. The 128-sector cases time
full dense accounts, all sparse columns in blocks of eight, four
selected columns and two grouped adjoint solves. The 8,002-sector
cases time four selected demand columns and two adjoint price groups.
Each timing covers the public call including validation, factorization,
residual checks and result allocation. Dense accounts additionally
return the Ghosh inverse and sector statistics, so timing differences
reflect the requested outputs as well as the solver.

## Native replay · 29 December 2026

Criterion 0.8.2 on macOS arm64, ten samples, one second each of warm-up
and target measurement. These are local point estimates during concurrent
builds. They describe this disconnected-pair design only.

| Public request | Sectors | Time |
| --- | ---: | ---: |
| Dense accounts | 128 | 998.08 µs |
| Blocked all columns | 128 | 125.17 µs |
| Selected columns | 128 | 15.120 µs |
| Group totals | 128 | 18.548 µs |
| Selected columns | 8,002 | 1.4175 ms |
| Grouped price response | 8,002 | 1.6394 ms |
