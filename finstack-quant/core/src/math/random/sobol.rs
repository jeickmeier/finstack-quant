//! Finite 32-bit Sobol points in natural binary index order using Joe–Kuo directions.
//!
//! An optional seeded prefix hash permutes each coordinate's binary digits.
//! This permutation preserves dyadic box structure. Its seed law and replicate
//! uncertainty are considerations for the estimator using the sequence.
//!
//! # References
//!
//! - Joe, S., & Kuo, F. Y. (2008). "Constructing Sobol Sequences with Better
//!   Two-Dimensional Projections." SIAM J. Sci. Comput., 30(5), 2635-2654. `docs/REFERENCES.md#joe-kuo-2008-sobol`
//!
//! - Sobol, I.M. (1967). "Distribution of points in a cube and approximate
//!   evaluation of integrals." USSR Comp. Math. and Math. Physics, 7(4), 86-112. `docs/REFERENCES.md#sobol-1967`
//!
//! - Owen, A. B. (1995). "Randomly Permuted (t,m,s)-Nets and (t,s)-Sequences."
//!   Monte Carlo and Quasi-Monte Carlo Methods in Scientific Computing, 299-317. `docs/REFERENCES.md#owen-1995-scrambling`
//!
//! - Owen, A. B. (1997). "Scrambled Net Variance for Integrals of Smooth Functions."
//!   Annals of Statistics, 25(4), 1541-1562. `docs/REFERENCES.md#owen-1995-scrambling`

use crate::math::special_functions::standard_normal_inv_cdf;

/// Maximum supported dimension for this Sobol implementation.
///
/// Higher dimensions require additional direction numbers from Joe & Kuo's tables.
/// See <https://web.maths.unsw.edu.au/~fkuo/sobol/> for tables up to 21201 dimensions.
pub const MAX_SOBOL_DIMENSION: usize = 40;

/// Distinct points in one Sobol period given 32-bit direction numbers.
pub const SOBOL_PERIOD: u64 = 1 << 32;

/// Exact reciprocal of `SOBOL_PERIOD` (`2^-32`), bit-identical to `/ SOBOL_PERIOD as f64`.
const INV_SOBOL_PERIOD: f64 = 1.0 / (SOBOL_PERIOD as f64);

/// Combine two values into a deterministic hash.
///
/// Uses a variant of the Boost hash_combine approach with improved mixing.
#[inline]
fn hash_combine(seed: u64, value: u64) -> u32 {
    // Mix the seed and value together
    let mut h = seed;
    h ^= value.wrapping_add(0x9e3779b97f4a7c15); // Golden ratio fractional part for 64-bit
    h = h.wrapping_mul(0xbf58476d1ce4e5b9); // Splitmix64 constant
    h ^= h >> 30;
    h = h.wrapping_mul(0x94d049bb133111eb);
    h ^= h >> 31;
    h as u32
}

#[inline]
fn flip_bit_mask(hash_input: u32) -> u32 {
    let mixed = hash_input
        .wrapping_mul(0x9e3779b9) // Golden ratio fractional part
        .wrapping_add(0x6a09e667); // SHA-256 initial hash value H0
    let mixed = mixed ^ (mixed >> 16);
    let mixed = mixed.wrapping_mul(0x85ebca6b); // MurmurHash3 constant
    let mixed = mixed ^ (mixed >> 13);
    mixed & 1
}

/// Precomputed Joe-Kuo direction numbers and transposed carry prefix-XORs for dimensions 1..=40.
const SOBOL_TABLES: (
    [[u32; 32]; MAX_SOBOL_DIMENSION],
    [[u32; MAX_SOBOL_DIMENSION]; 32],
) = build_sobol_tables();

const PREFIX_XOR: &[[u32; MAX_SOBOL_DIMENSION]; 32] = &SOBOL_TABLES.1;

/// Low-discrepancy vector sequence with up to 40 dimensions and 2^32 points per run.
/// The cursor selects the next point. Cloning copies that position and all digit permutations.
#[derive(Clone, Debug)]
pub struct SobolRng {
    index: u64,
    dimension: usize,
    /// Transposed per-bit scramble seeds for bits 8..32 (`seeds[bit - 8][d]`), empty if unscrambled.
    bit_seeds_low: Vec<[u32; MAX_SOBOL_DIMENSION]>,
    /// Precomputed 8-bit MSB scrambling lookup table per dimension (`msb8_lut[d][top8]`).
    msb8_lut: Vec<[u8; 256]>,
    state: [u32; MAX_SOBOL_DIMENSION],
}

