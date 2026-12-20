# Effective-rate reference words, v1

These 284 primitive cases have no dates. Both native and wasm32 Rust use
[the same reader](effective_rates.rs) and check the versioned Core content
hashes of [the input and target words](effective_rates.csv) and [the archived
enclosures](effective_rates.bounds.csv). The first data row has index 1.
The unique case identity is the operation and the two input words, in order.

All words are big-endian hexadecimal IEEE binary64. Rates are decimal.
For `periodic`, the input is annual-effective cash strictly above −1 and the
exponent is the reciprocal of the exact frequency. For `compound`, the input is
an observation return at least −1 and the exponent is the exact frequency.
The frequency is finite and positive, in observations per year. The result
rounds once to nearest-even, with zero tolerance. The three exceptional tags
denote validation, overflow (`range`), and nonzero loss or positive growth
lost to −1 (`collapse`). Exact terminal loss in the forward direction and zero
of either sign are identities after validation. No host result generated a
reference.

## Independent worksheet

Prepared offline using CPython 3.14.9, libmpdec 4.0.0, and Fraction.
The test does no conversion arithmetic. The method column identifies the
certificate used per row.

1. Decode each binary64 input exactly. Validate the rate before the factor.
   Record invalid arguments and exact identities directly. Add one at 1,200
   decimal digits and check exact equality with the rational sum.
2. Evaluate the natural logarithm of that exact base with correctly rounded
   Decimal `ln`. Take its predecessor and successor. Multiply or divide by
   the exact positive factor using downward rounding on the lower endpoint
   and upward rounding on the upper. An interval wholly above 1,000 implies
   overflow. An interval wholly below −100 implies rounded total loss.
3. Otherwise use the predecessor of the correctly rounded Decimal `exp` of
   the lower endpoint and the successor for the upper endpoint. Subtract
   one outward. Require both endpoints to round to the same binary64 word,
   including sign. Retry at 110, 380, 760, then 1,200 digits in order.
   Exactly 110, 58 and 20 cases closed at the first three precisions.
   Nine additional cases closed by the exponential range cutoffs at 110.
4. For integer exponents through 4,096, check the exact rational power minus
   one lies in the interval. For inverse conversions with integral frequency
   through 365, check both endpoints by raising their growth factors to that
   frequency in rational arithmetic. These checks apply before compression
   to all evaluated result intervals. For an exact tie, verify rational
   equality with the midpoint of adjacent words and select the even word.
   All five ties closed by this method at the first precision.
5. Compress each certified interval outwards to integer endpoints multiplied
   by `2^shift`. Require each compressed endpoint to round to the same word
   as the original pair. The `tie` records are exact singletons. Identities,
   invalid inputs and the two exponential cutoffs use their stated proof
   directly. No numeric fields are needed for these methods.

The S1–S7 half-subnormal cuts have an additional sign check. At each signed
cut the linear term of the integer growth power equals the annual input.
Strict convexity places the power above that tangent for either sign. Thus
the root is strictly below the signed cut. This also distinguishes the
positive half-unit underflow from the negative result that rounds to one
negative subnormal. The ties at input 2⁻⁵² round down to 2⁻⁵¹. At input
99,999,999 the square of the growth factor minus one is 9,999,999,999,999,999
and rounds up to 10,000,000,000,000,000. The remaining tie is −1 + 2⁻⁵⁴.

## Resolver bounds

The estimate only chooses a first candidate. At most three adjacent cuts
and 63 bisections cover the complete sign-specific word range. Dyadic growth
factors have at most 1,076 odd-significand bits and absolute exponent at most
1,075, including virtual endpoint midpoints. Up through degree 252 the exact
power and alignment are bounded by 271,152 and 271,975 bits, respectively.

For larger or fractional factors, the fixed-point series uses precisions
128 through 8,192 bits by doubling. With precision P, one series has
j = ceil(P/3) terms. The scaled truncation error is less than 5j + 1 units
as detailed in the implementation. A range-reduced logarithm has width at
most (1 + |k|) × (5j + 1) × 2⁻ᴾ where k is its binary exponent. Exact
multiplication by the fixed integer numerator and denominator preserves
convergence. Unequal logarithms therefore separate as P grows. Equality is
checked algebraically at the first overlap, with root trials bounded by the
input bit lengths. For each cut there are at most seven rounds of three
series of at most 2,731 terms. The largest recurrence numerator fits in
8,192 + 2 × 1,077 bits. No large factor is turned into a shift or exponent
in that recurrence.

The precision ceiling is a deterministic fail-closed work bound. Convergence
alone does not prove a universal 8,192-bit separation bound for all unequal
binary64 power pairs. A budget failure is a distinct computation error and
cannot satisfy any success, range or collapse reference in this set.
