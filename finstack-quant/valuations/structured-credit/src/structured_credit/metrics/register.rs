//! Metric registration and calculators.

use finstack_quant_core::market_data::traits::Discounting;

/// The flows on or after `settlement` as `(t, df, amount)`: the native
/// elapsed year fraction on `curve.day_count()`, the discount factor from
/// `settlement`, and the cashflow amount. Entitled same-day settlement cash
/// (`date == settlement`) carries `t = 0.0` and `df = 1.0`.
///
/// # Arguments
///
/// * `flows` - Dated cashflows; flows strictly before `settlement` are dropped.
/// * `curve` - Discount curve supplying `day_count()` and `df_between_dates(settlement, date)`.
/// * `settlement` - Date the flows are discounted to and timed from.
///
/// # Errors
///
/// Returns the first year-fraction or discount-factor error, in flow order.
pub(crate) fn discounted_flows(
    flows: &[(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )],
    curve: &finstack_quant_core::market_data::term_structures::DiscountCurve,
    settlement: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<Vec<(f64, f64, f64)>> {
    let day_count = curve.day_count();
    flows
        .iter()
        .filter(|(date, _)| *date >= settlement)
        .map(|(date, amount)| {
            if *date == settlement {
                return Ok((0.0, 1.0, amount.amount()));
            }
            let t = day_count.year_fraction(
                settlement,
                *date,
                finstack_quant_core::dates::DayCountContext::default(),
            )?;
            let df = curve.df_between_dates(settlement, *date)?;
            Ok((t, df, amount.amount()))
        })
        .collect()
}

pub(crate) fn metric_deal(
    context: &finstack_quant_valuations_core::metrics::MetricContext,
) -> finstack_quant_core::Result<&crate::structured_credit::StructuredCredit> {
    use crate::structured_credit::StructuredCreditTranche;
    if let Some(note) = context
        .instrument
        .as_any()
        .downcast_ref::<StructuredCreditTranche>()
    {
        return Ok(note.deal());
    }
    context.instrument_as()
}

/// Reprice a (bumped) deal on the scope of the metric context: the named
/// tranche when the context carries one tranche's cashflows (set by
/// [`tranche_metrics`](crate::structured_credit::tranche_metrics)'s registry pass), else the whole deal
/// through the context's pricing dispatch. Keeps the bump metrics
/// (Default01, Prepayment01, Recovery01, Severity01) per tranche.
///
/// # Arguments
///
/// * `context` - Metric context; its `detailed_tranche_cashflows` names the
///   tranche in scope.
/// * `deal` - The (bumped) deal to price.
/// * `as_of` - Valuation date of the reprice.
pub(crate) fn reprice_in_scope(
    context: &finstack_quant_valuations_core::metrics::MetricContext,
    deal: &crate::structured_credit::StructuredCredit,
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<f64> {
    match context.ext::<crate::structured_credit::TrancheCashflows>() {
        Some(flows) => Ok(deal
            .value_tranche(&flows.tranche_id, context.curves.as_ref(), as_of)?
            .amount()),
        None => context.reprice_instrument_raw(deal, context.curves.as_ref(), as_of),
    }
}

/// Register all structured credit metrics
pub(crate) fn register_structured_credit_metrics(
    registry: &mut finstack_quant_valuations_core::metrics::MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    register_scope_metrics(registry, InstrumentType::StructuredCredit)?;
    register_scope_metrics(registry, InstrumentType::StructuredCreditTranche)
}

fn register_scope_metrics(
    registry: &mut finstack_quant_valuations_core::metrics::MetricRegistry,
    instrument: finstack_quant_valuations_core::pricer::InstrumentType,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: instrument,
        metrics: [
            // Standard cashflow-based metrics
            (Accrued, super::pricing::AccruedCalculator),
            (DirtyPrice, super::pricing::DirtyPriceCalculator),
            (CleanPrice, super::pricing::CleanPriceCalculator),
            (CleanPricePct, super::pricing::PricePctCalculator::Clean),
            (DirtyPricePct, super::pricing::PricePctCalculator::Dirty),
            (WAL, super::pricing::WalCalculator),
            (DurationMac, super::risk::MacaulayDurationCalculator),
            (DurationMod, super::risk::ModifiedDurationCalculator),
            (Convexity, super::risk::ConvexityCalculator),
            (Ytm, super::risk::YtmCalculator),
            (ZSpread, super::risk::ZSpreadCalculator),
            (Cs01, super::risk::Cs01Calculator),
            // BucketedCs01: key-rate z-spread CS01 — the parallel z-spread shock
            // attributed to standard tenor buckets by cashflow year fraction.
            // (StructuredCredit has no credit curve; the z-spread is a scalar,
            // so "key-rate" here is a time-bucketing of that scalar's effect.)
            (BucketedCs01, super::risk::BucketedCs01Calculator),
            (SpreadDuration, super::risk::SpreadDurationCalculator),
            // AssetPool metrics
            (WAM, super::pool::WamCalculator),
            (CPR, super::pool::CprCalculator),
            (CDR, super::pool::CdrCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            // Model-specific risk metrics (custom metrics)
            (Recovery01, super::risk::recovery01::Recovery01Calculator),
            (Prepayment01, super::risk::prepayment01::Prepayment01Calculator),
            (Default01, super::risk::default01::Default01Calculator),
            (Severity01, super::risk::severity01::Severity01Calculator),
            (CloWarf, super::pool::CloWarfCalculator),
            (CmbsDscr, super::deal_specific::CmbsDscrCalculator::new()),
            (CloWas, super::pool::CloWasCalculator),
            (AbsChargeOff, super::deal_specific::AbsChargeOffCalculator),
            (AbsDelinquency, super::deal_specific::AbsDelinquencyCalculator),
            (AbsExcessSpread, super::deal_specific::AbsExcessSpreadCalculator),
            (AbsPaymentRate, super::deal_specific::AbsPaymentRateCalculator),
            (AbsCreditEnhancement, super::deal_specific::AbsCreditEnhancementCalculator),
        ]
    }
    Ok(())
}
