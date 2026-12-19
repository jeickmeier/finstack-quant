//! Philox 4x32-10 counter-based random number generator.
//!
//! Philox is a counter-based PRNG that enables:
//! - Deterministic parallel execution (each path gets independent stream)
//! - No shared state between threads
//! - Reproducible results regardless of thread count
//!
//! # Algorithm
//!
//! Philox uses a simplified Feistel network structure with S-box substitution
//! via multiplication. The "4x32-10" variant produces 4 32-bit outputs per
//! iteration using 10 rounds of mixing.
//!
//! # Why Philox for Monte Carlo?
//!
//! Counter-based PRNGs like Philox are ideal for Monte Carlo simulation:
//!
//! 1. **Perfect parallelization**: No mutable shared state between threads
//! 2. **Reproducibility**: Same seed + counter always gives same result
//! 3. **Stream splitting**: Each path can have an independent stream
//! 4. **Fast**: Optimized for modern CPUs, no memory lookups
//!
//! # Statistical Quality
//!
//! Philox passes all tests in the TestU01 BigCrush suite, the most stringent
//! battery of statistical tests for PRNGs. It has been validated for use in
//! high-stakes scientific computing applications.
//!
//! # Industry Adoption
//!
//! Philox is the default or recommended PRNG in several major frameworks:
//! - **TensorFlow**: `tf.random.Generator` uses Philox
//! - **JAX**: `jax.random` uses Threefry/Philox
//! - **NVIDIA cuRAND**: Philox available as `CURAND_RNG_PHILOX4_32_10`
//! - **NumPy**: Available via `numpy.random.Philox`
//!
//! # References
//!
//! - Salmon, J.K., Moraes, M.A., Dror, R.O., & Shaw, D.E. (2011).
//!   "Parallel Random Numbers: As Easy as 1, 2, 3."
//!   Proceedings of SC '11 (International Conference for High Performance
//!   Computing, Networking, Storage and Analysis).
//!   DOI: 10.1145/2063384.2063405 `docs/REFERENCES.md#salmon-2011-philox`
//!
//! - TestU01: L'Ecuyer, P., & Simard, R. (2007).
//!   "TestU01: A C Library for Empirical Testing of Random Number Generators."
//!   ACM Transactions on Mathematical Software, 33(4), Article 22. `docs/REFERENCES.md#salmon-2011-philox`

use super::super::traits::RandomStream;
use finstack_quant_core::math::random::box_muller;

/// Philox 4x32-10 random number generator.
///
/// Uses a 64-bit counter and 64-bit key for generating random numbers.
/// The algorithm is a Feistel-like construction that provides strong
/// statistical properties while being fast and parallel-friendly.
#[derive(Debug, Clone)]
pub struct PhiloxRng {
    /// Global seed (forms the key)
    key: u64,
    /// Stream ID (for splitting)
    stream_id: u64,
    /// Current counter value
    counter: u64,
    /// Index within current block (0-3)
    idx: usize,
    /// Current block of random values
    block: [u32; 4],
    /// Spare normal variate from the most recent Box-Muller pair.
    spare_normal: Option<f64>,
}

const PHILOX_M0: u32 = 0xD2511F53;
const PHILOX_M1: u32 = 0xCD9E8D57;
const PHILOX_W0: u32 = 0x9E3779B9;
const PHILOX_W1: u32 = 0xBB67AE85;

impl PhiloxRng {
    /// Create a new Philox RNG with the given seed.
    ///
    /// The first Philox block is generated lazily on the first draw, so
    /// constructing substreams that are never sampled (such as auxiliary
    /// uniform streams for payoffs that do not consume uniforms) is free.
    #[inline]
    pub fn new(seed: u64) -> Self {
        Self {
            key: seed,
            stream_id: 0,
            counter: 0,
            idx: 4,
            block: [0; 4],
            spare_normal: None,
        }
    }

    /// Infallible substream construction: returns a fresh `PhiloxRng` seeded
    /// from the same key but with the given `stream_id`.
    ///
    /// Equivalent to the trait method [`RandomStream::split`] but with a
    /// `Self` return type, avoiding `Option`-unwrapping at concrete call sites.
    #[inline]
    #[must_use]
    pub fn substream(&self, stream_id: u64) -> Self {
        Self::with_stream(self.key, stream_id)
    }

