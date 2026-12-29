//! Variation margin calculator.
//!
//! Implements ISDA CSA variation margin calculation logic including
//! threshold, MTA, and rounding rules.

use crate::types::{CsaSpec, MarginCall, MarginTenor};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, adjust, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
use std::collections::{BTreeMap, BTreeSet};
use tracing::debug;

/// Tracks settled variation-margin collateral separately from agreed in-flight
/// transfers awaiting settlement on `settlement_date`.
///
/// Agreed calls are credited immediately in [`Self::credited_balance`] per
/// ISDA 2016 VM CSA pending-transfer rules (preventing duplicate calls and
/// oscillation under `settlement_lag >= 2`), while [`Self::settled_collateral`]
/// only updates once `settlement_date <= call_date`.
#[derive(Debug, Clone)]
struct VmSettlementLedger {
    settled_collateral: Money,
    pending_transfers: Vec<(Date, Money)>,
}

impl VmSettlementLedger {
    fn new(initial_collateral: Money) -> Self {
        Self {
            settled_collateral: initial_collateral,
            pending_transfers: Vec::new(),
        }
    }

    fn settle_due(&mut self, call_date: Date) -> Result<()> {
        let mut remaining = Vec::with_capacity(self.pending_transfers.len());
        for (settlement_date, delta) in self.pending_transfers.drain(..) {
            if settlement_date <= call_date {
                self.settled_collateral = self.settled_collateral.checked_add(delta)?;
            } else {
                remaining.push((settlement_date, delta));
            }
        }
        self.pending_transfers = remaining;
        Ok(())
    }

    fn credited_balance(&self) -> Result<Money> {
        let mut total = self.settled_collateral;
        for &(_, delta) in &self.pending_transfers {
            total = total.checked_add(delta)?;
        }
        Ok(total)
    }

    fn record_transfer(
        &mut self,
        call_date: Date,
        settlement_date: Date,
        signed_delta: Money,
    ) -> Result<()> {
        if settlement_date <= call_date {
            self.settled_collateral = self.settled_collateral.checked_add(signed_delta)?;
        } else {
            self.pending_transfers.push((settlement_date, signed_delta));
        }
        Ok(())
    }

    #[cfg(test)]
    fn settled_balance(&self) -> Money {
        self.settled_collateral
    }

    #[cfg(test)]
    fn pending_count(&self) -> usize {
        self.pending_transfers.len()
    }
}

/// Variation margin calculation result.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmResult {
    /// Call date: the requested valuation date rolled to the next business
    /// day of the CSA calendar (Following) when it is not one.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,

    /// Gross mark-to-market exposure
    pub gross_exposure: Money,

    /// Net exposure after applying threshold and independent amount
    pub net_exposure: Money,

    /// Amount to post to the counterparty, including returned collateral
    pub post_amount: Money,

    /// Amount to collect from the counterparty, including returned collateral
    pub collect_amount: Money,

    /// Settlement date for the margin transfer
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,

    /// CSA threshold applied symmetrically to `|gross_exposure|`, in the CSA
    /// base currency (non-negative).
    pub threshold: Money,

    /// CSA independent amount added to the threshold-adjusted exposure to
    /// give `net_exposure`, in the CSA base currency.
    pub independent_amount: Money,

    /// Signed collateral balance netted against `net_exposure`, exactly as
    /// passed to the calculator: positive when the desk holds collateral,
    /// negative when the desk has posted it.
    pub collateral_balance: Money,

    /// Signed credit support amount before the minimum-transfer test and
    /// rounding: `net_exposure − collateral_balance`. Positive means collect
    /// from the counterparty, negative means the desk pays (post or return).
    pub unrounded_call: Money,

    /// CSA minimum transfer amount in the CSA base currency. When
    /// `|unrounded_call| < mta`, no transfer is made and both `post_amount`
    /// and `collect_amount` are zero.
    pub mta: Money,

    /// CSA rounding increment in the CSA base currency. A transfer that
    /// passes the MTA test has its magnitude rounded to a multiple of this
    /// increment: up when `unrounded_call` has the same sign as
    /// `net_exposure` (a delivery), down otherwise (a return). Zero disables
    /// rounding.
    pub rounding_increment: Money,
}

impl VmResult {
    /// Get net cash outflow: post minus collect, positive when the desk pays.
    ///
    /// At most one of the two amounts is non-zero. With no transfer the
    /// result is a positive zero (`"0"` on the wire), never the Decimal
    /// negative zero that negating a zero collect amount would produce.
    #[must_use]
    pub fn net_margin(&self) -> Money {
        if self.collect_amount.amount() > 0.0 {
            self.collect_amount.checked_neg()
        } else {
            self.post_amount
        }
    }

    /// Check if a margin call is required.
    #[must_use]
    pub fn requires_call(&self) -> bool {
        self.post_amount.amount() > 0.0 || self.collect_amount.amount() > 0.0
    }
}

