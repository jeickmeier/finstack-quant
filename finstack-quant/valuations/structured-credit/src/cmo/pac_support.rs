//! PAC/Support tranche logic.
//!
//! PAC (Planned Amortization Class) tranches receive principal according
//! to a pre-determined schedule as long as prepayments stay within the
//! PAC collar. Support tranches absorb prepayment variability to protect
//! the PAC.

use crate::cmo::types::PacCollar;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_valuations_fixed_income::mbs_passthrough::pricer::pool_month_step;

/// Dated contractual PAC planned ending balance, in the tranche currency's
/// major units (Record 18 item 4).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PacPayment {
    /// Contractual payment date, including the collateral's payment delay.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: finstack_quant_core::dates::Date,
    /// Planned ending principal balance on this distribution date, finite,
    /// nonnegative, and non-increasing across dates (`0.0` targets full
    /// retirement).
    pub planned_ending_balance: f64,
}

/// Original contractual PAC schedule. Pricing never regenerates these targets.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PacSchedule {
    /// Strictly increasing dated planned ending balances fixed at construction.
    pub payments: Vec<PacPayment>,
    /// PAC collar
    pub collar: PacCollar,
}

impl PacSchedule {
    /// Generate PAC schedule from collateral characteristics.
    ///
    /// The PAC schedule is the minimum principal **the collateral pool**
    /// throws off at each period across the collar range. For each period,
    /// we project total principal (scheduled amortization + prepayment) off
    /// the *collateral* balance at both the lower and upper PSA speeds and
    /// take the minimum. The resulting collateral-derived stream is then
    /// carved to the PAC tranche: cumulative scheduled principal is capped
    /// at the PAC balance (the PAC cannot receive more principal than its
    /// own face), with any excess flowing to the support tranche.
    ///
    /// Projecting off the (smaller) PAC balance — as a prior implementation
    /// did — understates absolute scheduled principal and shifts the
    /// effective collar, so the collateral balance is the correct basis.
    ///
    /// # Arguments
    ///
    /// * `collateral_balance` - Current balance of the underlying collateral pool
    /// * `pac_balance` - Current balance of the PAC tranche being carved
    /// * `payment_dates` - Strictly increasing actual monthly payment dates at
    ///   construction; the number of entries is the collateral's remaining WAM.
    ///   Dates must include contractual payment delay and calendar adjustment.
    /// * `wac` - Weighted average coupon (annual)
    /// * `seasoning_months` - Current collateral age (WALA) in months;
    ///   the PSA seasoning ramp is anchored at this age, not at age 0, so
    ///   seasoned collateral projects at the correct (post-ramp) speeds
    /// * `collar` - PAC collar (lower/upper PSA bounds)
    ///
    /// Reference: Fabozzi "Handbook of Mortgage-Backed Securities" Ch. 8
    pub fn generate(
        collateral_balance: f64,
        pac_balance: f64,
        payment_dates: &[finstack_quant_core::dates::Date],
        wac: f64,
        seasoning_months: u32,
        collar: PacCollar,
    ) -> finstack_quant_core::Result<Self> {
        let wam_months = u32::try_from(payment_dates.len()).map_err(|_| {
            finstack_quant_core::Error::Validation("PAC payment count exceeds supported WAM".into())
        })?;
        if payment_dates.is_empty()
            || payment_dates.windows(2).any(|dates| dates[0] >= dates[1])
            || !collateral_balance.is_finite()
            || collateral_balance <= 0.0
            || !pac_balance.is_finite()
            || pac_balance < 0.0
            || pac_balance > collateral_balance
            || !wac.is_finite()
            || wac < 0.0
        {
            return Err(finstack_quant_core::Error::Validation("PAC generation requires ordered dates, positive collateral, nonnegative WAC, and PAC face within collateral".into()));
        }
        // Project collateral principal at lower PSA
        let lower_principals = project_principal_stream(
            collateral_balance,
            wam_months,
            wac,
            seasoning_months,
            collar.lower_speed_multiplier,
        )?;
        // Project collateral principal at upper PSA
        let upper_principals = project_principal_stream(
            collateral_balance,
            wam_months,
            wac,
            seasoning_months,
            collar.upper_speed_multiplier,
        )?;

        // Collateral-derived PAC band = minimum principal at each period.
        let collateral_schedule = lower_principals
            .iter()
            .zip(upper_principals.iter())
            .map(|(lo, hi)| lo.min(*hi));

        // Carve to the PAC tranche as non-increasing planned ending balances:
        // cap cumulative scheduled principal at `pac_balance` so the planned
        // ending balance declines monotonically to `0.0` (or the remaining
        // balance if the collar envelope ends below `pac_balance`).
        let mut remaining_planned = pac_balance;
        let planned_balances: Vec<f64> = collateral_schedule
            .map(|principal| {
                let carved = principal.min(remaining_planned).max(0.0);
                remaining_planned = (remaining_planned - carved).max(0.0);
                remaining_planned
            })
            .collect();

        let result = Self {
            payments: payment_dates
                .iter()
                .copied()
                .zip(planned_balances)
                .map(|(date, planned_ending_balance)| PacPayment {
                    date,
                    planned_ending_balance,
                })
                .collect(),
            collar,
        };
        result.validate()?;
        Ok(result)
    }

