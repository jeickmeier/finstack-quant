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
    counter: u128,
    /// Words of the current block already drawn; at two the next draw makes a new block.
    idx: usize,
    /// Current block of random values, low word first.
    block: [u64; 2],
    /// Spare normal variate from the most recent Box-Muller pair.
    spare_normal: Option<f64>,
}

const PHILOX_M0: u32 = 0xD2511F53;
const PHILOX_M1: u32 = 0xCD9E8D57;
const PHILOX_W0: u32 = 0x9E3779B9;
const PHILOX_W1: u32 = 0xBB67AE85;

impl PhiloxRng {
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

    /// Start at block zero with an empty normal cache.
    ///
    /// # Arguments
    ///
    /// * `seed` - Full-width Philox key, including zero.
    /// * `stream_id` - Absolute stream address, zero for the root stream.
    #[inline]
    pub fn with_stream(seed: u64, stream_id: u64) -> Self {
        Self {
            key: seed,
            stream_id,
            counter: 0,
            idx: 2,
            block: [0; 2],
            spare_normal: None,
        }
    }

    /// The one-past-last block needs 65 bits. Check the complete fill
    /// before consuming a cached spare or modifying the output buffer.
    #[inline]
    fn require_words(&self, count: u128) -> finstack_quant_core::Result<()> {
        let available = ((1u128 << 64) - self.counter) * 2 + (2 - self.idx) as u128;
        if count > available {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Philox stream {} exhausted: requested {count} words, {available} left",
                self.stream_id
            )));
        }
        Ok(())
    }

    /// Create a stream positioned at the requested uniform draw.
    ///
    /// Each uniform consumes one 64-bit word. Philox is counter based, so
    /// positioning can select the containing two-word block
    /// directly instead of generating and discarding every preceding draw.
    ///
    /// # Arguments
    ///
    /// * `seed` - Root Philox key shared across the simulation.
    /// * `stream_id` - Absolute path or role stream address.
    /// * `offset` - Zero-based position in that stream's sequence of uniform draws.
    #[inline]
    pub fn with_stream_u01_offset(seed: u64, stream_id: u64, offset: u64) -> Self {
        let mut rng = Self::with_stream(seed, stream_id);
        rng.counter = u128::from(offset / 2);
        rng.generate_block();
        rng.idx = (offset % 2) as usize;
        rng
    }

    /// Position at an original index in a pure sequence of paired normal draws.
    ///
    /// # Arguments
    ///
    /// * `seed` - Root Philox key shared by the simulation.
    /// * `stream_id` - Absolute stream address for this path and role.
    /// * `offset` - Zero-based normal coordinate. An odd offset starts with
    ///   the second variate of its Box–Muller pair.
    pub fn with_stream_normal_offset(
        seed: u64,
        stream_id: u64,
        offset: u64,
    ) -> finstack_quant_core::Result<Self> {
        let mut rng = Self::with_stream_u01_offset(seed, stream_id, offset & !1);
        if offset % 2 == 1 {
            rng.require_words(2)?;
            let (_, spare) = rng.next_normal_pair()?;
            rng.spare_normal = Some(spare);
        }
        Ok(rng)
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

        let word = |lo: u32, hi: u32| (u64::from(hi) << 32) | u64::from(lo);
        self.block = [word(v0, v1), word(v2, v3)];
        self.idx = 0;
        self.counter += 1;
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        if self.idx == 2 {
            self.generate_block();
        }
        let word = self.block[self.idx];
        self.idx += 1;
        word
    }

    /// Called only after capacity admission for the complete draw.
    #[inline(always)]
    fn next_normal_pair(&mut self) -> finstack_quant_core::Result<(f64, f64)> {
        finstack_quant_core::math::random::box_muller(
            open_unit(self.next_u64()),
            open_unit(self.next_u64()),
        )
    }
}

impl RandomStream for PhiloxRng {
    fn root_seed(&self) -> Option<u64> {
        Some(self.key)
    }

