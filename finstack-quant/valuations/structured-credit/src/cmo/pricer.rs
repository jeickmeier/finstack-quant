//! Agency CMO pricing.
//!
//! CMO pricing projects collateral cashflows and distributes them
//! through the waterfall to calculate the PV of the reference tranche.

#[cfg(test)]
use super::types::CmoTranche;
use super::types::{AgencyCmo, CmoTrancheType};
use super::waterfall::execute_waterfall_with_principal_breakdown;
use crate::structured_credit::assumptions::CMO_COLLATERAL_DEFAULTS;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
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
        let result = execute_waterfall_with_principal_breakdown(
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
    for cf in tranche_cashflows {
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
                .with_principal_delta(pik)
                .with_principal_date(cf.payment_date)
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
                        .with_principal_delta(cash.checked_neg())
                        .with_principal_date(cf.payment_date)
                        .build()?,
                );
            }
        }
        opening = closing;
    }

    finstack_quant_cashflows::schedule_from_classified_flows(
        flows,
        DayCount::Thirty360,
        finstack_quant_cashflows::ScheduleBuildOpts {
            notional_hint: Some(tranche.current_face),
            meta: CashFlowMeta {
                overnight_coupons: Vec::new(),
                untracked_principal: interest_only,
                projected_fixings: Vec::new(),
                representation:
                    finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
                calendar_ids: Vec::new(),
                commitment: None,
                issue_date: Some(cmo.issue_date),
                maturity: None,
            },
        },
    )
}