    /// Return the contractual planned ending balance on `date`.
    ///
    /// # Arguments
    ///
    /// * `date` - Actual contractual distribution date. Missing required dates
    ///   return `Error::Validation` rather than defaulting to zero (Record 18 item 4).
    pub fn planned_ending_balance(
        &self,
        date: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        self.payments
            .binary_search_by_key(&date, |payment| payment.date)
            .map(|index| self.payments[index].planned_ending_balance)
            .map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "PAC schedule has no planned ending balance entry for payment date {date}"
                ))
            })
    }

    /// Compute the PAC principal claim `max(0, live_face − planned_ending_face)`
    /// for `date`, catching up any prior shortfall and reducing the claim after
    /// early paydown.
    ///
    /// # Arguments
    ///
    /// * `date` - Actual contractual distribution date.
    /// * `live_face` - Opening PAC tranche face prior to this period's principal.
    pub fn claim_for_date(
        &self,
        date: finstack_quant_core::dates::Date,
        live_face: f64,
    ) -> finstack_quant_core::Result<f64> {
        let planned_end = self.planned_ending_balance(date)?;
        Ok((live_face - planned_end).max(0.0))
    }

    /// Reject unordered dates, non-monotonic or invalid planned ending balances,
    /// or an invalid PSA collar.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.payments.is_empty()
            || self.payments.windows(2).any(|pair| {
                pair[0].date >= pair[1].date
                    || pair[1].planned_ending_balance > pair[0].planned_ending_balance + 1e-12
            })
            || self.payments.iter().any(|payment| {
                !payment.planned_ending_balance.is_finite() || payment.planned_ending_balance < 0.0
            })
            || !self.collar.lower_speed_multiplier.is_finite()
            || !self.collar.upper_speed_multiplier.is_finite()
            || self.collar.lower_speed_multiplier < 0.0
            || self.collar.lower_speed_multiplier > self.collar.upper_speed_multiplier
        {
            return Err(finstack_quant_core::Error::Validation(
                "PAC contract requires increasing dates, finite nonnegative non-increasing planned ending balances, and an ordered nonnegative collar".into(),
            ));
        }
        Ok(())
    }
}

