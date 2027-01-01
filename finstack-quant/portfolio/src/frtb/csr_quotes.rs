use super::regulatory_quotes::{RegulatoryQuoteReprice, diff_reprice_rows};
use crate::evaluation::{EvaluationProfile, PortfolioEvaluationPlan, PositionExecution};
use crate::{Error, Portfolio, Result};
use finstack_quant_calibration::api::schema::HazardCurveParams;
use finstack_quant_calibration::quotes::{CdsQuote, Pillar};
use finstack_quant_calibration::recalibration::{
    CachedRecalibrationProvider, CalibrationQuoteCoordinate,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::Seniority;
use finstack_quant_core::types::CurveId;
use finstack_quant_margin::regulatory::frtb::FrtbSensitivities;
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, RecalibrationProvider,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

const CSR_VERTICES: [&str; 5] = ["0.5Y", "1Y", "3Y", "5Y", "10Y"];

/// Sourced identity and approved non-securitisation CSR risk bucket.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CsrQuoteClassification {
    /// Authoritative issuer identifier matching the executed calibration quotes.
    pub issuer: String,
    /// Payment currency of the CDS spread and contractual claims.
    pub currency: Currency,
    /// Seniority of the funded reference claim.
    pub seniority: Seniority,
    /// One-based prescribed non-securitisation CSR bucket.
    pub bucket: u8,
    /// Identifier of the classification evidence admitted for this date.
    pub source_id: String,
    /// Information cut of the supplied issuer, bucket and seniority assignment.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
}

/// Exact market source and quote grid for one classified issuer CDS curve.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CsrQuoteSource {
    /// Exact hazard curve in the issuer market.
    pub curve_id: CurveId,
    /// Authoritative, dated identity and CSR bucket for the source.
    pub classification: CsrQuoteClassification,
    /// One executed coordinate per prescribed CSR vertex.
    pub vertices: std::collections::BTreeMap<String, CalibrationQuoteCoordinate>,
}

struct PreparedCsrQuotes<'a> {
    request: HazardRecalibrationRequest,
    indices: Vec<(&'a str, usize)>,
}

impl<'a> PreparedCsrQuotes<'a> {
    fn new(
        source: &'a CsrQuoteSource,
        market: &Arc<MarketContext>,
        date: Date,
        provider: &CachedRecalibrationProvider,
    ) -> Result<Self> {
        if source.classification.issuer.trim().is_empty()
            || source.classification.source_id.trim().is_empty()
            || source.classification.as_of > date
            || !(1..=18).contains(&source.classification.bucket)
        {
            return Err(Error::invalid_input(
                "Invalid or future-dated non-sec CSR classification",
            ));
        }
        if source.vertices.len() != CSR_VERTICES.len()
            || CSR_VERTICES
                .iter()
                .any(|vertex| !source.vertices.contains_key(*vertex))
        {
            return Err(Error::invalid_input(
                "Non-sec CSR requires every exact 0.5Y, 1Y, 3Y, 5Y and 10Y quote",
            ));
        }
        let hazard = market.get_hazard(source.curve_id.as_str())?;
        let discount_curve_id = provider.get_hazard_discount_curve_id(&hazard)?;
        let bindings = provider.hazard_spread_risk_buckets(&hazard)?;
        let recipe = hazard
            .hazard_calibration()
            .ok_or_else(|| Error::invalid_input("Missing exact issuer spread-risk recipe"))?;
        if recipe.calibration_inputs() != recipe.spread_risk_inputs() {
            return Err(Error::invalid_input(format!(
                "CSR curve '{}' requires executed par-spread quotes for the full replay strip",
                source.curve_id
            )));
        }
        let calibration: HazardCurveParams = serde_json::from_value(recipe.hazard_params().clone())
            .map_err(|err| {
                Error::invalid_input(format!("Invalid issuer calibration evidence: {err}"))
            })?;
        if calibration.entity != source.classification.issuer
            || calibration.currency != source.classification.currency
            || calibration.seniority != source.classification.seniority
        {
            return Err(Error::invalid_input(format!(
                "CSR issuer, currency or seniority differs from the executed curve '{}'",
                source.curve_id
            )));
        }
        let mut indices = Vec::with_capacity(CSR_VERTICES.len());
        for vertex in CSR_VERTICES {
            let quote = source.vertices.get(vertex).ok_or_else(|| {
                Error::invalid_input(format!(
                    "Missing CSR vertex {vertex} on curve '{}'",
                    source.curve_id
                ))
            })?;
            let mut matches = bindings.iter().filter(|binding| {
                binding.quote_id == quote.quote_id && binding.pillar_date == quote.pillar_date
            });
            let Some(binding) = matches.next() else {
                return Err(Error::invalid_input(format!(
                    "Missing executed CSR quote '{}' on {}",
                    quote.quote_id, source.curve_id
                )));
            };
            if matches.next().is_some()
                || indices
                    .iter()
                    .any(|(_, index)| *index == binding.quote_index)
            {
                return Err(Error::invalid_input(
                    "Ambiguous or duplicate CSR quote mapping",
                ));
            }
            let stored = recipe
                .spread_risk_inputs()
                .get(binding.quote_index)
                .ok_or_else(|| {
                    Error::invalid_input("CSR quote index is outside the stored replay recipe")
                })?;
            let quote: CdsQuote = serde_json::from_value(stored.quote.clone()).map_err(|err| {
                Error::invalid_input(format!("Invalid CSR quote evidence: {err}"))
            })?;
            check_vertex(vertex, &quote, source)?;
            indices.push((vertex, binding.quote_index));
        }
        // A quote on no CSR vertex is held fixed in every vertex bump, so the
        // spread risk around it would appear in no row (MAR21 allocation of
        // off-vertex risk is not implemented): reject the source instead.
        if let Some(extra) = bindings.iter().find(|binding| {
            !indices
                .iter()
                .any(|(_, index)| *index == binding.quote_index)
        }) {
            return Err(Error::invalid_input(format!(
                "Quote '{}' calibrates CSR curve '{}' but maps to no regulated vertex; its \
                 risk would be held fixed in every vertex bump",
                extra.quote_id, source.curve_id
            )));
        }
        let request = HazardRecalibrationRequest {
            hazard,
            source_market: Arc::clone(market),
            target_market: Arc::clone(market),
            discount_curve_id,
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadRiskCenterReplay,
        };
        Ok(Self { request, indices })
    }

