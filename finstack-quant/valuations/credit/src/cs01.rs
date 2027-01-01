//! Credit-convention-aware CS01 for the credit-derivative family.
//!
//! The generic bump-and-reprice CS01 in the metrics core shifts a hazard
//! curve in place. A CDS-family instrument instead re-bootstraps its hazard
//! curve from bumped par quotes under its own doc clause and valuation
//! convention, which [`CdsCs01Conventions`] supplies; single-name CDS add a
//! hazard-reprice cache so the key-rate series reuses one premium-leg
//! decomposition.

use std::marker::PhantomData;
use std::sync::{Arc, Weak};

use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    Cs01Request, compute_key_rate_cs01_series_with_context_raw,
    compute_parallel_cs01_with_context_raw, cs01_reval, resolve_optional_cs01_curves,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::recalibration::DealCdsQuoteOverride;

/// Per-deal CS01 conventions supplied by credit instruments (CDS, CDS Option).
///
/// The generic
/// [`GenericParallelCs01`](finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01) /
/// [`GenericBucketedCs01`](finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericBucketedCs01) calculators
/// re-bootstrap the hazard curve under fixed `doc_clause: None` /
/// `cds_valuation_convention: None`. For genuine credit instruments those are
/// **per-deal** quote-convention inputs to the par-spread→hazard bootstrap, so
/// they must be read off the specific instrument at `calculate()` time rather
/// than baked into a per-type calculator.
///
/// This trait collects every credit-specific CS01 input so the
/// [`CreditParallelCs01`] / [`CreditBucketedCs01`] calculators can fully
/// reproduce the behaviour of the former bespoke `cds` / `cds_option` CS01
/// calculators with byte-identical output.
pub(crate) trait CdsCs01Conventions {
    /// Doc clause and valuation convention used to re-bootstrap the hazard
    /// curve from par spreads.
    ///
    /// `as_of` is supplied so instruments that derive the convention from a
    /// date-dependent synthetic underlying (e.g. a CDS option) can build it
    /// against the actual valuation date.
    fn cs01_bootstrap_convention(
        &self,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(CdsDocClause, CdsValuationConvention)>;

    /// Optional pre-check run before the CS01 compute.
    ///
    /// Returning `Ok(Some(v))` short-circuits CS01 to `v` (e.g. a CDS option
    /// past expiry reports `0.0`). Returning `Err(..)` surfaces a hard
    /// validation/calibration error (e.g. a CDS option whose hazard curve
    /// carries no par-spread points). `Ok(None)` proceeds normally.
    fn cs01_precheck(
        &self,
        _context: &MetricContext,
        _hazard_id: &CurveId,
    ) -> finstack_quant_core::Result<Option<f64>> {
        Ok(None)
    }

    /// Optional deal-level clean-spread override passed to the provider.
    fn cs01_deal_quote_override(&self) -> Option<DealCdsQuoteOverride> {
        None
    }
}

/// Resolved CDS spread-risk inputs shared by CS01 and CS-Gamma.
pub(crate) struct PreparedCdsRiskContext {
    pub(crate) hazard_id: CurveId,
    pub(crate) discount_id: CurveId,
    pub(crate) doc_clause: CdsDocClause,
    pub(crate) valuation_convention: CdsValuationConvention,
    pub(crate) deal_quote_override: Option<DealCdsQuoteOverride>,
}

impl PreparedCdsRiskContext {
    /// Build the quote-space CS01 request for this deal's conventions.
    pub(crate) fn cs01_request(&self, bump_bp: f64) -> Cs01Request {
        Cs01Request {
            bump_bp,
            discount_curve_id: self.discount_id.clone(),
            doc_clause: Some(self.doc_clause),
            cds_valuation_convention: Some(self.valuation_convention),
            deal_quote_override: self.deal_quote_override,
        }
    }
}

/// Resolve CDS spread-risk inputs, apply any deal-quote market override, run
/// the calculation, and restore the original market on both success and error.
pub(crate) fn with_prepared_cds_risk_context<I>(
    context: &mut MetricContext,
    missing_credit_curve_value: Option<f64>,
    operation: &str,
    calculate: impl FnOnce(
        &mut MetricContext,
        &PreparedCdsRiskContext,
    ) -> finstack_quant_core::Result<f64>,
) -> finstack_quant_core::Result<f64>
where
    I: Instrument + CdsCs01Conventions + 'static,
{
    let instrument: &I = context.instrument_as()?;
    let Some((hazard_id, discount_id)) =
        resolve_optional_cs01_curves(instrument, missing_credit_curve_value.is_some(), operation)?
    else {
        return Ok(missing_credit_curve_value.unwrap_or(0.0));
    };

    if let Some(value) = context
        .instrument_as::<I>()?
        .cs01_precheck(context, &hazard_id)?
    {
        return Ok(value);
    }

    let discount_id = discount_id.ok_or_else(|| finstack_quant_core::Error::Calibration {
        message: format!(
            "{operation} requires the calibration discount curve for hazard curve '{}'",
            hazard_id.as_str()
        ),
        category: "cs01_rebootstrap".to_string(),
    })?;
    let (doc_clause, valuation_convention) = context
        .instrument_as::<I>()?
        .cs01_bootstrap_convention(context.as_of)?;
    let deal_quote_override = context.instrument_as::<I>()?.cs01_deal_quote_override();

    let prepared = PreparedCdsRiskContext {
        hazard_id,
        discount_id,
        doc_clause,
        valuation_convention,
        deal_quote_override,
    };
    calculate(context, &prepared)
}

struct RequestPreparedCds {
    instrument: Weak<dyn Instrument>,
    curves: Weak<MarketContext>,
    as_of: finstack_quant_core::dates::Date,
    prepared: Arc<crate::cds::pricing::PreparedCds>,
}

fn get_or_build_request_prepared_cds(
    context: &mut MetricContext,
) -> finstack_quant_core::Result<Option<Arc<crate::cds::pricing::PreparedCds>>> {
    let Ok(cds) = context.instrument_as::<crate::cds::CreditDefaultSwap>() else {
        return Ok(None);
    };
    let instrument = Arc::downgrade(&context.instrument);
    let curves = Arc::downgrade(&context.curves);
    let as_of = context.as_of;
    if let Some(existing) = context.ext::<RequestPreparedCds>()
        && existing.instrument.ptr_eq(&instrument)
        && existing.curves.ptr_eq(&curves)
        && existing.as_of == as_of
    {
        return Ok(Some(Arc::clone(&existing.prepared)));
    }
    let prepared = Arc::new(crate::cds::pricing::PreparedCds::new(
        cds,
        context.curves.as_ref(),
        as_of,
    )?);
    context.set_ext(RequestPreparedCds {
        instrument,
        curves,
        as_of,
        prepared: Arc::clone(&prepared),
    });
    Ok(Some(prepared))
}

/// Credit-convention-aware parallel CS01 calculator.
///
/// Behaves like
/// [`GenericParallelCs01`](finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01) but reads the per-deal `doc_clause`
/// and `cds_valuation_convention` (and optional pre-check / curve override)
/// from the instrument via [`CdsCs01Conventions`]. Used by `CreditDefaultSwap`
/// and `CdsOption`.
pub(crate) struct CreditParallelCs01<I> {
    _phantom: PhantomData<I>,
}

impl<I> Default for CreditParallelCs01<I> {
    fn default() -> Self {
        Self {
            _phantom: PhantomData,
        }
    }
}

impl<I> MetricCalculator for CreditParallelCs01<I>
where
    I: Instrument + CdsCs01Conventions + 'static,
{
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        with_prepared_cds_risk_context::<I>(context, None, "CS01", |context, prepared| {
            let bump_bp = bump_config::resolve(context)?.credit_spread_bump_bp;
            let request = prepared.cs01_request(bump_bp);
            finstack_quant_valuations_core::metrics::sensitivities::cs01::ensure_cs01_prefetch(
                context,
                &prepared.hazard_id,
                &request,
                true,
                false,
            );
            let cds_cache = get_or_build_request_prepared_cds(context)?;
            let cs01 = if let Some(cache) = cds_cache {
                let hazard_key = prepared.hazard_id.clone();
                compute_parallel_cs01_with_context_raw(
                    context,
                    &prepared.hazard_id,
                    &request,
                    move |temp_ctx: &MarketContext| {
                        let surv = temp_ctx.get_hazard(hazard_key.as_str())?;
                        cache.price(surv.as_ref())
                    },
                )?
            } else {
                let reval = cs01_reval(context);
                compute_parallel_cs01_with_context_raw(
                    context,
                    &prepared.hazard_id,
                    &request,
                    reval,
                )?
            };
            context.insert_computed(
                MetricId::composite(&MetricId::Cs01, &[prepared.hazard_id.as_str()]),
                cs01,
            )?;
            Ok(cs01)
        })
    }
}

