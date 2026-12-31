//! Build the initial `MarketContext` for a canonical `CalibrationEnvelope`.
//!
//! The canonical envelope splits market inputs into:
//!
//! - `prior_market`: pre-built calibrated curves and surfaces — applied first
//!   so credit-index reconstruction (which resolves hazard / base-correlation
//!   curves out of the populated context) sees every curve it might need.
//! - `market_data`: flat id-addressable inputs (FX spots, prices, fixings,
//!   dividends, credit indices, vol surfaces / cubes, and quote variants).
//!
//! Quote variants (`*Quote`) are intentionally skipped here — they're consumed
//! per-step by the engine (`resolve_step_quotes`), not stored on the context.
//!
//! Ordering rationale: curves go in first, then market-data buckets are applied
//! in an order where credit indices come *last* so their `get_hazard` /
//! `get_base_correlation` lookups always resolve against the fully populated
//! context.

use crate::api::market_datum::MarketDatum;
use crate::api::prior_market::PriorMarketObject;
use crate::config::CalibrationConfig;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::PriceCurveKind;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use std::sync::Arc;

/// Materialize a [`MarketContext`] from the canonical envelope inputs.
///
/// Mirrors the semantics of `MarketContext::try_from(MarketContextState)` but
/// operates on the flat `(prior, data, settings)` shape used by
/// [`crate::api::schema::CalibrationEnvelope`].
///
/// # Errors
/// Returns any error surfaced by FX matrix construction, or by `MarketContext::get_hazard` /
/// `MarketContext::get_base_correlation` lookups when reconstructing credit
/// indices.
///
/// # Arguments
///
/// * `prior` - Previously calibrated market objects inserted before new input
///   data so later records can reference established curves and surfaces.
/// * `data` - Flat canonical market-data records used to construct or replace context
///   objects after `prior` has been loaded.
/// * `settings` - Calibration configuration controlling construction policy,
///   including FX matrix and credit-index reconstruction behavior.
pub(crate) fn build_initial_context(
    prior: &[PriorMarketObject],
    data: &[MarketDatum],
    settings: &CalibrationConfig,
) -> finstack_quant_core::Result<MarketContext> {
    let mut ctx = MarketContext::new();

    // 1. Apply prior curves and surfaces first so credit-index reconstruction
    //    (later, from `market_data`) can resolve hazard / base-correlation
    //    references out of the populated context.
    let mut student_t_fits = Vec::new();
    for obj in prior {
        match obj {
            PriorMarketObject::StudentTFit(fit) => student_t_fits.push(fit),
            PriorMarketObject::CapFloorHullWhiteModel(model) => {
                ctx.insert_cap_floor_hw1f_mut(model.clone())?;
            }
            PriorMarketObject::DiscountCurve(c) => {
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::ForwardCurve(c) => {
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::HazardCurve(c) => {
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::InflationCurve(c) => {
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::BaseCorrelationCurve(c) => {
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::ParametricCurve(c) => {
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::PriceCurve(c) | PriorMarketObject::VolatilityIndexCurve(c) => {
                // The outer calibration tag must match the declared level family.
                let expected = match obj {
                    PriorMarketObject::VolatilityIndexCurve(_) => PriceCurveKind::VolIndex,
                    _ => PriceCurveKind::Price,
                };
                if c.kind() != expected {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "prior market object '{}' is tagged '{}' but holds a {:?} curve",
                        c.id(),
                        obj.kind_name(),
                        c.kind()
                    )));
                }
                ctx.insert_mut(c.clone())?;
            }
            PriorMarketObject::VolSurface(s) => {
                ctx.insert_surface_mut(s.clone());
            }
        }
    }

    // 2. Bucket `MarketDatum` entries by kind so credit indices can be applied
    //    after everything else (they need curves resolvable via the context).
    let mut fx_quotes: Vec<(
        finstack_quant_core::currency::Currency,
        finstack_quant_core::currency::Currency,
        f64,
    )> = Vec::new();
    let mut credit_states: Vec<&finstack_quant_core::market_data::context::CreditIndexState> =
        Vec::new();

    for datum in data {
        match datum {
            MarketDatum::FxSpot(fx) => {
                fx_quotes.push((fx.from, fx.to, fx.rate));
            }
            MarketDatum::Price(p) => {
                ctx.insert_price_mut(CurveId::from(p.id.clone()), p.scalar.clone());
            }
            MarketDatum::DividendSchedule(d) => {
                ctx.insert_dividends_mut(d.clone());
            }
            MarketDatum::FixingSeries(s) => {
                ctx.insert_series_mut(s.clone());
            }
            MarketDatum::InflationFixings(i) => {
                ctx.insert_inflation_index_mut(i.clone());
            }
            MarketDatum::CreditIndex(c) => {
                // Defer until all curves are in place.
                credit_states.push(c);
            }
            MarketDatum::FxVolSurface(s) => {
                ctx.insert_fx_delta_vol_surface_mut(s.clone());
            }
            MarketDatum::VolCube(c) => {
                ctx.insert_vol_cube_mut(c.clone());
            }
            // Quote variants are consumed per-step by the engine, not stored
            // on the market context.
            MarketDatum::RateQuote(_)
            | MarketDatum::CdsQuote(_)
            | MarketDatum::CdsTrancheQuote(_)
            | MarketDatum::InflationQuote(_)
            | MarketDatum::VolQuote(_)
            | MarketDatum::XccyQuote(_) => {}
        }
    }

    // 3. Materialize the FX matrix from the bucketed spot quotes (if any).
    //    Uses the same quote-only snapshot provider path as
    //    `MarketContext::try_from(MarketContextState)`.
    if !fx_quotes.is_empty() {
        tracing::info!(
            explicit_quote_count = fx_quotes.len(),
            "building MarketContext FX as quote-only snapshot (canonical envelope)"
        );
        let config = settings.fx.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FX spot quotes require an explicit `fx` configuration (pivot_currency, or null for direct quotes only)".to_string(),
            )
        })?;
        let matrix = FxMatrix::with_config(Arc::new(SimpleFxProvider::new()), config)?;
        matrix.set_quotes(&fx_quotes)?;
        ctx.insert_fx_mut(matrix);
    }

    // 4. Reconstruct credit indices before fitted laws — `get_hazard` /
    //    `get_base_correlation` need every relevant curve already present.
    for credit_state in credit_states {
        ctx.insert_credit_index_state(credit_state)?;
    }

    for fit in student_t_fits {
        ctx.insert_student_t_fit_mut(fit.clone())?;
    }

    // 5. Attach hierarchy if configured.
    if let Some(h) = settings.hierarchy.clone() {
        ctx.set_hierarchy(h);
    }

    Ok(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_inputs_build_empty_context() {
        let cfg = CalibrationConfig::default();
        let ctx = build_initial_context(&[], &[], &cfg).expect("empty build succeeds");
        // No public field accessors; use the stats helper for a coarse-grained
        // emptiness check.
        let stats = ctx.stats();
        assert_eq!(stats.total_curves, 0);
        assert_eq!(stats.surface_count, 0);
        assert!(ctx.fx().is_none());
        assert!(ctx.hierarchy().is_none());
    }

    #[test]
    fn prior_discount_curve_is_inserted() {
        use finstack_quant_core::dates::Date;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::InterpStyle;
        use time::Month;

        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).expect("valid date"))
            .knots([(0.0, 1.0), (5.0, 0.9)])
            .interp(InterpStyle::MonotoneConvex)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("DiscountCurve builder should succeed");
        let prior = vec![PriorMarketObject::DiscountCurve(curve)];
        let cfg = CalibrationConfig::default();
        let ctx = build_initial_context(&prior, &[], &cfg).expect("build succeeds");
        assert!(ctx.get_discount("USD-OIS").is_ok());
    }

    #[test]
    fn price_curve_prior_tag_must_match_the_curve_kind() {
        use finstack_quant_core::dates::Date;
        use finstack_quant_core::market_data::term_structures::PriceCurve;
        use time::Month;

        let curve = |kind| {
            PriceCurve::builder("VIX")
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .kind(kind)
                .base_date(Date::from_calendar_date(2025, Month::January, 1).expect("date"))
                .knots([(0.0, 15.0), (1.0, 18.0)])
                .build()
                .expect("curve")
        };
        let cfg = CalibrationConfig::default();
        let vol_index = vec![PriorMarketObject::VolatilityIndexCurve(curve(
            PriceCurveKind::VolIndex,
        ))];
        let ctx = build_initial_context(&vol_index, &[], &cfg).expect("matching tag");
        assert!(ctx.get_vol_index_curve("VIX").is_ok());

        let mismatched = vec![PriorMarketObject::VolatilityIndexCurve(curve(
            PriceCurveKind::Price,
        ))];
        let error = build_initial_context(&mismatched, &[], &cfg)
            .expect_err("a price curve under the vol-index tag is rejected");
        assert!(error.to_string().contains("volatility_index_curve"));
    }

    #[test]
    fn fx_spot_datum_yields_fx_matrix() {
        use crate::api::market_datum::FxSpotDatum;
        use finstack_quant_core::currency::Currency;

        let data = vec![MarketDatum::FxSpot(FxSpotDatum {
            id: "EUR/USD".into(),
            from: Currency::EUR,
            to: Currency::USD,
            rate: 1.085,
        })];
        // FX quotes need an explicit routing choice (record 013 #5).
        let mut cfg = CalibrationConfig::default();
        let error = build_initial_context(&[], &data, &cfg).expect_err("no fx configuration");
        assert!(
            error.to_string().contains("explicit `fx` configuration"),
            "{error}"
        );
        cfg.fx = Some(finstack_quant_core::money::fx::FxConfig::new(None));
        let ctx = build_initial_context(&[], &data, &cfg).expect("build succeeds");
        assert_eq!(ctx.fx().expect("fx").config().pivot_currency, None);
    }

    #[test]
    fn credit_index_snapshot_reconstruction_enforces_builder_invariants() {
        use finstack_quant_core::dates::Date;
        use finstack_quant_core::market_data::context::CreditIndexState;
        use finstack_quant_core::market_data::term_structures::{
            BaseCorrelationCurve, HazardCurve,
        };
        use time::Month;

        let base = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let hazard = HazardCurve::builder("CDX-HAZARD")
            .base_date(base)
            .knots([(1.0, 0.01), (5.0, 0.02)])
            .recovery_rate(0.40)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard");
        let correlation = BaseCorrelationCurve::builder("CDX-CORRELATION")
            .knots([(0.03, 0.2), (0.07, 0.35)])
            .build()
            .expect("base correlation");
        let prior = vec![
            PriorMarketObject::HazardCurve(hazard),
            PriorMarketObject::BaseCorrelationCurve(correlation),
        ];
        let mut state = CreditIndexState {
            id: "CDX".to_string(),
            composition:
                finstack_quant_core::market_data::context::CreditCompositionState::Homogeneous {
                    num_constituents: 0,
                    recovery_rate: 0.4,
                },
            index_credit_curve_id: "CDX-HAZARD".to_string(),
            correlation_bindings: Vec::new(),
            base_correlation_curve_id: "CDX-CORRELATION".to_string(),
        };

        let error = build_initial_context(
            &prior,
            &[MarketDatum::CreditIndex(state.clone())],
            &CalibrationConfig::default(),
        )
        .expect_err("zero constituents must be rejected");
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(_)),
            "{error}"
        );

        use finstack_quant_core::market_data::context::{
            CreditCompositionState, CreditMemberState,
        };
        state.composition = CreditCompositionState::Homogeneous {
            num_constituents: 2,
            recovery_rate: 0.4,
        };
        for heterogeneous in [false, true] {
            if heterogeneous {
                state.composition = CreditCompositionState::Named {
                    members: vec![
                        CreditMemberState {
                            issuer_id: "A".into(),
                            credit_curve_id: "CDX-HAZARD".into(),
                            recovery_rate: 0.3,
                            weight: 0.25,
                        },
                        CreditMemberState {
                            issuer_id: "B".into(),
                            credit_curve_id: "CDX-HAZARD".into(),
                            recovery_rate: 0.4,
                            weight: 0.75,
                        },
                    ],
                };
            }
            let ctx = build_initial_context(
                &prior,
                &[MarketDatum::CreditIndex(state.clone())],
                &CalibrationConfig::default(),
            )
            .expect("valid index state");
            let snapshot =
                finstack_quant_core::market_data::context::MarketContextState::try_from(&ctx)
                    .expect("snapshot");
            assert_eq!(
                serde_json::to_value(&snapshot.credit_indices[0]).expect("stored state"),
                serde_json::to_value(&state).expect("input state")
            );
            let restored = MarketContext::try_from(snapshot).expect("core restoration");
            assert_eq!(
                serde_json::to_value(&restored).expect("restored"),
                serde_json::to_value(&ctx).expect("calibration")
            );
        }
    }
}
