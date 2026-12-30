//! Gauss-Hermite quadrature nodes, weights, and integration.

use super::adaptive::{DIRECT_SUM_LIMIT, quadrature_failure};
use crate::Error;
use crate::math::summation::NeumaierAccumulator;

/// Gauss-Hermite quadrature points and weights for numerical integration
/// over the standard normal distribution.
///
/// These are pre-computed for common quadrature orders to avoid runtime
/// computation of the nodes and weights.
#[derive(Debug)]
pub struct GaussHermiteQuadrature {
    /// Quadrature points (x-coordinates)
    points: &'static [f64],
    /// Quadrature weights
    weights: &'static [f64],
}

// Physicist's measure exp(-x²). Reproducible offline derivation in 100-digit
// Decimal arithmetic: H0=1, H1=2x, H(k+1)=2x Hk-2k H(k-1). Bracket roots
// of Hn on [-7,7] with step .01, keep exact zeros, bisect sign changes
// 300 times. At root x use weight sqrt(pi) 2^(n-1) n! / (n H(n-1)(x))².
// Round each root and weight once to binary64. The standard-normal map
// X=sqrt(2) x and division by sqrt(pi) belong only to integrate().

static GAUSS_HERMITE_5_POINTS: &[f64] = &[
    -2.0201828704560856,
    -0.9585724646138185,
    0.0,
    0.9585724646138185,
    2.0201828704560856,
];
static GAUSS_HERMITE_5_WEIGHTS: &[f64] = &[
    0.019_953_242_059_045_913,
    0.393_619_323_152_241_2,
    0.945_308_720_482_941_9,
    0.393_619_323_152_241_2,
    0.019_953_242_059_045_913,
];

static GAUSS_HERMITE_7_POINTS: &[f64] = &[
    -2.6519613568352334,
    -1.6735516287674714,
    -0.8162878828589647,
    0.0,
    0.8162878828589647,
    1.6735516287674714,
    2.6519613568352334,
];
static GAUSS_HERMITE_7_WEIGHTS: &[f64] = &[
    0.0009717812450995191,
    0.05451558281912703,
    0.4256072526101278,
    0.8102646175568073,
    0.4256072526101278,
    0.05451558281912703,
    0.0009717812450995191,
];

static GAUSS_HERMITE_10_POINTS: &[f64] = &[
    -3.4361591188377376,
    -2.5327316742327897,
    -1.7566836492998819,
    -1.0366108297895136,
    -0.3429013272237046,
    0.3429013272237046,
    1.0366108297895136,
    1.7566836492998819,
    2.5327316742327897,
    3.4361591188377376,
];
static GAUSS_HERMITE_10_WEIGHTS: &[f64] = &[
    7.640_432_855_232_62e-6,
    0.0013436457467812326,
    0.033_874_394_455_481_063,
    0.24013861108231468,
    0.610_862_633_735_325_8,
    0.610_862_633_735_325_8,
    0.24013861108231468,
    0.033_874_394_455_481_063,
    0.0013436457467812326,
    7.640_432_855_232_62e-6,
];

static GAUSS_HERMITE_15_POINTS: &[f64] = &[
    -4.499_990_707_309_392,
    -3.6699503734044527,
    -2.967_166_927_905_603,
    -2.3257324861738575,
    -1.7199925751864888,
    -1.1361155852109206,
    -0.5650695832555758,
    0.0,
    0.5650695832555758,
    1.1361155852109206,
    1.7199925751864888,
    2.3257324861738575,
    2.967_166_927_905_603,
    3.6699503734044527,
    4.499_990_707_309_392,
];
static GAUSS_HERMITE_15_WEIGHTS: &[f64] = &[
    1.522_475_804_253_517e-9,
    1.0591155477110667e-06,
    0.00010000444123249986,
    2.778_068_842_912_776e-3,
    0.030780033872546082,
    0.15848891579593574,
    0.41202868749889865,
    0.5641003087264176,
    0.41202868749889865,
    0.15848891579593574,
    0.030780033872546082,
    2.778_068_842_912_776e-3,
    0.00010000444123249986,
    1.0591155477110667e-06,
    1.522_475_804_253_517e-9,
];

