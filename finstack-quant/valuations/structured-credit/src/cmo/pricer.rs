//! Agency CMO pricing.
//!
//! CMO pricing projects collateral cashflows and distributes them
//! through the waterfall to calculate the PV of the reference tranche.

#[cfg(test)]
use super::types::CmoTranche;
use super::types::{AgencyCmo, CmoTrancheType};
#[cfg(test)]
use super::waterfall::execute_waterfall_with_principal_breakdown;
use super::waterfall::{
    execute_validated_waterfall_with_principal_breakdown, validate_pac_schedules,
};
use crate::structured_credit::assumptions::embedded_registry;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_fixed_income::mbs_passthrough::pricer::generate_cashflows;
use finstack_quant_valuations_fixed_income::mbs_passthrough::{AgencyMbsPassthrough, PoolType};

/// Tranche cashflow for a single period.
#[derive(Debug, Clone)]
pub(crate) struct TrancheCashflow {
    /// Payment date
    pub(crate) payment_date: Date,
    /// Scheduled principal payment
    pub(crate) scheduled_principal: f64,
    /// Prepayment principal payment
    pub(crate) prepayment_principal: f64,
    /// Interest payment
    pub(crate) interest: f64,
    /// Total payment
    pub(crate) total: f64,
    /// Funded interest capitalized into a Z tranche’s face.
    pub(crate) accreted_interest: f64,
    /// Tranche face after capitalization and principal payments.
    pub(crate) ending_balance: f64,
}

/// Resolve the collateral pool used as the canonical source for tranche projection.
pub(crate) fn resolve_collateral(cmo: &AgencyCmo, as_of: Date) -> Result<AgencyMbsPassthrough> {
    if let Some(ref pool) = cmo.collateral {
        Ok(pool.as_ref().clone())
    } else {
        create_assumed_collateral(cmo, as_of)
    }
}

