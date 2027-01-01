//! Metric registration and calculators.

use super::{
    AccruedInterestCalculator, AssetSwapMarketCalculator, AssetSwapParCalculator,
    BondBucketedCs01Calculator, BondBucketedDv01Calculator, BondCs01Calculator, BondDv01Calculator,
    BondSpreadDurationCalculator, BondWalCalculator, CleanPriceCalculator, ConvexityCalculator,
    DirtyPriceCalculator, DiscountMarginCalculator, EmbeddedOptionValueCalculator,
    EmbeddedOptionVegaCalculator, GSpreadCalculator, ISpreadCalculator,
    JapaneseSimpleYieldCalculator, MacaulayDurationCalculator, ModifiedDurationCalculator,
    OasCalculator, PricePctCalculator, YieldDv01Calculator, YtmCalculator, YtwCalculator,
    ZSpreadCalculator,
};
use crate::bond::pricing::quote_conversions::{WorkoutPath, YieldCompounding, street_flow_times};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use std::sync::Arc;

/// Pricing model the metric request selected, else the bond's default model.
pub(crate) fn active_model(
    context: &finstack_quant_valuations_core::metrics::MetricContext,
    bond: &crate::bond::Bond,
) -> finstack_quant_valuations_core::pricer::ModelKey {
    context
        .pricing_model()
        .unwrap_or_else(|| bond.default_pricing_model())
}

/// `bond` with its price-driving quotes replaced by a quoted OAS (decimal).
pub(crate) fn oas_pinned(mut bond: crate::bond::Bond, oas: f64) -> crate::bond::Bond {
    crate::bond::pricing::quote_conversions::clear_price_driving_overrides(&mut bond);
    bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(oas);
    bond
}

/// `bond` with its price-driving quotes replaced by a spread (decimal) on top of
/// the default model.
pub(crate) fn curve_fit_pinned(mut bond: crate::bond::Bond, spread: f64) -> crate::bond::Bond {
    crate::bond::pricing::quote_conversions::clear_price_driving_overrides(&mut bond);
    bond.curve_fit_spread = Some(spread);
    bond
}

/// `bond` with its price-driving quotes replaced by a quoted Z-spread (decimal).
pub(crate) fn z_pinned(mut bond: crate::bond::Bond, z_spread: f64) -> crate::bond::Bond {
    crate::bond::pricing::quote_conversions::clear_price_driving_overrides(&mut bond);
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(z_spread);
    bond
}

/// Reprice `bond` at `as_of` through the context's dispatch when the request
/// selected a model, else through `model` directly on the bond.
pub(crate) fn reprice_selected(
    context: &finstack_quant_valuations_core::metrics::MetricContext,
    bond: &crate::bond::Bond,
    model: finstack_quant_valuations_core::pricer::ModelKey,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if context.pricing_model().is_some() {
        context.reprice_instrument_raw(bond, market, as_of)
    } else {
        bond.price_for_model_raw(model, market, as_of)
    }
}

/// [`quoted_workout_path`](crate::bond::pricing::quote_conversions::quoted_workout_path) for the context's bond on its entitled flows at
/// the quote date, computed once per metric request and cached on the
/// context.
pub(crate) fn context_workout_path(
    context: &mut finstack_quant_valuations_core::metrics::MetricContext,
) -> finstack_quant_core::Result<Option<WorkoutPath>> {
    if let Some(cached) = context.ext::<WorkoutPathCache>() {
        return Ok(cached.0.clone());
    }
    let path = {
        let bond: &crate::bond::Bond = context.instrument_as()?;
        let quotes = &bond.instrument_pricing_overrides.market_quotes;
        let has_workout_driver = quotes.quoted_clean_price_pct.is_some()
            || quotes.quoted_dirty_price_currency.is_some()
            || quotes.quoted_ytm.is_some()
            || quotes.quoted_ytw.is_some()
            || quotes.quoted_oas.is_some();
        if !bond.has_exercise_rights() || !has_workout_driver {
            context.set_ext(WorkoutPathCache(None));
            return Ok(None);
        }
        let quote_ctx = crate::bond::pricing::settlement::QuoteDateContext::new(
            bond,
            &context.curves,
            context.as_of,
        )?;
        let flows = quote_ctx.entitled_flows(bond, &context.curves, context.as_of)?;
        let precomputed_dirty = if quotes.quoted_oas.is_some()
            && quotes.quoted_clean_price_pct.is_none()
            && quotes.quoted_dirty_price_currency.is_none()
        {
            // Reuse the context's already-evaluated base PV under the selected
            // model rather than invoking a second tree/MC repricing.
            Some(
                crate::bond::pricing::settlement::model_dirty_at_quote_date_for_model(
                    bond,
                    super::active_model(context, bond),
                    context.curves.as_ref(),
                    context.as_of,
                    quote_ctx.quote_date,
                    context.base_value.amount(),
                )?,
            )
        } else {
            None
        };
        crate::bond::pricing::quote_conversions::quoted_workout_path_with_dirty(
            bond,
            context.curves.as_ref(),
            context.as_of,
            &flows,
            precomputed_dirty,
        )?
    };
    context.set_ext(WorkoutPathCache(path.clone()));
    Ok(path)
}