    /// Create with explicit stream ID (for splitting).
    #[inline]
    pub fn with_stream(seed: u64, stream_id: u64) -> Self {
        Self {
            key: seed,
            stream_id,
            counter: 0,
            idx: 4,
            block: [0; 4],
            spare_normal: None,
        }
    }

    /// Create a stream positioned at an even `normal_offset` from block 0.
    ///
    /// When `idx == 4` and `spare_normal == None`, each Box–Muller pair consumes
    /// one Philox counter block (2 normals). Returns `None` if `normal_offset`
    /// is odd.
    #[inline]
    pub fn at_normal_offset(seed: u64, stream_id: u64, normal_offset: u64) -> Option<Self> {
        if !normal_offset.is_multiple_of(2) {
            return None;
        }
        Some(Self {
            key: seed,
            stream_id,
            counter: normal_offset / 2,
            idx: 4,
            block: [0; 4],
            spare_normal: None,
        })
    }

    /// Return the first standard normal draw of `(seed, stream_id)`.
    ///
    /// Bit-identical to `PhiloxRng::with_stream(seed, stream_id).next_std_normal()`
    /// while skipping the unused sine component of the Box–Muller pair and
    /// avoiding stream-state setup.
    ///
    /// # Arguments
    ///
    /// * `seed` - 64-bit Philox key identifying the simulation or path seed.
    /// * `stream_id` - 64-bit substream identifier selecting an independent stream.
    #[inline]
    pub fn first_std_normal(seed: u64, stream_id: u64) -> finstack_quant_core::Result<f64> {
        const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
        let mut rng = Self::with_stream(seed, stream_id);
        rng.generate_block();
        let b = rng.block;
        let w0 = ((b[1] as u64) << 32) | (b[0] as u64);
        let w1 = ((b[3] as u64) << 32) | (b[2] as u64);
        let u1 = ((w0 >> 12) as f64 + 0.5) * SCALE;
        let u2 = ((w1 >> 12) as f64 + 0.5) * SCALE;
        let radius = (-2.0 * (-u1).ln_1p()).sqrt();
        let z = radius * (std::f64::consts::TAU * u2).cos();
        if z.is_finite() {
            Ok(z)
        } else {
            Err(finstack_quant_core::Error::Internal(
                "Philox Box–Muller normal draw was non-finite".into(),
            ))
        }
    }

    /// Generate one aligned Philox 4×32-10 block and transform directly to a
    /// Box–Muller normal pair without redundant unit-interval validation.
    #[inline(always)]
    fn next_aligned_normal_pair(&mut self) -> (f64, f64) {
        const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
        self.generate_block();
        let b = self.block;
        self.idx = 4;
        let w0 = ((b[1] as u64) << 32) | (b[0] as u64);
        let w1 = ((b[3] as u64) << 32) | (b[2] as u64);
        let u1 = ((w0 >> 12) as f64 + 0.5) * SCALE;
        let u2 = ((w1 >> 12) as f64 + 0.5) * SCALE;
        let radius = (-2.0 * (-u1).ln_1p()).sqrt();
        let (sin, cos) = (std::f64::consts::TAU * u2).sin_cos();
        (radius * cos, radius * sin)
    }

    /// Fill `out` with slot 0 of consecutive `stride`-wide `fill_std_normals`
    /// draws, skipping completely unused intermediate Box–Muller blocks.
    ///
    /// Bit-identical to calling `fill_std_normals(&mut [0.0; stride])` and
    /// keeping only element `0` on every iteration.
    pub(crate) fn fill_strided_normals_slot0(
        &mut self,
        stride: usize,
        out: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if stride == 3 && self.idx == 4 && self.spare_normal.is_none() {
            let (pairs, rem) = out.as_chunks_mut::<2>();
            for chunk in pairs {
                // Step 2k: B_{3k}.0 is kept; B_{3k}.1 and B_{3k+1}.0 are discarded;
                // B_{3k+1}.1 becomes the spare for step 2k+1.
                let (z0, _) = self.next_aligned_normal_pair();
                let (_, z1) = self.next_aligned_normal_pair();
                // Step 2k+1: emits B_{3k+1}.1 from spare, and B_{3k+2} is completely dead.
                self.counter = self.counter.wrapping_add(1);
                chunk[0] = z0;
                chunk[1] = z1;
            }
            if let Some(last) = rem.first_mut() {
                let (z0, _) = self.next_aligned_normal_pair();
                let (_, z1) = self.next_aligned_normal_pair();
                self.spare_normal = Some(z1);
                *last = z0;
            }
            return Ok(());
        }
        let mut scratch = smallvec::SmallVec::<[f64; 8]>::from_elem(0.0, stride);
        for slot in out {
            self.fill_std_normals(&mut scratch)?;
            *slot = scratch[0];
        }
        Ok(())
    }