/// Generate the holder's cashflows for the reference tranche.
///
/// Projects collateral cashflows (including a prior-month payment still in
/// flight at `as_of`) and runs them through the waterfall to determine the
/// reference tranche's cashflows.
#[tracing::instrument(
    name = "cmo.generate_tranche_cashflows",
    level = "debug",
    skip(cmo),
    fields(
        inst_id = %cmo.id.as_str(),
        tranche_id = %cmo.reference_tranche_id,
        as_of = %as_of,
        max_periods = ?max_periods,
    ),
    err,
)]
pub(crate) fn generate_tranche_cashflows(
    cmo: &AgencyCmo,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<Vec<TrancheCashflow>> {
    let collateral = resolve_collateral(cmo, as_of)?;
    tranche_cashflows_on(cmo, &collateral, as_of, max_periods)
}

/// Run `collateral`'s projected cashflows through the waterfall and return
/// the reference tranche's share.
///
/// Quote-based spreads pass the `quote_basis_pool` of the collateral so the
/// first projected period is the settlement month. PAC targets are selected
/// by the actual payment date from each tranche's persistent contract.
pub(crate) fn tranche_cashflows_on(
    cmo: &AgencyCmo,
    collateral: &AgencyMbsPassthrough,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<Vec<TrancheCashflow>> {
    let collateral_cfs = generate_cashflows(collateral, as_of, max_periods)?;

    let mut waterfall = cmo.waterfall.clone();
    validate_pac_schedules(&waterfall)?;

    let mut tranche_cfs = Vec::new();
    cmo.reference_tranche()?;
    let ref_id = &cmo.reference_tranche_id;

    for cf in &collateral_cfs {
        // Run waterfall for this period
        let total_interest = cf.interest;

        // Every reference class consumes the same priority waterfall. In
        // particular, IO coupons compete with other current-pay coupons for
        // collateral interest; they are not a separate claim on the full pool.
        // The waterfall accrues on beginning IO notional and applies collateral
        // survival to that notional only after allocating this period's cash.
        let collateral_survival = collateral_survival(cf.beginning_balance, cf.ending_balance);
        let result = execute_validated_waterfall_with_principal_breakdown(
            &mut waterfall,
            cf.scheduled_principal,
            cf.prepayment,
            total_interest,
            collateral_survival,
            cf.accrual_fraction,
            cf.payment_date,
        )?;

        if let Some(alloc) = result.allocations.iter().find(|a| a.tranche_id == *ref_id) {
            tranche_cfs.push(TrancheCashflow {
                payment_date: cf.payment_date,
                scheduled_principal: alloc.scheduled_principal,
                prepayment_principal: alloc.prepayment_principal,
                interest: alloc.interest,
                total: alloc.principal + alloc.interest,
                accreted_interest: alloc.accreted_interest,
                // The agency pool repays all principal to its funded tranches when
                // the last collateral balance is extinguished.
                ending_balance: if cf.ending_balance == 0.0 {
                    0.0
                } else {
                    alloc.ending_balance
                },
            });
        }
    }

    Ok(tranche_cfs)
}

/// Fraction of the collateral balance that survives a period
/// (`ending / beginning`), which IO notionals amortize by.
pub(crate) fn collateral_survival(beginning_balance: f64, ending_balance: f64) -> f64 {
    if beginning_balance > 0.0 {
        ending_balance / beginning_balance
    } else {
        0.0
    }
}

/// Build the canonical reference-tranche schedule used by pricing and providers.
///
pub(crate) fn build_reference_tranche_schedule(
    cmo: &AgencyCmo,
    as_of: Date,
    max_periods: Option<u32>,
) -> Result<CashFlowSchedule> {
    let tranche = cmo.reference_tranche()?;
    let tranche_cashflows = generate_tranche_cashflows(cmo, as_of, max_periods)?;
    let mut flows = Vec::with_capacity(tranche_cashflows.len() * 2);

    let mut opening = tranche.current_face;
    let ccy = opening.currency();
    let interest_only = tranche.tranche_type == CmoTrancheType::InterestOnly;
    // Each projection period supplies a closing stock, including periods
    // with no settlement cash and payments delayed beyond legal maturity.
    let mut through_date = as_of;
    for cf in tranche_cashflows {
        through_date = cf.payment_date;
        let interest = Money::from_model_value(cf.interest, ccy)?;
        if !interest.amount_decimal().is_zero() {
            flows.push(
                CashFlowParams::new(
                    cf.payment_date,
                    None,
                    interest,
                    CFKind::Fixed,
                    0.0,
                    Some(tranche.coupon),
                )
                .build()?,
            );
        }
        if interest_only {
            continue;
        }
        // Use the waterfall's admitted face at each boundary. Independently
        // converting its binary64 cash pieces can over-redeem the last period.
        let closing = if cf.scheduled_principal == 0.0
            && cf.prepayment_principal == 0.0
            && cf.accreted_interest == 0.0
            && cf.ending_balance != 0.0
        {
            opening
        } else {
            Money::from_model_value(cf.ending_balance, ccy)?
        };
        let capitalized = if cf.accreted_interest == 0.0 {
            opening
        } else if cf.scheduled_principal == 0.0 && cf.prepayment_principal == 0.0 {
            closing
        } else {
            Money::from_model_value(opening.amount() + cf.accreted_interest, ccy)?
        };
        let pik = capitalized.checked_sum_exact([opening.checked_neg()])?;
        if !pik.amount_decimal().is_zero() {
            flows.push(
                CashFlowParams::new(
                    cf.payment_date,
                    None,
                    Money::zero(ccy),
                    CFKind::Pik,
                    0.0,
                    None,
                )
                .with_principal(pik, cf.payment_date)
                .build()?,
            );
        }
        let total_principal = capitalized.checked_sum_exact([closing.checked_neg()])?;
        let scheduled = if cf.prepayment_principal == 0.0 {
            total_principal
        } else {
            let cash = Money::from_model_value(cf.scheduled_principal, ccy)?;
            Money::from_decimal(
                cash.amount_decimal().min(total_principal.amount_decimal()),
                ccy,
            )
        };
        let prepaid = total_principal.checked_sum_exact([scheduled.checked_neg()])?;
        for (kind, cash) in [
            (CFKind::Amortization, scheduled),
            (CFKind::PrePayment, prepaid),
        ] {
            if !cash.amount_decimal().is_zero() {
                flows.push(
                    CashFlowParams::new(cf.payment_date, None, cash, kind, 0.0, None)
                        .with_principal(cash.checked_neg(), cf.payment_date)
                        .build()?,
                );
            }
        }
        opening = closing;
    }

    finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        flows,
        if interest_only {
            None
        } else {
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: as_of,
                balance: tranche.current_face,
                through_date,
            })
        },
        CashFlowMeta {
            coupon_calculations: Vec::new(),
            retained_fixings: None,
            overnight_coupons: Vec::new(),

            projected_fixings: Vec::new(),
            representation: finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            calendar_ids: Vec::new(),
            commitment: None,
            issue_date: Some(cmo.issue_date),
            maturity: None,
        },
    )
}

