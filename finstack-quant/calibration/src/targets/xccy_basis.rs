//! Cross-currency basis curve bootstrap target.
//!
//! Derives a foreign currency discount curve from a domestic OIS curve,
//! FX spot rate, and FX forward or XCCY basis swap quotes.
//!
//! ## Spot-Date Convention
//!
//! `XccyBasisParams::fx_spot` is interpreted as the **zero-coupon (T+0) FX
//! spot** — i.e. the rate that prices the foreign cashflow today. Any
//! conventional offset between an observed market spot quote and the T+0 rate
//! (typically TN or T+2 for major pairs) must be applied by the caller before
//! constructing the params: e.g. `t0_spot = market_spot * fwd_pts(TN→T+0)`.
//! Mixing observed-spot and T+0-spot conventions silently introduces a small
//! systematic bias that compounds at long tenors (~1–2bp at 5y+ for typical
//! TN points).
//!
//! ## MtM-Resetting Support
//!
//! `XccySwap` instances priced through `value_raw` honour `NotionalExchange::MtmResetting`
//! transparently — the per-period notional and resetting-leg rebalancing cashflows are
//! computed via the CIP no-FX-vol approximation in `finstack_quant_valuations_rates::xccy_swap::pricing_mtm`.
//! At least one cross-currency basis swap is required. Supplementary foreign deposits
//! and independently projected swaps must specify the domestic collateral currency.

use crate::CalibrationReport;
use crate::api::schema::XccyBasisParams;
use crate::build::prepared::{PreparedQuote, prepare_rate_quote};
use crate::build::{RatesBuildCtx, XccyBuildCtx};
use crate::config::CalibrationConfig;
use crate::quotes::ExtractQuotes;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::quotes::XccyQuote;
use crate::solver::bootstrap;
use crate::solver::traits::BootstrapTarget;
use crate::targets::setup::ContextScratch;
use crate::validation::RateBounds;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, DiscountCurveBuilder};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use std::sync::Arc;

/// Instrument notional and residual normalization divisor.
const XCCY_RESIDUAL_NOTIONAL: f64 = 1_000_000.0;

/// Prepared quote for cross-currency basis bootstrapping, which mixes
/// short-end foreign [`RateQuote`] anchors with long-end [`XccyQuote`] swaps.
#[derive(Debug, Clone)]
pub(crate) enum XccyCalibrationQuote {
    Rates(PreparedQuote<RateQuote>),
    XccyBasis(PreparedQuote<XccyQuote>),
}

impl XccyCalibrationQuote {
    fn quote_id(&self) -> &str {
        match self {
            Self::Rates(pq) => pq.quote.id().as_str(),
            Self::XccyBasis(pq) => pq.quote.id.as_str(),
        }
    }

    fn quote_value(&self) -> f64 {
        match self {
            Self::Rates(pq) => pq.quote.value(),
            Self::XccyBasis(pq) => pq.quote.basis_spread_bp * 1e-4,
        }
    }

    fn pillar_time(&self) -> f64 {
        match self {
            Self::Rates(pq) => pq.pillar_time,
            Self::XccyBasis(pq) => pq.pillar_time,
        }
    }

    fn calibration_value_raw(&self, context: &MarketContext, as_of: Date) -> Result<f64> {
        match self {
            Self::Rates(pq) => pq.calibration_value_raw(context, as_of),
            Self::XccyBasis(pq) => pq.instrument.value_raw(context, as_of),
        }
    }
}

/// Parameters for constructing an [`XccyBasisTarget`].
#[derive(Clone)]
pub(crate) struct XccyBasisTargetParams {
    /// Base date for the calibration.
    pub(crate) base_date: Date,
    /// Day count for the foreign and basis-spread curve time axes.
    pub(crate) curve_day_count: DayCount,
    /// ID for the foreign discount curve being built.
    pub(crate) curve_id: CurveId,
    /// Pre-calibrated domestic discount curve.
    pub(crate) domestic_discount: Arc<dyn finstack_quant_core::market_data::traits::Discounting>,
    /// Interpolation style for the foreign curve.
    pub(crate) solve_interp: InterpStyle,
    /// Extrapolation policy for the foreign curve.
    pub(crate) extrapolation: ExtrapolationPolicy,
    /// Annual continuous zero-rate bounds for the calibrated currency.
    pub(crate) rate_bounds: RateBounds,
}

