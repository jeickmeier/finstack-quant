//! [`Pcg64Rng`] deterministic generator and [`box_muller`] sampling.

/// PCG default 128-bit LCG multiplier (O'Neill 2014, `pcg_setseq_128`).
const PCG_MULTIPLIER: u128 = 0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645;

/// PCG XSL-RR 128/64 (O'Neill 2014): a 128-bit LCG with an odd per-stream
/// increment and a xorshift-low / random-rotate output to 64 bits. Its output
/// is bit-identical to `rand_pcg::Pcg64` (pinned by the random-module tests).
#[derive(Clone)]
pub(super) struct Pcg64 {
    state: u128,
    increment: u128,
}

impl Pcg64 {
    fn new(state: u128, stream: u128) -> Self {
        let increment = (stream << 1) | 1;
        let mut pcg = Self {
            state: state.wrapping_add(increment),
            increment,
        };
        pcg.step();
        pcg
    }

    #[inline]
    fn step(&mut self) {
        self.state = self
            .state
            .wrapping_mul(PCG_MULTIPLIER)
            .wrapping_add(self.increment);
    }

    #[inline]
    pub(super) fn next_u64(&mut self) -> u64 {
        self.step();
        let rot = (self.state >> 122) as u32;
        let xsl = ((self.state >> 64) as u64) ^ (self.state as u64);
        xsl.rotate_right(rot)
    }
}

/// The state is not printed, matching the upstream generator.
impl std::fmt::Debug for Pcg64 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pcg64 {}")
    }
}