/// Maturity cash timed at settlement. The context fixes the instrument,
/// settlement date and entitled flows. Workout paths and Moosmüller yields
/// use separate clocks and never populate this entry.
#[derive(Clone)]
pub(super) struct StreetTiming {
    quote_date: Date,
    pub(super) timed: Arc<Vec<(Date, f64, Money)>>,
    pub(super) compounding: YieldCompounding,
}

/// Time the full maturity path under the bond's Street convention.
///
/// # Arguments
///
/// * `context` - Request with the settlement-entitled maturity cashflows.
/// * `quote_date` - Buyer settlement date from which to measure coupon periods.
pub(super) fn maturity_timing(
    context: &mut MetricContext,
    quote_date: Date,
) -> finstack_quant_core::Result<StreetTiming> {
    if let Some(timing) = context.ext::<StreetTiming>()
        && timing.quote_date == quote_date
    {
        return Ok(timing.clone());
    }
    let (timed, compounding) = street_flow_times(
        context.instrument_as()?,
        context.require_cashflows()?,
        quote_date,
    )?;
    let timing = StreetTiming {
        quote_date,
        timed: Arc::new(timed),
        compounding,
    };
    context.set_ext(timing.clone());
    Ok(timing)
}

/// One workout or maturity path shared by duration, convexity and yield DV01.
#[derive(Clone)]
pub(crate) struct YieldRiskBasis {
    /// Yield the risk is measured at (workout yield or YTM).
    pub(crate) yield_rate: f64,
    /// Risk cashflows with their year fractions from the quote date.
    pub(crate) timed: Arc<Vec<(Date, f64, Money)>>,
    /// Effective discount law for the dated yield experiment.
    pub(crate) compounding: YieldCompounding,
    /// Quote-law price at the selected yield.
    pub(crate) price: f64,
    /// Optional explicit contractual Moosmüller first-period anchor `w`
    /// (VALUATIONS-BONDS-10 §5).
    pub(crate) moosmuller_w: Option<f64>,
}