static GAUSS_HERMITE_20_POINTS: &[f64] = &[
    -5.387_480_890_011_233,
    -4.603_682_449_550_744,
    -3.944_764_040_115_625,
    -3.3478545673832163,
    -2.7888060584281305,
    -2.2549740020892757,
    -1.7385377121165861,
    -1.234_076_215_395_323,
    -0.7374737285453944,
    -0.24534070830090124,
    0.24534070830090124,
    0.7374737285453944,
    1.234_076_215_395_323,
    1.7385377121165861,
    2.2549740020892757,
    2.7888060584281305,
    3.3478545673832163,
    3.944_764_040_115_625,
    4.603_682_449_550_744,
    5.387_480_890_011_233,
];
static GAUSS_HERMITE_20_WEIGHTS: &[f64] = &[
    2.2293936455341513e-13,
    4.3993409922731804e-10,
    1.0860693707692817e-07,
    7.802_556_478_532_064e-6,
    0.00022833863601635397,
    0.003243773342237862,
    0.024810520887463612,
    0.10901720602002332,
    0.28667550536283415,
    4.622_436_696_006_101e-1,
    4.622_436_696_006_101e-1,
    0.28667550536283415,
    0.10901720602002332,
    0.024810520887463612,
    0.003243773342237862,
    0.00022833863601635397,
    7.802_556_478_532_064e-6,
    1.0860693707692817e-07,
    4.3993409922731804e-10,
    2.2293936455341513e-13,
];