    /// Create a stream positioned at the requested uniform draw.
    ///
    /// Each `fill_u01` scalar consumes two consecutive 32-bit words. Philox is
    /// counter based, so positioning can select the containing four-word block
    /// directly instead of generating and discarding every preceding draw.
    #[inline]
    pub(crate) fn with_stream_u01_offset(seed: u64, stream_id: u64, offset: u64) -> Self {
        let block_index = offset / 2;
        let word_index = usize::from(!offset.is_multiple_of(2)) * 2;
        let mut rng = Self {
            key: seed,
            stream_id,
            counter: block_index,
            idx: 4,
            block: [0; 4],
            spare_normal: None,
        };
        rng.generate_block();
        rng.idx = word_index;
        rng
    }

    #[inline(always)]
    fn generate_block(&mut self) {
        let ctr0 = (self.counter & 0xFFFFFFFF) as u32;
        let ctr1 = ((self.counter >> 32) & 0xFFFFFFFF) as u32;
        let ctr2 = (self.stream_id & 0xFFFFFFFF) as u32;
        let ctr3 = ((self.stream_id >> 32) & 0xFFFFFFFF) as u32;

        let key0 = (self.key & 0xFFFFFFFF) as u32;
        let key1 = ((self.key >> 32) & 0xFFFFFFFF) as u32;

        let (mut v0, mut v1, mut v2, mut v3) = (ctr0, ctr1, ctr2, ctr3);
        let (mut k0, mut k1) = (key0, key1);

        for _ in 0..10 {
            let (hi0, lo0) = mulhilo(v0, PHILOX_M0);
            let (hi1, lo1) = mulhilo(v2, PHILOX_M1);

            v0 = hi1 ^ v1 ^ k0;
            v1 = lo1;
            v2 = hi0 ^ v3 ^ k1;
            v3 = lo0;

            k0 = k0.wrapping_add(PHILOX_W0);
            k1 = k1.wrapping_add(PHILOX_W1);
        }

        self.block = [v0, v1, v2, v3];
        self.idx = 0;
        self.counter = self.counter.wrapping_add(1);
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        if self.idx >= 4 {
            self.generate_block();
        }
        let val = self.block[self.idx];
        self.idx += 1;
        val
    }

    #[cold]
    #[inline(never)]
    fn next_u64_odd(&mut self) -> u64 {
        let lo = self.next_u32() as u64;
        let hi = self.next_u32() as u64;
        (hi << 32) | lo
    }