    fn market(
        &self,
        provider: &CachedRecalibrationProvider,
        action: HazardRecalibrationAction,
    ) -> Result<MarketContext> {
        let request = HazardRecalibrationRequest {
            action,
            ..self.request.clone()
        };
        let curve = provider.rebuild_hazard_curve(&request)?;
        Ok(request
            .target_market
            .as_ref()
            .clone()
            .insert(curve.as_ref().clone())?)
    }
}

fn check_vertex(vertex: &str, quote: &CdsQuote, source: &CsrQuoteSource) -> Result<()> {
    let invalid = || {
        Error::invalid_input(format!(
            "CSR quote '{}' does not establish the exact {vertex} issuer vertex for '{}'",
            quote.id(),
            source.classification.issuer
        ))
    };
    let CdsQuote::CdsParSpread {
        entity,
        convention,
        pillar: Pillar::Tenor(tenor),
        ..
    } = quote
    else {
        return Err(invalid());
    };
    let months = match tenor.unit() {
        TenorUnit::Years => tenor.count().checked_mul(12).ok_or_else(invalid)?,
        TenorUnit::Months => tenor.count(),
        _ => return Err(invalid()),
    };
    let expected = match vertex {
        "0.5Y" => 6,
        "1Y" => 12,
        "3Y" => 36,
        "5Y" => 60,
        "10Y" => 120,
        _ => return Err(invalid()),
    };
    if entity != &source.classification.issuer
        || convention.currency != source.classification.currency
        || months != expected
    {
        return Err(invalid());
    }
    Ok(())
}

/// Build an `O(k)` portfolio containing only the live CDS positions exposed to
/// one issuer curve, preserving shared `Arc<dyn Instrument>` pointers for lot
/// deduplication while dropping unexposed positions and book hierarchies.
fn subset_portfolio(
    portfolio: &Portfolio,
    positions: &[(usize, &crate::types::PositionId)],
) -> Result<Portfolio> {
    let mut builder = Portfolio::builder(portfolio.id.clone())
        .base_currency(portfolio.base_currency)
        .as_of(portfolio.as_of);
    let mut seen_entities = finstack_quant_core::FxHashSet::default();
    for &(index, _) in positions {
        let position = portfolio.positions().get(index).ok_or_else(|| {
            Error::invalid_input("Exposed CSR position index is outside the portfolio")
        })?;
        if seen_entities.insert(&position.entity_id) {
            let entity = portfolio
                .entities()
                .get(&position.entity_id)
                .ok_or_else(|| {
                    Error::invalid_input(format!(
                        "Missing entity '{}' for position '{}'",
                        position.entity_id, position.position_id
                    ))
                })?;
            builder = builder.entity(entity.clone());
        }
        let mut subset_position = position.clone();
        subset_position.book_id = None;
        builder = builder.position(subset_position);
    }
    builder.build()
}

/// Position reprices at an exact issuer credit spread vertex.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CsrQuoteRisk {
    /// Issuer spread curve that was rebuilt on the selected quote.
    pub curve_id: CurveId,
    /// Exact admitted CSR non-securitisation vertex.
    pub vertex: String,
    /// Position changes with the held reporting FX evidence.
    pub positions: Vec<RegulatoryQuoteReprice>,
}

