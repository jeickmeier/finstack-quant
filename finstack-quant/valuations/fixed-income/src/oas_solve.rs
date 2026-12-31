//! OAS root search shared by callable loans and callable or puttable bonds.
//!
//! An option that can be exercised today makes the price flat: at every OAS
//! low enough for an issuer to call at once, the price is the call price, and
//! a search for that price can stop anywhere. Callers therefore solve on the
//! price with today's right withheld, which equals the price whenever the
//! right is not exercised, then restore the right and confirm the answer with
//! [`check_held_today`].

use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

/// OAS solve tolerance, in basis points.
const TOLERANCE_BP: f64 = 1e-6;
/// OAS solve iteration cap; Brent typically converges in 10-20.
const MAX_ITERATIONS: usize = 50;
/// Initial Brent bracket half-width, in basis points.
const INITIAL_BRACKET_BP: f64 = 1000.0;
/// Lowest OAS searched, in basis points.
const MIN_OAS_BP: f64 = -10_000.0;
/// Highest OAS searched, in basis points.
const MAX_OAS_BP: f64 = 20_000.0;
/// Smallest step of the search in [`largest_oas_bp`], in basis points.
const MIN_STEP_BP: f64 = 5.0;
/// Largest difference from the quote, as a fraction of it, at which an OAS
/// under call friction reproduces the quote: 5 cents per 100. A tighter limit
/// rejects ordinary quotes. On a seven-year loan quoted from 99.5 to 101, one
/// cent rejects one quote in eight. Five cents is worth 1 to 2 bp of OAS, below
/// the 10 bp by which the OAS moves with the number of tree steps.
const REPRICE_TOLERANCE: f64 = 5e-4;

/// Solve for the OAS, in basis points, at which `price` equals `target`.
///
/// # Arguments
///
/// * `price` - Settlement dirty value at an OAS in basis points, falling as
///   the OAS rises.
/// * `target` - Settlement dirty value of the quote, in the same currency.
pub(crate) fn solve_oas_bp(price: impl Fn(f64) -> Result<f64>, target: f64) -> Result<f64> {
    let root = BrentSolver::new(TOLERANCE_BP, MAX_ITERATIONS)?.solve(
        |oas_bp| Ok(price(oas_bp)? - target),
        0.0,
        MIN_OAS_BP,
        MAX_OAS_BP,
        INITIAL_BRACKET_BP,
        20,
    )?;
    // Convergence in spread space alone can land on a discontinuity.
    let residual = price(root)? - target;
    if !residual.is_finite() || residual.abs() > REPRICE_TOLERANCE * target.abs() {
        return Err(Error::Validation(format!(
            "OAS {root} bp misses settlement target {target} by {residual}"
        )));
    }
    Ok(root)
}

/// Search for the OAS, in basis points, at which a price with call friction
/// equals `target`, from the highest possible answer down.
///
/// Friction makes the price jump where the issuer starts to call, down at that
/// node and up at earlier nodes that are then held. A quote can therefore have
/// several OAS values, or none when a jump passes over it. A jump that misses the
/// quote by more than 5 cents per 100 is skipped.
///
/// Both limits come from the same instrument. A call never pays the holder more
/// than holding, so no answer lies above the OAS without calls. Friction only
/// moves the issuer away from its best exercise, which never lowers the price,
/// so no answer lies below the OAS without friction. With exercise unchanged,
/// lowering the OAS by `d` raises the price by at most `d * horizon` of its
/// value, which sets the step. A higher answer is missed when a jump back past
/// the quote follows it within [`MIN_STEP_BP`].
///
/// # Arguments
///
/// * `instrument` - Instrument name used in the error.
/// * `price` - Settlement dirty value at an OAS in basis points.
/// * `target` - Settlement dirty value of the quote, in the same currency.
/// * `limits_bp` - OAS without friction and OAS without calls, in basis points.
/// * `horizon` - Years to the last payment.
///
/// # Errors
///
/// Returns a validation error when the search finds no OAS that reproduces the
/// quote to 5 cents per 100.
pub(crate) fn largest_oas_bp(
    instrument: &str,
    price: impl Fn(f64) -> Result<f64>,
    target: f64,
    limits_bp: (f64, f64),
    horizon: f64,
) -> Result<f64> {
    // One step beyond each limit covers a root on the limit itself.
    let (lowest, mut upper) = (limits_bp.0 - MIN_STEP_BP, limits_bp.1 + MIN_STEP_BP);
    let mut gap = target - price(upper)?;
    while upper > lowest {
        let step = (10_000.0 * gap / (target.abs() * horizon)).max(MIN_STEP_BP);
        let lower = (upper - step).max(lowest);
        let next = target - price(lower)?;
        if gap > 0.0 && next <= 0.0 {
            let oas_bp = BrentSolver::new(TOLERANCE_BP, MAX_ITERATIONS)?.solve_in_bracket(
                |oas_bp| Ok(price(oas_bp)? - target),
                lower,
                upper,
            )?;
            if (price(oas_bp)? - target).abs() <= REPRICE_TOLERANCE * target.abs() {
                return Ok(oas_bp);
            }
        }
        (upper, gap) = (lower, next);
    }
    Err(Error::Validation(format!(
        "{instrument}: found no OAS that reproduces a settlement value of {target:.2}. Call \
         friction makes the price jump, and the jumps pass over this quote. A different \
         call_friction_cents or tree_steps moves them"
    )))
}

