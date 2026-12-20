# Risk comparison controls, version 1

The [fixed corpus](risk_comparisons.json) exercises the assertion policy in
[Stage 2](../../../../docs/plans/todo/DETERMINISTIC-MATH-AND-ROLLING-RISK-ACCURACY-V2.md).
All 114 cases apply to Rust, Python and WASM. Exactly 50 pass. Each case pairs
two binary64 words in the same units. These synthetic controls have no market
dates or cash conventions. Their SHA-256 is
`5da6ad9dcd0afd58637be527c5e067f70592ce0bdd658c5e30b8b56684a798db`.

The words are lowercase hexadecimal, most significant digit first. The three
threshold words are the nearest binary64 values to 1e-12, 0.01 and 1e16.
The magnitude of the **expected** word selects the regime. The limits within
the regime are exact decimals.

* `standard` requires identical zero, infinity and subnormal words, or two NaNs.
  Normal targets require a normal actual value of the same sign. Below the
  smallest threshold or above the largest, the relative error must be strictly
  below 4e-15. Otherwise the absolute error must be strictly below 3e-14 when
  below the middle threshold and strictly below 1e-12 elsewhere.
* `w3_tiny` additionally requires absolute error at most 2e-32 for the protected
  daily Sharpe check. The two tiny targets exercise each limit independently.

The decisions were prepared offline with CPython 3.14.9. Each finite word was
decoded exactly with `Fraction.from_float` and the tolerances were written as
integer fractions. A second arithmetic check used `Decimal.from_float` at
2,400 digits, enough to keep the finite binary64 differences and decimal
products exact. No financial implementation supplied any expected decision.

The cases include both signs, binade and class transitions, the predecessor,
equality and successor at all three thresholds, and nearby pairs straddling
the acceptance boundary. At the minimum normal, an 18-step change is inside
the relative bound and 19 steps is outside. At 2e16 the exact relative limit
is 80, or 20 steps, so equality fails. Nonzero decimal absolute tolerances
with a factor of five in the reduced denominator cannot equal a difference of
binary64 words. The companion Rust assertions use dyadic limits to test strict
and inclusive equality directly. Absent values are rejected before comparison.
