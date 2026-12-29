//! Haircut-based initial margin calculator.
//!
//! Standard methodology for repos and securities financing transactions
//! where IM is calculated as a percentage of collateral value.

use crate::Marginable;
use crate::calculators::traits::{ImCalculator, ImResult};
use crate::types::{CollateralAssetClass, EligibleCollateralSchedule, ImMethodology};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Result, types::CreditRating};

/// Margin period of risk in business days used for haircut-based repo IM.
pub const HAIRCUT_MPOR_DAYS: u32 = 2;

/// Haircut-based initial margin calculator.
///
/// Calculates IM based on collateral value and asset-class-specific haircuts.
/// This is the standard methodology for repos, securities lending, and
/// other secured financing transactions.
///
/// # Formula
///
/// ```text
/// IM = Collateral_Value × Haircut
/// Total_Haircut = Base_Haircut + FX_Addon (if currency mismatch)
/// ```
///
/// # BCBS-IOSCO Haircut Schedule
///
/// Standard haircuts by asset class:
/// - Cash: 0% (8% FX addon if currency mismatch)
/// - Government bonds ≤1yr: 0.5%
/// - Government bonds 1-5yr: 2%
/// - Government bonds >5yr: 4%
/// - Corporate bonds IG: 2-8%
/// - Equity: 15%
///
/// # Example
///
/// ```
/// use finstack_quant_core::{currency::Currency, money::Money};
/// # fn main() -> finstack_quant_core::Result<()> {
/// use finstack_quant_core::types::CreditRating;
/// use finstack_quant_margin::types::{CollateralAssetClass, EligibleCollateralSchedule};
/// use finstack_quant_margin::calculators::im::HaircutImCalculator;
/// let calc = HaircutImCalculator::from_schedule(EligibleCollateralSchedule::us_treasuries()?)
///     .with_collateral_terms(0.5, Some(CreditRating::AAA))?;
/// let collateral = Money::from((10_000_000_i64, Currency::USD));
/// let im = calc.calculate_for_collateral(
///     collateral, &CollateralAssetClass::GovernmentBonds, false, time::macros::date!(2025-01-02)
/// )?;
/// // The short Treasury band has a 0.5% haircut in the collateral currency.
/// assert_eq!(im.amount, Money::from((50_000_i64, Currency::USD)));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct HaircutImCalculator {
    /// Eligible collateral schedule with haircuts.
    eligible_collateral: EligibleCollateralSchedule,

    /// Default collateral asset class to assume.
    default_asset_class: CollateralAssetClass,

    /// Posted collateral currency. The FX add-on applies only when this is
    /// set and differs from the instrument's MTM currency.
    posted_collateral_currency: Option<finstack_quant_core::currency::Currency>,
    remaining_years: Option<f64>,
    rating: Option<CreditRating>,
}

impl HaircutImCalculator {
    /// Create a haircut calculator using the supplied collateral rules.
    ///
    /// # Arguments
    ///
    /// * `eligible_collateral` - Asset eligibility and haircut rules used to
    ///   value collateral and calculate initial margin on secured financing.
    #[must_use]
    pub fn from_schedule(eligible_collateral: EligibleCollateralSchedule) -> Self {
        Self {
            eligible_collateral,
            default_asset_class: CollateralAssetClass::GovernmentBonds,
            posted_collateral_currency: None,
            remaining_years: None,
            rating: None,
        }
    }

    /// Declare the posted collateral currency. The FX add-on is applied
    /// at calculation time when this currency differs from the
    /// instrument's MTM currency.
    ///
    /// # Arguments
    ///
    /// * `currency` - ISO-4217 currency of the posted collateral; triggers the
    ///   schedule's FX haircut add-on whenever it differs from the exposure
    ///   currency.
    #[must_use]
    pub fn with_posted_collateral_currency(
        mut self,
        currency: finstack_quant_core::currency::Currency,
    ) -> Self {
        self.posted_collateral_currency = Some(currency);
        self
    }

