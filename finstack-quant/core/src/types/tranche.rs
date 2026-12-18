//! Original-pool tranche coordinates shared by credit models, pricing and calibration.

use crate::decimal::{decimal_to_f64_nearest, f64_to_decimal};
use crate::{Error, InputError, Result};
use rust_decimal::Decimal;

/// A literal strike in percentage points of original pool notional.
///
/// Numeric equality identifies a knot. All constructors normalize signed zero.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct TrancheStrike(f64);

impl TrancheStrike {
    /// Admit a literal percentage coordinate, including sub-one-percent strikes.
    ///
    /// # Arguments
    ///
    /// * `percent` - Finite percentage points in `[0, 100]`, e.g. `0.5` for 0.5%.
    pub fn from_percent(percent: f64) -> Result<Self> {
        if !(0.0..=100.0).contains(&percent) {
            return Err(Error::Validation(format!(
                "tranche strike must be finite and in [0, 100] percent, got {percent}"
            )));
        }
        Ok(Self(if percent == 0.0 { 0.0 } else { percent }))
    }

    /// Convert an original-pool calibration fraction to its percent knot.
    ///
    /// The shortest decimal representation is scaled before rounding to binary64.
    /// Thus `0.07` and `700` bp select exactly the same knot.
    ///
    /// # Arguments
    ///
    /// * `fraction` - Finite original-pool fraction in `[0, 1]` whose shortest
    ///   decimal representation fits the exact Decimal domain.
    pub fn from_fraction(fraction: f64) -> Result<Self> {
        Self::from_decimal_fraction(f64_to_decimal(fraction)?)
    }

    fn from_decimal_fraction(fraction: Decimal) -> Result<Self> {
        if !(Decimal::ZERO..=Decimal::ONE).contains(&fraction) {
            return Err(Error::Validation(format!(
                "tranche strike fraction must be in [0, 1], got {fraction}"
            )));
        }
        let percent = fraction
            .checked_mul(Decimal::from(100))
            .ok_or(InputError::ConversionOverflow)?;
        Self::from_percent(decimal_to_f64_nearest(percent))
    }

    /// Convert a scenario detachment in whole basis points to a percent knot.
    ///
    /// # Arguments
    ///
    /// * `bp` - Original-pool basis points in `[0, 10_000]`, e.g. `700` for 7%.
    pub fn from_bp(bp: i32) -> Result<Self> {
        Self::from_percent(f64::from(bp) / 100.0)
    }

    /// Return the exact stored percentage-point coordinate.
    pub const fn as_percent(self) -> f64 {
        self.0
    }
}

/// An ordered tranche with resolvable fractional boundaries and width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrancheInterval {
    attachment: TrancheStrike,
    detachment: TrancheStrike,
}

impl TrancheInterval {
    /// Validate the original strikes and the fractional geometry used for pricing.
    ///
    /// # Arguments
    ///
    /// * `attach_pct` - Lower boundary in percentage points of original pool
    ///   notional, at least zero and strictly below `detach_pct`.
    /// * `detach_pct` - Upper boundary in percentage points, at most 100.
    pub fn from_percent(attach_pct: f64, detach_pct: f64) -> Result<Self> {
        Self::new(
            TrancheStrike::from_percent(attach_pct)?,
            TrancheStrike::from_percent(detach_pct)?,
        )
    }

    /// Convert exact calibration fractions to a checked percentage interval.
    ///
    /// # Arguments
    ///
    /// * `attachment` - Original-pool fraction in `[0, 1)` below `detachment`.
    /// * `detachment` - Original-pool fraction in `(0, 1]` above `attachment`.
    pub fn from_decimal_fractions(attachment: Decimal, detachment: Decimal) -> Result<Self> {
        Self::new(
            TrancheStrike::from_decimal_fraction(attachment)?,
            TrancheStrike::from_decimal_fraction(detachment)?,
        )
    }