/// Bootstrap target for cross-currency basis curve calibration.
///
/// Solves for the foreign discount curve knots that reprice FX forwards
/// or XCCY basis swaps given a known domestic discount curve and FX spot.
pub(crate) struct XccyBasisTarget {
    params: XccyBasisTargetParams,
    scratch: ContextScratch,
}

impl XccyBasisTarget {
    /// Create a new cross-currency basis target.
    pub(crate) fn new(params: XccyBasisTargetParams, base_context: MarketContext) -> Self {
        let scratch = ContextScratch::new(base_context);
        Self { params, scratch }
    }

    /// Curve builder shared by the solver and final builds.
    fn curve_builder(&self, knots: &[(f64, f64)]) -> DiscountCurveBuilder {
        DiscountCurve::builder(self.params.curve_id.clone())
            .base_date(self.params.base_date)
            .day_count(self.params.curve_day_count)
            .knots(knots.to_vec())
            .interp(self.params.solve_interp)
            .extrapolation(self.params.extrapolation)
    }

    /// Execute the full calibration for a cross-currency basis step.
    pub(crate) fn solve(
        schema_params: &XccyBasisParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(DiscountCurve, CalibrationReport)> {
        validate_xccy_bootstrap_interpolation(schema_params.interpolation)?;
        let domestic_discount = context.get_discounting(&schema_params.domestic_discount_id)?;

        let config = global_config.clone();
        let rate_bounds = config.effective_rate_bounds(schema_params.currency);
        rate_bounds.validate()?;

        let rates_quotes: Vec<crate::quotes::RateQuote> = quotes.extract_quotes();

        // XCCY-side preflight: dealer-screen `XccyQuote` quotes (par-spread on
        // either fixed-notional or MtM-resetting XCCY swaps per the pair convention).
        let xccy_quotes: Vec<XccyQuote> = quotes.extract_quotes();

        if xccy_quotes.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "XCCY calibration requires a cross-currency basis quote; route rates-only curves to discount calibration".into(),
            ));
        }
        let registry =
            finstack_quant_valuations_core::market::conventions::ConventionRegistry::try_global()?;
        let first_pair = registry.require_xccy(&xccy_quotes[0].convention)?;
        if first_pair.base_currency != schema_params.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "XCCY calibrated currency {} must be the convention base currency {}",
                schema_params.currency, first_pair.base_currency
            )));
        }
        for quote in &xccy_quotes {
            let pair = registry.require_xccy(&quote.convention)?;
            if [pair.base_index_id.as_str(), pair.quote_index_id.as_str()]
                .contains(&schema_params.curve_id.as_str())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "XCCY quote {} requires index projections independent of the fitted foreign discount source {}",
                    quote.id, schema_params.curve_id
                )));
            }
            if pair.base_currency != schema_params.currency
                || pair.quote_currency != first_pair.quote_currency
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "XCCY quote {} must have foreign currency {} and common domestic currency {}",
                    quote.id, schema_params.currency, first_pair.quote_currency
                )));
            }
        }
        if schema_params.domestic_discount_id == schema_params.curve_id {
            return Err(finstack_quant_core::Error::Validation(
                "XCCY domestic and foreign discount sources must be distinct".into(),
            ));
        }
        if quotes.len() != rates_quotes.len() + xccy_quotes.len() {
            return Err(finstack_quant_core::Error::Validation("XCCY calibration accepts only basis swaps and collateral-qualified foreign rate quotes".into()));
        }
        if schema_params.rate_anchor_collateral.len() != rates_quotes.len() {
            return Err(finstack_quant_core::Error::Validation(
                "Every supplementary XCCY rate anchor requires an explicit collateral currency"
                    .into(),
            ));
        }

        let curve_day_count = schema_params
            .conventions
            .curve_day_count
            .unwrap_or(finstack_quant_core::dates::DayCount::Act365F);

        let mut prepared_quotes: Vec<XccyCalibrationQuote> =
            Vec::with_capacity(rates_quotes.len() + xccy_quotes.len());

        for quote in rates_quotes {
            super::setup::validate_rate_currency(&quote, schema_params.currency)?;
            if schema_params
                .rate_anchor_collateral
                .get(quote.id().as_str())
                != Some(&first_pair.quote_currency)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Foreign rate anchor {} must be collateralized in {}",
                    quote.id(),
                    first_pair.quote_currency
                )));
            }
            let projection_id = match &quote {
                RateQuote::Deposit { .. } => schema_params.curve_id.as_str(),
                RateQuote::Swap { index, .. } => {
                    // The pair's independent foreign index supplies projection throughout the fit.
                    context.get_forward(index.as_str())?;
                    index.as_str()
                }
                _ => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Foreign rate anchor {} cannot identify a discount factor under independent projection",
                        quote.id()
                    )));
                }
            };
            let ctx = RatesBuildCtx::new(
                schema_params.base_date,
                XCCY_RESIDUAL_NOTIONAL,
                schema_params.curve_id.clone(),
                projection_id,
            )
            .with_ois_compounding_override(schema_params.conventions.ois_compounding);
            let anchor = prepare_rate_quote(quote, &ctx, curve_day_count)?;
            anchor.require_discount_cash_dates()?;
            prepared_quotes.push(XccyCalibrationQuote::Rates(anchor));
        }

        {
            let xccy_build_ctx = XccyBuildCtx::new(
                schema_params.base_date,
                XCCY_RESIDUAL_NOTIONAL,
                schema_params.domestic_discount_id.clone(),
                schema_params.curve_id.clone(),
            );
            for mut q in xccy_quotes {
                if q.spot_fx.is_none() {
                    q.spot_fx = Some(schema_params.fx_spot);
                }
                let prepared = crate::build::prepared::prepare_xccy_quote(
                    q,
                    &xccy_build_ctx,
                    curve_day_count,
                )?;
                prepared_quotes.push(XccyCalibrationQuote::XccyBasis(prepared));
            }
        }

        // Bootstrap requires strictly increasing pillar times. Sort the merged list.
        prepared_quotes.sort_by(|a, b| a.pillar_time().total_cmp(&b.pillar_time()));

        let target = Self::new(
            XccyBasisTargetParams {
                base_date: schema_params.base_date,
                curve_day_count,
                curve_id: schema_params.curve_id.clone(),
                domestic_discount: Arc::clone(&domestic_discount),
                solve_interp: schema_params.interpolation,
                extrapolation: schema_params.extrapolation,
                rate_bounds,
            },
            context.clone(),
        );

        let success_tolerance = config.discount_curve.validation_tolerance;

        let (curve, report) = bootstrap::bootstrap(
            &target,
            &prepared_quotes,
            vec![(0.0, 1.0)],
            &config,
            success_tolerance,
        )?;

        Ok((curve, report))
    }
}

