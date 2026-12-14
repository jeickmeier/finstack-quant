//! Exercise boundary protocol for LSMC-priced callable rate exotics.

use crate::monte_carlo::pricer::basis::BasisFunctions;
use crate::monte_carlo::traits::Payoff;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Additional contract a `Payoff` must implement to be priced via LSMC
/// in [`crate::rates::hw1f::Hw1fLsmcPricer`].
///
/// The harness handles path simulation, discounting, and backward regression;
/// each product implements the three product-specific hooks below.
///
/// Implementors must also satisfy [`Payoff`]'s `Send + Sync + Clone` bounds
/// (required because the harness clones payoffs per-path and may simulate
/// paths across threads).
pub trait ExerciseBoundaryPayoff: Payoff {
    /// The intrinsic value (i.e., "what the issuer pays on call") at the
    /// specified exercise-date index, evaluated along a single path whose
    /// state at that date is `short_rate`.
    ///
    /// The returned amount is the **undiscounted value at the exercise date**
    /// (e.g. `notional * price_pct_of_par / 100` for a note callable at par). The LSMC
    /// harness discounts it to time 0 with the pathwise money-market
    /// numeraire `B(t_exercise)` — implementations must NOT pre-discount with
    /// the deterministic curve DF.
    ///
    /// # Arguments
    ///
    /// * `exercise_idx` - Zero-based index of the contractual call date.
    /// * `short_rate` - Simulated annual decimal short rate at the decision.
    /// * `currency` - Denomination of the immediate call settlement including accrued entitlements.
    fn intrinsic_at(
        &self,
        exercise_idx: usize,
        short_rate: f64,
        currency: Currency,
    ) -> finstack_quant_core::Result<Money>;

    /// Contractual date of immediate settlement, absent for model-time-only payoffs.
    ///
    /// # Arguments
    ///
    /// * `exercise_idx` - Zero-based position in the eligible exercise schedule.
    fn exercise_date(&self, exercise_idx: usize) -> Option<finstack_quant_core::dates::Date> {
        let _ = exercise_idx;
        None
    }

    /// Regression basis used for continuation-value estimation at the
    /// specified exercise date. A canonical implementation returns
    /// the degree-2 [`ShortRateBasis::row`] (`[1, r, r²]`). A longer basis
    /// can describe additional observed product state.
    ///
    /// # Arguments
    ///
    /// * `exercise_idx` - Zero-based index of the contractual call date.
    /// * `t_years` - Decision time in ACT/365F years since valuation.
    /// * `short_rate` - Annual decimal short rate observed on this path at the decision.
    fn continuation_basis(&self, exercise_idx: usize, t_years: f64, short_rate: f64) -> Vec<f64>;

    /// Declare whether the decision state is contractually identical on every path.
    ///
    /// # Arguments
    ///
    /// * `exercise_idx` - Zero-based decision index in contractual order.
    fn common_decision_state(&self, exercise_idx: usize) -> bool {
        let _ = exercise_idx;
        false
    }

    /// Whether the path has reached a state where exercise is not allowed
    /// (e.g., knocked out). When `true`, the path is excluded from the
    /// continuation-value regression.
    ///
    /// The harness calls this at each exercise date after `Payoff::on_event`
    /// has processed any events on that date. Products that track knockout
    /// state internally (e.g., via path-dependent flags updated inside
    /// `Payoff::on_event`) should return the current path's status from here.
    fn is_path_inactive(&self) -> bool {
        false
    }

    /// Time-0 pathwise PV of the cashflows occurring strictly **after** the
    /// specified exercise date (same pathwise-numeraire discounting as
    /// [`Payoff::value`]).
    ///
    /// The LSMC harness uses this to decompose the pathwise value into a
    /// pre-exercise component (coupons already paid, kept regardless of the
    /// exercise decision) and a post-exercise component (regressed against
    /// the continuation basis and replaced by the call amount on exercise).
    ///
    /// The harness calls this once per exercise-date index after the full
    /// forward pass, so implementations may rely on complete path state.
    ///
    /// The default returns the full [`Payoff::value`], which is exact for
    /// bullet payoffs (a single cashflow at maturity, after every exercise
    /// date). Payoffs with intermediate coupons MUST override this so that
    /// coupons paid before an exercise date are neither fed into the
    /// continuation regression nor dropped when the issuer calls.
    ///
    /// # Arguments
    ///
    /// * `exercise_idx` - Decision index separating retained cash from subsequent continuation cash.
    /// * `currency` - Denomination of the subsequent cashflows' time-zero present value.
    fn value_after(
        &self,
        exercise_idx: usize,
        currency: Currency,
    ) -> finstack_quant_core::Result<Money> {
        let _ = exercise_idx;
        self.value(currency)
    }
}

/// Fixed-date polynomial in the product's short-rate coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortRateBasis {
    degree: usize,
}

impl ShortRateBasis {
    /// Select a literal polynomial degree from zero to three.
    ///
    /// # Arguments
    ///
    /// * `degree` - Highest power of the rate coordinate, inclusive.
    pub fn new(degree: usize) -> finstack_quant_core::Result<Self> {
        if degree > 3 {
            return Err(finstack_quant_core::Error::Validation(
                "short-rate basis degree must be in 0..=3".into(),
            ));
        }
        Ok(Self { degree })
    }

    /// Evaluate the fixed-date polynomial.
    ///
    /// # Arguments
    ///
    /// * `state` - Product-specified short-rate coordinate in annual decimal rate units.
    pub fn row(&self, state: f64) -> Vec<f64> {
        let mut out = vec![0.0; self.num_basis()];
        self.evaluate(state, &mut out);
        out
    }
}

impl BasisFunctions for ShortRateBasis {
    fn num_basis(&self) -> usize {
        self.degree + 1
    }

    fn evaluate(&self, state: f64, out: &mut [f64]) {
        let mut power = 1.0;
        for column in &mut out[..self.num_basis()] {
            *column = power;
            power *= state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_date_columns_have_literal_degree() {
        for degree in 0..=3 {
            let basis = ShortRateBasis::new(degree).expect("valid degree");
            assert_eq!(basis.row(2.0), [1.0, 2.0, 4.0, 8.0][..=degree]);
        }
        assert!(ShortRateBasis::new(4).is_err());
    }
}