/// Variation margin calculator following ISDA CSA rules.
///
/// Calculates variation margin based on mark-to-market exposure,
/// applying threshold, MTA, independent amount, and rounding rules.
///
/// # ISDA CSA Formula
///
/// Credit support follows the CSA terms in [`crate::types::VmParameters`]
/// (symmetric threshold in `|Exposure|`, bilateral handling of signed
/// exposure, then MTA and rounding). Delivery and collection amounts split
/// that signed amount by cashflow direction.
///
/// # Example
///
/// ```
/// use finstack_quant_margin::calculators::VmCalculator;
/// use finstack_quant_margin::types::CsaSpec;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::Date;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let csa = CsaSpec::usd_regulatory("USD-OIS")?;
/// let calc = VmCalculator::new(csa);
///
/// let exposure = Money::from((5_000_000_i64, Currency::USD));
/// let posted = Money::from((3_000_000_i64, Currency::USD));
/// let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("valid");
///
/// let result = calc.calculate(exposure, posted, as_of)?;
/// assert_eq!(result.collect_amount, Money::from((2_000_000_i64, Currency::USD)));
/// assert_eq!(result.post_amount, Money::zero(Currency::USD));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct VmCalculator {
    csa: CsaSpec,
}

impl VmCalculator {
    /// Borrow the agreement applied to every calculation and generated margin call.
    #[must_use]
    pub fn get_csa(&self) -> &CsaSpec {
        &self.csa
    }