    /// Supply collateral terms used to enforce contractual eligibility.
    ///
    /// # Arguments
    ///
    /// * `remaining_years` - Finite nonnegative residual maturity in years.
    /// * `rating` - Current collateral credit rating; absence is accepted only for entries without a rating floor.
    ///
    /// # Errors
    ///
    /// Rejects negative or non-finite maturity.
    pub fn with_collateral_terms(
        mut self,
        remaining_years: f64,
        rating: Option<CreditRating>,
    ) -> Result<Self> {
        if !remaining_years.is_finite() || remaining_years < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "collateral maturity must be finite and nonnegative".into(),
            ));
        }
        self.remaining_years = Some(remaining_years);
        self.rating = rating;
        Ok(self)
    }

    fn matching_entry(
        &self,
        asset_class: &CollateralAssetClass,
    ) -> Result<&crate::types::CollateralEligibility> {
        for entry in &self.eligible_collateral.eligible {
            if &entry.asset_class != asset_class {
                continue;
            }
            if let Some(constraints) = &entry.maturity_constraints
                && !self
                    .remaining_years
                    .is_some_and(|years| constraints.is_satisfied(years))
            {
                continue;
            }
            if let Some(min_rating) = &entry.min_rating {
                let floor: CreditRating = min_rating.parse()?;
                if !self
                    .rating
                    .is_some_and(|rating| rating != CreditRating::NR && rating <= floor)
                {
                    continue;
                }
            }
            entry.validate()?;
            return Ok(entry);
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "collateral {asset_class} has no eligible entry for the supplied maturity and rating"
        )))
    }

    /// Set the default asset class assumed by [`ImCalculator::calculate`].
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Collateral asset class selected when the trait-based
    ///   IM path scales an instrument's explicit exposure base.
    #[must_use]
    pub fn with_default_asset_class(mut self, asset_class: CollateralAssetClass) -> Self {
        self.default_asset_class = asset_class;
        self
    }

    /// Eligible-collateral schedule the haircuts are read from.
    #[must_use]
    pub fn eligible_collateral(&self) -> &EligibleCollateralSchedule {
        &self.eligible_collateral
    }

    /// Default collateral asset class assumed by trait-based calculations.
    #[must_use]
    pub fn default_asset_class(&self) -> &CollateralAssetClass {
        &self.default_asset_class
    }

    /// Posted-collateral currency used to detect an FX mismatch, if declared.
    #[must_use]
    pub fn posted_collateral_currency(&self) -> Option<finstack_quant_core::currency::Currency> {
        self.posted_collateral_currency
    }

    /// Margin period of risk stamped on every result ([`HAIRCUT_MPOR_DAYS`]).
    #[must_use]
    pub fn mpor_days(&self) -> u32 {
        HAIRCUT_MPOR_DAYS
    }

    /// Calculate haircut IM for a given collateral value and asset class.
    ///
    /// # Arguments
    ///
    /// * `collateral_value` - Collateral market value.
    /// * `asset_class` - Collateral asset class used for haircut lookup and
    ///   the result breakdown key.
    /// * `currency_mismatch` - Explicit caller-provided indicator that the
    ///   posted collateral currency differs from the exposure currency; the
    ///   asset-class FX add-on is applied iff true.
    /// * `as_of` - Calculation date stored on the returned result.
    ///
    /// # Returns
    ///
    /// An [`ImResult`] with methodology [`ImMethodology::Haircut`], the
    /// canonical repo haircut MPOR, and one breakdown entry keyed by
    /// `asset_class`.
    ///
    /// # Errors
    ///
    /// Returns an error for negative collateral, missing maturity or rating required
    /// by the schedule, ineligible collateral, or invalid contractual haircuts.
    pub fn calculate_for_collateral(
        &self,
        collateral_value: Money,
        asset_class: &CollateralAssetClass,
        currency_mismatch: bool,
        as_of: Date,
    ) -> Result<ImResult> {
        if collateral_value.amount_decimal().is_sign_negative() {
            return Err(finstack_quant_core::Error::Validation(
                "collateral value must be finite and nonnegative".into(),
            ));
        }
        let entry = self.matching_entry(asset_class)?;
        let total_haircut = entry.total_haircut(currency_mismatch)?;

        let amount = collateral_value.checked_mul_f64(total_haircut)?;
        Ok(Self::result_from_amount(
            amount,
            as_of,
            asset_class.to_string(),
        ))
    }

    /// Get the decimal haircut for an asset class under the configured
    /// collateral terms.
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Collateral asset class matched against the schedule's
    ///   eligibility entries, respecting any maturity and rating terms set via
    ///   [`Self::with_collateral_terms`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if no schedule entry matches the asset class
    /// and configured maturity/rating terms, or if the matched entry is invalid.
    pub fn haircut_for(&self, asset_class: &CollateralAssetClass) -> Result<f64> {
        Ok(self.matching_entry(asset_class)?.haircut)
    }

    fn result_from_amount(
        amount: Money,
        as_of: Date,
        breakdown_key: impl Into<String>,
    ) -> ImResult {
        ImResult::with_single_breakdown(
            amount,
            ImMethodology::Haircut,
            as_of,
            HAIRCUT_MPOR_DAYS,
            breakdown_key,
        )
    }
}