/// Create assumed collateral for CMO valuation.
fn create_assumed_collateral(cmo: &AgencyCmo, as_of: Date) -> Result<AgencyMbsPassthrough> {
    let defaults = embedded_registry()?.cmo_collateral_defaults();
    let total_face = cmo.waterfall.total_current_face()?;
    let original_face = Money::zero(total_face.currency()).checked_sum_exact(
        cmo.waterfall
            .tranches
            .iter()
            .filter(|tranche| tranche.receives_principal())
            .map(|tranche| tranche.original_face),
    )?;
    let wac = cmo.collateral_wac.unwrap_or(defaults.wac);
    let wam = cmo.collateral_wam_months.unwrap_or(defaults.wam_months);

    // Standard fee assumptions (annual bp).
    let servicing_fee = defaults.servicing_fee_bp;
    let guarantee_fee = defaults.guarantee_fee_bp;
    let pass_through = super::types::assumed_pass_through_coupon(wac, servicing_fee, guarantee_fee);

    let maturity = as_of.add_months(i32::try_from(wam).map_err(|_| {
        finstack_quant_core::Error::Validation(
            "collateral WAM months exceed supported range".into(),
        )
    })?)?;

    AgencyMbsPassthrough::builder()
        .id(InstrumentId::new(format!("{}-COLLATERAL", cmo.id.as_str())))
        .pool_id(format!("{}-POOL", cmo.deal_name).into())
        .agency(cmo.agency)
        .pool_type(PoolType::Generic)
        .original_face(original_face)
        .current_face(total_face)
        .wac(wac)
        .coupon(pass_through)
        .servicing_fee_bp(servicing_fee)
        .guarantee_fee_bp(guarantee_fee)
        .wam_months(wam)
        .issue_date(cmo.issue_date)
        .issue_loan_age_months(cmo.generated_collateral_age()?)
        .maturity(maturity)
        .prepayment_spec(PrepaymentModelSpec::psa(defaults.speed_multiplier)?)
        .discount_curve_id(cmo.discount_curve_id.clone())
        .day_count(DayCount::Thirty360)
        .build()
}

/// Price a CMO reference tranche.
///
/// Generates tranche cashflows and discounts them to present value.
#[tracing::instrument(
    name = "cmo.price",
    level = "debug",
    skip(cmo, market),
    fields(
        inst_id = %cmo.id.as_str(),
        tranche_id = %cmo.reference_tranche_id,
        tranche_count = cmo.waterfall.tranches.len(),
        as_of = %as_of,
    ),
    err,
)]
pub(crate) fn price_cmo(cmo: &AgencyCmo, market: &MarketContext, as_of: Date) -> Result<Money> {
    let schedule = build_reference_tranche_schedule(cmo, as_of, None)?;
    let currency = cmo.reference_tranche()?.current_face.currency();

    if schedule.get_flows().is_empty() {
        return Ok(Money::from((0_i64, currency)));
    }

    let discount_curve = market.get_discount(&cmo.discount_curve_id)?;
    let mut pv = 0.0;
    for cf in schedule.get_flows() {
        let df = discount_curve.df_between_dates(as_of, cf.get_date())?;
        pv += cf.get_amount().amount() * df;
    }

    Money::new(pv, currency)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
