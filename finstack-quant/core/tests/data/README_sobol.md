# Sobol direction-number golden data

## `sobol_joe_kuo_d2_40.txt`

Subset (dimensions d = 2..40, plus the original header line) of the official
Joe & Kuo direction-number table `new-joe-kuo-6.21201`, kept in the
original whitespace-separated text format with trailing spaces removed:

```
d  s  a  m_1 m_2 ... m_s
```

- **Source URL**: <https://web.maths.unsw.edu.au/~fkuo/sobol/new-joe-kuo-6.21201>
  (linked from <https://web.maths.unsw.edu.au/~fkuo/sobol/>)
- **Source file**: `new-joe-kuo-6.21201` (21201 dimensions; SHA-256 of the full
  downloaded file: `68eedd2a4e3b659b9695e7aff0f8ac68718bcf620730fc3d3a8c65df2a067441`)
- **Reference**: Joe, S., & Kuo, F. Y. (2008). "Constructing Sobol sequences
  with better two-dimensional projections." *SIAM J. Sci. Comput.*, 30(5),
  2635-2654.
- **Retrieved**: 2026-06-11
- **Rechecked**: 2026-12-30. A fresh download from the source URL matched the
  full SHA-256 above. The first 40 lines after trimming trailing whitespace
  matched the checked-in header and all 39 parameter rows byte for byte.
- **Subset taken**: rows for dimensions d = 2 through d = 40 — the range
  embedded in `finstack-quant/core/src/math/random/sobol.rs`, whose
  `MAX_SOBOL_DIMENSION` is 40. Dimension 1 is the conventional van der Corput
  sequence (`v_i = 2^(32-i)`) and has no table row, so the file is one header
  line plus 39 data rows.

Column semantics (matching the Joe & Kuo reference C++ code):

- `s`: degree of the primitive polynomial for the dimension.
- `a`: bit-encoding of the interior polynomial coefficients `a_1..a_{s-1}` of
  `x^s + a_1 x^{s-1} + ... + a_{s-1} x + 1` (bit `s-1-k` of `a` is `a_k`).
- `m_i`: odd initial direction integers; direction numbers are
  `v_i = m_i * 2^(32-i)` for `i <= s`, then the standard recurrence
  `v_i = v_{i-s} ^ (v_{i-s} >> s) ^ XOR_{k=1..s-1, a_k=1} v_{i-k}`.

`sobol.rs` uses the same encoding as the reference C++ code, so no re-encoding
step is needed when reading the table into the reference expansion.

## Independent numerical controls

The CSV files were prepared offline from this subset with Python integer
arithmetic. The worksheet expanded the unscaled direction integers before
shifting them into 32-bit words. It formed each point directly from the bits
of its natural binary index. This keeps the reference independent of the
incremental production cursor.

- `sobol_directions.csv` has one row per dimension and one column per bit.
  `sobol_prefix.csv` has one row per binary carry and one column per dimension.
  The tests compare every direction number and carry word exactly.
- `sobol_states_*.csv` contains an index followed by eight raw words.
  The initial block covers indices 0 through 299. Each later block contains
  its starting state followed by 257 updates around binary carries.
- `sobol_{raw,zero,forty_two}_words.csv` gives the first 64 points in all
  40 dimensions, with no permutation or with scramble seed 0 or 42.
  The two seeded cases use the fixed integer hash and output-prefix
  convention of [CORE-NUMERICS-18](../../../../docs/decisions/financial/core-numerics/sobol-sequences.md).
  Both scalar and eight-lane permutations must match the exact words.
- `sobol_{raw,zero,forty_two}_normals.csv` contains Python
  `statistics.NormalDist.inv_cdf` evaluated at the exact interior midpoint
  for each word. Absolute tolerance of `1e-13` allows for binary64 rounding
  by independent quantile algorithms. Batched and consecutive production
  calls must still agree exactly.
- `sobol_first_midpoints.csv` records the 16 initial unscrambled midpoints
  for all dimensions. The standalone inverse CDF and Sobol fill must each
  match the independent normal controls and agree exactly with one another.

Run `mise run rust-test-filter -- finstack-quant-core sobol::tests`.
Recheck the complete direction table against the published subset whenever
the table changes. Keep all reference calculations outside test execution.