impl GaussHermiteQuadrature {
    /// Get the immutable physicist's Hermite nodes for this quadrature order.
    #[must_use]
    pub fn get_points(&self) -> &'static [f64] {
        self.points
    }

    /// Get the immutable weights for `exp(-x²)` integration, paired with the nodes.
    #[must_use]
    pub fn get_weights(&self) -> &'static [f64] {
        self.weights
    }

    /// Create a Gauss-Hermite quadrature with the specified order.
    ///
    /// This is the canonical constructor for Gauss-Hermite quadrature.
    ///
    /// # Arguments
    /// * `order` - Quadrature order (supported: 5, 7, 10, 15, 20)
    ///
    /// # Returns
    /// `Ok(Self)` if order is supported, `Err` with descriptive message otherwise.
    ///
    /// In exact arithmetic an order n rule integrates polynomials of degree
    /// up to 2n−1 under the standard normal measure. Rounded rules incur
    /// numerical error. Check the accuracy needed for each integrand separately.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the order is not
    /// one of the supported values (5, 7, 10, 15, 20).
    ///
    /// # Example
    ///
    /// ```rust
    /// use finstack_quant_core::math::integration::GaussHermiteQuadrature;
    ///
    /// let quad = GaussHermiteQuadrature::new(7)?;
    /// let integral = quad.integrate(|x| Ok(x * x))?;
    /// assert!((integral - 1.0).abs() < 0.1); // E[X²] = 1 for standard normal
    ///
    /// // Unsupported orders return Err
    /// assert!(GaussHermiteQuadrature::new(3).is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn new(order: usize) -> crate::Result<Self> {
        match order {
            5 => Ok(Self {
                points: GAUSS_HERMITE_5_POINTS,
                weights: GAUSS_HERMITE_5_WEIGHTS,
            }),
            7 => Ok(Self {
                points: GAUSS_HERMITE_7_POINTS,
                weights: GAUSS_HERMITE_7_WEIGHTS,
            }),
            10 => Ok(Self {
                points: GAUSS_HERMITE_10_POINTS,
                weights: GAUSS_HERMITE_10_WEIGHTS,
            }),
            15 => Ok(Self {
                points: GAUSS_HERMITE_15_POINTS,
                weights: GAUSS_HERMITE_15_WEIGHTS,
            }),
            20 => Ok(Self {
                points: GAUSS_HERMITE_20_POINTS,
                weights: GAUSS_HERMITE_20_WEIGHTS,
            }),
            _ => Err(crate::Error::Validation(format!(
                "Unsupported Gauss-Hermite quadrature order: {}. Supported orders are: 5, 7, 10, 15, 20",
                order
            ))),
        }
    }

    /// Expectation of `f(Z)` for a standard normal `Z`.
    ///
    /// The stored nodes and weights follow the physicists' Gauss-Hermite rule
    /// for `∫ e^{-z^2} g(z) dz`. This method converts that convention to a
    /// standard-normal expectation by evaluating `f(√2 z)` and dividing the
    /// weighted sum by `√π`. The normalized weights sum to one, so the result
    /// is a weighted average of the samples: samples too large for the
    /// unnormalized sum are averaged with normalized weights instead, and a
    /// representable expectation is not lost to overflow.
    ///
    /// # Arguments
    ///
    /// * `f` - Fallible integrand taking a standard normal variate, evaluated
    ///   once per node in increasing coordinate order. It must describe one
    ///   deterministic function for the whole call. The first error it returns
    ///   stops the rule and is returned unchanged.
    ///
    /// # Returns
    ///
    /// The finite approximation of `∫ f(x) φ(x) dx` over the real line, where
    /// `φ` is the standard normal density.
    ///
    /// # Errors
    ///
    /// Returns the callback's own error unchanged. Returns
    /// [`InputError::SolverConvergenceFailed`](crate::InputError::SolverConvergenceFailed) (a computation error) when a
    /// sample is NaN or infinite, when a nonzero weighted sample underflows to
    /// zero, or when the weighted sum is not representable; `iterations` is
    /// the number of callbacks made and `last_x` the coordinate concerned.
    ///
    /// # Example
    ///
    /// ```rust
    /// use finstack_quant_core::math::integration::GaussHermiteQuadrature;
    ///
    /// // E[Z²] = 1 for a standard normal Z.
    /// let quad = GaussHermiteQuadrature::new(7)?;
    /// let second_moment = quad.integrate(|x| Ok(x * x))?;
    /// assert!((second_moment - 1.0).abs() < 1e-12);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn integrate<F>(&self, mut f: F) -> Result<f64, Error>
    where
        F: FnMut(f64) -> Result<f64, Error>,
    {
        const RULE: &str = "GaussHermiteQuadrature::integrate";
        const NOT_REPRESENTABLE: &str = "weighted sum is not representable";
        let sqrt_2 = std::f64::consts::SQRT_2;
        let sqrt_pi = std::f64::consts::PI.sqrt();
        let order = self.points.len();
        let mut samples = [0.0_f64; MAX_HERMITE_ORDER];
        let mut direct = true;
        for (i, &z) in self.points.iter().enumerate() {
            let x = sqrt_2 * z;
            let sample = f(x)?;
            if !sample.is_finite() {
                return Err(quadrature_failure(
                    RULE,
                    i + 1,
                    f64::NAN,
                    x,
                    "integrand was not finite",
                ));
            }
            direct &= sample.abs() <= DIRECT_SUM_LIMIT;
            samples[i] = sample;
        }
        let mut acc = NeumaierAccumulator::new();
        for (i, &sample) in samples.iter().enumerate().take(order) {
            let weight = if direct {
                self.weights[i]
            } else {
                self.weights[i] / sqrt_pi
            };
            let term = weight * sample;
            let x = sqrt_2 * self.points[i];
            if sample != 0.0 && term == 0.0 {
                return Err(quadrature_failure(
                    RULE,
                    order,
                    f64::NAN,
                    x,
                    "a nonzero weighted sample underflowed to zero",
                ));
            }
            acc.add(term)
                .map_err(|_| quadrature_failure(RULE, order, f64::NAN, x, NOT_REPRESENTABLE))?;
        }
        let total = acc
            .get_total()
            .map_err(|_| quadrature_failure(RULE, order, f64::NAN, 0.0, NOT_REPRESENTABLE))?;
        let value = if direct { total / sqrt_pi } else { total };
        if !value.is_finite() || (total != 0.0 && value == 0.0) {
            return Err(quadrature_failure(
                RULE,
                order,
                f64::NAN,
                0.0,
                NOT_REPRESENTABLE,
            ));
        }
        Ok(value)
    }
}

/// Largest supported Gauss-Hermite order.
pub(super) const MAX_HERMITE_ORDER: usize = 20;
