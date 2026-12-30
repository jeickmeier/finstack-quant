//! Basket formation, spread and conditional probability schemas. The constrained search and
//! clustering examples use the same three-leg panel in the same column order.

use super::{finance, registry::econ_schema};
use crate::{
    BasketFit, BasketSpec, ClusterFit, MixedVineFit, OuBands, PartialFit, SparseFit, SparseSpec,
    SpreadStudy, SpreadStudySpec, VineFit, VineSpec,
};
use finstack_quant_core::schema::SchemaArtifact;

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        BasketFit,
        "basket_fit",
        Output,
        "Best feasible unit-gross grid basket with attained limits, predictability and unrestricted lower bound.",
        crate::constrained_basket(&finance::BASKET_LEVELS, &finance::basket_spec())?
    ),
    econ_schema!(
        BasketSpec,
        "basket_spec",
        Input,
        "Ordered legs, signed integer weight grid, gross, net, cardinality, dispersion, exposure and turnover limits.",
        finance::basket_spec()
    ),
    econ_schema!(
        ClusterFit,
        "cluster_fit",
        Output,
        "Formation distance correlations and single-linkage group labels.",
        crate::pair_clusters(
            &finance::BASKET_LEVELS,
            &["a".into(), "b".into(), "c".into()],
            0.5
        )?
    ),
    econ_schema!(
        MixedVineFit,
        "mixed_vine_fit",
        Output,
        "Conditional pair families, fitted parameters, edge scores and held-out target probabilities.",
        crate::mixed_vine(&finance::BASKET_LEVELS, &finance::vine_spec())?
    ),
    econ_schema!(
        OuBands,
        "ou_bands",
        Output,
        "Optimal long-spread OU cycle with fixed round-trip cost and continuous monitoring.",
        crate::ou_thresholds(0., 1., 1., 0.5)?
    ),
    econ_schema!(
        PartialFit,
        "partial_fit",
        Output,
        "Partial cointegration hedge, variance decomposition and sequentially filtered states.",
        crate::partial_cointegration(
            &finance::Y,
            &finance::X,
            7,
            &[-0.5, 0., 0.5, 0.8],
            &[0., 0.25, 0.5, 0.75, 1.]
        )?
    ),
    econ_schema!(
        SparseFit,
        "sparse_fit",
        Output,
        "Continuous basket with selected subsets, search counts and fitted variance shares at every size.",
        crate::sparse_basket(&finance::BASKET_LEVELS, &finance::sparse_spec())?
    ),
    econ_schema!(
        SparseSpec,
        "sparse_spec",
        Input,
        "Column labels, subset size and exhaustive or forward continuous search.",
        finance::sparse_spec()
    ),
    econ_schema!(
        SpreadStudy,
        "spread_study",
        Output,
        "Training hedge, frozen weights and out-of-sample spread diagnostics.",
        finance::spread_study()?
    ),
    econ_schema!(
        SpreadStudySpec,
        "spread_study_spec",
        Input,
        "Dated training boundary, leg names and holdout diagnostic settings.",
        finance::spread_spec()
    ),
    econ_schema!(
        VineFit,
        "vine_fit",
        Output,
        "Gaussian C-vine partial correlations and conditional target probabilities.",
        crate::vine_scores(
            &finance::BASKET_LEVELS,
            &["a".into(), "b".into(), "c".into()],
            8
        )?
    ),
    econ_schema!(
        VineSpec,
        "vine_spec",
        Input,
        "Ordered columns, training cutoff, conditional pair families and fixed Student t degrees of freedom when requested.",
        finance::vine_spec()
    ),
];