impl BootstrapTarget for XccyBasisTarget {
    type Quote = XccyCalibrationQuote;
    type Curve = DiscountCurve;

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote_value())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote_id().to_string()
    }

    fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
        Ok(quote.pillar_time())
    }

    fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        self.curve_builder(knots).build()
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
        // Normalize the instrument PV to a per-unit-notional residual.
        self.scratch.with_curve(curve, |ctx| {
            Ok(quote.calibration_value_raw(ctx, self.params.base_date)? / XCCY_RESIDUAL_NOTIONAL)
        })
    }

    fn initial_guess(&self, quote: &Self::Quote, previous_knots: &[(f64, f64)]) -> Result<f64> {
        let t = self.quote_time(quote)?;
        if let Some(&(prev_t, prev_df)) = previous_knots.last() {
            // Geometric extrapolation from last known knot
            if prev_t > 0.0 && t > prev_t {
                let rate = -prev_df.ln() / prev_t;
                return Ok((-rate * t).exp());
            }
            Ok(prev_df)
        } else {
            self.params.domestic_discount.df(t)
        }
    }

    fn validate_knot(&self, time: f64, value: f64) -> Result<()> {
        let min_factor = (-self.params.rate_bounds.max_rate * time).exp();
        let max_factor = (-self.params.rate_bounds.min_rate * time).exp();
        if !value.is_finite() || value <= 0.0 || value < min_factor || value > max_factor {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Foreign discount factor out of rate bounds for {} at t={:.6}: {:.8} not in [{:.8}, {:.8}]",
                    self.params.curve_id, time, value, min_factor, max_factor
                ),
                category: "xccy_basis".to_string(),
            });
        }
        Ok(())
    }
}