/// Exact ordinary non-securitisation CDS input and its position evidence.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CsrQuoteDelta {
    /// Portfolio valuation date for the classification and pricing.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Trading book to which all positions and reporting FX belong.
    pub portfolio_id: String,
    /// Immutable original market fingerprint, before center or quote replay.
    pub market_hash: String,
    /// Fingerprint of the configuration shared by every center and shocked price.
    pub pricing_hash: String,
    /// Qualified issuer, currency, seniority, curve and exact quote evidence.
    pub sources: Vec<CsrQuoteSource>,
    /// Signed position-level changes before summing by regulated CSR factor.
    pub quote_risk: Vec<CsrQuoteRisk>,
    /// Ordinary non-securitisation credit spread aggregation inputs.
    pub sensitivities: FrtbSensitivities,
}

/// Reprice live ordinary single-name CDS against a qualified issuer spread grid.
///
/// # Arguments
/// * `portfolio` - Trading book in one reporting currency with its selected valuation date.
/// * `market` - Held market with the original accepted issuer recipes and the applicable currency basis.
/// * `pricing` - Shared pricing configuration for each prepared center and its quote reprices.
/// * `sources` - Dated authoritative classifications and exact spread quotes covering each live issuer CDS curve.
///
/// # Errors
/// Rejects missing or inconsistent curve bindings, pricing/FX errors, incomplete
/// classification or coverage, or non-securitisation claims that this CDS route
/// cannot qualify. Index and tranche risk require their own admission. A curve
/// calibrated with a quote on no CSR vertex (for example a 4Y CDS) is rejected,
/// because that quote stays fixed in every bump and its risk would be lost.
pub fn csr_quote_delta(
    portfolio: &Portfolio,
    market: &MarketContext,
    pricing: &FinstackConfig,
    sources: &[CsrQuoteSource],
) -> Result<CsrQuoteDelta> {
    let date = portfolio.as_of;
    let market = Arc::new(market.clone());
    let provider = CachedRecalibrationProvider::default();
    let mut positions_by_source = finstack_quant_core::FxHashMap::<
        &CurveId,
        Vec<(usize, &crate::types::PositionId)>,
    >::default();
    for (index, position) in portfolio.positions().iter().enumerate() {
        if position.quantity == 0.0 {
            continue;
        }
        let deps = position.instrument.market_dependencies()?;
        if deps.curves.credit_curves.is_empty() && deps.credit_index_ids.is_empty() {
            continue;
        }
        let cds = position
            .instrument
            .single_name_cds_binding()
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "Position '{}' has credit exposure outside the ordinary issuer CDS route",
                    position.position_id
                ))
            })?;
        if date >= cds.maturity {
            continue;
        }
        let curve_id = cds.credit_curve_id;
        let source = sources
            .iter()
            .find(|s| &s.curve_id == curve_id)
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "Missing qualified CSR source for position '{}' and curve '{curve_id}'",
                    position.position_id
                ))
            })?;
        if cds.protection_currency != source.classification.currency {
            return Err(Error::invalid_input(format!(
                "CSR quote currency differs from the protection currency on '{}'",
                position.position_id
            )));
        }
        positions_by_source
            .entry(curve_id)
            .or_default()
            .push((index, &position.position_id));
    }

    let mut seen = finstack_quant_core::FxHashSet::default();
    let mut prepared_sources = Vec::with_capacity(sources.len());
    for source in sources {
        if !seen.insert(source.curve_id.as_str()) {
            return Err(Error::invalid_input(format!(
                "Duplicate CSR classification for '{}'",
                source.curve_id
            )));
        }
        let positions = positions_by_source.get(&source.curve_id).ok_or_else(|| {
            Error::invalid_input(format!(
                "No live CDS position is exposed to '{}'",
                source.curve_id
            ))
        })?;
        let prepared = PreparedCsrQuotes::new(source, &market, date, &provider)?;
        let subset = subset_portfolio(portfolio, positions)?;
        prepared_sources.push((source, positions.as_slice(), prepared, subset));
    }

    let mut sensitivities = FrtbSensitivities::new(portfolio.base_currency);
    let mut quote_risk = Vec::with_capacity(prepared_sources.len() * CSR_VERTICES.len());

    if !prepared_sources.is_empty() {
        let mut recalibration_jobs =
            Vec::with_capacity(prepared_sources.len() * (1 + CSR_VERTICES.len()));
        for (source_index, (_, _, prepared, _)) in prepared_sources.iter().enumerate() {
            recalibration_jobs.push((
                source_index,
                HazardRecalibrationAction::SpreadRiskCenterReplay,
            ));
            for &(_, quote_index) in &prepared.indices {
                recalibration_jobs.push((
                    source_index,
                    HazardRecalibrationAction::ExactQuoteIndexBump {
                        quote_index,
                        bump_bp: 1.0,
                    },
                ));
            }
        }

        let recalibrated_markets = finstack_quant_core::parallel::try_map_ordered(
            &recalibration_jobs,
            |(source_index, action)| {
                let prepared = prepared_sources
                    .get(*source_index)
                    .map(|(_, _, prepared, _)| prepared)
                    .ok_or_else(|| {
                        Error::invalid_input("CSR recalibration job source index out of range")
                    })?;
                prepared.market(&provider, action.clone())
            },
        )?;

        let mut plan = PortfolioEvaluationPlan::new(pricing);
        let profile = EvaluationProfile::strict_metrics(&[]);
        let mut eval_plan = Vec::with_capacity(prepared_sources.len());
        let mut markets_iter = recalibrated_markets.into_iter();
        for (source, positions, prepared, subset) in prepared_sources {
            let portfolio_state = plan.register_portfolio(Cow::Owned(subset));
            let center_market = markets_iter
                .next()
                .ok_or_else(|| Error::invalid_input("Missing recalibrated CSR center market"))?;
            let center_market_state = plan.register_market(Cow::Owned(center_market), date);
            let center_eval = plan.register_evaluation(
                center_market_state,
                portfolio_state,
                profile.clone(),
                PositionExecution::Auto,
            )?;

            let mut vertex_evals = Vec::with_capacity(prepared.indices.len());
            for (vertex, _) in prepared.indices {
                let shocked_market = markets_iter.next().ok_or_else(|| {
                    Error::invalid_input("Missing recalibrated CSR vertex market")
                })?;
                let shocked_market_state = plan.register_market(Cow::Owned(shocked_market), date);
                let shocked_eval = plan.register_evaluation(
                    shocked_market_state,
                    portfolio_state,
                    profile.clone(),
                    PositionExecution::Auto,
                )?;
                vertex_evals.push((vertex, shocked_eval));
            }
            eval_plan.push((source, positions, center_eval, vertex_evals));
        }

        let outcome = plan.execute();
        for (source, positions, center_eval, vertex_evals) in eval_plan {
            let center = outcome.get(center_eval)?;
            for (vertex, shocked_eval) in vertex_evals {
                let shocked = outcome.get(shocked_eval)?;
                let reprices =
                    diff_reprice_rows(portfolio.base_currency, center, shocked, positions)?;
                for position in &reprices {
                    sensitivities.add_csr_nonsec_delta(
                        &source.classification.issuer,
                        source.classification.bucket,
                        vertex,
                        source.curve_id.as_str(),
                        position.pnl_base_per_pp,
                    )?;
                }
                quote_risk.push(CsrQuoteRisk {
                    curve_id: source.curve_id.clone(),
                    vertex: vertex.into(),
                    positions: reprices,
                });
            }
        }
    }

    sensitivities.validate()?;
    Ok(CsrQuoteDelta {
        as_of: date,
        portfolio_id: portfolio.id.clone(),
        market_hash: finstack_quant_core::canonical::content_hash(market.as_ref())?,
        pricing_hash: finstack_quant_core::canonical::content_hash(pricing)?,
        sources: sources.to_vec(),
        quote_risk,
        sensitivities,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::{Position, PositionUnit};
    use crate::types::Entity;
    use finstack_quant_calibration::CalibrationMethod;
    use finstack_quant_calibration::api::engine::calibrate;
    use finstack_quant_calibration::api::market_datum::MarketDatum;
    use finstack_quant_calibration::api::prior_market::PriorMarketObject;
    use finstack_quant_calibration::api::schema::{
        CalibrationEnvelope, CalibrationPlan, CalibrationStep, StepParams,
    };
    use finstack_quant_calibration::quotes::QuoteId;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    use time::macros::date;

    fn fit(as_of: Date, extra: &[(&'static str, u32, TenorUnit, f64)]) -> MarketContext {
        let mut terms = vec![
            ("0.5Y", 6, TenorUnit::Months, 80.0),
            ("1Y", 1, TenorUnit::Years, 85.0),
            ("3Y", 3, TenorUnit::Years, 95.0),
            ("5Y", 5, TenorUnit::Years, 105.0),
            ("10Y", 10, TenorUnit::Years, 115.0),
        ];
        terms.splice(3..3, extra.iter().copied());
        let quote_ids: Vec<QuoteId> = terms.iter().map(|(name, ..)| QuoteId::new(*name)).collect();
        let market_data = terms
            .into_iter()
            .map(|(name, count, unit, spread_bp)| {
                MarketDatum::CdsQuote(CdsQuote::CdsParSpread {
                    id: QuoteId::new(name),
                    entity: "CORP".into(),
                    convention: CdsConventionKey {
                        currency: Currency::USD,
                        doc_clause: CdsDocClause::IsdaNa,
                    },
                    pillar: Pillar::Tenor(Tenor::new(count, unit).expect("valid test tenor")),
                    spread_bp,
                    recovery_rate: 0.40,
                })
            })
            .collect();
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.81), (10.0, 0.65)])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("USD discount curve");
        let plan = CalibrationPlan {
            id: "csr".into(),
            description: None,
            settings: Default::default(),
            quote_sets: [("issuer".into(), quote_ids)].into_iter().collect(),
            steps: vec![CalibrationStep {
                id: "hazard".into(),
                quote_set: "issuer".into(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: "CORP-HAZARD".into(),
                    entity: "CORP".into(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date: as_of,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.40,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    doc_clause: Some("isda_na".into()),
                    cds_valuation_convention: None,
                }),
            }],
        };
        let envelope = CalibrationEnvelope::new(
            plan,
            market_data,
            vec![PriorMarketObject::DiscountCurve(discount)],
        );
        MarketContext::try_from(calibrate(&envelope).expect("execution").result.final_market)
            .expect("market")
    }

    #[test]
    fn exact_csr_quote_delta_uses_the_declared_vertex_and_signed_position_weight() {
        let as_of = date!(2024 - 03 - 20);
        let market = fit(as_of, &[]);
        let provider = CachedRecalibrationProvider::default();
        let hazard = market
            .get_hazard("CORP-HAZARD")
            .expect("issuer hazard curve");
        let vertices = provider
            .hazard_spread_risk_buckets(&hazard)
            .expect("risk bindings")
            .into_iter()
            .map(|quote| {
                (
                    quote.quote_id.clone(),
                    CalibrationQuoteCoordinate {
                        quote_id: quote.quote_id,
                        pillar_date: quote.pillar_date,
                    },
                )
            })
            .collect();
        let mut source = CsrQuoteSource {
            curve_id: "CORP-HAZARD".into(),
            classification: CsrQuoteClassification {
                issuer: "CORP".into(),
                currency: Currency::USD,
                seniority: Seniority::Senior,
                bucket: 5,
                source_id: "issuer-classification-review".into(),
                as_of,
            },
            vertices,
        };
        let cds = CreditDefaultSwap::example().expect("standard CDS");
        let position = Position::new(
            "SHORT",
            "CREDIT",
            cds.id().to_owned(),
            Arc::new(cds),
            -2.0,
            PositionUnit::Units,
        )
        .expect("signed short position");
        let portfolio = Portfolio::builder("credit")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("CREDIT"))
            .position(position)
            .build()
            .expect("book");
        let config = FinstackConfig::default();
        let market_hash =
            finstack_quant_core::canonical::content_hash(&market).expect("market fingerprint");
        let result = csr_quote_delta(&portfolio, &market, &config, &[source.clone()])
            .expect("CSR quote grid");
        assert_eq!(result.market_hash, market_hash);
        assert_eq!(
            result
                .quote_risk
                .iter()
                .map(|row| row.vertex.as_str())
                .collect::<Vec<_>>(),
            ["0.5Y", "1Y", "3Y", "5Y", "10Y"]
        );
        // Independent clean par bootstrap, 40% recovery, log-linear DFs,
        // ACT/360 coupons, half-day default accrual and T+3 accrued rebate.
        // Eight-point Gauss-Legendre quadrature split at hazard/DF knots.
        // One-sided +1bp at each quote, short two USD 10mm contracts.
        // Allow two cents/bp for the calibration root solve.
        for (risk, (native_bp, base_pp)) in result.quote_risk.iter().zip([
            (0.453822229, 45.382222896),
            (1.537723331, 153.772333089),
            (-702.673840090, -70_267.384009046),
            (-8_040.136851713, -804_013.685171315),
            (0.0, 0.0),
        ]) {
            assert_eq!(risk.positions.len(), 1);
            let row = &risk.positions[0];
            assert_eq!(row.pnl_native_per_bp.currency(), Currency::USD);
            assert!(
                (row.pnl_native_per_bp.amount() - native_bp).abs() < 0.02,
                "{} {:?}",
                risk.vertex,
                row.pnl_native_per_bp
            );
            assert!((row.pnl_base_per_pp - base_pp).abs() < 2.0);
        }
        assert_eq!(
            finstack_quant_core::canonical::content_hash(&market).unwrap(),
            market_hash
        );
        source.classification.seniority = Seniority::Junior;
        assert!(csr_quote_delta(&portfolio, &market, &config, &[source.clone()]).is_err());
        source.classification.seniority = Seniority::Senior;
        let mut swapped = source.clone();
        swapped
            .vertices
            .insert("3Y".into(), source.vertices["5Y"].clone());
        swapped
            .vertices
            .insert("5Y".into(), source.vertices["3Y"].clone());
        assert!(csr_quote_delta(&portfolio, &market, &config, &[swapped]).is_err());
        source.vertices.remove("3Y");
        assert!(csr_quote_delta(&portfolio, &market, &config, &[source]).is_err());
    }

    /// An issuer curve calibrated with a 4Y quote, which is no CSR vertex,
    /// holds 4Y fixed in every vertex bump, so spread risk near 4Y appears in
    /// no CSR row. The source must be rejected.
    #[test]
    fn off_vertex_cds_quote_is_rejected() {
        let as_of = date!(2024 - 03 - 20);
        let market = fit(as_of, &[("4Y", 4, TenorUnit::Years, 100.0)]);
        let hazard = market
            .get_hazard("CORP-HAZARD")
            .expect("issuer hazard curve");
        let vertices = CachedRecalibrationProvider::default()
            .hazard_spread_risk_buckets(&hazard)
            .expect("risk bindings")
            .into_iter()
            .filter(|quote| quote.quote_id != "4Y")
            .map(|quote| {
                (
                    quote.quote_id.clone(),
                    CalibrationQuoteCoordinate {
                        quote_id: quote.quote_id,
                        pillar_date: quote.pillar_date,
                    },
                )
            })
            .collect();
        let source = CsrQuoteSource {
            curve_id: "CORP-HAZARD".into(),
            classification: CsrQuoteClassification {
                issuer: "CORP".into(),
                currency: Currency::USD,
                seniority: Seniority::Senior,
                bucket: 5,
                source_id: "issuer-classification-review".into(),
                as_of,
            },
            vertices,
        };
        let cds = CreditDefaultSwap::example().expect("standard CDS");
        let portfolio = Portfolio::builder("credit")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("CREDIT"))
            .position(
                Position::new(
                    "LONG",
                    "CREDIT",
                    cds.id().to_owned(),
                    Arc::new(cds.clone()),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("position"),
            )
            .build()
            .expect("book");
        let error = csr_quote_delta(&portfolio, &market, &FinstackConfig::default(), &[source])
            .expect_err("the 4Y quote has no CSR vertex");
        assert!(error.to_string().contains("4Y"), "{error}");
    }

    fn fit_issuer(as_of: Date, entity: &str, curve_id: &str, spreads: [f64; 5]) -> MarketContext {
        let terms = [
            ("0.5Y", 6, TenorUnit::Months, spreads[0]),
            ("1Y", 1, TenorUnit::Years, spreads[1]),
            ("3Y", 3, TenorUnit::Years, spreads[2]),
            ("5Y", 5, TenorUnit::Years, spreads[3]),
            ("10Y", 10, TenorUnit::Years, spreads[4]),
        ];
        let quote_ids: Vec<QuoteId> = terms.iter().map(|(name, ..)| QuoteId::new(*name)).collect();
        let market_data = terms
            .into_iter()
            .map(|(name, count, unit, spread_bp)| {
                MarketDatum::CdsQuote(CdsQuote::CdsParSpread {
                    id: QuoteId::new(name),
                    entity: entity.into(),
                    convention: CdsConventionKey {
                        currency: Currency::USD,
                        doc_clause: CdsDocClause::IsdaNa,
                    },
                    pillar: Pillar::Tenor(Tenor::new(count, unit).expect("valid tenor")),
                    spread_bp,
                    recovery_rate: 0.40,
                })
            })
            .collect();
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.81), (10.0, 0.65)])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("USD discount curve");
        let plan = CalibrationPlan {
            id: format!("csr-{entity}"),
            description: None,
            settings: Default::default(),
            quote_sets: [("issuer".into(), quote_ids)].into_iter().collect(),
            steps: vec![CalibrationStep {
                id: "hazard".into(),
                quote_set: "issuer".into(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: curve_id.into(),
                    entity: entity.into(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date: as_of,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.40,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    doc_clause: Some("isda_na".into()),
                    cds_valuation_convention: None,
                }),
            }],
        };
        let envelope = CalibrationEnvelope::new(
            plan,
            market_data,
            vec![PriorMarketObject::DiscountCurve(discount)],
        );
        MarketContext::try_from(calibrate(&envelope).expect("execution").result.final_market)
            .expect("market")
    }

    fn csr_source_for(
        market: &MarketContext,
        as_of: Date,
        entity: &str,
        curve_id: &str,
        bucket: u8,
    ) -> CsrQuoteSource {
        let hazard = market.get_hazard(curve_id).expect("issuer hazard curve");
        let vertices = CachedRecalibrationProvider::default()
            .hazard_spread_risk_buckets(&hazard)
            .expect("risk bindings")
            .into_iter()
            .map(|quote| {
                (
                    quote.quote_id.clone(),
                    CalibrationQuoteCoordinate {
                        quote_id: quote.quote_id,
                        pillar_date: quote.pillar_date,
                    },
                )
            })
            .collect();
        CsrQuoteSource {
            curve_id: curve_id.into(),
            classification: CsrQuoteClassification {
                issuer: entity.into(),
                currency: Currency::USD,
                seniority: Seniority::Senior,
                bucket,
                source_id: "issuer-classification-review".into(),
                as_of,
            },
            vertices,
        }
    }

    #[test]
    fn multi_issuer_csr_skips_unexposed_positions_and_preserves_order_and_strict_credit_admission()
    {
        use crate::book::Book;
        use finstack_quant_core::math::Compounding;
        use finstack_quant_core::money::Money;
        use finstack_quant_valuations::instruments::equity::spot::Equity;
        use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

        let as_of = date!(2024 - 03 - 20);
        let market_a = fit_issuer(
            as_of,
            "CORP",
            "CORP-HAZARD",
            [80.0, 85.0, 95.0, 105.0, 115.0],
        );
        let market_b = fit_issuer(
            as_of,
            "CORP_B",
            "CORP_B-HAZARD",
            [120.0, 130.0, 145.0, 160.0, 175.0],
        );
        let combined_market = market_a
            .insert(
                market_b
                    .get_hazard("CORP_B-HAZARD")
                    .expect("issuer B hazard")
                    .as_ref()
                    .clone(),
            )
            .expect("combined market");

        let source_a = csr_source_for(&combined_market, as_of, "CORP", "CORP-HAZARD", 5);
        let source_b = csr_source_for(&combined_market, as_of, "CORP_B", "CORP_B-HAZARD", 6);

        let cds_a = CreditDefaultSwap::example().expect("CDS A");
        let mut cds_b = CreditDefaultSwap::example().expect("CDS B");
        cds_b.id = "CDS-CORP-B".into();
        cds_b.protection_leg.credit_curve_id = "CORP_B-HAZARD".into();

        let mut expired_cds = CreditDefaultSwap::example().expect("expired CDS");
        expired_cds.id = "CDS-EXPIRED".into();
        expired_cds.premium_leg.end = as_of;

        // Unexposed equity whose spot price is intentionally absent from `combined_market`.
        let unpriced_equity =
            Equity::new("UNPRICED-EQ", "NO_SPOT", Currency::USD, 1.0, "MISSING-DISC")
                .with_spot_id("MISSING-SPOT");
        // Unexposed rate-only bond whose discount curve is also absent from `combined_market`.
        let unpriced_bond = Bond::zero_coupon(
            "UNPRICED-BOND",
            Money::from((100_000_i64, Currency::USD)),
            as_of,
            date!(2026 - 03 - 20),
            Compounding::Continuous,
            "MISSING-RATE-CURVE",
        )
        .expect("rate bond");

        let mut credit_book = Book::new("CREDIT-BOOK", Some("Credit Trading".to_string()));
        credit_book.add_position("SHORT-A".into());
        credit_book.add_position("LONG-B".into());
        credit_book.add_position("ZERO-A".into());
        credit_book.add_position("EXPIRED-A".into());
        credit_book.add_position("UNPRICED-EQ".into());
        credit_book.add_position("UNPRICED-BOND".into());

        let mixed_portfolio = Portfolio::builder("mixed-csr")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("CREDIT"))
            .book(credit_book)
            .position(
                Position::new(
                    "SHORT-A",
                    "CREDIT",
                    cds_a.id().to_owned(),
                    Arc::new(cds_a.clone()),
                    -2.0,
                    PositionUnit::Units,
                )
                .expect("short A")
                .with_book("CREDIT-BOOK"),
            )
            .position(
                Position::new(
                    "LONG-B",
                    "CREDIT",
                    cds_b.id().to_owned(),
                    Arc::new(cds_b.clone()),
                    1.5,
                    PositionUnit::Units,
                )
                .expect("long B")
                .with_book("CREDIT-BOOK"),
            )
            .position(
                Position::new(
                    "ZERO-A",
                    "CREDIT",
                    cds_a.id().to_owned(),
                    Arc::new(cds_a.clone()),
                    0.0,
                    PositionUnit::Units,
                )
                .expect("zero A")
                .with_book("CREDIT-BOOK"),
            )
            .position(
                Position::new(
                    "EXPIRED-A",
                    "CREDIT",
                    expired_cds.id().to_owned(),
                    Arc::new(expired_cds),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("expired A")
                .with_book("CREDIT-BOOK"),
            )
            .position(
                Position::new(
                    "UNPRICED-EQ",
                    "CREDIT",
                    unpriced_equity.id().to_owned(),
                    Arc::new(unpriced_equity),
                    10.0,
                    PositionUnit::Units,
                )
                .expect("unpriced eq")
                .with_book("CREDIT-BOOK"),
            )
            .position(
                Position::new(
                    "UNPRICED-BOND",
                    "CREDIT",
                    unpriced_bond.id().to_owned(),
                    Arc::new(unpriced_bond),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("unpriced bond")
                .with_book("CREDIT-BOOK"),
            )
            .build()
            .expect("mixed portfolio");

        let config = FinstackConfig::default();
        let combined = csr_quote_delta(
            &mixed_portfolio,
            &combined_market,
            &config,
            &[source_a.clone(), source_b.clone()],
        )
        .expect("unexposed broken positions must be skipped cleanly");

        assert_eq!(combined.quote_risk.len(), 10);
        let keys: Vec<(&str, &str)> = combined
            .quote_risk
            .iter()
            .map(|r| (r.curve_id.as_str(), r.vertex.as_str()))
            .collect();
        assert_eq!(
            keys,
            vec![
                ("CORP-HAZARD", "0.5Y"),
                ("CORP-HAZARD", "1Y"),
                ("CORP-HAZARD", "3Y"),
                ("CORP-HAZARD", "5Y"),
                ("CORP-HAZARD", "10Y"),
                ("CORP_B-HAZARD", "0.5Y"),
                ("CORP_B-HAZARD", "1Y"),
                ("CORP_B-HAZARD", "3Y"),
                ("CORP_B-HAZARD", "5Y"),
                ("CORP_B-HAZARD", "10Y"),
            ]
        );
        assert_eq!(
            combined.market_hash,
            finstack_quant_core::canonical::content_hash(&combined_market).unwrap()
        );
        assert_eq!(
            combined.pricing_hash,
            finstack_quant_core::canonical::content_hash(&config).unwrap()
        );

        // Verify bit-for-bit parity against standalone single-issuer CSR calls.
        let standalone_a = Portfolio::builder("only-a")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("CREDIT"))
            .position(
                Position::new(
                    "SHORT-A",
                    "CREDIT",
                    cds_a.id().to_owned(),
                    Arc::new(cds_a),
                    -2.0,
                    PositionUnit::Units,
                )
                .expect("short A"),
            )
            .build()
            .expect("portfolio A");
        let standalone_b = Portfolio::builder("only-b")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("CREDIT"))
            .position(
                Position::new(
                    "LONG-B",
                    "CREDIT",
                    cds_b.id().to_owned(),
                    Arc::new(cds_b),
                    1.5,
                    PositionUnit::Units,
                )
                .expect("long B"),
            )
            .build()
            .expect("portfolio B");

        let only_a = csr_quote_delta(&standalone_a, &combined_market, &config, &[source_a])
            .expect("standalone A");
        let only_b = csr_quote_delta(&standalone_b, &combined_market, &config, &[source_b])
            .expect("standalone B");

        for (actual, expected) in combined.quote_risk[..5].iter().zip(&only_a.quote_risk) {
            assert_eq!(actual.positions.len(), 1);
            assert_eq!(
                actual.positions[0].position_id,
                expected.positions[0].position_id
            );
            assert_eq!(
                actual.positions[0].pnl_native_per_bp,
                expected.positions[0].pnl_native_per_bp
            );
            assert_eq!(
                actual.positions[0].pnl_base_per_pp.to_bits(),
                expected.positions[0].pnl_base_per_pp.to_bits()
            );
        }
        for (actual, expected) in combined.quote_risk[5..].iter().zip(&only_b.quote_risk) {
            assert_eq!(actual.positions.len(), 1);
            assert_eq!(
                actual.positions[0].position_id,
                expected.positions[0].position_id
            );
            assert_eq!(
                actual.positions[0].pnl_native_per_bp,
                expected.positions[0].pnl_native_per_bp
            );
            assert_eq!(
                actual.positions[0].pnl_base_per_pp.to_bits(),
                expected.positions[0].pnl_base_per_pp.to_bits()
            );
        }

        // Non-CDS credit instrument (credit-linked bond) must still be rejected.
        let mut credit_bond = Bond::zero_coupon(
            "CREDIT-BOND",
            Money::from((100_000_i64, Currency::USD)),
            as_of,
            date!(2026 - 03 - 20),
            Compounding::Continuous,
            "USD-OIS",
        )
        .expect("bond");
        credit_bond.credit_curve_id = Some("CORP-HAZARD".into());
        let non_cds_credit_portfolio = Portfolio::builder("non-cds-credit")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("CREDIT"))
            .position(
                Position::new(
                    "BOND-CREDIT",
                    "CREDIT",
                    credit_bond.id().to_owned(),
                    Arc::new(credit_bond),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("credit bond position"),
            )
            .build()
            .expect("credit bond portfolio");
        let err = csr_quote_delta(&non_cds_credit_portfolio, &combined_market, &config, &[])
            .expect_err("non-CDS credit exposure must be rejected");
        assert!(
            matches!(err, Error::InvalidInput(_))
                && err
                    .to_string()
                    .contains("outside the ordinary issuer CDS route"),
            "unexpected error: {err}"
        );
    }
}