impl ImCalculator for HaircutImCalculator {
    fn calculate(
        &self,
        instrument: &dyn Marginable,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<ImResult> {
        let collateral_value = super::require_im_exposure_base(
            "Haircut",
            instrument,
            context,
            as_of,
            "an explicit collateral exposure base",
        )?;

        let currency_mismatch = self
            .posted_collateral_currency
            .is_some_and(|c| c != collateral_value.currency());

        self.calculate_for_collateral(
            collateral_value,
            &self.default_asset_class,
            currency_mismatch,
            as_of,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;

    fn test_date() -> Date {
        Date::from_calendar_date(2024, time::Month::January, 1).expect("valid date")
    }

    #[test]
    fn haircut_calculation() {
        let calc = HaircutImCalculator::from_schedule(
            EligibleCollateralSchedule::us_treasuries().expect("registry should load"),
        )
        .with_collateral_terms(0.5, Some(CreditRating::AAA))
        .expect("terms");

        let collateral = Money::from((10_000_000_i64, Currency::USD));
        let im = calc
            .calculate_for_collateral(
                collateral,
                &CollateralAssetClass::GovernmentBonds,
                false,
                test_date(),
            )
            .expect("calculation ok");

        // Six-month Treasury, 50 bp haircut, no FX add-on.
        assert_eq!(im.amount, Money::from((50_000_i64, Currency::USD)));
    }

    #[test]
    fn fx_addon_applied() {
        let calc = HaircutImCalculator::from_schedule(
            EligibleCollateralSchedule::bcbs_standard().expect("registry should load"),
        )
        .with_collateral_terms(0.5, Some(CreditRating::AAA))
        .expect("terms");

        let collateral = Money::from((10_000_000_i64, Currency::USD));

        let im_no_fx = calc
            .calculate_for_collateral(collateral, &CollateralAssetClass::Cash, false, test_date())
            .expect("calculation ok");

        let im_with_fx = calc
            .calculate_for_collateral(collateral, &CollateralAssetClass::Cash, true, test_date())
            .expect("calculation ok");

        // Cash with FX mismatch should have 8% haircut
        assert_eq!(im_no_fx.amount.amount(), 0.0); // Cash has 0% haircut
        assert_eq!(im_with_fx.amount.amount(), 800_000.0); // 8% FX addon
    }

    #[test]
    fn calculate_respects_currency_mismatch_runtime_flag() {
        use crate::calculators::im::inputs::TradeInputs;
        use finstack_quant_core::market_data::context::MarketContext;
        use time::macros::date;

        let instrument = TradeInputs {
            id: "CASH",
            mtm: Money::from((25_000_i64, Currency::USD)),
            exposure: Some(Money::from((10_000_000_i64, Currency::USD))),
            sensitivities: crate::types::SimmSensitivities::new(Currency::USD),
        };
        let context = MarketContext::new();
        let as_of: Date = date!(2025 - 01 - 01);

        // No posted-collateral-currency declared → no FX addon, even
        // for an FX-sensitive asset class like cash.
        let calc_no_decl = HaircutImCalculator::from_schedule(
            EligibleCollateralSchedule::bcbs_standard().expect("registry should load"),
        )
        .with_default_asset_class(CollateralAssetClass::Cash);
        let im_same_currency = calc_no_decl
            .calculate(&instrument, &context, as_of)
            .expect("calculation ok");
        assert_eq!(
            im_same_currency.amount.amount(),
            0.0,
            "no posted-collateral-currency declared → no FX addon"
        );

        // Posted collateral currency matches MTM → no FX addon.
        let calc_match = HaircutImCalculator::from_schedule(
            EligibleCollateralSchedule::bcbs_standard().expect("registry should load"),
        )
        .with_default_asset_class(CollateralAssetClass::Cash)
        .with_posted_collateral_currency(Currency::USD);
        let im_match = calc_match
            .calculate(&instrument, &context, as_of)
            .expect("calculation ok");
        assert_eq!(
            im_match.amount.amount(),
            0.0,
            "posted USD == MTM USD → no FX addon"
        );

        // Posted collateral currency differs → FX addon applied.
        let calc_mismatch = HaircutImCalculator::from_schedule(
            EligibleCollateralSchedule::bcbs_standard().expect("registry should load"),
        )
        .with_default_asset_class(CollateralAssetClass::Cash)
        .with_posted_collateral_currency(Currency::EUR);
        let im_mismatch = calc_mismatch
            .calculate(&instrument, &context, as_of)
            .expect("calculation ok");
        assert_eq!(
            im_mismatch.amount.amount(),
            800_000.0,
            "posted EUR ≠ MTM USD → 8% FX addon applied to cash"
        );
    }

    #[test]
    fn calculate_uses_im_exposure_base_not_net_mtm() {
        use crate::calculators::im::inputs::TradeInputs;
        use finstack_quant_core::market_data::context::MarketContext;
        use time::macros::date;

        let repo = TradeInputs {
            id: "REPO",
            mtm: Money::zero(Currency::USD),
            exposure: Some(Money::from((100_000_000_i64, Currency::USD))),
            sensitivities: crate::types::SimmSensitivities::new(Currency::USD),
        };
        let calc = HaircutImCalculator::from_schedule(
            EligibleCollateralSchedule::bcbs_standard().expect("registry should load"),
        )
        .with_collateral_terms(0.5, Some(CreditRating::AAA))
        .expect("terms");
        let result = calc
            .calculate(&repo, &MarketContext::new(), date!(2025 - 01 - 01))
            .expect("haircut IM should calculate from exposure base");

        assert_eq!(result.amount, Money::from((500_000_i64, Currency::USD)));
    }

    #[test]
    fn calculate_for_collateral_enforces_combined_haircut_bound() {
        let boundary_schedule = EligibleCollateralSchedule {
            eligible: vec![crate::types::CollateralEligibility {
                asset_class: CollateralAssetClass::GovernmentBonds,
                min_rating: None,
                maturity_constraints: None,
                haircut: 0.92,
                fx_haircut_addon: 0.08,
                concentration_limit: None,
            }],
            default_haircut: None,
        };
        let calc_ok = HaircutImCalculator::from_schedule(boundary_schedule);
        let res = calc_ok
            .calculate_for_collateral(
                Money::from((1_000_000_i64, Currency::USD)),
                &CollateralAssetClass::GovernmentBonds,
                true,
                test_date(),
            )
            .expect("boundary 0.92 + 0.08 must succeed");
        assert_eq!(res.amount, Money::from((1_000_000_i64, Currency::USD)));

        let invalid_schedule = EligibleCollateralSchedule {
            eligible: vec![crate::types::CollateralEligibility {
                asset_class: CollateralAssetClass::GovernmentBonds,
                min_rating: None,
                maturity_constraints: None,
                haircut: 0.95,
                fx_haircut_addon: 0.08,
                concentration_limit: None,
            }],
            default_haircut: None,
        };
        let calc_bad = HaircutImCalculator::from_schedule(invalid_schedule);
        let err = calc_bad
            .calculate_for_collateral(
                Money::from((1_000_000_i64, Currency::USD)),
                &CollateralAssetClass::GovernmentBonds,
                true,
                test_date(),
            )
            .expect_err("combined haircut 0.95 + 0.08 must fail");
        assert!(
            err.to_string().contains("haircut") && err.to_string().contains("fx_haircut_addon")
        );
    }
}