/// Build the yield basis once per instrument and pricing dispatch.
///
/// Order-independent: registered yield-risk metrics (`DurationMac`,
/// `DurationMod`, `Convexity`, `YieldDv01`) always anchor on the bond's
/// canonical Street `Ytm` / `WorkoutPath` basis and never depend on whether
/// `MoosmullerYtm` happened to execute earlier in the same request. Callers
/// electing an explicit non-Street compounding basis (such as Moosmüller with
/// contractual anchor `moosmuller_w`) use [`bond_yield_risk`].
///
/// # Arguments
///
/// * `context` - Request holding the computed yield, entitled cashflows and
///   selected workout path, if applicable.
pub(crate) fn yield_risk_basis(
    context: &mut MetricContext,
) -> finstack_quant_core::Result<YieldRiskBasis> {
    if let Some(basis) = context.ext::<YieldRiskBasis>() {
        return Ok(basis.clone());
    }
    let bond: &crate::bond::Bond = context.instrument_as()?;
    let elected = bond
        .yield_risk_compounding
        .unwrap_or(YieldCompounding::Street);
    let frequency = bond.cashflow_spec.frequency();
    let quote_date = crate::bond::pricing::settlement::settlement_date(bond, context.as_of)?;

    let (yield_rate, timed, compounding, moosmuller_w) = match elected {
        YieldCompounding::Street => {
            let ytm = context.computed_metric(&MetricId::Ytm)?;
            let workout = context_workout_path(context)?;
            let bond: &crate::bond::Bond = context.instrument_as()?;
            match workout {
                Some(path) => {
                    let (timed, compounding) = street_flow_times(bond, &path.flows, quote_date)?;
                    (path.yield_rate, Arc::new(timed), compounding, None)
                }
                None => {
                    let timing = maturity_timing(context, quote_date)?;
                    (ytm, timing.timed, timing.compounding, None)
                }
            }
        }
        YieldCompounding::Moosmuller => {
            if bond.has_exercise_rights() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Moosmüller yield risk is not defined for option-bearing workout bond '{}'",
                    bond.id.as_str()
                )));
            }
            let quote_ctx = crate::bond::pricing::settlement::QuoteDateContext::new(
                bond,
                &context.curves,
                context.as_of,
            )?;
            let dirty_amount =
                super::price_yield_spread::quote_date_dirty_target(bond, context, &quote_ctx)?;
            let dirty_money = Money::from_model_value(dirty_amount, bond.notional.currency())?;
            let flows = quote_ctx.entitled_flows(bond, &context.curves, context.as_of)?;
            let (timed, w) = crate::bond::pricing::quote_conversions::moosmuller_flow_times(
                bond, &flows, quote_date,
            )?;
            let spec = crate::bond::pricing::ytm_solver::YtmPricingSpec {
                day_count: bond.cashflow_spec.day_count(),
                notional: bond.notional,
                coupon_rate: bond.cashflow_spec.fixed_coupon_rate().unwrap_or(0.0),
                compounding: YieldCompounding::Moosmuller,
                frequency,
            };
            let y = crate::bond::pricing::ytm_solver::solve_ytm_timed_with_anchor(
                &timed,
                dirty_money,
                spec,
                Some(w),
            )?;
            (y, Arc::new(timed), YieldCompounding::Moosmuller, Some(w))
        }
        YieldCompounding::Rate(rate_comp) => {
            let quote_ctx = crate::bond::pricing::settlement::QuoteDateContext::new(
                bond,
                &context.curves,
                context.as_of,
            )?;
            let dirty_amount =
                super::price_yield_spread::quote_date_dirty_target(bond, context, &quote_ctx)?;
            let dirty_money = Money::from_model_value(dirty_amount, bond.notional.currency())?;
            let flows = quote_ctx.entitled_flows(bond, &context.curves, context.as_of)?;
            let timed =
                crate::bond::pricing::quote_conversions::bond_flow_times(bond, &flows, quote_date)?;
            let eff = YieldCompounding::Rate(rate_comp);
            let spec = crate::bond::pricing::ytm_solver::YtmPricingSpec {
                day_count: bond.cashflow_spec.day_count(),
                notional: bond.notional,
                coupon_rate: bond.cashflow_spec.fixed_coupon_rate().unwrap_or(0.0),
                compounding: eff,
                frequency,
            };
            let y = crate::bond::pricing::ytm_solver::solve_ytm_timed_with_anchor(
                &timed,
                dirty_money,
                spec,
                None,
            )?;
            (y, Arc::new(timed), eff, None)
        }
    };
    let price = crate::bond::pricing::quote_conversions::price_from_ytm_timed_with_anchor(
        &timed,
        frequency,
        yield_rate,
        compounding,
        moosmuller_w,
    )?;
    if !price.is_finite() || price <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Yield risk requires a finite positive dirty price".into(),
        ));
    }
    let basis = YieldRiskBasis {
        yield_rate,
        timed,
        compounding,
        price,
        moosmuller_w,
    };
    context.set_ext(basis.clone());
    Ok(basis)
}

/// Complete quoted-yield risk bundle on an explicitly elected compounding basis
/// (VALUATIONS-BONDS-14 §1–§4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BondYieldRisk {
    /// Quoted yield solving the settlement dirty price under the elected law (decimal).
    pub yield_rate: f64,
    /// Repriced settlement dirty price at `yield_rate` (whole-position native currency).
    pub price: f64,
    /// Macaulay duration in quote years.
    pub duration_mac: f64,
    /// Modified duration (`-(1/P) dP/dy`) in years.
    pub duration_mod: f64,
    /// Unscaled convexity (`(1/P) d²P/dy²`) in years².
    pub convexity: f64,
    /// Signed yield DV01 (`1e-4 * dP/dy`) in whole-position native currency per +1 bp yield move.
    pub yield_dv01: f64,
}