    #[inline(never)]
    fn next_u64_refill(&mut self) -> u64 {
        if self.idx >= 4 {
            self.generate_block();
            let lo = self.block[0] as u64;
            let hi = self.block[1] as u64;
            self.idx = 2;
            (hi << 32) | lo
        } else {
            self.next_u64_odd()
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        if self.idx <= 2 {
            let lo = self.block[self.idx] as u64;
            let hi = self.block[self.idx + 1] as u64;
            self.idx += 2;
            (hi << 32) | lo
        } else {
            self.next_u64_refill()
        }
    }

    #[cold]
    #[inline(never)]
    fn next_u01_pair_unaligned(&mut self) -> (f64, f64) {
        const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
        let bits1 = self.next_u64() >> 12;
        let bits2 = self.next_u64() >> 12;
        ((bits1 as f64 + 0.5) * SCALE, (bits2 as f64 + 0.5) * SCALE)
    }

    #[inline]
    fn next_u01_pair(&mut self) -> (f64, f64) {
        const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
        let (w0, w1) = if self.idx == 0 {
            let b = self.block;
            self.idx = 4;
            (
                ((b[1] as u64) << 32) | (b[0] as u64),
                ((b[3] as u64) << 32) | (b[2] as u64),
            )
        } else if self.idx == 4 || self.idx == 2 {
            let prev_hi = ((self.block[3] as u64) << 32) | (self.block[2] as u64);
            let was_mid = self.idx == 2;
            self.generate_block();
            let b = self.block;
            let lo = ((b[1] as u64) << 32) | (b[0] as u64);
            let hi = ((b[3] as u64) << 32) | (b[2] as u64);
            if was_mid {
                self.idx = 2;
                (prev_hi, lo)
            } else {
                self.idx = 4;
                (lo, hi)
            }
        } else {
            return self.next_u01_pair_unaligned();
        };
        (
            ((w0 >> 12) as f64 + 0.5) * SCALE,
            ((w1 >> 12) as f64 + 0.5) * SCALE,
        )
    }

    #[inline]
    fn next_normal_pair(&mut self) -> finstack_quant_core::Result<(f64, f64)> {
        let (u1, u2) = self.next_u01_pair();
        box_muller(u1, u2)
    }

    #[inline]
    fn fill_std_normals_slice(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let mut i = 0;
        if let Some(first) = out.first_mut()
            && let Some(spare) = self.spare_normal.take()
        {
            *first = spare;
            i = 1;
        }

        if self.idx == 4 {
            let tail = &mut out[i..];
            let (pairs, rem) = tail.as_chunks_mut::<2>();
            for chunk in pairs {
                let (z1, z2) = self.next_aligned_normal_pair();
                chunk[0] = z1;
                chunk[1] = z2;
            }
            if let Some(last) = rem.first_mut() {
                let (z1, z2) = self.next_aligned_normal_pair();
                *last = z1;
                self.spare_normal = Some(z2);
            }
            return Ok(());
        }

        while i < out.len() {
            let (u1, u2) = self.next_u01_pair();

            let (z1, z2) = box_muller(u1, u2)?;
            out[i] = z1;
            i += 1;

            if i < out.len() {
                out[i] = z2;
                i += 1;
            } else {
                self.spare_normal = Some(z2);
            }
        }
        Ok(())
    }
}

impl RandomStream for PhiloxRng {
    #[inline]
    fn split(&self, stream_id: u64) -> Option<Self> {
        // Independent streams require distinct stream_id values.
        Some(PhiloxRng::with_stream(self.key, stream_id))
    }

    /// Generate a single uniform random number in the open interval (0, 1).
    #[inline]
    fn next_u01(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
        let bits = self.next_u64() >> 12;
        (bits as f64 + 0.5) * SCALE
    }

    /// Fill buffer with uniform random numbers in the open interval (0, 1).
    ///
    /// Uses 52 random bits with the grid-centred mapping `(bits + 0.5)·2⁻⁵²`.
    /// Every midpoint is exactly representable in `f64`, ranging from `2⁻⁵³`
    /// to `1 − 2⁻⁵³`. Both the result and its antithetic mirror `1 − u`
    /// remain strictly inside the unit interval. Using 53 random bits here
    /// would round the largest midpoint, or the mirror of the smallest, to 1.
    ///
    /// # Arguments
    ///
    /// * `out` - Output buffer filled with open-unit-interval uniforms; each
    ///   value consumes two consecutive 32-bit Philox words.
    #[inline]
    fn fill_u01(&mut self, out: &mut [f64]) {
        const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
        for x in out {
            let bits = self.next_u64() >> 12;
            *x = (bits as f64 + 0.5) * SCALE;
        }
    }

    /// Fill buffer with standard normal random numbers.
    ///
    /// Uses Box-Muller transform in pairs.
    #[inline]
    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        if out.len() == 1 {
            if let Some(spare) = self.spare_normal.take() {
                out[0] = spare;
                return Ok(());
            }
            let (z1, z2) = self.next_normal_pair()?;
            out[0] = z1;
            self.spare_normal = Some(z2);
            return Ok(());
        }
        self.fill_std_normals_slice(out)
    }
}