    fn new(attachment: TrancheStrike, detachment: TrancheStrike) -> Result<Self> {
        if attachment >= detachment {
            return Err(Error::Validation(format!(
                "tranche attachment must be strictly below detachment in percent, got {} and {}",
                attachment.as_percent(),
                detachment.as_percent()
            )));
        }
        let interval = Self {
            attachment,
            detachment,
        };
        if interval.width() == 0.0
            || interval.attachment() >= interval.detachment()
            || (interval.attachment_pct() > 0.0 && interval.attachment() == 0.0)
        {
            return Err(Error::Validation(
                "tranche boundary fractions must be distinct and preserve positive strikes and width".into(),
            ));
        }
        Ok(interval)
    }

    /// Return the lower strike as literal percentage points of the original pool.
    pub const fn attachment_pct(self) -> f64 {
        self.attachment.as_percent()
    }

    /// Return the upper strike as literal percentage points of the original pool.
    pub const fn detachment_pct(self) -> f64 {
        self.detachment.as_percent()
    }

    /// Return the lower strike as a fraction of the original pool.
    pub fn attachment(self) -> f64 {
        self.attachment_pct() / 100.0
    }

    /// Return the upper strike as a fraction of the original pool.
    pub fn detachment(self) -> f64 {
        self.detachment_pct() / 100.0
    }

    /// Return the positive fractional width, subtracting before scaling.
    pub fn width(self) -> f64 {
        (self.detachment_pct() - self.attachment_pct()) / 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_and_scenario_coordinates_agree_at_every_basis_point() {
        // Fixed original-pool coordinates, in bp, fractions and percentage points.
        for (bp, fraction, percent) in [
            (0, 0.0, 0.0),
            (1, 0.0001, 0.01),
            (50, 0.005, 0.5),
            (700, 0.07, 7.0),
            (1250, 0.125, 12.5),
            (9999, 0.9999, 99.99),
            (10_000, 1.0, 100.0),
        ] {
            assert_eq!(
                TrancheStrike::from_fraction(fraction)
                    .expect("quote")
                    .as_percent(),
                percent
            );
            assert_eq!(
                TrancheStrike::from_bp(bp).expect("scenario").as_percent(),
                percent
            );
        }
        // Check routing parity on the complete whole-bp grid.
        for bp in 0..=10_000 {
            let units = crate::types::Bps::new(bp);
            let quote = TrancheStrike::from_fraction(units.as_decimal()).expect("valid quote");
            let scenario = TrancheStrike::from_bp(bp).expect("valid scenario");
            assert_eq!(quote, scenario, "different knot for {bp} bp");
            assert_eq!(quote.as_percent(), units.as_percent());
        }
        for bp in [-1, 10_001] {
            assert!(TrancheStrike::from_bp(bp).is_err());
        }
        for invalid in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
            assert!(TrancheStrike::from_fraction(invalid).is_err());
        }
    }

    #[test]
    fn literal_percent_preserves_sub_one_percent_and_thin_layers() {
        let first_loss = TrancheInterval::from_percent(-0.0, 0.5).expect("half a percent");
        assert_eq!(first_loss.attachment_pct().to_bits(), 0);
        assert_eq!(first_loss.detachment(), 0.005);
        let thin = TrancheInterval::from_percent(3.0, 3.00000005).expect("thin layer");
        // Decimal difference of the exact binary64 boundaries, rounded once.
        assert_eq!(thin.width(), 5.000000014021566e-10);
        assert_eq!(thin.attachment(), 0.03);
        assert_eq!(thin.detachment_pct(), 3.00000005);
    }

    #[test]
    fn reject_invalid_or_unrepresentable_fractional_geometry() {
        for (a, d) in [
            (-0.1, 1.0),
            (0.0, 100.1),
            (7.0, 7.0),
            (7.0, 3.0),
            (f64::NAN, 3.0),
            (0.0, f64::INFINITY),
            (0.0, f64::from_bits(1)),
            (f64::from_bits(1), 3.0),
            (7.0, 7.0_f64.next_up()),
        ] {
            assert!(
                TrancheInterval::from_percent(a, d).is_err(),
                "{a} through {d}"
            );
        }
    }
}