/// Compute quoted-yield duration, convexity, and yield DV01 under an explicitly
/// elected [`YieldCompounding`] law (order-independent, resolving contractual
/// `moosmuller_w` directly from the bond schedule when Moosmüller is elected).
///
/// # Arguments
///
/// * `bond` - Bond contract (with optional market quotes for target dirty price).
/// * `curves` - Market context used to project cashflows and derive settlement dirty price.
/// * `as_of` - Trade/valuation date from which settlement is resolved.
/// * `compounding` - Explicitly elected quoted-yield compounding law (`Street`,
///   `Moosmuller`, or `Rate(Compounding)`).
///
/// # Errors
///
/// Returns a validation error when Moosmüller is requested on an ineligible
/// schedule or option-bearing workout path, or when the yield solve or
/// derivatives encounter a non-positive denominator or non-positive dirty price.
pub fn bond_yield_risk(
    bond: &crate::bond::Bond,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
    compounding: YieldCompounding,
) -> finstack_quant_core::Result<BondYieldRisk> {
    let quote_ctx = crate::bond::pricing::settlement::QuoteDateContext::new(bond, curves, as_of)?;
    let quote_date = quote_ctx.quote_date;
    let flows = quote_ctx.entitled_flows(bond, curves, as_of)?;
    let model = bond.default_pricing_model();
    let dirty_amount =
        match crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides(
            bond, curves, as_of, model, None,
        )? {
            Some(dirty) => dirty,
            None => {
                let pv = bond.price_for_model_raw(model, curves, as_of)?;
                crate::bond::pricing::settlement::model_dirty_at_quote_date_for_model(
                    bond, model, curves, as_of, quote_date, pv,
                )?
            }
        };
    let dirty_money = Money::from_model_value(dirty_amount, bond.notional.currency())?;
    let frequency = bond.cashflow_spec.frequency();
    let make_spec =
        |eff_compounding: YieldCompounding| crate::bond::pricing::ytm_solver::YtmPricingSpec {
            day_count: bond.cashflow_spec.day_count(),
            notional: bond.notional,
            coupon_rate: bond.cashflow_spec.fixed_coupon_rate().unwrap_or(0.0),
            compounding: eff_compounding,
            frequency,
        };
    let (yield_rate, timed, effective_compounding, moosmuller_w) = match compounding {
        YieldCompounding::Moosmuller => {
            if bond.has_exercise_rights() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Moosmüller yield risk is not defined for option-bearing workout bond '{}'",
                    bond.id.as_str()
                )));
            }
            let (timed, w) = crate::bond::pricing::quote_conversions::moosmuller_flow_times(
                bond, &flows, quote_date,
            )?;
            let y = crate::bond::pricing::ytm_solver::solve_ytm_timed_with_anchor(
                &timed,
                dirty_money,
                make_spec(YieldCompounding::Moosmuller),
                Some(w),
            )?;
            (y, Arc::new(timed), YieldCompounding::Moosmuller, Some(w))
        }
        YieldCompounding::Street => {
            if let Some(workout) =
                crate::bond::pricing::quote_conversions::quoted_workout_path_with_dirty(
                    bond,
                    curves,
                    as_of,
                    &flows,
                    bond.instrument_pricing_overrides
                        .market_quotes
                        .quoted_oas
                        .map(|_| dirty_amount),
                )?
            {
                let (timed, eff) = street_flow_times(bond, &workout.flows, quote_date)?;
                (workout.yield_rate, Arc::new(timed), eff, None)
            } else {
                let (timed, eff) = street_flow_times(bond, &flows, quote_date)?;
                let y = crate::bond::pricing::ytm_solver::solve_ytm_timed_with_anchor(
                    &timed,
                    dirty_money,
                    make_spec(eff),
                    None,
                )?;
                (y, Arc::new(timed), eff, None)
            }
        }
        YieldCompounding::Rate(rate_comp) => {
            let timed =
                crate::bond::pricing::quote_conversions::bond_flow_times(bond, &flows, quote_date)?;
            let eff = YieldCompounding::Rate(rate_comp);
            let y = crate::bond::pricing::ytm_solver::solve_ytm_timed_with_anchor(
                &timed,
                dirty_money,
                make_spec(eff),
                None,
            )?;
            (y, Arc::new(timed), eff, None)
        }
    };
    let price = crate::bond::pricing::quote_conversions::price_from_ytm_timed_with_anchor(
        &timed,
        frequency,
        yield_rate,
        effective_compounding,
        moosmuller_w,
    )?;
    if !price.is_finite() || price <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Yield risk requires a finite positive dirty price".into(),
        ));
    }
    let basis = YieldRiskBasis {
        yield_rate,
        timed,
        compounding: effective_compounding,
        price,
        moosmuller_w,
    };
    let duration_mac = super::duration_macaulay::duration_macaulay_from_basis(bond, &basis)?;
    let duration_mod =
        super::duration_modified::duration_modified_from_basis(bond, &basis, duration_mac)?;
    let convexity = super::convexity::convexity_from_basis(bond, &basis)?;
    let yield_dv01 = -(price * duration_mod * 0.0001);
    Ok(BondYieldRisk {
        yield_rate,
        price,
        duration_mac,
        duration_mod,
        convexity,
        yield_dv01,
    })
}

