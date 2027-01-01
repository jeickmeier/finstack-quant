//! Matcher inputs shared by `factor_model` and `factor_model_scale`.

use finstack_quant_core::types::{Attributes, CurveId};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, IssuerBetaMode, IssuerBetaRow, IssuerBetas,
};
use finstack_quant_factor::{
    AttributeFilter, CreditHierarchicalConfig, CurveType, DependencyFilter, DependencyType,
    FactorId, ISSUER_ID_META_KEY, MappingRule, MarketDependency,
};

use crate::credit_book::{credit_config, issuer_id, issuer_tags};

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
                spread_duration: Some(5.0),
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

/// Declared rating, region and sector factor axis for the shared credit book.
pub(crate) fn credit_factor_ids() -> Vec<FactorId> {
    [
        "credit::generic",
        "credit::level0::Rating::IG",
        "credit::level0::Rating::HY",
        "credit::level0::Rating::EM",
        "credit::level1::Rating.Region::IG.NA",
        "credit::level1::Rating.Region::HY.NA",
        "credit::level1::Rating.Region::EM.NA",
        "credit::level1::Rating.Region::IG.EU",
        "credit::level1::Rating.Region::HY.EU",
        "credit::level1::Rating.Region::EM.EU",
        "credit::level2::Rating.Region.Sector::IG.NA.FIN",
        "credit::level2::Rating.Region.Sector::HY.NA.FIN",
        "credit::level2::Rating.Region.Sector::EM.NA.FIN",
        "credit::level2::Rating.Region.Sector::IG.EU.FIN",
        "credit::level2::Rating.Region.Sector::HY.EU.FIN",
        "credit::level2::Rating.Region.Sector::EM.EU.FIN",
        "credit::level2::Rating.Region.Sector::IG.NA.UTIL",
        "credit::level2::Rating.Region.Sector::HY.NA.UTIL",
        "credit::level2::Rating.Region.Sector::EM.NA.UTIL",
        "credit::level2::Rating.Region.Sector::IG.EU.UTIL",
        "credit::level2::Rating.Region.Sector::HY.EU.UTIL",
        "credit::level2::Rating.Region.Sector::EM.EU.UTIL",
    ]
    .into_iter()
    .map(FactorId::new)
    .collect()
}