    #[inline]
    fn split(&self, stream_id: u64) -> Option<Self> {
        // Independent streams require distinct stream_id values.
        Some(PhiloxRng::with_stream(self.key, stream_id))
    }

    /// Generate a single uniform random number in the open interval (0, 1).
    #[inline]
    fn next_u01(&mut self) -> finstack_quant_core::Result<f64> {
        self.require_words(1)?;
        Ok(open_unit(self.next_u64()))
    }

    #[inline]
    fn next_std_normal(&mut self) -> finstack_quant_core::Result<f64> {
        if let Some(spare) = self.spare_normal.take() {
            return Ok(spare);
        }
        self.require_words(2)?;
        let (z, spare) = self.next_normal_pair()?;
        self.spare_normal = Some(spare);
        Ok(z)
    }

    /// Fill buffer with uniform random numbers in the open interval (0, 1).
    ///
    /// # Arguments
    ///
    /// * `out` - Output buffer; each value is one [`Self::next_u01`] draw.
    #[inline]
    fn fill_u01(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        self.require_words(out.len() as u128)?;
        for x in out {
            *x = open_unit(self.next_u64());
        }
        Ok(())
    }

    /// Fill buffer with standard normal random numbers.
    ///
    /// Uses Box-Muller transform in pairs. The unused half of a pair opens the
    /// next request.
    #[inline]
    fn fill_std_normals(&mut self, mut out: &mut [f64]) -> finstack_quant_core::Result<()> {
        let remaining = out
            .len()
            .saturating_sub(usize::from(self.spare_normal.is_some()));
        self.require_words(2 * (remaining as u128).div_ceil(2))?;
        if !out.is_empty()
            && let Some(spare) = self.spare_normal.take()
        {
            out[0] = spare;
            out = &mut out[1..];
        }
        let (pairs, last) = out.as_chunks_mut::<2>();
        for pair in pairs {
            *pair = self.next_normal_pair()?.into();
        }
        if let Some(last) = last.first_mut() {
            let (z, spare) = self.next_normal_pair()?;
            *last = z;
            self.spare_normal = Some(spare);
        }
        Ok(())
    }
}

