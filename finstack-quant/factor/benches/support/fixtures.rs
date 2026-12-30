//! Matrix and matcher inputs shared by `factor_model` and `factor_model_scale`.

use finstack_quant_core::types::{Attributes, CurveId};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, IssuerBetaMode, IssuerBetaRow, IssuerBetas,
};
use finstack_quant_factor::{
    AttributeFilter, CreditHierarchicalConfig, CurveType, DependencyFilter, DependencyType,
    FactorId, ISSUER_ID_META_KEY, MappingRule, MarketDependency,
};

use crate::credit_book::{credit_config, issuer_id, issuer_tags};

/// `F0`, `F1`, … factor identifiers.
pub(crate) fn factor_ids(n: usize) -> Vec<FactorId> {
    (0..n).map(|i| FactorId::new(format!("F{i}"))).collect()
}

/// Positive definite matrix: unit diagonal, off-diagonal `0.3 / (|i−j| + 1)`.
pub(crate) fn psd_matrix(n: usize) -> Vec<f64> {
    (0..n * n)
        .map(|entry| match (entry / n).abs_diff(entry % n) {
            0 => 1.0,
            lag => 0.3 / (lag + 1) as f64,
        })
        .collect()
}

/// First-match-wins mapping-table rules, one curve id per rule.
pub(crate) fn mapping_rules(n: usize) -> Vec<MappingRule> {
    (0..n)
        .map(|i| MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Discount),
                curve_type: Some(CurveType::Discount),
                id: Some(format!("CURVE-{i}")),
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new(format!("Factor-{i}")),
        })
        .collect()
}

/// Three-level credit matcher config with `n_issuers` sorted rows.
pub(crate) fn credit_hierarchical_config(n_issuers: usize) -> CreditHierarchicalConfig {
    let issuer_betas = (0..n_issuers)
        .map(|idx| {
            let betas = IssuerBetas {
                pc: 0.9,
                levels: vec![0.85, 0.8, 0.75],
            };
            IssuerBetaRow {
                issuer_id: issuer_id(idx),
                tags: issuer_tags(idx, 3),
                mode: IssuerBetaMode::IssuerBeta,
                loadings: betas.supplied_loadings(),
                betas,
                adder_at_anchor: 0.0,
                adder_vol_annualized: 0.01,
                adder_vol_source: AdderVolSource::CallerSupplied,
                fit_quality: None,
                level_fit_quality: vec![None; 3],
                spread_duration: 5.0,
            }
        })
        .collect();
    CreditHierarchicalConfig {
        proxies: Default::default(),
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: credit_config(3).hierarchy,
        issuer_betas,
        require_issuer_id: true,
    }
}

/// Credit-curve dependency used by matcher benches.
pub(crate) fn credit_dependency(id: &str) -> MarketDependency {
    MarketDependency::CreditCurve {
        id: CurveId::new(id),
    }
}

/// Attributes carrying `credit::issuer_id` for a known calibrated issuer.
pub(crate) fn known_issuer_attrs(idx: usize) -> Attributes {
    Attributes::default().with_meta(ISSUER_ID_META_KEY, issuer_id(idx).as_str())
}
