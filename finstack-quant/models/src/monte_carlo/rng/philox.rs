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
    counter: u64,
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
            idx: 2,
            block: [0; 2],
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
            idx: 2,
            block: [0; 2],
            spare_normal: None,
        }
    }

    /// Discard the next `count` standard normals, jumping over whole pairs.
    ///
    /// Later draws are the ones that follow `count` calls to
    /// [`RandomStream::next_std_normal`], up to the last bit.
    #[inline(always)]
    pub(crate) fn skip_std_normals(&mut self, mut count: u64) {
        if count > 0 && self.spare_normal.take().is_some() {
            count -= 1;
        }
        self.counter = self.counter.wrapping_add(count / 2);
        if self.idx < 2 && count >= 2 {
            // Part of a block is left: resume at the same word of the later one.
            let idx = self.idx;
            self.counter = self.counter.wrapping_sub(1);
            self.generate_block();
            self.idx = idx;
        }
        if !count.is_multiple_of(2) {
            self.spare_normal = Some(self.next_normal_pair().1);
        }
    }

    /// Create a stream positioned at the requested uniform draw.
    ///
    /// Each uniform consumes one 64-bit word. Philox is counter based, so
    /// positioning can select the containing two-word block
    /// directly instead of generating and discarding every preceding draw.
    #[inline]
    pub(crate) fn with_stream_u01_offset(seed: u64, stream_id: u64, offset: u64) -> Self {
        let mut rng = Self::with_stream(seed, stream_id);
        rng.counter = offset / 2;
        rng.generate_block();
        rng.idx = (offset % 2) as usize;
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

        let word = |lo: u32, hi: u32| (u64::from(hi) << 32) | u64::from(lo);
        self.block = [word(v0, v1), word(v2, v3)];
        self.idx = 0;
        self.counter = self.counter.wrapping_add(1);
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

    /// Box–Muller pair from the next two words. Same transform as core's
    /// `box_muller`, whose range check costs 15% here and cannot fail on
    /// [`open_unit`] values.
    #[inline(always)]
    fn next_normal_pair(&mut self) -> (f64, f64) {
        let [a, b] = if self.idx == 2 {
            // Whole block: only an odd number of uniforms leaves half of one.
            self.generate_block();
            self.idx = 2;
            self.block
        } else {
            [self.next_u64(), self.next_u64()]
        };
        let (u1, u2) = (open_unit(a), open_unit(b));
        let radius = (-2.0 * (-u1).ln_1p()).sqrt();
        let (sin, cos) = (std::f64::consts::TAU * u2).sin_cos();
        (radius * cos, radius * sin)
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
        open_unit(self.next_u64())
    }

    #[inline]
    fn next_std_normal(&mut self) -> finstack_quant_core::Result<f64> {
        if let Some(spare) = self.spare_normal.take() {
            return Ok(spare);
        }
        let (z, spare) = self.next_normal_pair();
        self.spare_normal = Some(spare);
        Ok(z)
    }

    /// Fill buffer with uniform random numbers in the open interval (0, 1).
    ///
    /// # Arguments
    ///
    /// * `out` - Output buffer; each value is one [`Self::next_u01`] draw.
    #[inline]
    fn fill_u01(&mut self, out: &mut [f64]) {
        for x in out {
            *x = self.next_u01();
        }
    }

    /// Fill buffer with standard normal random numbers.
    ///
    /// Uses Box-Muller transform in pairs. The unused half of a pair opens the
    /// next request.
    #[inline]
    fn fill_std_normals(&mut self, mut out: &mut [f64]) -> finstack_quant_core::Result<()> {
        if !out.is_empty()
            && let Some(spare) = self.spare_normal.take()
        {
            out[0] = spare;
            out = &mut out[1..];
        }
        let (pairs, last) = out.as_chunks_mut::<2>();
        for pair in pairs {
            *pair = self.next_normal_pair().into();
        }
        if let Some(last) = last.first_mut() {
            let (z, spare) = self.next_normal_pair();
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
        let mut rng1 = PhiloxRng::new(42);
        let mut rng2 = PhiloxRng::new(42);

        for _ in 0..100 {
            assert_eq!(rng1.next_u64(), rng2.next_u64());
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
            assert_eq!(stream1a.next_u64(), stream1b.next_u64());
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
        rng.block = [0, u64::MAX];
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

        rng.block = [0, u64::MAX];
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
    fn test_skip_std_normals_matches_drawing_them() {
        for uniforms in 0..3 {
            for spare_start in [false, true] {
                for count in [0_usize, 1, 2, 3, 4, 7, 100, 1001] {
                    let mut jumped = PhiloxRng::with_stream(77, 5);
                    for _ in 0..uniforms {
                        jumped.next_u01();
                    }
                    if spare_start {
                        jumped.next_std_normal().unwrap();
                    }
                    let mut drawn = jumped.clone();
                    jumped.skip_std_normals(count as u64);
                    drawn.fill_std_normals(&mut vec![0.0; count]).unwrap();
                    let (mut a, mut b) = ([0.0; 5], [0.0; 5]);
                    jumped.fill_std_normals(&mut a).unwrap();
                    drawn.fill_std_normals(&mut b).unwrap();
                    let case = format!("uniforms={uniforms}, spare={spare_start}, count={count}");
                    // A platform may round a lone sine differently from the
                    // sine of a pair, so the first draw can move by one ulp.
                    assert!((a[0] - b[0]).abs() <= 1e-15 * b[0].abs(), "{case}");
                    assert_eq!(a[1..], b[1..], "{case}");
                    assert_eq!(
                        jumped.next_u01().to_bits(),
                        drawn.next_u01().to_bits(),
                        "{case}"
                    );
                }
            }
        }
    }

    #[test]
    fn philox_normals_match_pinned_36_sequence_vectors_and_stream_boundary() {
        use finstack_quant_core::math::random::box_muller;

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

        let mut cases_checked = 0_usize;
        for &(seed, stream, pairs) in PINNED_UNIFORM_PAIRS {
            let mut expected = Vec::with_capacity(14);
            for (u1_bits, u2_bits) in pairs {
                let (z1, z2) =
                    box_muller(f64::from_bits(u1_bits), f64::from_bits(u2_bits)).unwrap();
                expected.push(z1);
                expected.push(z2);
            }
            for len in [1_usize, 5, 6, 13] {
                let mut got = vec![0.0_f64; len];
                PhiloxRng::with_stream(seed, stream)
                    .fill_std_normals(&mut got)
                    .unwrap();
                for idx in 0..len {
                    assert_eq!(
                        got[idx].to_bits(),
                        expected[idx].to_bits(),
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