/// Stream selector for one short Monte Carlo path.
///
/// Returns the SplitMix64 output for state `path`. PCG streams with
/// neighbouring selectors start out correlated, so numbering one stream per
/// path makes an average over paths less precise than its standard error
/// reports. The map is one-to-one, so every path still has its own stream.
///
/// # Arguments
///
/// * `path` - Zero-based number of the path, or of the antithetic pair.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::random::{Pcg64Rng, path_stream};
///
/// let first_draws: Vec<f64> = (0..4)
///     .map(|path| Pcg64Rng::new(42, path_stream(path)).uniform())
///     .collect();
/// assert_eq!(first_draws.len(), 4);
/// ```
#[must_use]
pub fn path_stream(path: u64) -> u64 {
    let z = path.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// PCG XSL-RR 128/64 with an explicit seed and stream and a cached normal companion.
/// A clone copies both the PCG state and any pending companion.
#[derive(Clone, Debug)]
pub struct Pcg64Rng {
    pub(super) inner: Pcg64,
    pub(super) cached_normal: Option<f64>,
}

impl Pcg64Rng {
    /// Select a deterministic PCG sequence.
    ///
    /// # Arguments
    ///
    /// * `seed` - Initial state input passed directly to the PCG constructor.
    /// * `stream` - Sequence selector. PCG uses the odd increment `2 * stream + 1`.
    #[must_use]
    pub fn new(seed: u64, stream: u64) -> Self {
        Self {
            inner: Pcg64::new(u128::from(seed), u128::from(stream)),
            cached_normal: None,
        }
    }

    /// Generate a uniform random number in `[0, 1)`.
    #[inline]
    pub fn uniform(&mut self) -> f64 {
        (self.inner.next_u64() >> 11) as f64 * (1.0 / (1_u64 << 53) as f64)
    }

    /// Draw a normal variate or return a domain or numerical error.
    ///
    /// # Arguments
    ///
    /// * `mean` - Finite location in the caller's units.
    /// * `std_dev` - Finite nonnegative standard deviation in the same units.
    ///   Zero returns the mean and consumes no random variate.
    pub fn normal(&mut self, mean: f64, std_dev: f64) -> crate::Result<f64> {
        if !mean.is_finite() || !std_dev.is_finite() || std_dev < 0.0 {
            return Err(crate::Error::Validation(
                "normal draws require finite mean and nonnegative finite standard deviation".into(),
            ));
        }
        if std_dev == 0.0 {
            return Ok(mean);
        }
        let z = match self.cached_normal.take() {
            Some(spare) => spare,
            None => {
                let (first, spare) = box_muller(self.uniform(), self.uniform())?;
                self.cached_normal = Some(spare);
                first
            }
        };
        let value = std_dev.mul_add(z, mean);
        if !value.is_finite() {
            return Err(crate::Error::Internal(
                "normal draw exceeds the finite range".into(),
            ));
        }
        Ok(value)
    }

    /// Draw an index uniformly from `0..len` without modulo or rounding bias.
    ///
    /// Takes 64-bit words from the generator and rejects those in the
    /// incomplete final block of `len` values, so every index is exactly
    /// equally likely and the result is the same on 32-bit and 64-bit
    /// targets.
    ///
    /// # Arguments
    ///
    /// * `len` - Number of equally likely outcomes; must be at least 1. The
    ///   result is in `0..len`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::math::random::Pcg64Rng;
    ///
    /// let mut rng = Pcg64Rng::new(42, 0);
    /// assert!(rng.index(3) < 3);
    /// ```
    ///
    /// # Panics
    ///
    /// Panics when `len` is zero.
    pub fn index(&mut self, len: usize) -> usize {
        assert!(len > 0, "cannot draw an index from an empty range");
        let len = len as u64;
        // The number of words in the incomplete final block: 2^64 mod len.
        let excess = (u64::MAX % len + 1) % len;
        loop {
            let word = self.inner.next_u64();
            if word <= u64::MAX - excess {
                return (word % len) as usize;
            }
        }
    }

    /// Construct a reusable rejection sampler for uniform indices in `0..len`,
    /// hoisting the threshold calculation out of tight loops.
    ///
    /// Bit-identical to repeated calls to [`Self::index`] with the same `len`.
    ///
    /// # Arguments
    ///
    /// * `len` - Number of equally likely outcomes; must be at least 1.
    ///
    /// # Panics
    ///
    /// Panics when `len` is zero.
    #[inline]
    #[must_use]
    pub fn index_sampler(len: usize) -> Pcg64IndexSampler {
        assert!(len > 0, "cannot draw an index from an empty range");
        let len_u64 = len as u64;
        let excess = (u64::MAX % len_u64 + 1) % len_u64;
        Pcg64IndexSampler {
            len: len_u64,
            limit: u64::MAX - excess,
        }
    }
}

/// Precomputed unbiased index sampler for [`Pcg64Rng`], avoiding per-draw
/// remainder work when drawing repeatedly from a fixed range `0..len`.
#[derive(Clone, Copy, Debug)]
pub struct Pcg64IndexSampler {
    len: u64,
    limit: u64,
}

impl Pcg64IndexSampler {
    /// Draw an index uniformly from the configured range using `rng`.
    ///
    /// # Arguments
    ///
    /// * `rng` - Mutable [`Pcg64Rng`] stream providing 64-bit words.
    #[inline]
    pub fn sample(self, rng: &mut Pcg64Rng) -> usize {
        loop {
            let word = rng.inner.next_u64();
            if word <= self.limit {
                return (word % self.len) as usize;
            }
        }
    }
}

/// Transform a pair of independent half-open uniform draws into standard normal coordinates.
/// The finite binary64 grid bounds the radius by approximately 8.57.
///
/// # Arguments
///
/// * `u1` - Finite uniform coordinate in `[0,1)` selecting the radius. Zero gives a zero radius.
/// * `u2` - Finite uniform coordinate in `[0,1)` selecting the angle in turns.
#[inline]
pub fn box_muller(u1: f64, u2: f64) -> crate::Result<(f64, f64)> {
    if !(0.0..1.0).contains(&u1) || !(0.0..1.0).contains(&u2) {
        return Err(crate::Error::Validation(
            "Box–Muller coordinates must lie in [0, 1)".into(),
        ));
    }
    let radius = (-2.0 * (-u1).ln_1p()).sqrt();
    let (sin, cos) = (std::f64::consts::TAU * u2).sin_cos();
    Ok((radius * cos, radius * sin))
}