/// Map a 64-bit word to a uniform in the open interval (0, 1).
///
/// Uses 52 random bits with the grid-centred mapping `(bits + 0.5)·2⁻⁵²`.
/// Every midpoint is exactly representable in `f64`, ranging from `2⁻⁵³`
/// to `1 − 2⁻⁵³`. Both the result and its antithetic mirror `1 − u`
/// remain strictly inside the unit interval. Using 53 random bits here
/// would round the largest midpoint, or the mirror of the smallest, to 1.
#[inline(always)]
fn open_unit(word: u64) -> f64 {
    const SCALE: f64 = 1.0 / (1u64 << 52) as f64;
    ((word >> 12) as f64 + 0.5) * SCALE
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
        let mut rng = PhiloxRng::with_stream(42, 0);
        let val = rng.next_u01().unwrap();
        assert!(val > 0.0 && val < 1.0);
    }

    /// Known-answer test against the Random123 reference distribution
    /// (Salmon et al. 2011, `kat_vectors`): philox4x32-10 with
    /// `ctr = {0,0,0,0}`, `key = {0,0}` must produce
    /// `{0x6627e8d5, 0xe169c58d, 0xbc57ac4c, 0x9b00dbd8}`.
    ///
    /// `PhiloxRng::with_stream(0, 0)` maps exactly onto that input: key = seed = 0,
    /// counter words = [counter_lo, counter_hi, stream_lo, stream_hi] =
    /// {0,0,0,0} for the first block. Moment tests cannot detect a
    /// transposed multiplier or a swapped Weyl constant; this can.
    #[test]
    fn test_philox_matches_random123_reference_vector() {
        let mut rng = PhiloxRng::with_stream(0, 0);
        // Each 64-bit draw holds two reference words, low word first.
        let expected: [u64; 2] = [0xe169_c58d_6627_e8d5, 0x9b00_dbd8_bc57_ac4c];
        for (i, &e) in expected.iter().enumerate() {
            let got = rng.next_u64();
            assert_eq!(got, e, "word {i}: got {got:#018x}, expected {e:#018x}");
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
        let mut rng1 = PhiloxRng::with_stream(42, 0);
        let mut rng2 = PhiloxRng::with_stream(42, 0);

        for _ in 0..100 {
            assert_eq!(rng1.next_u64(), rng2.next_u64());
        }
    }

    #[test]
    fn test_philox_split_independence() {
        let rng = PhiloxRng::with_stream(42, 0);
        let mut stream1 = rng.substream(1);
        let mut stream2 = rng.substream(2);

        let val1 = stream1.next_u01().unwrap();
        let val2 = stream2.next_u01().unwrap();
        assert_ne!(val1, val2);
    }

    #[test]
    fn test_philox_split_reproducibility() {
        let rng = PhiloxRng::with_stream(42, 0);
        let mut stream1a = rng.substream(1);
        let mut stream1b = rng.substream(1);

        for _ in 0..100 {
            assert_eq!(stream1a.next_u64(), stream1b.next_u64());
        }
    }

    #[test]
    fn test_philox_normals() {
        let mut rng = PhiloxRng::with_stream(42, 0);
        let mut normals = vec![0.0; 1000];
        rng.fill_std_normals(&mut normals).unwrap();

        let (mean, variance) = finstack_quant_core::math::stats::mean_var(&normals).unwrap();
        let (mean, variance) = (mean.unwrap(), variance.unwrap());

        assert!(mean.abs() < 0.1);
        assert!((variance - 1.0).abs() < 0.1);
    }

    #[test]
    fn test_fill_u01_range() {
        let mut rng = PhiloxRng::with_stream(12345, 0);
        let mut values = vec![0.0; 1000];
        rng.fill_u01(&mut values).unwrap();

        for &val in &values {
            assert!(val > 0.0 && val < 1.0);
            let mirrored = 1.0 - val;
            assert!(mirrored > 0.0 && mirrored < 1.0);
        }
    }

    #[test]
    fn test_fill_u01_boundary_words_and_antithetic_mirrors_are_open() {
        let mut rng = PhiloxRng::with_stream(0, 0);
        // Exercise both extreme u64 words through the actual stream conversion.
        rng.block = [0, u64::MAX];
        rng.idx = 0;
        let mut values = [0.0; 2];
        rng.fill_u01(&mut values).unwrap();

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

        rng.block = [0, u64::MAX];
        rng.idx = 0;
        let mut normals = [0.0; 2];
        rng.fill_std_normals(&mut normals).unwrap();
        assert!(normals.iter().all(|z| z.is_finite()));
    }

    #[test]
    fn test_philox_reuses_spare_normal_after_odd_request() {
        let mut rng_odd = PhiloxRng::with_stream(42, 0);
        let mut rng_even = PhiloxRng::with_stream(42, 0);

        let mut odd = [0.0; 1];
        rng_odd.fill_std_normals(&mut odd).unwrap();
        let next_from_odd = rng_odd.next_std_normal().unwrap();

        let mut even = [0.0; 2];
        rng_even.fill_std_normals(&mut even).unwrap();

        assert_eq!(odd[0], even[0]);
        assert_eq!(next_from_odd, even[1]);
    }

    #[test]
    fn last_block_is_available_once_and_capacity_errors_are_atomic() {
        let mut rng = PhiloxRng::with_stream(u64::MAX, u64::MAX);
        rng.counter = u128::from(u64::MAX);
        // Random123 published Philox4x32-10 all-ones counter and key.
        let mut words = rng.clone();
        assert_eq!(words.next_u64(), 0x41c8_3b0e_408f_276d);
        assert_eq!(words.next_u64(), 0x6d54_51fd_a20b_c7c6);
        let mut with_spare = rng.clone();
        rng.next_u01().unwrap();
        let mut out = [9.0; 2];
        assert!(rng.fill_u01(&mut out).is_err());
        assert!(rng.next_std_normal().is_err());
        assert_eq!(out, [9.0; 2]);
        assert!(rng.next_u01().is_ok());
        assert!(rng.next_u01().is_err());
        with_spare.next_std_normal().unwrap();
        assert!(with_spare.fill_std_normals(&mut out).is_err());
        assert_eq!(out, [9.0; 2]);
        with_spare.fill_std_normals(&mut []).unwrap();
        assert!(with_spare.next_std_normal().is_ok());
        assert!(with_spare.next_std_normal().is_err());
    }

    #[test]
    fn published_mixed_block_pins_key_stream_and_counter_word_order() {
        // Random123 Philox4x32-10 test vector for the digits-of-pi input.
        let mut rng = PhiloxRng::with_stream(0x299f_31d0_a409_3822, 0x0370_7344_1319_8a2e);
        rng.counter = 0x85a3_08d3_243f_6a88;
        assert_eq!(rng.next_u64(), 0x94fd_cceb_d16c_fe09);
        assert_eq!(rng.next_u64(), 0x2412_6ea1_5001_e420);
    }

    #[test]
    fn reflected_random123_zero_vector_survives_an_interposed_uniform() {
        let mut rng = PhiloxRng::with_stream(0, 0);
        // Record 02 independent reflection of the published zero block.
        assert!((rng.next_std_normal().unwrap() + 1.62496344087104).abs() < 1e-14);
        rng.fill_std_normals(&mut []).unwrap();
        assert_eq!(rng.next_u01().unwrap().to_bits(), 4600194473572317490);
        assert!((rng.next_std_normal().unwrap() + 1.26834920254695).abs() < 1e-14);
        assert_eq!(rng.next_u01().unwrap().to_bits(), 4585506641459497712);
    }

    #[test]
    fn philox_normals_match_pinned_36_sequence_vectors_and_stream_boundary() {
        type PinnedUniformCase = (u64, u64, [(u64, u64); 7]);
        const PINNED_UNIFORM_PAIRS: &[PinnedUniformCase] = &[
            (
                0,
                0,
                [
                    (4606106240415483133, 4603628915248302837),
                    (4600194473572317490, 4585506641459497712),
                    (4599426243283205802, 4598566978427880774),
                    (4601149523752019002, 4601359746688528966),
                    (4604423186549696441, 4606434612034282989),
                    (4583655450331652704, 4600075134733837782),
                    (4605447464721765865, 4585137894664488368),
                ],
            ),
            (
                0,
                1,
                [
                    (4606638907152435363, 4602818520466711353),
                    (4605837646247841695, 4601369729517459894),
                    (4604870659877158723, 4604146451172732587),
                    (4603805218290027789, 4596453071594748148),
                    (4597810981226745212, 4606483862643207819),
                    (4599361660995894166, 4606790766424296775),
                    (4592862817564901848, 4605672445532212919),
                ],
            ),
            (
                0,
                199,
                [
                    (4606631402401505237, 4604810037611170485),
                    (4596487360561898564, 4602786674194795565),
                    (4607030728950549431, 4604757867767557927),
                    (4607171236383018631, 4604183684837386467),
                    (4594936724990973124, 4604138326122073201),
                    (4600621986213825378, 4595214511099577364),
                    (4599728396931808982, 4601654889093302534),
                ],
            ),
            (
                42,
                0,
                [
                    (4602112924195437246, 4599812035705090006),
                    (4599563470004762314, 4601855842216633302),
                    (4604104798671367553, 4605143050941057453),
                    (4604215806328789217, 4600501348027697046),
                    (4605732669075649029, 4597660722185981860),
                    (4598958267053647478, 4586012868832035696),
                    (4604868806979303207, 4595743463978128876),
                ],
            ),
            (
                42,
                1,
                [
                    (4593716650661988764, 4604584857266777367),
                    (4607105743743885299, 4597299314720343420),
                    (4593514024803924296, 4599787904319628990),
                    (4604305320467222969, 4584689437076467856),
                    (4603384832110617901, 4603466541982751423),
                    (4606878034684400491, 4605182952726643569),
                    (4601909773118822602, 4606726925035108247),
                ],
            ),
            (
                42,
                199,
                [
                    (4598664482766608182, 4601110367917519754),
                    (4606462511918941969, 4602164238896286610),
                    (4606053039307480957, 4580457185485360928),
                    (4604624277612591003, 4607149973240652467),
                    (4556284029368399872, 4604028328390734669),
                    (4589645709778176136, 4602803067003756467),
                    (4597003098190489556, 4597398188339919428),
                ],
            ),
            (
                0xDEAD_BEEF_CAFE_BABE,
                0,
                [
                    (4605331880889839829, 4603657479024046447),
                    (4605518600456547625, 4606134741547577855),
                    (4603868818058533867, 4603726639914732985),
                    (4601212138822237074, 4604104202232109355),
                    (4606510841947078167, 4598234378929421654),
                    (4604556534727260239, 4605191631973116897),
                    (4590100420354339096, 4601272869080565846),
                ],
            ),
            (
                0xDEAD_BEEF_CAFE_BABE,
                1,
                [
                    (4601696774060167586, 4600342558473965702),
                    (4606736483222833925, 4606414670614326461),
                    (4605762943070079257, 4602418259090252362),
                    (4604741717228537515, 4605619411408284001),
                    (4587046593447115568, 4605072681985962725),
                    (4603136143415973983, 4606599778115783859),
                    (4600964777104257630, 4603708292858432461),
                ],
            ),
            (
                0xDEAD_BEEF_CAFE_BABE,
                199,
                [
                    (4600038945769575198, 4601204896149111226),
                    (4606601360798344035, 4602296315114263010),
                    (4606832310954896987, 4601096777666706902),
                    (4603105645320139221, 4602867759425777545),
                    (4604884234179526659, 4599838224580148842),
                    (4592855993318501240, 4600587363527914730),
                    (4593637819081454760, 4603997042207565613),
                ],
            ),
        ];

        // Offline Decimal (80 digits): radius sqrt(-2 ln(1-u)) times
        // the Taylor series for cos(2πv), sin(2πv). The 1e-14 budget covers
        // binary64 radius, angle reduction and libm rounding. Require bitwise
        // identity for the underlying 52-bit midpoint coordinates.
        const NORMALS: [[f64; 14]; 9] = [
            [
                -1.6249634408710394,
                -1.2683492025469478,
                0.9225813876375341,
                0.2190050773729213,
                -0.11950502671808386,
                0.869145603320975,
                -0.9279976746408097,
                0.4598621509822498,
                1.3336400145022018,
                -0.7665166139969866,
                -0.14595568297716544,
                0.18703042515542606,
                1.7723999241283492,
                0.39074923943452666,
            ],
            [
                -2.3584520156343234,
                -0.23056609333719041,
                -1.750494247597699,
                0.8598653694217734,
                -0.8578417267853065,
                -1.40859453882652,
                0.414377756037417,
                1.33800044663245,
                0.6544540979725192,
                -0.34680687495248375,
                0.8389972711872024,
                -0.23509811399787614,
                0.24313935942719211,
                -0.4271457068404749,
            ],
            [
                -0.1986037492627715,
                -2.35554374150122,
                -0.672025171278747,
                -0.05065665954668776,
                -0.3435692875126039,
                -2.837224543052829,
                -1.8210230827297904,
                -3.1728139831874462,
                -0.3101238763540252,
                -0.5027929342080348,
                0.48746597565108685,
                0.8586737572486354,
                -0.8481972245308718,
                0.31649086033448903,
            ],
            [
                -0.60765105393352,
                0.9461447819697146,
                -0.8536440633116091,
                0.2519922121066045,
                0.2163762879661862,
                -1.4494538371141883,
                -1.0808154976343713,
                1.026179696763981,
                0.1712659613188112,
                1.9036634273748845,
                0.8065475570607903,
                0.21036690512281753,
                0.6784414676956296,
                1.5027128135627252,
            ],
            [
                -0.12409858730465648,
                -0.5045009195379753,
                0.46978382953784736,
                3.0515093276680356,
                -0.2730051705212985,
                0.4330567844863917,
                1.48143740266746,
                0.29635628164618905,
                -1.1207979847218412,
                -0.6863881267076332,
                0.45580006797769906,
                -2.5626596187309665,
                1.0502923512113445,
                -0.34542393885504874,
            ],
            [
                -0.6881061459162677,
                0.4190984256251512,
                -2.2118487422342477,
                0.40129827480464497,
                2.0266749089054965,
                0.21283900638878447,
                1.586252555248972,
                -0.03590805360545762,
                -0.016953465504820898,
                -0.023280759773421148,
                -0.37708908194739826,
                -0.0327651576533902,
                0.09460867152854836,
                0.6938932319333689,
            ],
            [
                -1.3803462437138978,
                -1.1223813428720661,
                1.3685238794100607,
                -1.2267682769429709,
                -1.0529502136429465,
                -0.9440727335667689,
                -0.5676637461849179,
                -0.8731160172712549,
                -0.04701461677078239,
                2.278177257190565,
                0.28430022111569786,
                -1.5441458726031858,
                -0.34939803392046587,
                0.18653395915846263,
            ],
            [
                -0.7449435902843988,
                0.7901796353876078,
                2.1084852251567905,
                -1.2511994130325415,
                -1.9144282633806864,
                0.17446367976994848,
                0.7469311154052043,
                -1.4330286821377038,
                0.030959247899251918,
                -0.3113826176659856,
                1.1620315839234796,
                -0.5001373292129005,
                -0.7671681609595147,
                -0.6703296468519239,
            ],
            [
                -0.8132166474714178,
                0.4592511797141553,
                -2.320531062013882,
                0.31143752577569406,
                -2.1703012735668064,
                1.3359898268989325,
                -1.248220666934716,
                -0.16547444686336837,
                -0.9058315572752696,
                1.382489966581961,
                -0.36626247860118377,
                0.32742676013413485,
                -0.31262898058092353,
                -0.41018777197078804,
            ],
        ];
        let mut cases_checked = 0_usize;
        for (&(seed, stream, pairs), expected) in PINNED_UNIFORM_PAIRS.iter().zip(NORMALS) {
            let mut coordinates = PhiloxRng::with_stream(seed, stream);
            for (a, b) in pairs {
                assert_eq!(coordinates.next_u01().unwrap().to_bits(), a);
                assert_eq!(coordinates.next_u01().unwrap().to_bits(), b);
            }
            // Use the same independent uniform/normal pairs to check direct
            // addressing, including the spare and the subsequent full pair.
            let mut odd = PhiloxRng::with_stream_normal_offset(seed, stream, 1).unwrap();
            for reference in &expected[1..4] {
                assert!((odd.next_std_normal().unwrap() - reference).abs() < 1e-14);
            }
            let mut even = PhiloxRng::with_stream_normal_offset(seed, stream, 2).unwrap();
            assert!((even.next_std_normal().unwrap() - expected[2]).abs() < 1e-14);
            for len in [1_usize, 5, 6, 13] {
                let mut got = vec![0.0_f64; len];
                PhiloxRng::with_stream(seed, stream)
                    .fill_std_normals(&mut got)
                    .unwrap();
                for idx in 0..len {
                    assert!(
                        (got[idx] - expected[idx]).abs() < 1e-14,
                        "mismatch seed={seed} stream={stream} len={len} idx={idx}"
                    );
                }
                cases_checked += 1;
            }
        }
        assert_eq!(cases_checked, 36);

        // Stream boundary across the 32-bit word boundary produces distinct normals.
        let mut lo = [0.0_f64; 5];
        let mut hi = [0.0_f64; 5];
        PhiloxRng::with_stream(42, 0xFFFF_FFFF)
            .fill_std_normals(&mut lo)
            .unwrap();
        PhiloxRng::with_stream(42, 0x1_0000_0000)
            .fill_std_normals(&mut hi)
            .unwrap();
        assert_ne!(lo[0].to_bits(), hi[0].to_bits());
    }
}