/// Quoted workout path cached on the metric context for the bond under
/// evaluation; `None` records that the bond has no quoted workout path.
struct WorkoutPathCache(Option<WorkoutPath>);

/// Registers all bond metrics to a registry.
///
/// This function registers all bond-specific metric calculators to the provided
/// metric registry, enabling computation of price, yield, duration, convexity,
/// and spread metrics for bonds.
///
/// # Arguments
///
/// * `registry` - The metric registry to register bond metrics into
pub(crate) fn register_bond_metrics(
    registry: &mut finstack_quant_valuations_core::metrics::MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use super::risk_view::InBondRiskView;
    use finstack_quant_valuations_core::metrics::sensitivities::cross_factor::{
        CrossFactorCalculator, make_credit_bumper, make_rates_bumper,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Bond,
        metrics: [
            (Accrued, AccruedInterestCalculator),
            (DirtyPrice, DirtyPriceCalculator),
            (CleanPrice, CleanPriceCalculator),
            (CleanPricePct, PricePctCalculator::Clean),
            (DirtyPricePct, PricePctCalculator::Dirty),
            (Ytm, YtmCalculator::Bond(YieldCompounding::Street)),
            (OptionFreeYtm, YtmCalculator::OptionFree),
            (Ytw, YtwCalculator),
            (JapaneseSimpleYield, JapaneseSimpleYieldCalculator),
            (MoosmullerYtm, YtmCalculator::Bond(YieldCompounding::Moosmuller)),

            (DurationMac, MacaulayDurationCalculator),
            (DurationMod, ModifiedDurationCalculator),
            (YieldDv01, YieldDv01Calculator),
            (Convexity, ConvexityCalculator),
            (EffectiveDuration, super::effective::EffectiveDurationCalculator),
            (EffectiveConvexity, super::effective::EffectiveConvexityCalculator),

            (Oas, OasCalculator),
            (EmbeddedOptionValue, EmbeddedOptionValueCalculator),
            (EmbeddedOptionVega, EmbeddedOptionVegaCalculator),
            (ZSpread, ZSpreadCalculator),
            (ISpread, ISpreadCalculator),
            (GSpread, GSpreadCalculator),
            (DiscountMargin, DiscountMarginCalculator),
            (ASWPar, AssetSwapParCalculator),
            (ASWMarket, AssetSwapMarketCalculator),

            (WAL, BondWalCalculator),
            (CarryTotal, InBondRiskView(super::carry::BondCarryDecompositionCalculator)),
            (Breakeven, InBondRiskView(super::breakeven::BondBreakevenCalculator)),

            (Dv01, BondDv01Calculator),
            (BucketedDv01, BondBucketedDv01Calculator),

            (Cs01, BondCs01Calculator),
            (BucketedCs01, BondBucketedCs01Calculator),
            // Always quote-reproducing Z-spread risk, even when CS01 uses a
            // hazard/par-CDS curve.
            (SpreadDuration, BondSpreadDurationCalculator),

            (Recovery01, super::default_risk::BondRecovery01Calculator),
            (JumpToDefault, super::default_risk::BondJumpToDefaultCalculator),

            (Moic, super::return_metrics::moic::MoicCalculator),
            (MoicToWorst, super::return_metrics::moic::MoicToWorstCalculator),
            (Xirr, super::return_metrics::xirr::XirrCalculator),
            (XirrToWorst, super::return_metrics::xirr::XirrToWorstCalculator),
            (CrossGammaRatesCredit, CrossFactorCalculator::new(make_rates_bumper, make_credit_bumper)),

        ]
    };
    Ok(())
}