impl SobolRng {
    /// Construct a generator at point zero.
    ///
    /// # Arguments
    ///
    /// * `dimension` - Number of coordinates per point, from 1 through 40.
    /// * `scramble_seed` - Optional seed for the prefix hash digit permutation.
    ///   `None` preserves the raw Sobol directions. Every `Some` value selects a permutation.
    pub fn new(dimension: usize, scramble_seed: Option<u64>) -> crate::Result<Self> {
        if !(1..=MAX_SOBOL_DIMENSION).contains(&dimension) {
            return Err(crate::Error::Validation(format!(
                "Sobol dimension must be 1-{MAX_SOBOL_DIMENSION}, got {dimension}"
            )));
        }
        let mut bit_seeds_low = Vec::new();
        let mut msb8_lut = Vec::new();
        if let Some(seed) = scramble_seed {
            bit_seeds_low
                .try_reserve_exact(24)
                .map_err(|e| crate::Error::Internal(format!("Sobol digit seed allocation: {e}")))?;
            bit_seeds_low.resize(24, [0u32; MAX_SOBOL_DIMENSION]);
            msb8_lut
                .try_reserve_exact(dimension)
                .map_err(|e| crate::Error::Internal(format!("Sobol LUT allocation: {e}")))?;
            msb8_lut.resize(dimension, [0u8; 256]);
            for (d, lut) in msb8_lut.iter_mut().enumerate() {
                let base = hash_combine(seed, d as u64);
                let top_seeds: [u32; 8] =
                    std::array::from_fn(|bit| hash_combine(u64::from(base), bit as u64));
                for (bit_offset, row) in bit_seeds_low.iter_mut().enumerate() {
                    row[d] = hash_combine(u64::from(base), (bit_offset + 8) as u64);
                }
                for (prefix, slot) in lut.iter_mut().enumerate() {
                    let mut s = prefix as u32;
                    // Bit 0: higher_bits == 0
                    s ^= flip_bit_mask(top_seeds[0]) << 7;
                    for (bit, &bit_seed) in top_seeds.iter().enumerate().skip(1) {
                        let shift = 7 - bit;
                        let higher = s >> (shift + 1);
                        s ^= flip_bit_mask(higher ^ bit_seed) << shift;
                    }
                    *slot = s as u8;
                }
            }
        }
        Ok(Self {
            index: 0,
            dimension,
            bit_seeds_low,
            msb8_lut,
            state: [0; MAX_SOBOL_DIMENSION],
        })
    }

    /// Apply the seeded prefix hash from bit 8 down to 0 after applying the MSB-8 LUT.
    #[inline]
    fn permute_scalar(&self, value: u32, d: usize) -> u32 {
        let mut scrambled =
            (u32::from(self.msb8_lut[d][(value >> 24) as usize]) << 24) | (value & 0x00ff_ffff);
        for (idx, seeds_row) in self.bit_seeds_low.iter().enumerate() {
            let bit_pos = 23 - idx;
            let higher = scrambled >> (bit_pos + 1);
            scrambled ^= flip_bit_mask(higher ^ seeds_row[d]) << bit_pos;
        }
        scrambled
    }

    /// Vectorization-friendly 8-lane digit permutation across dimensions `d0..d0+8`.
    #[inline]
    fn permute_chunk8(&self, vals: [u32; 8], d0: usize) -> [u32; 8] {
        let mut s = [0u32; 8];
        for lane in 0..8 {
            let v = vals[lane];
            s[lane] =
                (u32::from(self.msb8_lut[d0 + lane][(v >> 24) as usize]) << 24) | (v & 0x00ff_ffff);
        }
        for (idx, seeds_row) in self.bit_seeds_low.iter().enumerate() {
            let bit_pos = 23 - idx;
            let shift_hi = bit_pos + 1;
            let sr = &seeds_row[d0..d0 + 8];
            for lane in 0..8 {
                let higher = s[lane] >> shift_hi;
                s[lane] ^= flip_bit_mask(higher ^ sr[lane]) << bit_pos;
            }
        }
        s
    }

