# XVA worksheet

The ACT/360 cases use 1 January 2025 as the opening date. The independent
references were prepared with 45-digit decimal arithmetic and rounded once
to binary64. Dollar checks allow floating-point interpolation, summation
and curve-normalization error. The detailed rows use a scaled tolerance of
1e-12, including an absolute floor of 1e-12 for probabilities near zero.

For a constant exposure and regular grid of n intervals, let x, y and z
be the one-step exponential factors for default, discounting and survival
of the other party. The first credit increment is LGD times exposure times
(1 − x)(1 + y)(1 + z)/4. Each following increment is the previous one
times xyz. The finite geometric sum gives the credit leg. Funding instead
starts with the net annual funding cost times the year fraction and
(1 + x)(1 + y)(1 + z)/8. For a unilateral leg the other survival factors
equal one. The continuous limits use the exact exponential integrals.

The 21 nodes in `xva_rows.json` specify a ten-year semiannual USD book.
The opening and six-month EPE and ENE are 785,000 and 305,000. Thereafter
EPE declines by 15,000 and ENE rises by 5,000 each half year. The discount
rate is 4%. Default intensities are 2% and 3%, with recoveries of 40% and
35%. Funding is 50 bp on EPE and 30 bp on ENE. Each dated row uses the
endpoint-average exposure, discount and survival weights for that interval.
The opening row has zero length and zero contribution. Independent sums of
the decimal contributions supply the leg and all-in controls.

For constant IM, integrate the product of linearly interpolated discount
and survival factors using Simpson's rule over each ACT/365F funding
interval. The product is at most cubic, so this rule is exact. The hazard
and discount factors retain the day count of their respective curves.