/// Create assumed collateral for CMO valuation.
fn create_assumed_collateral(cmo: &AgencyCmo, as_of: Date) -> Result<AgencyMbsPassthrough> {
    let defaults = CMO_COLLATERAL_DEFAULTS;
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
    let pass_through =
        wac - servicing_fee / BASIS_POINTS_PER_UNIT - guarantee_fee / BASIS_POINTS_PER_UNIT;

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
        .maturity(maturity)
        .prepayment_spec(PrepaymentModelSpec::psa(defaults.speed_multiplier))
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
mod tests {
    use super::*;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use time::Month;

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn test_generate_tranche_cashflows() {
        let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        let cfs = generate_tranche_cashflows(&cmo, as_of, Some(12)).expect("should generate");

        assert!(!cfs.is_empty());

        // Sequential A tranche should get principal first
        for cf in &cfs {
            // Should have some cashflow
            assert!(cf.total >= 0.0);
        }
    }

    #[test]
    fn test_reference_tranche_schedule_preserves_scheduled_and_prepay_rows() {
        let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let schedule = build_reference_tranche_schedule(&cmo, as_of, Some(6))
            .expect("reference tranche schedule should build");

        assert!(!schedule.get_flows().is_empty());
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::Fixed)
        );
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::Amortization)
        );
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::PrePayment)
        );
    }

    #[test]
    fn principal_tranche_receipts_retire_exact_face_including_z_accretion() {
        let as_of = time::macros::date!(2024 - 01 - 15);
        let mut cmo = AgencyCmo::example_accrual().unwrap();
        let face = Money::from_decimal_str("39999999.99999999991111", Currency::USD).unwrap();
        cmo.waterfall.tranches[0].current_face = face;
        for tranche in &cmo.waterfall.tranches {
            let mut reference = cmo.clone();
            reference.reference_tranche_id = tranche.id.clone();
            let schedule = build_reference_tranche_schedule(&reference, as_of, None).unwrap();
            let flows = schedule.get_flows();
            let capitalized = flows.iter().filter(|row| row.get_kind() == CFKind::Pik);
            let claim = tranche
                .current_face
                .checked_sum_exact(capitalized.map(|row| {
                    assert_eq!(row.get_amount(), Money::zero(Currency::USD));
                    row.get_principal_delta().unwrap()
                }))
                .unwrap();
            let repaid = Money::zero(Currency::USD)
                .checked_sum_exact(
                    flows
                        .iter()
                        .filter(|row| {
                            matches!(row.get_kind(), CFKind::Amortization | CFKind::PrePayment)
                        })
                        .map(|row| row.get_amount()),
                )
                .unwrap();
            assert_eq!(claim, repaid, "unsettled face on {}", tranche.id);
            if tranche.tranche_type == CmoTrancheType::Accrual {
                assert!(claim.amount_decimal() > tranche.current_face.amount_decimal());
            }
        }
    }

    /// PAC/support schedule classification.
    ///
    /// RE-BLESSED for item 1 (library-self-calculated regression, no external
    /// provenance). Before the PAC context was wired in, the PAC tranche fell
    /// through to balance-limited sequential allocation and therefore received
    /// prepayment principal — this test previously asserted that buggy
    /// behavior (`PrePayment` rows on the PAC reference tranche).
    ///
    /// With the PAC schedule now driving amortization, a PAC tranche *within
    /// its collar* receives only scheduled principal (its collateral-derived
    /// collar schedule) — never prepayment. The correct, fixture-independent
    /// expectations are:
    ///   - the PAC reference schedule has `Amortization` (scheduled) rows;
    ///   - the PAC reference schedule has **no** `PrePayment` rows while the
    ///     pool runs inside the collar.
    #[test]
    fn test_pac_support_reference_schedule_preserves_prepayment_rows() {
        let cmo = AgencyCmo::example_pac_support().expect("PAC/support example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        // PAC reference: within the collar it amortizes on its schedule, so it
        // has scheduled-principal (`Amortization`) rows.
        let pac_schedule = build_reference_tranche_schedule(&cmo, as_of, Some(12))
            .expect("PAC schedule should build");
        assert!(
            pac_schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::Amortization),
            "PAC tranche should receive scheduled principal"
        );
        // The PAC tranche, priced on its schedule, must not show prepayment
        // rows while inside the collar — prepayment variability is diverted to
        // the support tranche. (Under the pre-fix sequential fallback the PAC
        // wrongly carried prepayment rows.)
        assert!(
            !pac_schedule
                .get_flows()
                .iter()
                .any(|cf| cf.get_kind() == CFKind::PrePayment),
            "PAC tranche within collar must not carry prepayment rows"
        );
    }

    #[test]
    fn test_price_cmo() {
        let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let pv = price_cmo(&cmo, &market, as_of).expect("should price");

        // PV should be positive
        assert!(pv.amount() > 0.0);
    }

    /// PAC targets come from the persisted contract, including its payment dates.
    #[test]
    fn test_pac_tranche_amortizes_on_pac_schedule_not_sequential() {
        let cmo = AgencyCmo::example_pac_support().expect("PAC/support example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        // PAC reference tranche cashflows (PAC context active).
        let pac_cfs = generate_tranche_cashflows(&cmo, as_of, Some(24))
            .expect("PAC tranche cashflows should generate");
        assert!(!pac_cfs.is_empty());

        let schedule = cmo
            .waterfall
            .get_tranche("PAC")
            .expect("PAC tranche")
            .pac_schedule
            .as_ref()
            .expect("dated PAC contract");

        // Within the collar, the PAC tranche's principal each period must not
        // exceed the PAC schedule amount for that period (the defining PAC
        // property). A plain-sequential fallback would hand the PAC the full
        // collateral principal and violate this for early periods.
        let mut total_pac_principal = 0.0;
        for (i, cf) in pac_cfs.iter().enumerate() {
            let scheduled = schedule.get_payment(cf.payment_date);
            let principal = cf.total - cf.interest;
            total_pac_principal += principal;
            assert!(
                principal <= scheduled + 1.0,
                "period {i}: PAC principal {principal} exceeds PAC schedule {scheduled}; \
                 PAC is being priced as a plain sequential"
            );
        }

        // And the PAC must actually receive some scheduled principal — i.e.
        // the schedule path is live, not a degenerate all-zero schedule.
        assert!(
            total_pac_principal > 0.0,
            "PAC tranche received no principal over 24 months"
        );
    }

    #[test]
    fn test_price_io_strip() {
        let cmo = AgencyCmo::example_io_po().expect("AgencyCmo IO/PO example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        // Change reference to IO
        let mut io_cmo = cmo;
        io_cmo.reference_tranche_id = "IO".to_string();

        let pv = price_cmo(&io_cmo, &market, as_of).expect("should price");

        // IO should have positive value
        assert!(pv.amount() > 0.0);
    }

    #[test]
    fn mixed_io_references_match_waterfall_and_conserve_collateral_cash() {
        use super::super::types::CmoWaterfall;
        use finstack_quant_valuations_core::instruments::Instrument;

        let face = |amount| Money::new(amount, Currency::USD).expect("money");
        for io_count in [1, 2] {
            let mut cmo = AgencyCmo::example_io_po().expect("CMO");
            let mut po = CmoTranche::po_strip("PO", face(50_000_000.0));
            po.priority = 1;
            let mut tranches = vec![
                po,
                CmoTranche::sequential("SEQ", face(50_000_000.0), 0.035, 2),
            ];
            for i in 0..io_count {
                let mut io = CmoTranche::io_strip(
                    &format!("IO{i}"),
                    face(100_000_000.0),
                    0.0175 / f64::from(io_count),
                );
                io.priority = 3 + i as u32;
                tranches.push(io);
            }
            cmo.waterfall = CmoWaterfall::new(tranches);
            cmo.reference_tranche_id = "IO0".into();
            let mut pool = AgencyMbsPassthrough::example().expect("pool");
            pool.original_face = face(100_000_000.0);
            pool.current_face = pool.original_face;
            pool.issue_date = cmo.issue_date;
            pool.maturity = pool.issue_date.add_months(12).expect("maturity");
            pool.wam_months = 12;
            pool.wac = 0.04;
            pool.coupon = 0.035;
            pool.servicing_fee_bp = 25.0;
            pool.guarantee_fee_bp = 25.0;
            pool.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0);
            cmo.collateral = Some(Box::new(pool.clone()));
            cmo.validate_invariants().expect("accepted deal");
            let as_of = cmo.issue_date;
            let collateral = generate_cashflows(&pool, as_of, None).expect("cashflows");
            let reference_flows: Vec<_> = cmo
                .waterfall
                .tranches
                .iter()
                .map(|tranche| {
                    let mut reference = cmo.clone();
                    reference.reference_tranche_id = tranche.id.clone();
                    generate_tranche_cashflows(&reference, as_of, None).expect("reference")
                })
                .collect();
            let mut waterfall = cmo.waterfall.clone();
            for (period, cf) in collateral.iter().enumerate() {
                let result = execute_waterfall_with_principal_breakdown(
                    &mut waterfall,
                    cf.scheduled_principal,
                    cf.prepayment,
                    cf.interest,
                    collateral_survival(cf.beginning_balance, cf.ending_balance),
                    cf.accrual_fraction,
                    cf.payment_date,
                )
                .expect("waterfall");
                let mut total = 0.0;
                for (tranche, flows) in cmo.waterfall.tranches.iter().zip(&reference_flows) {
                    let allocation = result
                        .allocations
                        .iter()
                        .find(|a| a.tranche_id == tranche.id)
                        .expect("allocation");
                    assert!((flows[period].interest - allocation.interest).abs() < 1e-7);
                    assert!(
                        (flows[period].total - allocation.principal - allocation.interest).abs()
                            < 1e-7
                    );
                    assert!(
                        (flows[period].ending_balance - allocation.ending_balance).abs() < 1e-7
                    );
                    total += flows[period].total;
                }
                assert!(
                    (total + result.residual_interest + result.residual_principal - cf.total).abs()
                        < 1e-6,
                    "all reference classes must conserve collateral cash in period {period}"
                );
            }
        }
    }

    /// Interest conservation (finding 17): the IO strip's interest is capped
    /// at the collateral interest each period, so IO + PO PV cannot exceed
    /// the PV of the collateral's total cashflows.
    #[test]
    fn io_plus_po_pv_bounded_by_collateral_pv() {
        let cmo = AgencyCmo::example_io_po().expect("AgencyCmo IO/PO example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let mut io_cmo = cmo.clone();
        io_cmo.reference_tranche_id = "IO".to_string();
        let io_pv = price_cmo(&io_cmo, &market, as_of).expect("IO prices");

        let mut po_cmo = cmo.clone();
        po_cmo.reference_tranche_id = "PO".to_string();
        let po_pv = price_cmo(&po_cmo, &market, as_of).expect("PO prices");

        // Collateral PV: discount the pool's total investor cashflows with
        // the same curve and day count as the tranche pricer.
        let collateral = resolve_collateral(&cmo, as_of).expect("collateral resolves");
        let collateral_cfs =
            generate_cashflows(&collateral, as_of, None).expect("collateral cashflows");
        let curve = market
            .get_discount(&cmo.discount_curve_id)
            .expect("discount curve");
        let day_count = curve.day_count();
        let mut collateral_pv = 0.0;
        for cf in &collateral_cfs {
            let years = day_count
                .year_fraction(as_of, cf.payment_date, DayCountContext::default())
                .expect("year fraction");
            let total = cf.interest + cf.scheduled_principal + cf.prepayment;
            collateral_pv += total * curve.df(years).expect("df");
        }

        let combined = io_pv.amount() + po_pv.amount();
        assert!(
            combined <= collateral_pv * (1.0 + 1e-9) + 1e-6,
            "IO ({}) + PO ({}) = {combined} must not exceed collateral PV {collateral_pv}",
            io_pv.amount(),
            po_pv.amount()
        );
    }

    /// The IO strip's notional must amortize with the collateral: its
    /// reported ending balance tracks `current_face × collateral balance /
    /// collateral current face` and declines as the pool pays down.
    #[test]
    fn io_notional_amortizes_with_collateral_factor() {
        let cmo = AgencyCmo::example_io_po().expect("AgencyCmo IO/PO example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        let mut io_cmo = cmo;
        io_cmo.reference_tranche_id = "IO".to_string();
        let cfs = generate_tranche_cashflows(&io_cmo, as_of, Some(60)).expect("IO cashflows");
        assert!(cfs.len() > 12);

        let original = io_cmo
            .waterfall
            .get_tranche("IO")
            .expect("IO tranche")
            .original_face
            .amount();

        // Balances strictly decrease (positive prepayment + amortization)
        // and stay below the unamortized notional after the first period.
        for window in cfs.windows(2) {
            assert!(
                window[1].ending_balance < window[0].ending_balance,
                "IO notional must amortize with the pool factor: {} -> {}",
                window[0].ending_balance,
                window[1].ending_balance
            );
        }
        let last = cfs.last().expect("non-empty");
        assert!(
            last.ending_balance < original,
            "IO ending balance {} must fall below original notional {original}",
            last.ending_balance
        );
    }

    /// Accrual (Z) acceleration: with the Z accreting, the front tranche A
    /// retires strictly faster than in the identical deal where the third
    /// tranche is a plain current-pay sequential (`example()` vs
    /// `example_accrual()` differ only in the third tranche's type).
    #[test]
    fn z_accretion_accelerates_senior_retirement() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        let retirement_period = |cmo: &AgencyCmo| -> usize {
            let mut cmo = cmo.clone();
            cmo.reference_tranche_id = "A".to_string();
            let cfs = generate_tranche_cashflows(&cmo, as_of, None).expect("cashflows");
            cfs.iter()
                .position(|cf| cf.ending_balance < 0.01)
                .expect("A retires within the projection")
        };

        let plain = AgencyCmo::example().expect("plain sequential example");
        let accrual = AgencyCmo::example_accrual().expect("accrual example");

        let plain_retire = retirement_period(&plain);
        let accrual_retire = retirement_period(&accrual);
        assert!(
            accrual_retire < plain_retire,
            "A must retire strictly earlier with a Z accrual ({accrual_retire}) than with a \
             plain sequential third tranche ({plain_retire})"
        );
    }

    /// Deal-level cash conservation with a Z tranche: across every period,
    /// cash distributed to tranches plus residuals equals collateral cash
    /// received. The accretion-directed principal is redirected interest, not
    /// new money.
    #[test]
    fn z_deal_cash_conservation_across_periods() {
        let cmo = AgencyCmo::example_accrual().expect("accrual example");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");

        let collateral = resolve_collateral(&cmo, as_of).expect("collateral resolves");
        let collateral_cfs =
            generate_cashflows(&collateral, as_of, None).expect("collateral cashflows");

        let mut waterfall = cmo.waterfall;
        let mut total_in = 0.0;
        let mut total_out = 0.0;
        for cf in &collateral_cfs {
            let result = execute_waterfall_with_principal_breakdown(
                &mut waterfall,
                cf.scheduled_principal,
                cf.prepayment,
                cf.interest,
                collateral_survival(cf.beginning_balance, cf.ending_balance),
                cf.accrual_fraction,
                cf.payment_date,
            )
            .expect("valid execute_waterfall_with_principal_breakdown fixture");
            total_in += cf.scheduled_principal + cf.prepayment + cf.interest;
            total_out += result
                .allocations
                .iter()
                .map(|a| a.interest + a.principal)
                .sum::<f64>()
                + result.residual_interest
                + result.residual_principal;
        }
        assert!(
            (total_in - total_out).abs() < 1e-4,
            "tranche cash + residuals {total_out} must equal collateral cash {total_in}"
        );
    }

    /// Priced Z cashflows are cash-only: no phantom interest while the
    /// current-pay tranches are outstanding, positive cash after they retire,
    /// and a positive PV discounted from actual cash.
    #[test]
    fn z_tranche_priced_on_cash_only() {
        let cmo = AgencyCmo::example_accrual().expect("accrual example");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let cfs = generate_tranche_cashflows(&cmo, as_of, None).expect("Z cashflows");
        assert!(!cfs.is_empty());

        // During the accretion phase (balance strictly growing) the Z pays no
        // cash at all; afterwards it pays cash interest + principal.
        let original = 30_000_000.0;
        assert!(
            cfs[0].total.abs() < 1e-9 && cfs[0].ending_balance > original,
            "period 0 must be pure accretion: total {} balance {}",
            cfs[0].total,
            cfs[0].ending_balance
        );
        let first_cash = cfs
            .iter()
            .position(|cf| cf.total > 0.0)
            .expect("Z eventually pays cash");
        assert!(first_cash > 0, "Z must not pay cash in period 0");
        for cf in &cfs[..first_cash] {
            assert!(
                cf.interest.abs() < 1e-9 && (cf.total - cf.interest).abs() < 1e-9,
                "no phantom cash during accretion"
            );
        }
        // Balance accretes strictly during the accretion phase.
        for window in cfs[..first_cash].windows(2) {
            assert!(
                window[1].ending_balance > window[0].ending_balance,
                "Z balance must grow during accretion"
            );
        }
        // Once current-pay, the Z receives cash interest on its accreted
        // balance.
        assert!(
            cfs[first_cash..].iter().any(|cf| cf.interest > 0.0),
            "Z must receive cash interest after seniors retire"
        );
        // And it is fully retired by the end of the projection.
        let last = cfs.last().expect("non-empty");
        assert!(
            last.ending_balance < 1.0,
            "Z must be retired at the end, balance {}",
            last.ending_balance
        );

        let pv = price_cmo(&cmo, &market, as_of).expect("Z prices");
        assert!(pv.amount() > 0.0, "Z PV must be positive");
    }

    #[test]
    fn test_price_po_strip() {
        let cmo = AgencyCmo::example_io_po().expect("AgencyCmo IO/PO example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        // Change reference to PO
        let mut po_cmo = cmo;
        po_cmo.reference_tranche_id = "PO".to_string();

        let pv = price_cmo(&po_cmo, &market, as_of).expect("should price");

        // PO should have positive value
        assert!(pv.amount() > 0.0);
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn date_offset_rejects_assumed_collateral_overflow() {
        let mut cmo = AgencyCmo::example_io_po().expect("cmo");
        assert!(create_assumed_collateral(&cmo, Date::MAX).is_err());
        cmo.collateral_wam_months = Some(u32::MAX);
        assert!(create_assumed_collateral(&cmo, date!(2025 - 01 - 01)).is_err());
    }

    #[test]
    fn seasoned_io_uses_current_reference_balance() {
        let mut cmo = AgencyCmo::example_io_po().expect("cmo");
        for tranche in &mut cmo.waterfall.tranches {
            tranche.current_face =
                Money::new(tranche.original_face.amount() * 0.6, Currency::USD).expect("money");
            if tranche.tranche_type == CmoTrancheType::InterestOnly {
                tranche.coupon = 0.01;
            }
        }
        let as_of = date!(2024 - 01 - 15);
        let flows = generate_tranche_cashflows(&cmo, as_of, Some(1)).expect("flows");
        let expected = 60_000_000.0 * 0.01 / 12.0;
        assert!(
            (flows[0].interest - expected).abs() < 1e-8,
            "{} versus {expected}",
            flows[0].interest
        );
    }
    /// Deal issued on seasoned collateral: the pool has original face 100mm
    /// and factor 0.7, so it enters the deal with 70mm current face. The IO
    /// references that 70mm (original = current = 70mm) and the PO carries the
    /// 70mm of principal. The IO's first coupon is `70mm × 3.5% / 12 =
    /// 204_166.67`. Scaling the IO's original face by the pool's *original*
    /// factor (the old rule) gave `70mm × 0.7 × 3.5% / 12 = 142_916.67`.
    #[test]
    fn io_on_seasoned_collateral_accrues_on_its_current_notional() {
        let as_of = date!(2024 - 01 - 15);
        let mut pool = AgencyMbsPassthrough::example().expect("pool");
        pool.original_face = Money::new(100_000_000.0, Currency::USD).expect("money");
        pool.current_face = Money::new(70_000_000.0, Currency::USD).expect("money");
        pool.issue_date = date!(2024 - 01 - 01);
        pool.maturity = date!(2054 - 01 - 01);
        pool.wam_months = 360;
        let notional = Money::new(70_000_000.0, Currency::USD).expect("money");
        let mut cmo = AgencyCmo::example_io_po().expect("cmo");
        cmo.waterfall.tranches = vec![
            CmoTranche::io_strip("IO", notional, 0.035),
            CmoTranche::po_strip("PO", notional),
        ];
        cmo.collateral = Some(Box::new(pool));
        cmo.validate().expect("deal is consistent");

        let flows = generate_tranche_cashflows(&cmo, as_of, Some(2)).expect("flows");
        let expected = 70_000_000.0 * 0.035 / 12.0;
        assert!(
            (flows[0].interest - expected).abs() < 1e-6,
            "IO first coupon {} versus {expected}",
            flows[0].interest
        );
        assert!((flows[0].interest - 142_916.666_666_67).abs() > 1.0);
    }

    /// Tranche coupons accrue on the collateral's day count. An Act/360 pool
    /// valued 15 Jan 2024 (issued 1 Jan) accrues January over 31 days, so
    /// class A (40mm, 3.5%) receives `40mm × 3.5% × 31/360 = 120_555.56`
    /// rather than the flat `40mm × 3.5% / 12 = 116_666.67`.
    #[test]
    fn tranche_interest_uses_collateral_day_count() {
        let as_of = date!(2024 - 01 - 15);
        let mut cmo = AgencyCmo::example().expect("cmo");
        let mut pool = resolve_collateral(&cmo, as_of).expect("collateral");
        pool.day_count = DayCount::Act360;
        cmo.collateral = Some(Box::new(pool));
        let flows = generate_tranche_cashflows(&cmo, as_of, Some(1)).expect("flows");
        let expected = 40_000_000.0 * 0.035 * 31.0 / 360.0;
        assert!(
            (flows[0].interest - expected).abs() < 1e-6,
            "{} versus {expected}",
            flows[0].interest
        );
        assert!((flows[0].interest - 116_666.666_666_67).abs() > 1.0);
    }

    /// The collateral backs exactly the principal tranches: a pool whose
    /// current face disagrees with the sum of principal-tranche current faces
    /// is an inconsistent deal.
    #[test]
    fn collateral_face_must_match_principal_tranches() {
        let mut pool = AgencyMbsPassthrough::example().expect("pool");
        pool.original_face = Money::new(100_000_000.0, Currency::USD).expect("money");
        let mut cmo = AgencyCmo::example_io_po().expect("cmo");
        for face in ["90000000", "99999999.999999999"] {
            pool.current_face = Money::from_decimal_str(face, Currency::USD).unwrap();
            cmo.collateral = Some(Box::new(pool.clone()));
            let err = cmo.validate().expect_err("underfunded PO");
            assert!(err.to_string().contains("collateral current face"), "{err}");
        }
    }
}

#[cfg(test)]
mod persistent_pac_regressions {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn seasoned_pac_keeps_original_dated_targets_after_serialization() {
        let mut cmo = AgencyCmo::example_pac_support().expect("PAC contract");
        let original =
            serde_json::to_value(&cmo.waterfall.tranches[0].pac_schedule).expect("schedule");
        for tranche in &mut cmo.waterfall.tranches {
            tranche.current_face = Money::new(0.8 * tranche.current_face.amount(), Currency::USD)
                .expect("seasoned face");
        }
        cmo.collateral_wam_months = Some(358);
        let roundtrip: AgencyCmo =
            serde_json::from_str(&serde_json::to_string(&cmo).expect("serialize"))
                .expect("reconstruct");
        let flows = generate_tranche_cashflows(&roundtrip, date!(2024 - 03 - 15), Some(3))
            .expect("seasoned cashflows");
        let plan = roundtrip.waterfall.tranches[0]
            .pac_schedule
            .as_ref()
            .expect("contract");
        assert_eq!(serde_json::to_value(plan).expect("schedule"), original);
        assert!(flows[0].payment_date > plan.payments[0].date);
        let pool = resolve_collateral(&roundtrip, date!(2024 - 03 - 15)).expect("pool");
        let collateral =
            finstack_quant_valuations_fixed_income::mbs_passthrough::pricer::generate_cashflows(
                &pool,
                date!(2024 - 03 - 15),
                Some(3),
            )
            .expect("collateral flows");
        for (flow, pool_flow) in flows.into_iter().zip(collateral) {
            let available = pool_flow.scheduled_principal + pool_flow.prepayment;
            let target = plan.get_payment(flow.payment_date).min(available);
            assert!(
                (flow.scheduled_principal + flow.prepayment_principal - target).abs() < 1e-7,
                "flow {flow:?}, target {}",
                plan.get_payment(flow.payment_date)
            );
        }
    }
}

/// DV01 rebuilds the collateral at the bumped prepayment speed; see the
/// dollar-roll metrics tests in `finstack-quant-valuations-fixed-income` for
/// the TBA and roll cases of the same invariant.
#[cfg(test)]
mod rate_risk_rebuild_tests {
    use super::{price_cmo, resolve_collateral};
    use crate::cmo::AgencyCmo;
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    const AS_OF: Date = date!(2026 - 01 - 15);

    fn market() -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(AS_OF)
                    .knots([(0.0, 1.0), (40.0, (-0.04_f64 * 40.0).exp())])
                    .interp(InterpStyle::LogLinear)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve")
    }

    fn bumped(bp: f64) -> MarketContext {
        market()
            .bump([MarketBump::DiscountCurve {
                id: "USD-OIS".into(),
                spec: BumpSpec::parallel_bp(bp),
            }])
            .expect("bump")
    }

    fn psa(model: &PrepaymentModelSpec) -> f64 {
        match model {
            PrepaymentModelSpec::Psa { speed_multiplier } => *speed_multiplier,
            _ => panic!("generic pools use a PSA model"),
        }
    }

    fn dv01(instrument: &dyn Instrument) -> f64 {
        instrument
            .price_with_metrics(
                &market(),
                AS_OF,
                &[MetricId::Dv01],
                PricingOptions::default(),
            )
            .expect("metrics")
            .measures["dv01"]
    }

    fn assert_prepayment_aware(actual: f64, expected: f64, static_dv01: f64) {
        assert!(
            (actual - expected).abs() < 1e-6 * expected.abs().max(1.0),
            "dv01 {actual} versus hand {expected}"
        );
        assert!(
            (actual - static_dv01).abs() > 1e-3 * static_dv01.abs(),
            "dv01 {actual} must differ from the static-prepayment {static_dv01}"
        );
    }

    #[test]
    fn cmo_dv01_shifts_the_collateral_speed() {
        let mut cmo = AgencyCmo::example().expect("cmo");
        cmo.metric_pricing_overrides.bump_config.rate_bump_bp = Some(1.0);
        let collateral = resolve_collateral(&cmo, AS_OF).expect("collateral");
        let base_psa = psa(&collateral.prepayment_spec);
        let at = |bp: f64| {
            let mut pool = collateral.clone();
            pool.prepayment_spec = PrepaymentModelSpec::psa(base_psa * 2f64.powf(-0.01 * bp));
            let mut shifted = cmo.clone();
            shifted.collateral = Some(Box::new(pool));
            price_cmo(&shifted, &bumped(bp), AS_OF)
                .expect("price")
                .amount()
        };
        let expected = (at(1.0) - at(-1.0)) / 2.0;
        let static_dv01 = (price_cmo(&cmo, &bumped(1.0), AS_OF).expect("up").amount()
            - price_cmo(&cmo, &bumped(-1.0), AS_OF)
                .expect("down")
                .amount())
            / 2.0;
        assert_prepayment_aware(dv01(&cmo), expected, static_dv01);
    }
}