pub(crate) fn validate_xccy_bootstrap_interpolation(interpolation: InterpStyle) -> Result<()> {
    if !matches!(interpolation, InterpStyle::Linear | InterpStyle::LogLinear) {
        return Err(finstack_quant_core::Error::Validation(
            "XCCY bootstrap requires local Linear or LogLinear interpolation".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod xccy_quote_calibration_tests {
    use super::*;
    use crate::quotes::{Pillar, QuoteId};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::market::conventions::ids::XccyConventionId;
    use std::sync::Arc;
    use time::Month;

    fn build_market_context() -> MarketContext {
        let base = Date::from_calendar_date(2025, Month::January, 2).expect("date");
        let usd_disc = DiscountCurve::builder(CurveId::new("USD-OIS"))
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, 0.8187307530779818)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("USD-OIS");
        let eur_disc_seed = DiscountCurve::builder(CurveId::new("EUR-OIS"))
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, 0.9048374180359595)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("EUR-OIS seed");
        // Forward curve names must match the EUR/USD-XCCY pair convention's index ids
        // (`USD-SOFR-OIS` and `EUR-ESTR-OIS` per the registry JSON).
        let usd_fwd = ForwardCurve::flat("USD-SOFR-OIS", base, 0.02, DayCount::Act365F)
            .expect("USD-SOFR-OIS fwd");
        let eur_fwd = ForwardCurve::flat("EUR-ESTR-OIS", base, 0.01, DayCount::Act365F)
            .expect("EUR-ESTR-OIS fwd");

        let provider = Arc::new(SimpleFxProvider::new());
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("set fx");
        let fx = FxMatrix::new(provider, None);

        MarketContext::new()
            .insert(usd_disc)
            .expect("insert market curve")
            .insert(eur_disc_seed)
            .expect("insert market curve")
            .insert(usd_fwd)
            .expect("insert market curve")
            .insert(eur_fwd)
            .expect("insert market curve")
            .insert_fx(fx)
    }

    /// Drive `XccyBasisTarget::solve` with `XccyQuote` quotes (the dealer-
    /// screen format) instead of generic `RateQuote::Swap` quotes. The EUR/USD-XCCY
    /// convention is registered as `MtmResetting { Leg1 }` (Task 3), so this exercises
    /// the full MtM-reset pricing inside the bootstrap residual loop.
    ///
    /// Verifies (a) the calibration runs and reports success, (b) the resulting
    /// foreign discount curve is non-degenerate and replaces the seed.
    #[test]
    fn xccy_basis_target_accepts_xccy_basis_quotes() {
        let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("base");
        let ctx = build_market_context();

        let params = crate::api::schema::XccyBasisParams {
            curve_id: CurveId::new("EUR-OIS"),
            currency: Currency::EUR,
            base_date: as_of,
            fx_spot: 1.10,
            domestic_discount_id: CurveId::new("USD-OIS"),
            rate_anchor_collateral: Default::default(),
            interpolation: InterpStyle::Linear,
            extrapolation: ExtrapolationPolicy::Flat,
            conventions: crate::config::RatesStepConventions {
                curve_day_count: Some(DayCount::Act365F),
                ois_compounding: None,
            },
        };

        let quote_5y = MarketQuote::Xccy(XccyQuote {
            id: QuoteId::new("EURUSD-XCCY-5Y"),
            convention: XccyConventionId::new("EUR/USD-XCCY"),
            far_pillar: Pillar::Tenor("5Y".parse::<Tenor>().expect("5Y tenor")),
            basis_spread_bp: -10.0,
            spot_fx: Some(1.10),
        });

        let cfg = CalibrationConfig::default();
        let result = XccyBasisTarget::solve(&params, &[quote_5y], &ctx, &cfg);

        let (calibrated, report) =
            result.expect("XccyBasisTarget::solve should accept XccyQuote quotes");

        assert!(
            report.success,
            "calibration should succeed: max_residual={}",
            report.max_residual
        );
        assert!(report.residuals["EURUSD-XCCY-5Y"].abs() < 1e-8);
        // 5Y first-order par relation: EUR projection 1% less 10bp,
        // plus the USD 5Y funding differential (linear DF 0.90936538
        // versus 2% projection). 25bp of DF covers quarterly resets,
        // linear EUR interpolation, payment lags and day-count effects.
        let df = calibrated.df(5.0).expect("5Y");
        assert!((df - 0.960875).abs() < 0.0025, "{df}");
    }

    #[test]
    fn xccy_basis_knot_accepts_factor_above_one_point_five_within_rate_bounds() {
        let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("base");
        let context = build_market_context();
        let target = XccyBasisTarget::new(
            XccyBasisTargetParams {
                base_date: as_of,
                curve_day_count: DayCount::Act365F,
                curve_id: CurveId::new("EUR-OIS"),
                domestic_discount: context
                    .get_discounting("USD-OIS")
                    .expect("domestic discount curve"),
                solve_interp: InterpStyle::LogLinear,
                extrapolation: ExtrapolationPolicy::Flat,
                rate_bounds: RateBounds::for_currency(Currency::EUR),
            },
            context,
        );

        assert!(target.validate_knot(10.0, 1.6).is_ok());
        assert!(target.validate_knot(10.0, 1.7).is_err());
        // A zero factor remains invalid even if the lower bound underflows.
        assert!(target.validate_knot(2_000.0, 0.0).is_err());
    }

    #[test]
    fn xccy_basis_rejects_calibrated_currency_outside_convention_base() {
        let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("base");
        let context = build_market_context();
        let params = crate::api::schema::XccyBasisParams {
            curve_id: CurveId::new("USD-OIS"),
            currency: Currency::USD,
            base_date: as_of,
            fx_spot: 1.10,
            domestic_discount_id: CurveId::new("EUR-OIS"),
            rate_anchor_collateral: Default::default(),
            interpolation: InterpStyle::Linear,
            extrapolation: ExtrapolationPolicy::Flat,
            conventions: crate::config::RatesStepConventions {
                curve_day_count: Some(DayCount::Act365F),
                ois_compounding: None,
            },
        };
        let quote = MarketQuote::Xccy(XccyQuote {
            id: QuoteId::new("EURUSD-XCCY-5Y"),
            convention: XccyConventionId::new("EUR/USD-XCCY"),
            far_pillar: Pillar::Tenor("5Y".parse::<Tenor>().expect("5Y tenor")),
            basis_spread_bp: -10.0,
            spot_fx: Some(1.10),
        });

        let error =
            XccyBasisTarget::solve(&params, &[quote], &context, &CalibrationConfig::default())
                .expect_err("the fitted currency must be the convention base");

        assert!(
            error
                .to_string()
                .contains("must be the convention base currency")
        );
    }

    #[test]
    fn xccy_basis_rejects_non_local_bootstrap_interpolation() {
        let error = validate_xccy_bootstrap_interpolation(InterpStyle::MonotoneConvex)
            .expect_err("non-local interpolation is not valid for sequential bootstrap");

        assert!(
            error
                .to_string()
                .contains("requires local Linear or LogLinear")
        );
    }
}
