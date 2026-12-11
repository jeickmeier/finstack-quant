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

#[cfg(test)]
const DIRECTION_NUMBERS: &[[u32; 32]; MAX_SOBOL_DIMENSION] = &SOBOL_TABLES.0;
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

    #[cfg(test)]
    fn fill(
        &mut self,
        out: &mut [f64],
        mut transform: impl FnMut(f64) -> crate::Result<f64>,
    ) -> crate::Result<()> {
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
        let scrambled = !self.msb8_lut.is_empty();
        for (index, row) in (self.index..target).zip(out.chunks_exact_mut(dim)) {
            for (d, slot) in row.iter_mut().enumerate() {
                let k = if scrambled {
                    self.permute_scalar(state[d], d)
                } else {
                    state[d]
                };
                *slot = transform((f64::from(k) + 0.5) * INV_SOBOL_PERIOD)?;
            }
            Self::advance_state(&mut state, dim, index + 1);
        }
        self.index = target;
        self.state = state;
        Ok(())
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

    /// Raw Sobol integer for dimension `d` at an arbitrary sequence index.
    ///
    /// The reference (from-scratch) definition: XOR of the direction numbers
    /// selected by the set bits of `index`. Pins the incremental cache to
    /// this definition.
    fn value_at(index: u64, d: usize) -> u32 {
        let mut value = 0u32;
        let mut index = index;
        let mut bit = 0;
        while index > 0 {
            if (index & 1) == 1 {
                value ^= DIRECTION_NUMBERS[d][bit];
            }
            index >>= 1;
            bit += 1;
        }
        value
    }

    /// Move the cursor to `index`, rebuilding the cached state from scratch.
    fn jump(rng: &mut SobolRng, index: u64) {
        let dim = rng.dimension;
        for (d, slot) in rng.state[..dim].iter_mut().enumerate() {
            *slot = if index == SOBOL_PERIOD {
                0
            } else {
                value_at(index, d)
            };
        }
        rng.index = index;
    }

    /// Next Sobol point on the interior uniform grid, as an owned vector.
    fn point(sobol: &mut SobolRng) -> Vec<f64> {
        let mut out = vec![0.0; sobol.dimension];
        sobol.fill(&mut out, Ok).unwrap();
        out
    }

    #[test]
    fn constructor_rejects_invalid_dimension() {
        assert!(SobolRng::new(0, None).is_err());
        assert!(SobolRng::new(MAX_SOBOL_DIMENSION + 1, None).is_err());
    }

    #[test]
    fn test_sobol_basic() {
        let mut sobol = SobolRng::new(2, None).expect("valid dimension");

        // First few points should be deterministic
        let p1 = point(&mut sobol);
        assert_eq!(p1.len(), 2);

        let p2 = point(&mut sobol);
        assert_eq!(p2.len(), 2);

        // Points should be different
        assert_ne!(p1[0], p2[0]);
    }

    #[test]
    fn test_sobol_range() {
        let mut sobol = SobolRng::new(3, None).expect("valid dimension");

        for _ in 0..100 {
            let point = point(&mut sobol);
            for &val in &point {
                assert!((0.0..1.0).contains(&val));
            }
        }
    }

    #[test]
    fn batched_fill_matches_consecutive_points() {
        let mut sobol_fill = SobolRng::new(2, Some(123)).expect("valid dimension");
        let mut out = vec![0.0; 4];
        sobol_fill.fill(&mut out, Ok).unwrap();

        let mut sobol_points = SobolRng::new(2, Some(123)).expect("valid dimension");
        let p1 = point(&mut sobol_points);
        let p2 = point(&mut sobol_points);

        assert_eq!(out, vec![p1[0], p1[1], p2[0], p2[1]]);
        assert!(out.iter().all(|&u| (0.0..1.0).contains(&u)));
    }

    #[test]
    fn fill_std_normals_matches_inverse_cdf_of_uniform_points() {
        // Ties the live normal path (including its 8-lane scramble) to the
        // scalar uniform path the reference checks validate.
        for seed in [None, Some(0), Some(42)] {
            let mut normals = SobolRng::new(MAX_SOBOL_DIMENSION, seed).unwrap();
            let mut uniforms = SobolRng::new(MAX_SOBOL_DIMENSION, seed).unwrap();
            let mut z = vec![0.0; 64 * MAX_SOBOL_DIMENSION];
            let mut expected = vec![0.0; 64 * MAX_SOBOL_DIMENSION];
            normals.fill_std_normals(&mut z).unwrap();
            uniforms
                .fill(&mut expected, standard_normal_inv_cdf)
                .unwrap();
            for (index, (&actual, &reference)) in z.iter().zip(&expected).enumerate() {
                assert_eq!(
                    actual.to_bits(),
                    reference.to_bits(),
                    "seed {seed:?}, value {index}"
                );
            }
            assert_eq!(normals.index, uniforms.index);
            assert_eq!(normals.state, uniforms.state);
        }
    }

    #[test]
    fn zero_seed_matches_prefix_hash_reference_words() {
        // Integer-only reference applies the two fixed hashes to the running
        // output prefix, then forms the exact midpoint of each scrambled word.
        let mut sobol = SobolRng::new(2, Some(0)).unwrap();
        let mut values = [0.0; 4];
        sobol.fill(&mut values, Ok).unwrap();
        let expected = [
            0x992bca72_u32,
            0x7652bbf5_u32,
            0x32c6c857_u32,
            0xa114a27a_u32,
        ];
        for (value, word) in values.into_iter().zip(expected) {
            assert_eq!(value, (f64::from(word) + 0.5) / SOBOL_PERIOD as f64);
        }
    }

    #[test]
    fn prefix_hash_changes_points() {
        let mut sobol_no_scramble = SobolRng::new(2, None).expect("valid dimension");
        let mut sobol_scrambled = SobolRng::new(2, Some(12345)).expect("valid dimension");

        // Different scrambling should give different sequences
        let p1 = point(&mut sobol_no_scramble);
        let p2 = point(&mut sobol_scrambled);

        assert_ne!(p1[0], p2[0]);
    }

    #[test]
    fn test_scrambled_sobol_is_deterministic_for_same_seed() {
        let mut sobol1 = SobolRng::new(3, Some(12345)).expect("valid dimension");
        let mut sobol2 = SobolRng::new(3, Some(12345)).expect("valid dimension");
        let mut different_seed = SobolRng::new(3, Some(54321)).expect("valid dimension");

        for _ in 0..32 {
            assert_eq!(point(&mut sobol1), point(&mut sobol2));
        }

        assert_ne!(point(&mut sobol1), point(&mut different_seed));
    }

    #[test]
    fn test_fill_std_normals() {
        let mut sobol = SobolRng::new(1, None).expect("valid dimension");
        let mut normals = vec![0.0; 100];
        sobol.fill_std_normals(&mut normals).unwrap();

        // All values should be finite, including the first Sobol point.
        for &n in &normals {
            assert!(n.is_finite(), "Non-finite value: {}", n);
        }

        // Mean should be reasonable (QMC doesn't guarantee mean=0)
        let mean = normals.iter().sum::<f64>() / normals.len() as f64;
        assert!(mean.abs() < 2.0);
    }

    #[test]
    fn first_normal_is_the_quantile_of_the_first_midpoint() {
        let mut sobol = SobolRng::new(1, None).unwrap();
        let mut out = [0.0];
        sobol.fill_std_normals(&mut out).unwrap();
        assert!((out[0] + 6.337957754553789).abs() < 1e-7);
    }

    #[test]
    fn transform_failure_leaves_cursor_and_cache_unmodified() {
        let mut sobol = SobolRng::new(2, Some(9)).unwrap();
        let previous = sobol.clone();
        let mut out = [0.0; 4];
        let calls = std::cell::Cell::new(0);
        let result = sobol.fill(&mut out, |value| {
            calls.set(calls.get() + 1);
            if calls.get() == 3 {
                return Err(crate::Error::Internal("test transform failure".into()));
            }
            Ok(value)
        });
        assert!(result.is_err());
        assert_eq!(sobol.index, previous.index);
        assert_eq!(sobol.state, previous.state);
    }

    #[test]
    fn incremental_state_matches_from_scratch_definition() {
        // The cached per-dimension state must equal the reference definition
        // value_at(index, d) at every step, including after cursor jumps
        // across power-of-two boundaries where many bits flip at once.
        let mut rng = SobolRng::new(8, None).expect("valid dimension");

        let check = |rng: &SobolRng| {
            for d in 0..8 {
                assert_eq!(rng.state[d], value_at(rng.index, d), "dim {d}");
            }
        };

        for _ in 0..300 {
            check(&rng);
            let mut buf = [0.0f64; 8];
            rng.fill_std_normals(&mut buf).unwrap();
        }
        for start in [5_112, 105_112, (1 << 31) - 3] {
            jump(&mut rng, start);
            for _ in 0..257 {
                let mut buf = [0.0f64; 8];
                rng.fill_std_normals(&mut buf).unwrap();
                check(&rng);
            }
        }
    }

    #[test]
    fn partial_points_and_exhausted_requests_preserve_state_and_output() {
        let mut rng = SobolRng::new(2, Some(0)).unwrap();
        let mut raw = SobolRng::new(2, None).unwrap();
        assert_ne!(point(&mut rng), point(&mut raw));
        jump(&mut rng, SOBOL_PERIOD - 1);
        let mut too_many = [123.0; 4];
        assert!(rng.fill_std_normals(&mut too_many).is_err());
        assert!(rng.fill_std_normals(&mut too_many[..3]).is_err());
        assert_eq!(too_many, [123.0; 4]);
        assert_eq!(rng.index, SOBOL_PERIOD - 1);
        rng.fill_std_normals(&mut too_many[..2]).unwrap();
        assert_eq!(rng.index, SOBOL_PERIOD);
        assert!(rng.state.iter().all(|&x| x == 0));
        rng.fill_std_normals(&mut []).unwrap();
        assert!(rng.fill_std_normals(&mut too_many[..2]).is_err());
    }

    mod golden {
        //! Golden test: Sobol direction numbers vs the published Joe & Kuo (2008) table.
        //!
        //! Validates [`SobolRng`] against the official `new-joe-kuo-6.21201`
        //! direction-number table (dimensions 2-40), stored verbatim at
        //! `tests/data/sobol_joe_kuo_d2_40.txt` (provenance in
        //! `tests/data/README_sobol.md`).
        //!
        //! # Encoding mapping (table -> library)
        //!
        //! `build_sobol_tables` uses the same encoding as the Joe & Kuo reference C++
        //! code, so no re-encoding is needed:
        //!
        //! - `s` is the primitive-polynomial degree.
        //! - `a` packs the interior coefficients `a_1..a_{s-1}` of
        //!   `x^s + a_1 x^{s-1} + ... + a_{s-1} x + 1`; bit `s-1-k` of `a` is `a_k`
        //!   (leading `x^s` and trailing `1` are implicit, not stored).
        //! - Direction numbers: `v_i = m_i << (32 - i)` for `i = 1..=s` (1-based),
        //!   then `v_i = v_{i-s} ^ (v_{i-s} >> s) ^ XOR_{k=1..s-1, a_k=1} v_{i-k}`.
        //!
        //! The direction numbers and the carry prefix-XOR table that drives the
        //! incremental generator are compared entry by entry with an independent
        //! expansion of the table file, an exact check of `s`, `a` and every `m_i`.
        //!
        //! # Point construction and ordering
        //!
        //! Point `n` equals the binary-expansion construction
        //! (`x_n = XOR of v_j over set bits j of n`), not the Gray-code order. Both
        //! produce the same point set; Gray-code order is a permutation
        //! (`gray-code point m == direct point gray(m)`). The reference here uses the
        //! direct construction to match the library's order.
        //!
        //! # Dimension indexing
        //!
        //! Library dimension index 0 is the van der Corput / table d=1 dimension
        //! (`v_k = 2^(31-k)`, no table row); library index `i` corresponds to table
        //! dimension `d = i + 1`.
        //!
        //! # Normal mapping
        //!
        //! Without a scramble seed the generator maps integer state `x` to
        //! `(x + 0.5) / 2^32`, exact in f64 (33-bit numerator, power-of-two divisor),
        //! and emits its standard normal quantile, so point comparisons are bit-exact.

        use super::super::{DIRECTION_NUMBERS, MAX_SOBOL_DIMENSION, PREFIX_XOR, SobolRng};
        use crate::math::special_functions::standard_normal_inv_cdf;
        use std::path::Path;

        /// One parsed row of the Joe & Kuo table.
        struct JoeKuoRow {
            d: usize,
            s: usize,
            a: u32,
            m: Vec<u32>,
        }

        /// Parse `tests/data/sobol_joe_kuo_d2_40.txt` (header line + rows d=2..40).
        fn load_joe_kuo_rows() -> Vec<JoeKuoRow> {
            let path =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sobol_joe_kuo_d2_40.txt");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            let mut rows = Vec::new();
            for line in text.lines().skip(1) {
                let fields: Vec<u64> = line
                    .split_whitespace()
                    .map(|t| t.parse().expect("integer field"))
                    .collect();
                if fields.is_empty() {
                    continue;
                }
                let (d, s) = (fields[0] as usize, fields[1] as usize);
                assert_eq!(fields.len(), 3 + s, "row d={d}: expected {s} m-values");
                rows.push(JoeKuoRow {
                    d,
                    s,
                    a: fields[2] as u32,
                    m: fields[3..].iter().map(|&x| x as u32).collect(),
                });
            }
            assert_eq!(rows.len(), 39, "expected rows for d=2..40");
            assert_eq!(rows.first().expect("non-empty").d, 2);
            assert_eq!(rows.last().expect("non-empty").d, 40);
            rows
        }

        /// Standard Joe & Kuo direction-number expansion (independent reimplementation).
        ///
        /// Returns the 32 direction numbers `v_0..v_31` (0-based; `v_k` scales `2^-(k+1)`),
        /// each stored as a 32-bit integer `v * 2^32`.
        fn expand_direction_numbers(s: usize, a: u32, m: &[u32]) -> [u32; 32] {
            let mut v = [0u32; 32];
            for (i, &mi) in m.iter().enumerate().take(s) {
                assert!(mi % 2 == 1 && mi < (1 << (i + 1)), "m_i constraints");
                v[i] = mi << (31 - i);
            }
            for i in s..32 {
                let mut vi = v[i - s] ^ (v[i - s] >> s);
                for k in 1..s {
                    if (a >> (s - 1 - k)) & 1 == 1 {
                        vi ^= v[i - k];
                    }
                }
                v[i] = vi;
            }
            v
        }

        /// Full reference table: index 0 is the van der Corput (d=1) dimension.
        fn reference_direction_numbers() -> Vec<[u32; 32]> {
            let mut all = Vec::with_capacity(MAX_SOBOL_DIMENSION);
            let mut vdc = [0u32; 32];
            for (k, slot) in vdc.iter_mut().enumerate() {
                *slot = 1u32 << (31 - k);
            }
            all.push(vdc);
            for row in load_joe_kuo_rows() {
                assert_eq!(row.d, all.len() + 1, "table rows must be contiguous");
                all.push(expand_direction_numbers(row.s, row.a, &row.m));
            }
            all
        }

        /// Direct (binary-expansion) Sobol integer state for point `n`, dimension `dims`.
        fn reference_point_int(v: &[u32; 32], n: u64) -> u32 {
            let mut x = 0u32;
            let mut n = n;
            let mut bit = 0usize;
            while n > 0 {
                if n & 1 == 1 {
                    x ^= v[bit];
                }
                n >>= 1;
                bit += 1;
            }
            x
        }

        /// Exact u01 value the library maps integer state `x` to (unscrambled).
        fn to_u01(x: u32) -> f64 {
            (f64::from(x) + 0.5) / 4_294_967_296.0
        }

        /// (a) Parameter check: every direction number `v_k` (k=0..31) of every
        /// dimension (1..=40), and every carry prefix-XOR `v_0 ^ ... ^ v_k` used by the
        /// incremental generator, must match the Joe & Kuo table expansion.
        #[test]
        fn sobol_direction_numbers_match_joe_kuo_table() {
            let reference = reference_direction_numbers();
            assert_eq!(reference.len(), MAX_SOBOL_DIMENSION);

            for (dim_idx, v) in reference.iter().enumerate() {
                let mut prefix = 0u32;
                for (k, &vk) in v.iter().enumerate() {
                    assert_eq!(
                        DIRECTION_NUMBERS[dim_idx][k],
                        vk,
                        "direction number v_{k} mismatch for table dimension d={}",
                        dim_idx + 1,
                    );
                    prefix ^= vk;
                    assert_eq!(
                        PREFIX_XOR[k][dim_idx],
                        prefix,
                        "carry prefix-XOR through v_{k} mismatch for table dimension d={}",
                        dim_idx + 1,
                    );
                }
            }
        }

        /// (b) Reference-point check: first 16 points for table dimensions
        /// d in {1, 2, 5, 21, 30, 40} (library indices d-1), generated by an
        /// independent reimplementation of the Joe & Kuo expansion + direct Sobol
        /// construction, must equal the library's normal output bit for bit.
        #[test]
        fn sobol_first_16_points_match_reference() {
            let reference = reference_direction_numbers();
            let mut sobol = SobolRng::new(MAX_SOBOL_DIMENSION, None).expect("valid dimension");

            let check_dims: [usize; 6] = [1, 2, 5, 21, 30, 40]; // table d
            let mut point = vec![0.0; MAX_SOBOL_DIMENSION];
            for n in 0..16u64 {
                sobol
                    .fill_std_normals(&mut point)
                    .expect("valid Sobol request");
                for &d in &check_dims {
                    let dim_idx = d - 1; // library index
                    let x = reference_point_int(&reference[dim_idx], n);
                    let expected =
                        standard_normal_inv_cdf(to_u01(x)).expect("interior probability");
                    assert_eq!(
                        point[dim_idx].to_bits(),
                        expected.to_bits(),
                        "point n={n}, table dimension d={d}: library {} != reference {expected} \
                         (reference integer state {x})",
                        point[dim_idx],
                    );
                }
            }
        }
    }
}