/// Multiply two u32 values and return high and low parts of 64-bit result.
#[inline(always)]
fn mulhilo(a: u32, b: u32) -> (u32, u32) {
    let product = (a as u64) * (b as u64);
    let hi = (product >> 32) as u32;
    let lo = (product & 0xFFFFFFFF) as u32;
    (hi, lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_philox_basic() {
        let mut rng = PhiloxRng::new(42);
        let val = rng.next_u01();
        assert!(val > 0.0 && val < 1.0);
    }

    /// Known-answer test against the Random123 reference distribution
    /// (Salmon et al. 2011, `kat_vectors`): philox4x32-10 with
    /// `ctr = {0,0,0,0}`, `key = {0,0}` must produce
    /// `{0x6627e8d5, 0xe169c58d, 0xbc57ac4c, 0x9b00dbd8}`.
    ///
    /// `PhiloxRng::new(0)` maps exactly onto that input: key = seed = 0,
    /// counter words = [counter_lo, counter_hi, stream_lo, stream_hi] =
    /// {0,0,0,0} for the first block. Moment tests cannot detect a
    /// transposed multiplier or a swapped Weyl constant; this can.
    #[test]
    fn test_philox_matches_random123_reference_vector() {
        let mut rng = PhiloxRng::new(0);
        let expected: [u32; 4] = [0x6627_e8d5, 0xe169_c58d, 0xbc57_ac4c, 0x9b00_dbd8];
        for (i, &e) in expected.iter().enumerate() {
            let got = rng.next_u32();
            assert_eq!(got, e, "word {i}: got {got:#010x}, expected {e:#010x}");
        }
    }

    /// Adjacent streams must be statistically uncorrelated, not merely
    /// "first draws differ". A 4σ bound on the sample correlation of 20k
    /// normal pairs is ≈ 0.028.
    #[test]
    fn test_adjacent_streams_uncorrelated() {
        let n = 20_000;
        let mut a = PhiloxRng::with_stream(42, 1);
        let mut b = PhiloxRng::with_stream(42, 2);
        let mut za = vec![0.0; n];
        let mut zb = vec![0.0; n];
        a.fill_std_normals(&mut za).unwrap();
        b.fill_std_normals(&mut zb).unwrap();

        let corr = finstack_quant_core::math::stats::correlation(&za, &zb)
            .unwrap()
            .unwrap();
        let bound = 0.0282842712474619; // Four standard errors under independence.
        assert!(
            corr.abs() < bound,
            "adjacent streams correlated: |{corr}| >= {bound}"
        );
    }

    #[test]
    fn test_philox_reproducibility() {
        let mut rng1 = PhiloxRng::new(42);
        let mut rng2 = PhiloxRng::new(42);

        for _ in 0..100 {
            assert_eq!(rng1.next_u32(), rng2.next_u32());
        }
    }

    #[test]
    fn test_philox_split_independence() {
        let rng = PhiloxRng::new(42);
        let mut stream1 = rng.substream(1);
        let mut stream2 = rng.substream(2);

        let val1 = stream1.next_u01();
        let val2 = stream2.next_u01();
        assert_ne!(val1, val2);
    }

    #[test]
    fn test_philox_split_reproducibility() {
        let rng = PhiloxRng::new(42);
        let mut stream1a = rng.substream(1);
        let mut stream1b = rng.substream(1);

        for _ in 0..100 {
            assert_eq!(stream1a.next_u32(), stream1b.next_u32());
        }
    }

    #[test]
    fn test_philox_normals() {
        let mut rng = PhiloxRng::new(42);
        let mut normals = vec![0.0; 1000];
        rng.fill_std_normals(&mut normals).unwrap();

        let (mean, variance) = finstack_quant_core::math::stats::mean_var(&normals).unwrap();
        let (mean, variance) = (mean.unwrap(), variance.unwrap());

        assert!(mean.abs() < 0.1);
        assert!((variance - 1.0).abs() < 0.1);
    }

    #[test]
    fn test_fill_u01_range() {
        let mut rng = PhiloxRng::new(12345);
        let mut values = vec![0.0; 1000];
        rng.fill_u01(&mut values);

        for &val in &values {
            assert!(val > 0.0 && val < 1.0);
            let mirrored = 1.0 - val;
            assert!(mirrored > 0.0 && mirrored < 1.0);
        }
    }

    #[test]
    fn test_fill_u01_boundary_words_and_antithetic_mirrors_are_open() {
        let mut rng = PhiloxRng::new(0);
        // Exercise both extreme u64 words through the actual stream conversion.
        rng.block = [0, 0, u32::MAX, u32::MAX];
        rng.idx = 0;
        let mut values = [0.0; 2];
        rng.fill_u01(&mut values);

        let half_epsilon = 0.5 * f64::EPSILON;
        assert_eq!(values, [half_epsilon, 1.0 - half_epsilon]);
        for value in values {
            for uniform in [value, 1.0 - value] {
                assert!(uniform > 0.0 && uniform < 1.0);
                assert!(
                    finstack_quant_core::math::special_functions::standard_normal_inv_cdf(uniform)
                        .expect("valid probability")
                        .is_finite()
                );
            }
        }

        rng.block = [0, 0, u32::MAX, u32::MAX];
        rng.idx = 0;
        let mut normals = [0.0; 2];
        rng.fill_std_normals(&mut normals).unwrap();
        assert!(normals.iter().all(|z| z.is_finite()));
    }

    #[test]
    fn test_philox_reuses_spare_normal_after_odd_request() {
        let mut rng_odd = PhiloxRng::new(42);
        let mut rng_even = PhiloxRng::new(42);

        let mut odd = [0.0; 1];
        rng_odd.fill_std_normals(&mut odd).unwrap();
        let next_from_odd = rng_odd.next_std_normal().unwrap();

        let mut even = [0.0; 2];
        rng_even.fill_std_normals(&mut even).unwrap();

        assert_eq!(odd[0], even[0]);
        assert_eq!(next_from_odd, even[1]);
    }

    #[test]
    fn test_first_std_normal_matches_next_std_normal_bit_exact() {
        for seed in [0_u64, 1, 42, 0xdead_beef_cafe_babe] {
            for stream in [0_u64, 7, 12345, u64::MAX] {
                let fast = PhiloxRng::first_std_normal(seed, stream).unwrap();
                let slow = PhiloxRng::with_stream(seed, stream)
                    .next_std_normal()
                    .unwrap();
                assert_eq!(fast.to_bits(), slow.to_bits());
            }
        }
    }

    #[test]
    fn test_fill_strided_normals_slot0_matches_fill_std_normals_and_stream_state() {
        for spare_start in [false, true] {
            for stride in [1_usize, 2, 3, 4] {
                for len in [0_usize, 1, 2, 3, 4, 5, 7, 8] {
                    let mut fast = PhiloxRng::with_stream(1234, 9);
                    let mut ref_rng = PhiloxRng::with_stream(1234, 9);
                    if spare_start {
                        let mut one = [0.0; 1];
                        fast.fill_std_normals(&mut one).unwrap();
                        ref_rng.fill_std_normals(&mut one).unwrap();
                    }
                    let mut got = vec![0.0; len];
                    fast.fill_strided_normals_slot0(stride, &mut got).unwrap();

                    let mut all = vec![0.0; len * stride];
                    ref_rng.fill_std_normals(&mut all).unwrap();
                    for (i, &val) in got.iter().enumerate() {
                        assert_eq!(
                            val.to_bits(),
                            all[i * stride].to_bits(),
                            "spare={spare_start}, stride={stride}, len={len}, i={i}"
                        );
                    }

                    let mut tail_fast = [0.0; 5];
                    let mut tail_ref = [0.0; 5];
                    fast.fill_std_normals(&mut tail_fast).unwrap();
                    ref_rng.fill_std_normals(&mut tail_ref).unwrap();
                    for (a, b) in tail_fast.iter().zip(&tail_ref) {
                        assert_eq!(
                            a.to_bits(),
                            b.to_bits(),
                            "tail mismatch spare={spare_start}, stride={stride}, len={len}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_at_normal_offset_matches_sequential_stream_and_rejects_odd() {
        for odd in [1_u64, 3, 99, 1001] {
            assert!(PhiloxRng::at_normal_offset(77, 5, odd).is_none());
        }
        for offset in [0_u64, 2, 4, 100, 1002] {
            let mut jumped = PhiloxRng::at_normal_offset(77, 5, offset).unwrap();
            let mut seq = PhiloxRng::with_stream(77, 5);
            let mut skip = vec![0.0; offset as usize];
            if !skip.is_empty() {
                seq.fill_std_normals(&mut skip).unwrap();
            }
            let mut a = [0.0; 6];
            let mut b = [0.0; 6];
            jumped.fill_std_normals(&mut a).unwrap();
            seq.fill_std_normals(&mut b).unwrap();
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.to_bits(), y.to_bits(), "offset={offset}");
            }
        }
    }
}
