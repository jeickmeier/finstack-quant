//! Bond specs that share a credit factor model.

use crate::fixtures::{BASE_RATE, USD_OIS, build_flat_curve, sample_bond};
use finstack_quant_attribution::{AttributionEnvelope, AttributionMethod, AttributionSpec};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::{CurveState, MarketContextState};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::MatchingConfig;
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, CreditCalibrationDiagnostics, CreditFactorModel, CreditHierarchySpec,
    DateRange, FactorCorrelationMatrix, GenericFactorSpec, HierarchyDimension, IssuerBetaMode,
    IssuerBetaPolicy, IssuerBetaRow, IssuerBetas, IssuerTags, LevelsAtAnchor, VolState,
};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorModelConfig};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use std::collections::BTreeMap;
use std::hint::black_box;
use time::Month;

/// Move of the USD curve between the two markets.
pub const SHIFT_BP: f64 = 1.0;

/// A bond that matures in one to ten years.
pub fn sample_bond_idx(idx: usize) -> Bond {
    sample_bond(&format!("BENCH-BOND-{idx}"), 1 + (idx % 10) as i32)
}

fn market_state(as_of: Date, rate: f64, curve_id: &str) -> MarketContextState {
    MarketContextState {
        fixing_cutoff: None,
        fixings_known_through: None,
        published_fixings: Default::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        curves: vec![CurveState::Discount(build_flat_curve(
            curve_id, as_of, rate,
        ))],
        fx: None,
        surfaces: vec![],
        prices: BTreeMap::new(),
        series: vec![],
        inflation_indices: vec![],
        dividends: vec![],
        credit_indices: vec![],
        fx_delta_vol_surfaces: vec![],
        hierarchy: None,
        overnight_projections: Default::default(),
        student_t_fits: Vec::new(),
        cap_floor_hw1f_models: Vec::new(),
        stochastic_vol_models: Vec::new(),
        swaption_hw1f_models: Vec::new(),
        vol_cubes: vec![],
    }
}

/// Build a minimal `CreditFactorModel` that covers `n` synthetic issuers.
/// Each issuer has a single-level (Rating) bucket tag and a pc beta of 0.7.
fn build_credit_model_for_n(n: usize) -> CreditFactorModel {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let mut issuer_betas: Vec<IssuerBetaRow> = (0..n)
        .map(|i| {
            let rating = if i % 2 == 0 { "IG" } else { "HY" };
            let mut tags_map = BTreeMap::new();
            tags_map.insert("rating".to_owned(), rating.to_owned());
            let betas = IssuerBetas {
                pc: 0.7,
                levels: vec![0.5],
            };
            IssuerBetaRow {
                issuer_id: IssuerId::new(format!("BENCH-BOND-{i}")),
                tags: IssuerTags(tags_map),
                mode: IssuerBetaMode::IssuerBeta,
                loadings: betas.supplied_loadings(),
                betas,
                adder_at_anchor: 0.0,
                adder_vol_annualized: 0.01,
                adder_vol_source: AdderVolSource::CallerSupplied,
                fit_quality: None,
                level_fit_quality: vec![],
                spread_duration: Some(1.0),
            }
        })
        .collect();
    issuer_betas.sort_by(|left, right| left.issuer_id.cmp(&right.issuer_id));

    let calibration_window = DateRange {
        start: Date::from_calendar_date(2022, Month::January, 1).unwrap(),
        end: as_of,
    };

    let config = FactorModelConfig {
        factors: vec![],
        covariance: FactorCovarianceMatrix::new(vec![], vec![]).unwrap(),
        matching: MatchingConfig::MappingTable(vec![]),

        horizon_years: 1.0,
        risk_measure: finstack_quant_factor::RiskMeasure::Variance,
        bump_config: None,
        unmatched_policy: None,
    };

    CreditFactorModel::try_from(finstack_quant_factor::credit::hierarchy::CreditModelData {
        schema: finstack_quant_factor::credit::hierarchy::CreditFactorModelSchema::CURRENT,
        source: finstack_quant_factor::credit::hierarchy::CreditModelSource::Supplied,
        as_of,
        calibration_window,
        policy: IssuerBetaPolicy::GloballyOff,
        generic_factor: GenericFactorSpec {
            name: "CDX IG 5Y".to_owned(),
            series_id: "cdx.ig.5y".to_owned(),
        },
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        panel_frequency: finstack_quant_factor::credit::calibration::PanelFrequency::Monthly,
        use_returns_or_levels: finstack_quant_factor::credit::calibration::PanelSpace::Returns,
        bucket_weighting: finstack_quant_factor::credit::calibration::BucketWeighting::Equal,
        config,
        issuer_betas,
        anchor_state: LevelsAtAnchor {
            pc: 100.0,
            by_level: vec![],
        },
        static_correlation: FactorCorrelationMatrix {
            factor_ids: vec![],
            data: vec![],
        },
        vol_state: VolState {
            factors: BTreeMap::new(),
            idiosyncratic: (0..n)
                .map(|i| {
                    (
                        IssuerId::new(format!("BENCH-BOND-{i}")),
                        finstack_quant_factor::credit::hierarchy::VolModel::Sample {
                            variance: 0.0001,
                        },
                    )
                })
                .collect(),
        },
        factor_histories: None,
        diagnostics: CreditCalibrationDiagnostics {
            mode_counts: BTreeMap::new(),
            bucket_sizes_per_level: vec![],
            fold_ups: vec![],
            r_squared_histogram: None,
            tag_taxonomy: BTreeMap::new(),
            covariance: None,
        },
    })
    .expect("valid supplied credit model")
}

/// A bond whose issuer is in the credit model.
fn sample_bond_with_issuer(idx: usize) -> Bond {
    let mut bond = sample_bond_idx(idx);
    bond.attributes = Attributes::new().with_meta("credit::issuer_id", format!("BENCH-BOND-{idx}"));
    bond
}

pub struct CreditFixture {
    /// Pre-built attribution specs (one per bond).
    specs: Vec<AttributionEnvelope>,
}

impl CreditFixture {
    pub fn new(n: usize) -> Self {
        let as_of_t0 = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let as_of_t1 = Date::from_calendar_date(2025, Month::January, 16).unwrap();
        let market_t0 = market_state(as_of_t0, BASE_RATE, USD_OIS);
        let market_t1 = market_state(as_of_t1, BASE_RATE + SHIFT_BP / 10_000.0, USD_OIS);
        let credit_model = build_credit_model_for_n(n);
        let model_ref = Box::new(credit_model);

        let specs: Vec<AttributionEnvelope> = (0..n)
            .map(|i| {
                let bond = sample_bond_with_issuer(i);
                let spec = AttributionSpec {
                    instrument: InstrumentJson::Bond(bond),
                    inputs: finstack_quant_attribution::AttributionInputs {
                        market_t0: market_t0.clone(),
                        market_t1: market_t1.clone(),
                        options: finstack_quant_attribution::AttributionOptions {
                            credit_factor_model: Some(model_ref.clone()),
                            ..finstack_quant_attribution::AttributionOptions::new(
                                as_of_t0,
                                as_of_t1,
                                AttributionMethod::Parallel,
                            )
                        },
                    },
                };
                AttributionEnvelope::new(spec)
            })
            .collect();

        Self { specs }
    }
}

/// Run attribution for all specs in the credit fixture.
pub fn run_attribution_with_credit_model(fx: &CreditFixture) {
    for envelope in &fx.specs {
        let result = finstack_quant_attribution::attribute_pnl_envelope(envelope).unwrap();
        black_box(result);
    }
}