    fn calendar_for_csa(&self) -> Result<&'static dyn finstack_quant_core::dates::HolidayCalendar> {
        calendar_by_id_strict(&self.csa.calendar_id)
    }

    fn add_business_days(&self, date: Date, days: i32) -> Result<Date> {
        if days == 0 {
            return Ok(date);
        }
        date.add_business_days(days, self.calendar_for_csa()?)
    }

    fn adjust_to_business_day(&self, date: Date) -> Result<Date> {
        adjust(
            date,
            BusinessDayConvention::Following,
            self.calendar_for_csa()?,
        )
    }

    /// Create a new VM calculator with the given CSA specification.
    ///
    /// # Arguments
    ///
    /// * `csa` - CSA specification supplying the base currency, holiday
    ///   calendar, VM threshold, MTA, rounding increment, independent amount,
    ///   call frequency, and settlement lag.
    #[must_use]
    pub fn new(csa: CsaSpec) -> Self {
        Self { csa }
    }

    /// Calculate variation margin given current exposure and posted collateral.
    ///
    /// # Arguments
    ///
    /// * `exposure` - Current mark-to-market exposure (positive = counterparty owes us)
    /// * `posted_collateral` - Signed collateral balance, positive held and negative posted, including pending agreed calls.
    /// * `as_of` - Valuation date. A date that is not a business day of the
    ///   CSA calendar (`calendar_id`) is rolled Following, so the call is made
    ///   on the next business day and settles `settlement_lag` business days
    ///   after that.
    ///
    /// # Returns
    ///
    /// [`VmResult`] with desk post and collect amounts, dated on the call
    /// business day.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the CSA is invalid, an amount is not in
    /// the CSA base currency, or the CSA calendar is not registered.
    pub fn calculate(
        &self,
        exposure: Money,
        posted_collateral: Money,
        as_of: Date,
    ) -> Result<VmResult> {
        self.csa.validate()?;
        let currency = self.csa.base_currency;

        crate::metrics::ensure_same_currency("VM exposure", currency, exposure.currency())?;
        crate::metrics::ensure_same_currency(
            "VM collateral",
            currency,
            posted_collateral.currency(),
        )?;

        let vm_params = &self.csa.vm_params;
        let steps = vm_params.margin_call_steps(exposure, posted_collateral)?;
        let net_call = steps.call;
        let (post, collect) = if net_call.amount_decimal().is_sign_negative() {
            (net_call.checked_neg(), Money::zero(currency))
        } else {
            (Money::zero(currency), net_call)
        };

        let call_date = self.adjust_to_business_day(as_of)?;
        let settlement_date = self.calculate_settlement_date(call_date)?;

        Ok(VmResult {
            date: call_date,
            gross_exposure: exposure,
            net_exposure: steps.required,
            post_amount: post,
            collect_amount: collect,
            settlement_date,
            threshold: vm_params.threshold,
            independent_amount: vm_params.independent_amount,
            collateral_balance: posted_collateral,
            unrounded_call: steps.unrounded,
            mta: vm_params.mta,
            rounding_increment: vm_params.rounding,
        })
    }

    /// Generate a series of margin calls from an exposure time series.
    ///
    /// Enforces the CSA's [`MarginTenor`] call frequency and tracks settled
    /// collateral separately from in-flight agreed transfers settling at
    /// `call_date + settlement_lag` business days. Pending agreed calls are
    /// credited in the effective collateral balance per ISDA 2016 VM CSA
    /// pending-transfer conventions so multi-day settlement lags (`T+2` or
    /// longer) do not double-call or oscillate before settlement.
    ///
    /// # Arguments
    ///
    /// * `exposures` - Time series of `(valuation_date, exposure)` pairs in the
    ///   CSA base currency with strictly increasing valuation dates. Each date
    ///   is rolled Following on the CSA calendar, as in [`Self::calculate`].
    ///   Under periodic tenors (`Daily`, `Weekly`, `Monthly`), only
    ///   observations whose effective call date falls on a scheduled call date
    ///   from [`Self::margin_call_dates`] (at most once per scheduled call
    ///   date) are evaluated; under [`MarginTenor::OnDemand`], every
    ///   observation is evaluated.
    /// * `initial_collateral` - Initial settled signed collateral balance in
    ///   the CSA base currency: positive held, negative posted.
    ///
    /// # Returns
    ///
    /// Vector of [`MarginCall`] events, each dated on a business day of the
    /// CSA calendar.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the CSA or its calendar is invalid, if
    /// `initial_collateral` or any exposure (including on off-schedule days)
    /// is not in the CSA base currency, or if `exposures` dates are not
    /// strictly increasing.
    pub fn generate_margin_calls(
        &self,
        exposures: &[(Date, Money)],
        initial_collateral: Money,
    ) -> Result<Vec<MarginCall>> {
        self.csa.validate()?;
        self.calendar_for_csa()?;
        crate::metrics::ensure_same_currency(
            "VM collateral",
            self.csa.base_currency,
            initial_collateral.currency(),
        )?;
        let (Some(&(first_date, _)), Some(&(last_val_date, _))) =
            (exposures.first(), exposures.last())
        else {
            return Ok(Vec::new());
        };
        for pair in exposures.windows(2) {
            if pair[1].0 <= pair[0].0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "VM exposures must have strictly increasing valuation dates: {} is not after {}",
                    pair[1].0, pair[0].0
                )));
            }
        }
        for &(_, exposure) in exposures {
            crate::metrics::ensure_same_currency(
                "VM exposure",
                self.csa.base_currency,
                exposure.currency(),
            )?;
        }

        let observations: Vec<(Date, Date, Money)> =
            if matches!(self.csa.vm_params.frequency, MarginTenor::OnDemand) {
                let mut obs = Vec::with_capacity(exposures.len());
                for &(val_date, exposure) in exposures {
                    obs.push((self.adjust_to_business_day(val_date)?, val_date, exposure));
                }
                obs
            } else {
                let last_call_date = self.adjust_to_business_day(last_val_date)?;
                let scheduled: BTreeSet<Date> = self
                    .margin_call_dates(first_date, last_call_date)?
                    .into_iter()
                    .collect();
                // Exposures are strictly increasing in val_date, so overwriting
                // on rolled call_date keeps the latest mark for that day.
                let mut coalesced: BTreeMap<Date, (Date, Money)> = BTreeMap::new();
                for &(val_date, exposure) in exposures {
                    let call_date = self.adjust_to_business_day(val_date)?;
                    if scheduled.contains(&call_date) {
                        coalesced.insert(call_date, (val_date, exposure));
                    }
                }
                coalesced
                    .into_iter()
                    .map(|(call_date, (val_date, exposure))| (call_date, val_date, exposure))
                    .collect()
            };

        let mut calls = Vec::new();
        let mut ledger = VmSettlementLedger::new(initial_collateral);

        for (call_date, val_date, exposure) in observations {
            ledger.settle_due(call_date)?;
            let credited_collateral = ledger.credited_balance()?;
            let result = self.calculate(exposure, credited_collateral, val_date)?;

            if result.requires_call() {
                let settlement_date = result.settlement_date;

                if result.post_amount.amount() > 0.0 {
                    debug!(date = %result.date, amount = result.post_amount.amount(), "VM post margin call");
                    calls.push(MarginCall::vm_post(
                        result.date,
                        settlement_date,
                        result.post_amount,
                        exposure,
                        self.csa.vm_params.threshold,
                        self.csa.vm_params.mta,
                    ));
                    ledger.record_transfer(
                        result.date,
                        settlement_date,
                        result.post_amount.checked_neg(),
                    )?;
                } else if result.collect_amount.amount() > 0.0 {
                    debug!(date = %result.date, amount = result.collect_amount.amount(), "VM collect margin call");
                    calls.push(MarginCall::vm_collect(
                        result.date,
                        settlement_date,
                        result.collect_amount,
                        exposure,
                        self.csa.vm_params.threshold,
                        self.csa.vm_params.mta,
                    ));
                    ledger.record_transfer(result.date, settlement_date, result.collect_amount)?;
                }
            }
        }

        Ok(calls)
    }

    /// Generate contractual margin call business dates within an inclusive window.
    ///
    /// Every returned date is a business day on the CSA calendar satisfying
    /// `start <= date <= end`. Weekend-only or holiday-only windows return an
    /// empty vector rather than rolling past `end`.
    ///
    /// # Arguments
    ///
    /// * `start` - Inclusive start date of the schedule window (and unadjusted
    ///   cadence anchor for [`MarginTenor::Weekly`] and [`MarginTenor::Monthly`]).
    /// * `end` - Inclusive end date of the schedule window; must satisfy
    ///   `start <= end`.
    ///
    /// # Returns
    ///
    /// Chronologically ordered business days in `[start, end]` matching the
    /// CSA's [`MarginTenor`]: every business day for `Daily`, weekly/monthly
    /// Following-adjusted anchor dates inside `[start, end]` for `Weekly` and
    /// `Monthly`, or the first (`Following`) and last (`Preceding`) business
    /// days in `[start, end]` for `OnDemand`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `start > end`, if the CSA holiday
    /// calendar is not registered, or if calendar arithmetic overflows.
    pub fn margin_call_dates(&self, start: Date, end: Date) -> Result<Vec<Date>> {
        let cal = self.calendar_for_csa()?;
        if start > end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "VM margin_call_dates requires start ({start}) <= end ({end})"
            )));
        }

        let mut dates = Vec::new();
        let adjusted_start = adjust(start, BusinessDayConvention::Following, cal)?;
        if matches!(self.csa.vm_params.frequency, MarginTenor::OnDemand) {
            let adjusted_end = adjust(end, BusinessDayConvention::Preceding, cal)?;
            if adjusted_start > adjusted_end {
                return Ok(dates);
            }
            dates.push(adjusted_start);
            if adjusted_end != adjusted_start {
                dates.push(adjusted_end);
            }
            return Ok(dates);
        }
        if matches!(self.csa.vm_params.frequency, MarginTenor::Daily) {
            let mut current = adjusted_start;
            while current <= end {
                dates.push(current);
                current = current.add_business_days(1, cal)?;
            }
            return Ok(dates);
        }

        // Weekly/monthly contracts retain their unadjusted roll anchor. If a
        // holiday moves one call date, the adjustment must not permanently
        // move every later contractual date.
        let mut period = 0_i32;
        loop {
            let contractual = match self.csa.vm_params.frequency {
                MarginTenor::Weekly => {
                    let Some(date) = start.checked_add(time::Duration::weeks(i64::from(period)))
                    else {
                        break;
                    };
                    date
                }
                MarginTenor::Monthly => start.add_months(period)?,
                MarginTenor::Daily | MarginTenor::OnDemand => return Ok(dates),
            };
            if contractual > end {
                break;
            }
            let adjusted = adjust(contractual, BusinessDayConvention::Following, cal)?;
            if adjusted <= end && dates.last().copied() != Some(adjusted) {
                dates.push(adjusted);
            }
            period = period.checked_add(1).ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "margin-call schedule period overflow".into(),
                )
            })?;
        }

        Ok(dates)
    }

    /// Calculate settlement date based on lag.
    fn calculate_settlement_date(&self, call_date: Date) -> Result<Date> {
        let lag = self.csa.vm_params.settlement_lag as i32;
        self.add_business_days(call_date, lag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MarginCallType;
    use crate::types::{EligibleCollateralSchedule, VmParameters};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::types::CurveId;
    use time::Month;

    fn test_date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), d)
            .expect("valid date")
    }

    fn threshold_csa() -> CsaSpec {
        CsaSpec {
            id: "TEST".to_string(),
            base_currency: Currency::USD,
            calendar_id: "usny".to_string(),
            vm_params: VmParameters::with_threshold(
                Money::from((1_000_000_i64, Currency::USD)),
                Money::from((100_000_i64, Currency::USD)),
            ),
            im_params: None,
            eligible_collateral: EligibleCollateralSchedule::default(),
            collateral_curve_id: CurveId::new("USD-OIS"),
        }
    }

    #[test]
    fn vm_calculator_no_threshold() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa);

        let exposure = Money::from((5_000_000_i64, Currency::USD));
        let posted = Money::from((3_000_000_i64, Currency::USD));
        let result = calc
            .calculate(exposure, posted, test_date(2025, 1, 15))
            .expect("calc ok");

        // With zero threshold, delivery = exposure - posted = 2M
        assert_eq!(result.collect_amount.amount(), 2_000_000.0);
        assert_eq!(result.post_amount.amount(), 0.0);
    }

    #[test]
    fn vm_calculator_bilateral_negative_exposure_delivery() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa);

        let exposure = Money::from((-2_000_000_i64, Currency::USD));
        let posted = Money::from((0_i64, Currency::USD));
        let result = calc
            .calculate(exposure, posted, test_date(2025, 1, 15))
            .expect("calc ok");

        assert_eq!(result.post_amount.amount(), 2_000_000.0);
        assert_eq!(result.collect_amount.amount(), 0.0);
    }

    #[test]
    fn vm_calculator_with_threshold() {
        let csa = threshold_csa();
        let calc = VmCalculator::new(csa);

        // Exposure below threshold: no margin call
        let exposure = Money::from((500_000_i64, Currency::USD));
        let posted = Money::from((0_i64, Currency::USD));
        let result = calc
            .calculate(exposure, posted, test_date(2025, 1, 15))
            .expect("calc ok");

        assert_eq!(result.post_amount.amount(), 0.0);
        assert!(!result.requires_call());
    }

    #[test]
    fn vm_calculator_return_excess() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa);

        // Exposure dropped, have excess collateral
        let exposure = Money::from((1_000_000_i64, Currency::USD));
        let posted = Money::from((3_000_000_i64, Currency::USD));
        let result = calc
            .calculate(exposure, posted, test_date(2025, 1, 15))
            .expect("calc ok");

        // Return = posted - required = 3M - 1M = 2M
        assert_eq!(result.collect_amount.amount(), 0.0);
        assert_eq!(result.post_amount.amount(), 2_000_000.0);
    }

    #[test]
    fn vm_delivery_at_exact_rounding_boundary_does_not_gain_an_increment() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        csa.vm_params.mta = Money::zero(Currency::USD);
        let calc = VmCalculator::new(csa);
        let usd = |s| Money::from_decimal_str(s, Currency::USD).expect("exact USD amount");
        let posted = usd("17382.21");
        for (exposure, unrounded, collect) in [
            ("67382.20", "49999.99", "50000"),
            ("67382.21", "50000", "50000"),
            ("67382.22", "50000.01", "60000"),
        ] {
            let result = calc
                .calculate(usd(exposure), posted, test_date(2025, 1, 15))
                .expect("call");
            assert_eq!(result.unrounded_call, usd(unrounded));
            assert_eq!(result.collect_amount, usd(collect));
        }
    }

    #[test]
    fn vm_calculator_below_mta() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load"); // MTA = 500K
        let calc = VmCalculator::new(csa);

        let exposure = Money::from((300_000_i64, Currency::USD));
        let posted = Money::from((0_i64, Currency::USD));
        let result = calc
            .calculate(exposure, posted, test_date(2025, 1, 15))
            .expect("calc ok");

        // 300K < 500K MTA, no call
        assert!(!result.requires_call());
    }

    #[test]
    fn vm_calculator_matches_vm_params() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa.clone());
        let as_of = test_date(2025, 1, 15);

        let exposure = Money::from((2_000_000_i64, Currency::USD));
        let posted = Money::from((0_i64, Currency::USD));

        let params_call = csa
            .vm_params
            .margin_call_steps(exposure, posted)
            .expect("matching currencies should succeed")
            .call;
        let result = calc.calculate(exposure, posted, as_of).expect("calc ok");

        assert_eq!(params_call, Money::from((2_000_000_i64, Currency::USD)));
        assert_eq!(
            result.collect_amount,
            Money::from((2_000_000_i64, Currency::USD))
        );
        assert_eq!(result.post_amount.amount(), 0.0);

        // Now flip to a return scenario
        let exposure = Money::from((500_000_i64, Currency::USD));
        let posted = Money::from((3_000_000_i64, Currency::USD));

        let params_call = csa
            .vm_params
            .margin_call_steps(exposure, posted)
            .expect("matching currencies should succeed")
            .call;
        let result = calc.calculate(exposure, posted, as_of).expect("calc ok");

        assert_eq!(result.collect_amount.amount(), 0.0);
        assert_eq!(params_call, Money::from((-2_500_000_i64, Currency::USD)));
        assert_eq!(
            result.post_amount,
            Money::from((2_500_000_i64, Currency::USD))
        );
    }

    #[test]
    fn vm_result_reports_each_step_for_delivery_return_and_mta() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        csa.vm_params.threshold = Money::from((1_000_000_i64, Currency::USD));
        csa.vm_params.independent_amount = Money::from((250_000_i64, Currency::USD));
        csa.vm_params.mta = Money::from((500_000_i64, Currency::USD));
        csa.vm_params.rounding = Money::from((100_000_i64, Currency::USD));
        let calc = VmCalculator::new(csa.clone());
        let as_of = test_date(2025, 1, 15);

        // CSA worksheet in USD. Threshold 1m, IA +250k, MTA 500k, 100k increments.
        for (exposure, collateral, required, unrounded, collect, post) in [
            (
                5_234_567.0,
                1_000_000.0,
                4_484_567.0,
                3_484_567.0,
                3_500_000.0,
                0.0,
            ),
            (
                1_500_000.0,
                3_034_567.0,
                750_000.0,
                -2_284_567.0,
                0.0,
                2_200_000.0,
            ),
            (1_600_000.0, 600_000.0, 850_000.0, 250_000.0, 0.0, 0.0),
            (
                -4_321_000.0,
                -1_000_000.0,
                -3_071_000.0,
                -2_071_000.0,
                0.0,
                2_100_000.0,
            ),
        ] {
            let exposure = Money::new(exposure, Currency::USD).expect("money");
            let collateral = Money::new(collateral, Currency::USD).expect("money");
            let r = calc.calculate(exposure, collateral, as_of).expect("calc");

            assert_eq!(r.threshold, csa.vm_params.threshold);
            assert_eq!(r.independent_amount, csa.vm_params.independent_amount);
            assert_eq!(r.mta, csa.vm_params.mta);
            assert_eq!(r.rounding_increment, csa.vm_params.rounding);
            assert_eq!(r.collateral_balance, collateral);

            assert_eq!(r.gross_exposure, exposure);
            assert_eq!(r.net_exposure.amount(), required);
            assert_eq!(r.unrounded_call.amount(), unrounded);
            assert_eq!(r.collect_amount.amount(), collect);
            assert_eq!(r.post_amount.amount(), post);
        }
    }

    #[test]
    fn generate_margin_call_series() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa);

        let exposures = vec![
            (
                test_date(2025, 1, 15),
                Money::from((1_000_000_i64, Currency::USD)),
            ),
            (
                test_date(2025, 1, 16),
                Money::from((2_000_000_i64, Currency::USD)),
            ),
            (
                test_date(2025, 1, 17),
                Money::from((1_500_000_i64, Currency::USD)),
            ),
        ];

        let calls = calc
            .generate_margin_calls(&exposures, Money::from((0_i64, Currency::USD)))
            .expect("margin calls ok");

        // Three calls: 2 deliveries (1M, then 1M more), then 1 return (0.5M excess)
        assert_eq!(calls.len(), 3);
        // New York settles Friday's call after the Martin Luther King Jr. holiday.
        for (call, (day, settlement, amount)) in calls.iter().zip([
            (15, 16, 1_000_000_i64),
            (16, 17, 1_000_000),
            (17, 21, 500_000),
        ]) {
            assert_eq!(call.call_date, test_date(2025, 1, day));
            assert_eq!(call.settlement_date, test_date(2025, 1, settlement));
            assert_eq!(call.amount, Money::from((amount, Currency::USD)));
        }
        assert_eq!(calls[0].call_type, MarginCallType::VariationMarginCollect);
        assert_eq!(calls[1].call_type, MarginCallType::VariationMarginCollect);
        assert_eq!(calls[2].call_type, MarginCallType::VariationMarginPost);
    }

    #[test]
    fn generate_margin_calls_tracks_negative_exposure_as_signed_collateral() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa);

        let exposures = vec![
            (
                test_date(2025, 1, 15),
                Money::from((-2_000_000_i64, Currency::USD)),
            ),
            (
                test_date(2025, 1, 16),
                Money::from((-2_000_000_i64, Currency::USD)),
            ),
            (
                test_date(2025, 1, 17),
                Money::from((-2_000_000_i64, Currency::USD)),
            ),
        ];

        let calls = calc
            .generate_margin_calls(&exposures, Money::from((0_i64, Currency::USD)))
            .expect("margin calls ok");

        assert_eq!(
            calls.len(),
            1,
            "persistent deficit should not be called repeatedly"
        );
        assert_eq!(calls[0].call_type, MarginCallType::VariationMarginPost);
        assert_eq!(calls[0].amount, Money::from((2_000_000_i64, Currency::USD)));
    }

    #[test]
    fn on_demand_margin_call_dates_do_not_loop_when_start_equals_end() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        csa.vm_params.frequency = MarginTenor::OnDemand;
        let calc = VmCalculator::new(csa);

        let date = test_date(2025, 1, 15);
        let dates = calc.margin_call_dates(date, date).expect("call dates");

        assert_eq!(dates, vec![date]);
    }

    #[test]
    fn settlement_lag_uses_business_days() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load"); // settlement_lag = 1
        let calc = VmCalculator::new(csa);
        let friday = test_date(2025, 1, 10);
        let exposure = Money::from((1_000_000_i64, Currency::USD));
        let posted = Money::from((0_i64, Currency::USD));

        let result = calc.calculate(exposure, posted, friday).expect("calc ok");
        // T+1 business day from Friday should be Monday.
        assert_eq!(result.settlement_date, test_date(2025, 1, 13));
    }

    #[test]
    fn daily_margin_call_dates_skip_weekends() {
        let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let calc = VmCalculator::new(csa);
        let dates = calc
            .margin_call_dates(test_date(2025, 1, 10), test_date(2025, 1, 14))
            .expect("call dates");
        assert_eq!(
            dates,
            vec![
                test_date(2025, 1, 10),
                test_date(2025, 1, 13),
                test_date(2025, 1, 14)
            ]
        );
    }

    #[test]
    fn weekly_calls_preserve_calendar_cadence_across_holidays() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        csa.vm_params.frequency = MarginTenor::Weekly;
        let calc = VmCalculator::new(csa);
        let dates = calc
            .margin_call_dates(test_date(2025, 6, 27), test_date(2025, 7, 11))
            .expect("weekly dates");
        assert_eq!(
            dates,
            vec![
                test_date(2025, 6, 27),
                test_date(2025, 7, 7),  // Independence Day rolls following.
                test_date(2025, 7, 11), // Subsequent call keeps Friday anchor.
            ]
        );
    }

    #[test]
    fn monthly_calls_preserve_end_of_month_anchor() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        csa.vm_params.frequency = MarginTenor::Monthly;
        let calc = VmCalculator::new(csa);
        let dates = calc
            .margin_call_dates(test_date(2025, 1, 31), test_date(2025, 3, 31))
            .expect("monthly dates");
        assert_eq!(
            dates,
            vec![
                test_date(2025, 1, 31),
                test_date(2025, 2, 28),
                test_date(2025, 3, 31),
            ]
        );
    }

    #[test]
    fn invalid_contractual_calendar_is_an_error() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        csa.calendar_id = "missing-calendar".to_string();
        let calc = VmCalculator::new(csa);
        assert!(
            calc.margin_call_dates(test_date(2025, 1, 17), test_date(2025, 1, 24))
                .is_err()
        );
    }

    #[test]
    fn settlement_ledger_separates_settled_from_pending_until_settlement_date() {
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let mut ledger = VmSettlementLedger::new(usd(0));

        // T+0 settles immediately into settled_balance with zero pending transfers.
        ledger
            .record_transfer(test_date(2025, 1, 13), test_date(2025, 1, 13), usd(500_000))
            .expect("t+0 record");
        assert_eq!(ledger.settled_balance(), usd(500_000));
        assert_eq!(ledger.credited_balance().expect("credited"), usd(500_000));
        assert_eq!(ledger.pending_count(), 0);

        // T+2 agreed call on Mon 2025-01-13 settles Wed 2025-01-15:
        // credited immediately, NOT settled on Mon or Tue, settles on Wed.
        ledger
            .record_transfer(
                test_date(2025, 1, 13),
                test_date(2025, 1, 15),
                usd(2_000_000),
            )
            .expect("t+2 record");
        assert_eq!(ledger.settled_balance(), usd(500_000));
        assert_eq!(ledger.credited_balance().expect("credited"), usd(2_500_000));
        assert_eq!(ledger.pending_count(), 1);

        ledger.settle_due(test_date(2025, 1, 14)).expect("tue");
        assert_eq!(ledger.settled_balance(), usd(500_000));
        assert_eq!(ledger.credited_balance().expect("credited"), usd(2_500_000));
        assert_eq!(ledger.pending_count(), 1);

        ledger.settle_due(test_date(2025, 1, 15)).expect("wed");
        assert_eq!(ledger.settled_balance(), usd(2_500_000));
        assert_eq!(ledger.credited_balance().expect("credited"), usd(2_500_000));
        assert_eq!(ledger.pending_count(), 0);
    }

    #[test]
    fn generate_margin_calls_t0_and_t2_settlement_lags_do_not_double_call() {
        let usd = |amount: i64| Money::from((amount, Currency::USD));

        // T+0: settlement_date equals call_date.
        let mut csa_t0 = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        csa_t0.vm_params.settlement_lag = 0;
        csa_t0.vm_params.mta = usd(0);
        let calls_t0 = VmCalculator::new(csa_t0)
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 13), usd(2_000_000)),
                    (test_date(2025, 1, 14), usd(2_000_000)),
                ],
                usd(0),
            )
            .expect("t+0 calls");
        assert_eq!(calls_t0.len(), 1);
        assert_eq!(calls_t0[0].call_date, test_date(2025, 1, 13));
        assert_eq!(calls_t0[0].settlement_date, test_date(2025, 1, 13));
        assert_eq!(calls_t0[0].amount, usd(2_000_000));

        // T+2: flat exposure over 5 days issues exactly 1 call (never double-calls or oscillates),
        // and incremental step-up on Tuesday issues only the incremental 1M delta.
        let mut csa_t2 = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        csa_t2.vm_params.settlement_lag = 2;
        csa_t2.vm_params.mta = usd(0);
        let calc_t2 = VmCalculator::new(csa_t2);

        let flat_calls = calc_t2
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 13), usd(2_000_000)),
                    (test_date(2025, 1, 14), usd(2_000_000)),
                    (test_date(2025, 1, 15), usd(2_000_000)),
                    (test_date(2025, 1, 16), usd(2_000_000)),
                    (test_date(2025, 1, 17), usd(2_000_000)),
                ],
                usd(0),
            )
            .expect("flat t+2");
        assert_eq!(flat_calls.len(), 1);
        assert_eq!(flat_calls[0].call_date, test_date(2025, 1, 13));
        assert_eq!(flat_calls[0].settlement_date, test_date(2025, 1, 15));
        assert_eq!(flat_calls[0].amount, usd(2_000_000));

        let step_calls = calc_t2
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 13), usd(2_000_000)),
                    (test_date(2025, 1, 14), usd(3_000_000)),
                    (test_date(2025, 1, 15), usd(3_000_000)),
                ],
                usd(0),
            )
            .expect("step t+2");
        assert_eq!(step_calls.len(), 2);
        assert_eq!(step_calls[0].call_date, test_date(2025, 1, 13));
        assert_eq!(step_calls[0].settlement_date, test_date(2025, 1, 15));
        assert_eq!(step_calls[0].amount, usd(2_000_000));
        assert_eq!(step_calls[1].call_date, test_date(2025, 1, 14));
        assert_eq!(step_calls[1].settlement_date, test_date(2025, 1, 16));
        assert_eq!(step_calls[1].amount, usd(1_000_000));
    }

    #[test]
    fn generate_margin_calls_enforces_weekly_and_monthly_frequencies() {
        let usd = |amount: i64| Money::from((amount, Currency::USD));

        let mut weekly_csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        weekly_csa.vm_params.frequency = MarginTenor::Weekly;
        weekly_csa.vm_params.mta = usd(0);
        let weekly_calc = VmCalculator::new(weekly_csa);
        let weekly_calls = weekly_calc
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 6), usd(1_000_000)),  // Mon (call)
                    (test_date(2025, 1, 7), usd(2_000_000)),  // Tue (off-schedule)
                    (test_date(2025, 1, 8), usd(3_000_000)),  // Wed (off-schedule)
                    (test_date(2025, 1, 13), usd(4_000_000)), // Next Mon (call)
                    (test_date(2025, 1, 14), usd(5_000_000)), // Tue (off-schedule)
                ],
                usd(0),
            )
            .expect("weekly calls");
        assert_eq!(weekly_calls.len(), 2);
        assert_eq!(weekly_calls[0].call_date, test_date(2025, 1, 6));
        assert_eq!(weekly_calls[0].amount, usd(1_000_000));
        assert_eq!(weekly_calls[1].call_date, test_date(2025, 1, 13));
        assert_eq!(weekly_calls[1].amount, usd(3_000_000));

        // Wrong currency on a skipped off-frequency day must still fail up-front validation.
        let bad_currency_err = weekly_calc
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 6), usd(1_000_000)),
                    (
                        test_date(2025, 1, 7),
                        Money::from((2_000_000_i64, Currency::EUR)),
                    ),
                ],
                usd(0),
            )
            .expect_err("wrong currency on off-frequency day must error");
        assert!(bad_currency_err.to_string().contains("currency"));

        let mut monthly_csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        monthly_csa.vm_params.frequency = MarginTenor::Monthly;
        monthly_csa.vm_params.mta = usd(0);
        let monthly_calls = VmCalculator::new(monthly_csa)
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 31), usd(1_000_000)),
                    (test_date(2025, 2, 14), usd(5_000_000)), // mid-month skipped
                    (test_date(2025, 2, 28), usd(2_500_000)),
                    (test_date(2025, 3, 14), usd(6_000_000)), // mid-month skipped
                    (test_date(2025, 3, 31), usd(1_500_000)),
                ],
                usd(0),
            )
            .expect("monthly calls");
        assert_eq!(monthly_calls.len(), 3);
        assert_eq!(monthly_calls[0].call_date, test_date(2025, 1, 31));
        assert_eq!(monthly_calls[0].amount, usd(1_000_000));
        assert_eq!(monthly_calls[1].call_date, test_date(2025, 2, 28));
        assert_eq!(monthly_calls[1].amount, usd(1_500_000));
        assert_eq!(monthly_calls[2].call_date, test_date(2025, 3, 31));
        assert_eq!(
            monthly_calls[2].call_type,
            MarginCallType::VariationMarginPost
        );
        assert_eq!(monthly_calls[2].amount, usd(1_000_000));
    }

    #[test]
    fn generate_margin_calls_validates_dates_and_empty_inputs_up_front() {
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let calc = VmCalculator::new(CsaSpec::usd_regulatory("USD-OIS").expect("registry"));

        // Empty exposures with valid CSA and currency succeeds cleanly.
        assert!(
            calc.generate_margin_calls(&[], usd(0))
                .expect("empty exposures")
                .is_empty()
        );

        // Empty exposures with wrong initial_collateral currency fails.
        assert!(
            calc.generate_margin_calls(&[], Money::from((0_i64, Currency::EUR)))
                .is_err()
        );

        // Empty exposures with invalid CSA calendar fails.
        let mut bad_csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        bad_csa.calendar_id = "missing-calendar".to_string();
        assert!(
            VmCalculator::new(bad_csa)
                .generate_margin_calls(&[], usd(0))
                .is_err()
        );

        // Duplicate valuation dates fail.
        let dup_err = calc
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 15), usd(1_000_000)),
                    (test_date(2025, 1, 15), usd(2_000_000)),
                ],
                usd(0),
            )
            .expect_err("duplicate dates must fail");
        assert!(dup_err.to_string().contains("strictly increasing"));

        // Decreasing valuation dates fail.
        let dec_err = calc
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 16), usd(1_000_000)),
                    (test_date(2025, 1, 15), usd(2_000_000)),
                ],
                usd(0),
            )
            .expect_err("decreasing dates must fail");
        assert!(dec_err.to_string().contains("strictly increasing"));
    }

    #[test]
    fn margin_call_dates_enforces_inclusive_window_and_on_demand_weekends() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        csa.vm_params.frequency = MarginTenor::OnDemand;
        let on_demand = VmCalculator::new(csa);

        // Weekend-only window returns empty (never rolls past end).
        assert_eq!(
            on_demand
                .margin_call_dates(test_date(2025, 1, 11), test_date(2025, 1, 12))
                .expect("Sat..Sun"),
            Vec::<Date>::new()
        );
        // Single USNY holiday returns empty.
        assert_eq!(
            on_demand
                .margin_call_dates(test_date(2025, 7, 4), test_date(2025, 7, 4))
                .expect("July 4 holiday"),
            Vec::<Date>::new()
        );
        // Fri..Sun returns [Fri]; Sat..Mon returns [Mon]; Fri..Tue returns [Fri, Tue].
        assert_eq!(
            on_demand
                .margin_call_dates(test_date(2025, 1, 10), test_date(2025, 1, 12))
                .expect("Fri..Sun"),
            vec![test_date(2025, 1, 10)]
        );
        assert_eq!(
            on_demand
                .margin_call_dates(test_date(2025, 1, 11), test_date(2025, 1, 13))
                .expect("Sat..Mon"),
            vec![test_date(2025, 1, 13)]
        );
        assert_eq!(
            on_demand
                .margin_call_dates(test_date(2025, 1, 10), test_date(2025, 1, 14))
                .expect("Fri..Tue"),
            vec![test_date(2025, 1, 10), test_date(2025, 1, 14)]
        );
        // Reversed window is rejected.
        assert!(
            on_demand
                .margin_call_dates(test_date(2025, 1, 15), test_date(2025, 1, 14))
                .is_err()
        );

        // Weekly holiday rolling at window end (2025-07-04 -> 2025-07-07) must not exceed end.
        let mut weekly_csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        weekly_csa.vm_params.frequency = MarginTenor::Weekly;
        let weekly = VmCalculator::new(weekly_csa);
        assert_eq!(
            weekly
                .margin_call_dates(test_date(2025, 6, 27), test_date(2025, 7, 4))
                .expect("weekly bounded at holiday"),
            vec![test_date(2025, 6, 27)]
        );
        assert!(
            weekly
                .margin_call_dates(test_date(2025, 7, 11), test_date(2025, 6, 27))
                .is_err()
        );
    }

    #[test]
    fn generate_margin_calls_coalesces_rolled_dates_to_latest_observation() {
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
        csa.vm_params.mta = usd(0);
        let calc = VmCalculator::new(csa);

        // Sat 2025-01-11, Sun 2025-01-12, and Mon 2025-01-13 all roll onto Mon 2025-01-13.
        let calls_with_mon = calc
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 11), usd(2_000_000)),
                    (test_date(2025, 1, 12), usd(3_000_000)),
                    (test_date(2025, 1, 13), usd(4_000_000)),
                ],
                usd(0),
            )
            .expect("Sat..Mon daily calls");
        assert_eq!(calls_with_mon.len(), 1);
        assert_eq!(calls_with_mon[0].call_date, test_date(2025, 1, 13));
        assert_eq!(calls_with_mon[0].amount, usd(4_000_000));

        // Without Monday's mark, Sunday's latest weekend mark governs Monday's call.
        let calls_weekend_only = calc
            .generate_margin_calls(
                &[
                    (test_date(2025, 1, 11), usd(2_000_000)),
                    (test_date(2025, 1, 12), usd(3_000_000)),
                ],
                usd(0),
            )
            .expect("Sat..Sun daily calls");
        assert_eq!(calls_weekend_only.len(), 1);
        assert_eq!(calls_weekend_only[0].call_date, test_date(2025, 1, 13));
        assert_eq!(calls_weekend_only[0].amount, usd(3_000_000));
    }
}