    #[inline]
    fn advance_state(state: &mut [u32; MAX_SOBOL_DIMENSION], dim: usize, next: u64) {
        if next == SOBOL_PERIOD {
            state[..dim].fill(0);
        } else {
            let carry = next.trailing_zeros() as usize;
            let px = &PREFIX_XOR[carry][..dim];
            for (slot, &delta) in state[..dim].iter_mut().zip(px) {
                *slot ^= delta;
            }
        }
    }

    fn target_index(&self, count: u64) -> crate::Result<u64> {
        if count > SOBOL_PERIOD - self.index {
            return Err(crate::Error::Validation(format!(
                "Sobol cursor {} cannot consume {count} points in a period of {SOBOL_PERIOD}",
                self.index
            )));
        }
        Ok(self.index + count)
    }

    /// Emit inverse-normal quantiles of complete consecutive interior-grid points.
    ///
    /// # Arguments
    ///
    /// * `out` - Row-major buffer of standard normal coordinates. Its length
    ///   must be a multiple of the dimension within the remaining period.
    pub fn fill_std_normals(&mut self, out: &mut [f64]) -> crate::Result<()> {
        let dim = self.dimension;
        if !out.len().is_multiple_of(dim) {
            return Err(crate::Error::Validation(format!(
                "Sobol output length {} is not a multiple of dimension {dim}",
                out.len()
            )));
        }
        let count = (out.len() / dim) as u64;
        let target = self.target_index(count)?;
        let mut state = self.state;
        if self.msb8_lut.is_empty() {
            for (index, row) in (self.index..target).zip(out.chunks_exact_mut(dim)) {
                for (slot, &raw) in row.iter_mut().zip(&state[..dim]) {
                    let z = standard_normal_inv_cdf((f64::from(raw) + 0.5) * INV_SOBOL_PERIOD)?;
                    if !z.is_finite() {
                        return Err(crate::Error::Internal("non-finite Sobol transform".into()));
                    }
                    *slot = z;
                }
                Self::advance_state(&mut state, dim, index + 1);
            }
        } else {
            let chunks8 = dim / 8;
            let rem_start = chunks8 * 8;
            for (index, row) in (self.index..target).zip(out.chunks_exact_mut(dim)) {
                for c in 0..chunks8 {
                    let d0 = c * 8;
                    let vals = [
                        state[d0],
                        state[d0 + 1],
                        state[d0 + 2],
                        state[d0 + 3],
                        state[d0 + 4],
                        state[d0 + 5],
                        state[d0 + 6],
                        state[d0 + 7],
                    ];
                    let scrambled = self.permute_chunk8(vals, d0);
                    let dst = &mut row[d0..d0 + 8];
                    for lane in 0..8 {
                        let z = standard_normal_inv_cdf(
                            (f64::from(scrambled[lane]) + 0.5) * INV_SOBOL_PERIOD,
                        )?;
                        if !z.is_finite() {
                            return Err(crate::Error::Internal(
                                "non-finite Sobol transform".into(),
                            ));
                        }
                        dst[lane] = z;
                    }
                }
                for (offset, slot) in row[rem_start..].iter_mut().enumerate() {
                    let d = rem_start + offset;
                    let k = self.permute_scalar(state[d], d);
                    let z = standard_normal_inv_cdf((f64::from(k) + 0.5) * INV_SOBOL_PERIOD)?;
                    if !z.is_finite() {
                        return Err(crate::Error::Internal("non-finite Sobol transform".into()));
                    }
                    *slot = z;
                }
                Self::advance_state(&mut state, dim, index + 1);
            }
        }
        self.index = target;
        self.state = state;
        Ok(())
    }
}