/// Credit-convention-aware bucketed (key-rate) CS01 calculator.
///
/// Behaves like
/// [`GenericBucketedCs01`](finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericBucketedCs01) but reads the per-deal CDS bootstrap
/// convention from the instrument via [`CdsCs01Conventions`].
pub(crate) struct CreditBucketedCs01<I> {
    _phantom: PhantomData<I>,
}

impl<I> Default for CreditBucketedCs01<I> {
    fn default() -> Self {
        Self {
            _phantom: PhantomData,
        }
    }
}

impl<I> MetricCalculator for CreditBucketedCs01<I>
where
    I: Instrument + CdsCs01Conventions + 'static,
{
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        with_prepared_cds_risk_context::<I>(context, None, "bucketed CS01", |context, prepared| {
            let defaults = bump_config::resolve(context)?;
            let bump_bp = defaults.credit_spread_bump_bp;
            let series_id =
                MetricId::composite(&MetricId::BucketedCs01, &[prepared.hazard_id.as_str()]);
            let request = prepared.cs01_request(bump_bp);
            finstack_quant_valuations_core::metrics::sensitivities::cs01::ensure_cs01_prefetch(
                context,
                &prepared.hazard_id,
                &request,
                false,
                true,
            );
            let cds_cache = get_or_build_request_prepared_cds(context)?;
            if let Some(cache) = cds_cache {
                let hazard_key = prepared.hazard_id.clone();
                compute_key_rate_cs01_series_with_context_raw(
                    context,
                    &prepared.hazard_id,
                    series_id,
                    &request,
                    move |temp_ctx: &MarketContext| {
                        let surv = temp_ctx.get_hazard(hazard_key.as_str())?;
                        cache.price(surv.as_ref())
                    },
                )
            } else {
                let reval = cs01_reval(context);
                compute_key_rate_cs01_series_with_context_raw(
                    context,
                    &prepared.hazard_id,
                    series_id,
                    &request,
                    reval,
                )
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cds::{CdsTradeParams, CreditDefaultSwap};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_valuations_core::instruments::PayReceive;
    use finstack_quant_valuations_core::market::conventions::CdsConvention;
    use rust_decimal::Decimal;
    use time::macros::date;

    #[test]
    fn request_prepared_cds_reuses_same_arc_and_invalidates_on_replacement()
    -> finstack_quant_core::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)?;
        let market = Arc::new(MarketContext::new().insert(disc)?);
        let cds = Arc::new(CreditDefaultSwap::from_convention(
            CdsConvention::IsdaNa,
            Decimal::from(100),
            CdsTradeParams {
                id: InstrumentId::new("CDS-CACHE"),
                notional: Money::from((10_000_000_i64, Currency::USD)),
                side: PayReceive::Pay,
                include_valuation_date_cashflows: false,
                start: date!(2025 - 03 - 20),
                end: date!(2030 - 03 - 20),
                recovery_rate: 0.4,
                discount_curve_id: CurveId::new("USD-OIS"),
                credit_curve_id: CurveId::new("CREDIT"),
            },
        )?);
        let mut context = MetricContext::new(
            Arc::clone(&cds) as Arc<dyn Instrument>,
            Arc::clone(&market),
            as_of,
            Money::new(0.0, Currency::USD)?,
            MetricContext::default_config(),
        );

        let first = get_or_build_request_prepared_cds(&mut context)?.expect("prepared cds");
        let second = get_or_build_request_prepared_cds(&mut context)?.expect("cached cds");
        assert!(Arc::ptr_eq(&first, &second));

        let cached_entry = context.ext::<RequestPreparedCds>().expect("entry present");
        let old_curves_weak = Weak::clone(&cached_entry.curves);
        let old_inst_weak = Weak::clone(&cached_entry.instrument);
        assert!(old_inst_weak.ptr_eq(&Arc::downgrade(&context.instrument)));

        // Replacing the instrument clears extensions and produces a fresh cache entry.
        context.set_instrument(Arc::new((*cds).clone()));
        let third = get_or_build_request_prepared_cds(&mut context)?.expect("rebuilt cds");
        assert!(!Arc::ptr_eq(&first, &third));

        // Dropping every strong reference while Weak keys stay alive must leave
        // the old allocation identity distinct from a newly allocated market.
        drop(cds);
        drop(market);
        drop(context);
        assert_eq!(old_curves_weak.strong_count(), 0);
        assert_eq!(old_inst_weak.strong_count(), 0);
        let replacement_disc = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F)?;
        let replacement_market = Arc::new(MarketContext::new().insert(replacement_disc)?);
        assert!(!old_curves_weak.ptr_eq(&Arc::downgrade(&replacement_market)));
        Ok(())
    }
}