/// Project total principal (scheduled + prepaid) at a given PSA speed.
///
/// Uses the shared level-pay pool step
/// ([`pool_month_step`]):
/// scheduled principal from the level-pay annuity, prepayment = SMM × the
/// post-scheduled balance.
///
/// `seasoning_months` anchors the PSA seasoning ramp: projection month `m` of a
/// pool aged `a` months uses the PSA CPR at loan age `a + m`, so seasoned
/// collateral does not restart the 30-month ramp at age 0.
fn project_principal_stream(
    initial_balance: f64,
    wam_months: u32,
    wac: f64,
    seasoning_months: u32,
    speed_multiplier: f64,
) -> finstack_quant_core::Result<Vec<f64>> {
    let psa = PrepaymentModelSpec::psa(speed_multiplier)?;
    let mut remaining = initial_balance;
    let mut principals = Vec::with_capacity(wam_months as usize);

    for month in 1..=wam_months {
        if remaining <= 1e-10 {
            principals.push(0.0);
            continue;
        }
        // Prepayment on post-scheduled balance, at the pool's actual loan age.
        let age = seasoning_months.checked_add(month).ok_or_else(|| {
            finstack_quant_core::Error::Validation("PAC loan month exceeds u32".into())
        })?;
        let smm = psa.smm(age)?;
        let step = pool_month_step(remaining, wam_months - (month - 1), wac, smm, 0.0, 0.0);
        principals.push(step.scheduled_principal + step.prepayment);
        remaining = step.ending_balance;
    }

    Ok(principals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use finstack_quant_valuations_fixed_income::mbs_passthrough::pricer::generate_cashflows;

    fn dates(count: u32) -> Vec<Date> {
        let cmo = crate::cmo::AgencyCmo::example().expect("agency deal");
        let pool = crate::cmo::pricer::resolve_collateral(&cmo, cmo.issue_date).expect("pool");
        generate_cashflows(&pool, cmo.issue_date, Some(count))
            .expect("contractual payment dates")
            .into_iter()
            .map(|flow| flow.payment_date)
            .collect()
    }

    #[test]
    fn test_pac_schedule_generation() {
        // Collateral pool of 100k, PAC tranche of 60k carved from it.
        let schedule = PacSchedule::generate(
            100_000.0,
            60_000.0,
            &dates(360),
            0.045,
            0,
            PacCollar::standard(),
        )
        .expect("PAC contract");

        // The 100–300 PSA lower envelope carries USD 66,454.54 before
        // the contractual principal cap. February 25 falls on a Sunday.
        assert_eq!(schedule.payments.len(), 360);
        assert_eq!(
            schedule.payments[0].date,
            time::macros::date!(2024 - 02 - 26)
        );
        assert!(
            (60_000.0 - schedule.payments[0].planned_ending_balance - 148.345_306_124_47).abs()
                < 1e-9
        );
        assert!(
            schedule
                .payments
                .last()
                .expect("last")
                .planned_ending_balance
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn test_pac_schedule_generated_off_collateral_not_pac_balance() {
        // A PAC tranche smaller than the collateral pool.
        let collateral_balance = 100_000.0;
        let pac_balance = 40_000.0;
        let wam_months = 360;
        let wac = 0.05;
        let collar = PacCollar::standard();
        let schedule = PacSchedule::generate(
            collateral_balance,
            pac_balance,
            &dates(wam_months),
            wac,
            0,
            collar,
        )
        .expect("PAC contract");

        // Independent closed-form mortgage balances on USD 100k at 5%,
        // taking the lower principal of 100 and 300 PSA in month one.
        assert!(
            (40_000.0 - schedule.payments[0].planned_ending_balance - 136.816_876_133_47).abs()
                < 1e-9
        );
        assert!(
            schedule
                .payments
                .last()
                .expect("last")
                .planned_ending_balance
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn test_pac_schedule_anchors_ramp_at_collateral_age() {
        // A pool seasoned past the 30-month PSA ramp prepays at terminal CPR
        // from projection month 1; a fresh pool is still ramping. The seasoned
        // schedule must therefore start with strictly more principal.
        let balance = 100_000.0;
        let wam_months = 330;
        let wac = 0.05;

        let fresh = PacSchedule::generate(
            balance,
            balance,
            &dates(wam_months),
            wac,
            0,
            PacCollar::standard(),
        )
        .expect("PAC contract");
        let seasoned = PacSchedule::generate(
            balance,
            balance,
            &dates(wam_months),
            wac,
            30,
            PacCollar::standard(),
        )
        .expect("PAC contract");

        // Independent 330-month annuity with 0.2% or 6% annual CPR.
        assert!(
            (balance - fresh.payments[0].planned_ending_balance - 158.199_025_854_64).abs() < 1e-9
        );
        assert!(
            (balance - seasoned.payments[0].planned_ending_balance - 655.114_011_305_92).abs()
                < 1e-9
        );

        // At age ≥ 30 the ramp is flat, so adding more age changes nothing.
        let very_seasoned = PacSchedule::generate(
            balance,
            balance,
            &dates(wam_months),
            wac,
            120,
            PacCollar::standard(),
        )
        .expect("PAC contract");
        assert!(
            (balance - very_seasoned.payments[0].planned_ending_balance - 655.114_011_305_92).abs()
                < 1e-9
        );
    }

    #[test]
    fn pac_loan_month_overflow_is_rejected() {
        assert!(
            PacSchedule::generate(
                100_000.0,
                100_000.0,
                &dates(1),
                0.06,
                u32::MAX,
                PacCollar::standard(),
            )
            .is_err()
        );
    }

    #[test]
    fn test_psa_to_smm() {
        // Monthly mortality at the end of the PSA ramp from 6% and
        // 12% annual mortality. Allow only floating-point conversion noise.
        assert!(
            (PrepaymentModelSpec::psa(1.0)
                .expect("valid speed")
                .smm(30)
                .expect("100 PSA")
                - 0.005_143_012_831_823)
                .abs()
                < 1e-12
        );
        assert!(
            (PrepaymentModelSpec::psa(2.0)
                .expect("valid speed")
                .smm(30)
                .expect("200 PSA")
                - 0.010_596_241_035_319)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn test_psa_to_smm_ramp_and_cap() {
        // Independent twelfth roots of annual survival at ages 1, 15,
        // and 30+ months. The final row reaches the 100% CPR cap.
        for (speed, first, mid, terminal) in [
            (0.0, 0.0, 0.0, 0.0),
            (0.5, 0.000083371552198, 0.001258677018264, 0.002535048613837),
            (1.0, 0.000166819639946, 0.002535048613837, 0.005143012831823),
            (2.0, 0.000333946010742, 0.005143012831823, 0.010596241035319),
            (3.0, 0.000501380294002, 0.007828420342483, 0.016401583188388),
            (18.0, 0.003050669254042, 0.062661434212338, 1.0),
        ] {
            for (month, expected) in [
                (1, first),
                (15, mid),
                (30, terminal),
                (60, terminal),
                (360, terminal),
            ] {
                let smm = PrepaymentModelSpec::psa(speed)
                    .expect("valid speed")
                    .smm(month)
                    .expect("valid PSA");
                assert!(
                    (smm - expected).abs() < 1e-12,
                    "speed {speed}, month {month}: {smm}"
                );
            }
        }
    }
}