/// Build compile-time direction numbers and transposed carry prefix-XORs from Joe & Kuo (2008).
const fn build_sobol_tables() -> (
    [[u32; 32]; MAX_SOBOL_DIMENSION],
    [[u32; MAX_SOBOL_DIMENSION]; 32],
) {
    let mut dirs = [[0u32; 32]; MAX_SOBOL_DIMENSION];
    let mut i = 0;
    while i < 32 {
        dirs[0][i] = 1u32 << (31 - i);
        i += 1;
    }

    // Direction numbers from Joe & Kuo (2008) "new-joe-kuo-6.21201" for dimensions 2-40.
    let joe_kuo_data: &[(usize, u32, &[u32])] = &[
        (1, 0, &[1]),
        (2, 1, &[1, 3]),
        (3, 1, &[1, 3, 1]),
        (3, 2, &[1, 1, 1]),
        (4, 1, &[1, 1, 3, 3]),
        (4, 4, &[1, 3, 5, 13]),
        (5, 2, &[1, 1, 5, 5, 17]),
        (5, 4, &[1, 1, 5, 5, 5]),
        (5, 7, &[1, 1, 7, 11, 19]),
        (5, 11, &[1, 1, 5, 1, 1]),
        (5, 13, &[1, 1, 1, 3, 11]),
        (5, 14, &[1, 3, 5, 5, 31]),
        (6, 1, &[1, 3, 3, 9, 7, 49]),
        (6, 13, &[1, 1, 1, 15, 21, 21]),
        (6, 16, &[1, 3, 1, 13, 27, 49]),
        (6, 19, &[1, 1, 1, 15, 7, 5]),
        (6, 22, &[1, 3, 1, 15, 13, 25]),
        (6, 25, &[1, 1, 5, 5, 19, 61]),
        (7, 1, &[1, 3, 7, 11, 23, 15, 103]),
        (7, 4, &[1, 3, 7, 13, 13, 15, 69]),
        (7, 7, &[1, 1, 3, 13, 7, 35, 63]),
        (7, 8, &[1, 3, 5, 9, 1, 25, 53]),
        (7, 14, &[1, 3, 1, 13, 9, 35, 107]),
        (7, 19, &[1, 3, 1, 5, 27, 61, 31]),
        (7, 21, &[1, 1, 5, 11, 19, 41, 61]),
        (7, 28, &[1, 3, 5, 3, 3, 13, 69]),
        (7, 31, &[1, 1, 7, 13, 1, 19, 1]),
        (7, 32, &[1, 3, 7, 5, 13, 19, 59]),
        (7, 37, &[1, 1, 3, 9, 25, 29, 41]),
        (7, 41, &[1, 3, 5, 13, 23, 1, 55]),
        (7, 42, &[1, 3, 7, 3, 13, 59, 17]),
        (7, 50, &[1, 3, 1, 3, 5, 53, 69]),
        (7, 55, &[1, 1, 5, 5, 23, 33, 13]),
        (7, 56, &[1, 1, 7, 7, 1, 61, 123]),
        (7, 59, &[1, 1, 7, 9, 13, 61, 49]),
        (7, 62, &[1, 3, 3, 5, 3, 55, 33]),
        (8, 14, &[1, 3, 1, 15, 31, 13, 49, 245]),
        (8, 21, &[1, 3, 5, 15, 31, 59, 63, 97]),
        (8, 22, &[1, 3, 1, 11, 11, 11, 77, 249]),
    ];

    let mut d = 1;
    while d < MAX_SOBOL_DIMENSION {
        let (s, a, initial_m) = joe_kuo_data[d - 1];
        let mut bit = 0;
        while bit < initial_m.len() {
            dirs[d][bit] = initial_m[bit] << (31 - bit);
            bit += 1;
        }
        let mut idx = s;
        while idx < 32 {
            let mut v = dirs[d][idx - s] >> s;
            let mut k = 1;
            while k < s {
                let coeff = (a >> (s - 1 - k)) & 1;
                if coeff == 1 {
                    v ^= dirs[d][idx - k];
                }
                k += 1;
            }
            v ^= dirs[d][idx - s];
            dirs[d][idx] = v;
            idx += 1;
        }
        d += 1;
    }

    let mut prefix = [[0u32; MAX_SOBOL_DIMENSION]; 32];
    let mut dim = 0;
    while dim < MAX_SOBOL_DIMENSION {
        let mut acc = 0u32;
        let mut bit = 0;
        while bit < 32 {
            acc ^= dirs[dim][bit];
            prefix[bit][dim] = acc;
            bit += 1;
        }
        dim += 1;
    }

    (dirs, prefix)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fixed numeric controls expanded offline from the published direction
    // table. See tests/data/README_sobol.md for conventions and provenance.
    fn rows<T: std::str::FromStr + std::fmt::Debug, const N: usize>(
        csv: &str,
    ) -> impl Iterator<Item = [T; N]>
    where
        T::Err: std::fmt::Debug,
    {
        csv.lines().map(|row| {
            row.split(',')
                .map(|field| field.parse::<T>().expect("fixture field"))
                .collect::<Vec<_>>()
                .try_into()
                .expect("fixture column count")
        })
    }

    fn point<const N: usize>(rng: &mut SobolRng) -> [f64; N] {
        assert_eq!(rng.dimension, N);
        let mut out = [0.0; N];
        rng.fill_std_normals(&mut out).expect("one complete point");
        out
    }

    // Independent normal quantiles use Python NormalDist. Allow for the
    // different inverse-erfc algorithms, including the outer midpoints.
    fn assert_normals(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        for (coordinate, (value, target)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (value - target).abs() < 1e-13,
                "coordinate {coordinate}: {value} vs {target}"
            );
        }
    }

    #[test]
    fn constructor_rejects_invalid_dimension() {
        assert!(SobolRng::new(0, None).is_err());
        assert!(SobolRng::new(41, None).is_err());
    }

    #[test]
    fn test_sobol_basic() {
        let mut rng = SobolRng::new(2, None).unwrap();
        assert_normals(&point::<2>(&mut rng), &[-6.337_957_754_553_789_5; 2]);
        assert_normals(&point::<2>(&mut rng), &[2.9180993729166224e-10; 2]);
    }

    #[test]
    fn test_sobol_range() {
        let mut rng = SobolRng::new(3, None).unwrap();
        for _ in 0..100 {
            for value in point::<3>(&mut rng) {
                assert!((-6.337_957_754_553_8..=6.337_957_754_553_8).contains(&value));
            }
        }
    }

    #[test]
    fn batched_fill_matches_consecutive_points() {
        let mut rng = SobolRng::new(2, Some(123)).unwrap();
        let mut consecutive = rng.clone();
        let mut batch = [0.0; 4];
        rng.fill_std_normals(&mut batch).unwrap();
        assert_normals(
            &batch,
            &[
                1.065_351_650_820_812_7,
                1.368_300_582_631_694_3,
                -0.731_170_198_254_955_6,
                -0.246_914_275_803_598_26,
            ],
        );
        assert_eq!(point::<2>(&mut consecutive), batch[..2]);
        assert_eq!(point::<2>(&mut consecutive), batch[2..]);
    }

    const RAW_WORDS: &str = include_str!("../../../tests/data/sobol_raw_words.csv");
    const RAW_NORMALS: &str = include_str!("../../../tests/data/sobol_raw_normals.csv");

    #[test]
    fn full_width_normals_and_digit_permutations_match_independent_points() {
        assert_eq!(RAW_WORDS.lines().count(), 64);
        for (seed, words, expected) in [
            (None, RAW_WORDS, RAW_NORMALS),
            (
                Some(0),
                include_str!("../../../tests/data/sobol_zero_words.csv"),
                include_str!("../../../tests/data/sobol_zero_normals.csv"),
            ),
            (
                Some(42),
                include_str!("../../../tests/data/sobol_forty_two_words.csv"),
                include_str!("../../../tests/data/sobol_forty_two_normals.csv"),
            ),
        ] {
            assert_eq!(words.lines().count(), 64);
            assert_eq!(expected.lines().count(), 64);
            let mut rng = SobolRng::new(40, seed).unwrap();
            let mut batch = rng.clone();
            let mut all = [0.0; 2560];
            batch.fill_std_normals(&mut all).unwrap();
            for (((raw, permuted), normal), batched) in rows::<u32, 40>(RAW_WORDS)
                .zip(rows::<u32, 40>(words))
                .zip(rows::<f64, 40>(expected))
                .zip(all.as_chunks::<40>().0)
            {
                assert_eq!(rng.state, raw);
                if seed.is_some() {
                    for (d, word) in raw.into_iter().enumerate() {
                        assert_eq!(rng.permute_scalar(word, d), permuted[d]);
                    }
                    for offset in [0, 8, 16, 24, 32] {
                        let input = raw[offset..][..8].try_into().unwrap();
                        assert_eq!(rng.permute_chunk8(input, offset), permuted[offset..][..8]);
                    }
                }
                let actual = point::<40>(&mut rng);
                assert_normals(&actual, &normal);
                assert_eq!(&actual, batched);
            }
            assert_eq!(rng.index, 64);
            assert_eq!(rng.index, batch.index);
            assert_eq!(rng.state, batch.state);
        }
    }

    #[test]
    fn low_digits_are_permuted_as_in_the_reference_hash() {
        // The first 64 points leave the low 24 digits of every raw word zero.
        // Python prefix hash, seed 42, dimensions 8 to 15.
        let rng = SobolRng::new(16, Some(42)).unwrap();
        let raw = std::array::from_fn(|lane| 0x1234_5678 + 0x0101_0101 * lane as u32);
        let expected = [
            0x7ee1_6d27,
            0x0fcc_1f9c,
            0xbe14_09ff,
            0x7c6e_c56a,
            0xf408_af2c,
            0x14a7_cb15,
            0xac34_728c,
            0x188d_d8f8,
        ];
        assert_eq!(rng.permute_chunk8(raw, 8), expected);
        for (lane, (word, permuted)) in raw.into_iter().zip(expected).enumerate() {
            assert_eq!(rng.permute_scalar(word, 8 + lane), permuted);
        }
    }

    #[test]
    fn zero_seed_matches_prefix_hash_reference_words() {
        let mut rng = SobolRng::new(2, Some(0)).unwrap();
        assert_eq!(rng.permute_scalar(0, 0), 0x992bca72);
        assert_eq!(rng.permute_scalar(0, 1), 0x7652bbf5);
        assert_eq!(rng.permute_scalar(0x8000_0000, 0), 0x32c6c857);
        assert_eq!(rng.permute_scalar(0x8000_0000, 1), 0xa114a27a);
        let mut out = [0.0; 4];
        rng.fill_std_normals(&mut out).unwrap();
        assert_normals(
            &out,
            &[
                0.249_012_502_285_630_02,
                -0.094_892_960_666_705_74,
                -0.847_545_094_575_412_9,
                0.329_791_143_924_798_2,
            ],
        );
    }

    #[test]
    fn prefix_hash_changes_points() {
        let mut rng = SobolRng::new(2, Some(12345)).unwrap();
        assert_normals(
            &point::<2>(&mut rng),
            &[-0.142_593_304_131_691_05, -0.592_337_501_546_819_5],
        );
    }

    #[test]
    fn test_scrambled_sobol_is_deterministic_for_same_seed() {
        let mut first = SobolRng::new(3, Some(12345)).unwrap();
        let mut second = SobolRng::new(3, Some(12345)).unwrap();
        let mut other = SobolRng::new(3, Some(54321)).unwrap();
        for _ in 0..32 {
            let actual = point::<3>(&mut first);
            assert_eq!(actual, point::<3>(&mut second));
            assert_ne!(actual, point::<3>(&mut other));
        }
    }

    #[test]
    fn test_fill_std_normals() {
        let mut rng = SobolRng::new(1, None).unwrap();
        let mut normals = [0.0; 100];
        rng.fill_std_normals(&mut normals).unwrap();
        assert!(normals.iter().all(|n| n.is_finite()));
        let mean = crate::math::stats::mean(&normals).unwrap().unwrap();
        assert!((mean - (-0.094_751_917_271_548_83)).abs() < 1e-13);
    }

    #[test]
    fn first_normal_is_the_quantile_of_the_first_midpoint() {
        let mut rng = SobolRng::new(1, None).unwrap();
        assert_normals(&point::<1>(&mut rng), &[-6.337_957_754_553_789_5]);
    }

    #[test]
    fn invalid_fill_leaves_cursor_cache_and_output_unmodified() {
        let mut rng = SobolRng::new(2, Some(9)).unwrap();
        point::<2>(&mut rng);
        let previous = rng.clone();
        let mut out = [123.0; 3];
        let error = rng.fill_std_normals(&mut out).expect_err("partial point");
        assert!(matches!(error, crate::Error::Validation(_)));
        assert_eq!(rng.index, previous.index);
        assert_eq!(rng.state, previous.state);
        assert_eq!(out, [123.0; 3]);
    }

    #[test]
    fn incremental_state_matches_from_scratch_definition() {
        let mut rng = SobolRng::new(8, None).unwrap();
        let start = include_str!("../../../tests/data/sobol_states_0.csv");
        assert_eq!(start.lines().count(), 300);
        for row in rows::<u32, 9>(start) {
            assert_eq!(rng.index, u64::from(row[0]));
            assert_eq!(rng.state[..8], row[1..]);
            point::<8>(&mut rng);
        }
        // Exercise the production carry update directly on fixed raw inputs
        // around large binary carries, including the most significant bit.
        for csv in [
            include_str!("../../../tests/data/sobol_states_5112.csv"),
            include_str!("../../../tests/data/sobol_states_105112.csv"),
            include_str!("../../../tests/data/sobol_states_2147483645.csv"),
        ] {
            assert_eq!(csv.lines().count(), 258);
            let mut controls = rows::<u32, 9>(csv);
            let mut state = [0; MAX_SOBOL_DIMENSION];
            state[..8].copy_from_slice(&controls.next().unwrap()[1..]);
            for row in controls {
                SobolRng::advance_state(&mut state, 8, u64::from(row[0]));
                assert_eq!(state[..8], row[1..]);
            }
        }
    }

    #[test]
    fn partial_points_and_exhausted_requests_preserve_state_and_output() {
        // The last valid two-dimensional point from the Joe–Kuo table,
        // with the constructor's normal seed-zero digit permutation.
        let mut state = [0; MAX_SOBOL_DIMENSION];
        state[..2].copy_from_slice(&[0xffff_ffff, 1]);
        let mut rng = SobolRng {
            index: 4_294_967_295,
            state,
            ..SobolRng::new(2, Some(0)).unwrap()
        };
        let mut out = [123.0; 4];
        assert!(rng.fill_std_normals(&mut out).is_err());
        assert!(rng.fill_std_normals(&mut out[..3]).is_err());
        assert_eq!(out, [123.0; 4]);
        assert_eq!(rng.index, 4_294_967_295);
        assert_eq!(rng.state, state);
        rng.fill_std_normals(&mut out[..2]).unwrap();
        assert_normals(
            &out[..2],
            &[-0.496_573_119_983_213_9, -0.094_892_961_252_959_2],
        );
        assert_eq!(rng.index, SOBOL_PERIOD);
        assert_eq!(rng.state, [0; MAX_SOBOL_DIMENSION]);
        rng.fill_std_normals(&mut []).unwrap();
        assert!(rng.fill_std_normals(&mut out[..2]).is_err());
    }

    mod joe_kuo {
        use super::*;

        #[test]
        fn sobol_direction_numbers_match_joe_kuo_table() {
            let joe_kuo = include_str!("../../../tests/data/sobol_joe_kuo_d2_40.txt");
            let mut parsed_rows = 0usize;
            for line in joe_kuo.lines().skip(1) {
                let mut fields = line.split_whitespace();
                let d: usize = fields.next().expect("d").parse().expect("d usize");
                let s: usize = fields.next().expect("s").parse().expect("s usize");
                let _a: u32 = fields.next().expect("a").parse().expect("a u32");
                let m_i: Vec<u32> = fields.map(|v| v.parse().expect("m_i u32")).collect();
                assert_eq!(m_i.len(), s, "dim {d} must list s={s} m_i values");
                assert_eq!(d, parsed_rows + 2);
                for (bit, &m) in m_i.iter().enumerate() {
                    assert_eq!(
                        SOBOL_TABLES.0[d - 1][bit],
                        m << (31 - bit),
                        "dim {d} initial direction {bit}"
                    );
                }
                parsed_rows += 1;
            }
            assert_eq!(parsed_rows, 39);

            let directions =
                rows::<u32, 32>(include_str!("../../../tests/data/sobol_directions.csv"))
                    .collect::<Vec<_>>();
            let prefix = rows::<u32, 40>(include_str!("../../../tests/data/sobol_prefix.csv"))
                .collect::<Vec<_>>();
            assert_eq!(SOBOL_TABLES.0.as_slice(), directions);
            assert_eq!(PREFIX_XOR.as_slice(), prefix);
        }

        #[test]
        fn sobol_first_16_points_match_reference() {
            let mut rng = SobolRng::new(40, None).unwrap();
            let midpoints = include_str!("../../../tests/data/sobol_first_midpoints.csv");
            assert_eq!(midpoints.lines().count(), 16);
            for (inputs, expected) in rows::<f64, 40>(midpoints).zip(rows::<f64, 40>(RAW_NORMALS)) {
                let actual = point::<40>(&mut rng);
                assert_normals(&actual, &expected);
                // Separate bit-exact parity with the public inverse CDF,
                // evaluated at fixed, independently prepared midpoints.
                let standalone = inputs.map(|u| standard_normal_inv_cdf(u).unwrap());
                assert_normals(&standalone, &expected);
                assert_eq!(actual, standalone);
            }
        }
    }
}