/// Confirm that no right is exercised today at the solved OAS.
///
/// # Arguments
///
/// * `instrument` - Instrument name used in the error.
/// * `oas_bp` - Solved OAS, in basis points.
/// * `target` - Settlement dirty value of the quote.
/// * `held_today` - Value at `oas_bp` with today's right withheld.
/// * `repriced` - Value at `oas_bp` with today's right live.
/// * `remedy` - Sentence naming the inputs that let the model reach the quote,
///   or an empty string when there are none.
///
/// # Errors
///
/// Returns a validation error when the right would be exercised today.
pub(crate) fn check_held_today(
    instrument: &str,
    oas_bp: f64,
    target: f64,
    held_today: f64,
    repriced: f64,
    remedy: &str,
) -> Result<()> {
    if (repriced - held_today).abs() > 1e-9 * target.abs() {
        let message = format!(
            "{instrument}: no OAS reproduces a settlement value of {target:.2}. The OAS that \
             would match it, {oas_bp:.2} bp, has the option exercised today for {repriced:.2}. \
             {remedy}"
        );
        return Err(Error::Validation(message.trim_end().to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Falls by 1 per 100 bp, and drops by 0.5 at every OAS below -100 bp.
    fn drops_below_minus_100(oas_bp: f64) -> Result<f64> {
        let jump = if oas_bp < -100.0 { -0.5 } else { 0.0 };
        Ok(100.0 - oas_bp / 100.0 + jump)
    }

    /// Falls by 1 per 100 bp, but is 0.5 higher from -120 to -100 bp.
    fn raised_from_minus_120_to_minus_100(oas_bp: f64) -> Result<f64> {
        let jump = if (-120.0..-100.0).contains(&oas_bp) {
            0.5
        } else {
            0.0
        };
        Ok(100.0 - oas_bp / 100.0 + jump)
    }

    #[test]
    fn the_largest_of_several_roots_is_returned() {
        // 100.8 is reached at -80 bp and again at -130 bp. 101.2 is above the
        // first peak of 101.0, so only -170 bp remains.
        for (quote, root) in [(100.8, -80.0), (101.2, -170.0)] {
            let oas = largest_oas_bp("X", drops_below_minus_100, quote, (-200.0, 40.0), 5.0)
                .expect("root");
            assert!((oas - root).abs() < 1e-6, "{quote}: {oas}");
        }
    }

    #[test]
    fn a_jump_past_the_quote_is_not_a_root() {
        // The price goes from 101.0 to 101.5 at -100 bp and back at -120 bp,
        // from 101.7 to 101.2. It passes 101.3 again at -130 bp, but 101.1
        // only by the jump.
        let price = raised_from_minus_120_to_minus_100;
        let oas = largest_oas_bp("X", price, 101.3, (-200.0, 40.0), 5.0).expect("root");
        assert!((oas + 130.0).abs() < 1e-6, "{oas}");
        let error = largest_oas_bp("X", price, 101.1, (-200.0, 40.0), 5.0)
            .expect_err("only a jump")
            .to_string();
        assert!(error.contains("the jumps pass over this quote"), "{error}");
    }

    #[test]
    fn a_root_on_either_limit_is_found() {
        for limits in [(-200.0, -80.0), (-80.0, 40.0)] {
            let oas = largest_oas_bp("X", drops_below_minus_100, 100.8, limits, 5.0).expect("root");
            assert!((oas + 80.0).abs() < 1e-6, "{limits:?}: {oas}");
        }
    }

    #[test]
    fn exercise_today_is_an_error() {
        check_held_today("X", -50.0, 100.0, 100.0, 100.0, "").expect("held");
        let error = check_held_today("X", -50.0, 100.0, 100.0, 99.99, "")
            .expect_err("exercised")
            .to_string();
        assert!(error.contains("exercised today for 99.99"), "{error}");
    }
}
