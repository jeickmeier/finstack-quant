//! Synthetic credit panels shared by the factor benches.
//!
//! Every issuer has a rating, region and sector. Its monthly spread moves by a
//! common factor, its three buckets and its own noise. Spreads are decimal
//! (`0.01` is 100 bp).

use std::collections::BTreeMap;

use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CovarianceStrategy,
    CreditCalibrationConfig, CreditCalibrationInputs, GenericFactorSeries, HistoryPanel,
    IssuerTagPanel, PanelFrequency, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    CreditHierarchySpec, GenericFactorSpec, HierarchyDimension, IssuerBetaPolicy, IssuerTags,
};
use time::Month;

/// Issuer counts of a small, a medium and a large credit book.
pub(crate) const ISSUER_COUNTS: [usize; 3] = [25, 100, 500];

/// Months of history in the usual calibration window.
pub(crate) const MONTHS: usize = 36;

/// Generator streams of the factor moves. Issuer streams start at 100.
const COMMON_STREAM: u64 = 0;
const RATING_STREAM: u64 = 10;
const REGION_STREAM: u64 = 20;
const SECTOR_STREAM: u64 = 30;
const ISSUER_STREAM: u64 = 100;

/// Rating, region and sector positions of one issuer. They repeat every 12
/// issuers, so 25 issuers fill each of the 12 sector buckets at least twice.
fn buckets(idx: usize) -> [usize; 3] {
    [idx % 3, idx / 3 % 2, idx / 6 % 2]
}

/// `ISSUER-0000`, `ISSUER-0001`, … in panel order.
pub(crate) fn issuer_id(idx: usize) -> IssuerId {
    IssuerId::new(format!("ISSUER-{idx:04}"))
}

/// The first `n_levels` of an issuer's rating, region and sector tags.
pub(crate) fn issuer_tags(idx: usize, n_levels: usize) -> IssuerTags {
    let [rating, region, sector] = buckets(idx);
    IssuerTags(
        [
            ("rating", ["IG", "HY", "EM"][rating]),
            ("region", ["NA", "EU"][region]),
            ("sector", ["FIN", "UTIL"][sector]),
        ]
        .into_iter()
        .take(n_levels)
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect(),
    )
}

fn draws(rng: &mut Pcg64Rng, vol: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|_| rng.normal(0.0, vol).expect("normal draw"))
        .collect()
}

fn factor_moves(stream: u64, vol: f64, n: usize) -> Vec<f64> {
    draws(&mut Pcg64Rng::new(2020, stream), vol, n)
}

/// Spread path from `start` under monthly log moves. The first move is unused.
fn path(start: f64, moves: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut log_change = 0.0;
    moves
        .enumerate()
        .map(|(month, step)| {
            if month > 0 {
                log_change += step;
            }
            start * f64::exp(log_change)
        })
        .collect()
}

/// Complete monthly panel with `n_levels` tags per issuer.
pub(crate) fn credit_inputs(
    n_issuers: usize,
    n_months: usize,
    n_levels: usize,
) -> CreditCalibrationInputs {
    assert!(
        (1..=3).contains(&n_levels),
        "fixture hierarchy supports 1..=3 levels"
    );
    let origin = Date::from_calendar_date(2020, Month::January, 28).expect("valid origin");
    let dates = (0..n_months)
        .map(|month| {
            origin
                .add_months(i32::try_from(month).expect("panel fits i32"))
                .expect("date in range")
        })
        .collect();

    let common = factor_moves(COMMON_STREAM, 0.06, n_months);
    let rating_moves = [0, 1, 2].map(|i| factor_moves(RATING_STREAM + i, 0.03, n_months));
    let region_moves = [0, 1].map(|i| factor_moves(REGION_STREAM + i, 0.02, n_months));
    let sector_moves = [0, 1].map(|i| factor_moves(SECTOR_STREAM + i, 0.02, n_months));

    let mut spreads = BTreeMap::new();
    let mut tags = BTreeMap::new();
    let mut spread_durations = BTreeMap::new();
    for idx in 0..n_issuers {
        let [rating, region, sector] = buckets(idx);
        let mut rng = Pcg64Rng::new(2020, ISSUER_STREAM + idx as u64);
        let dispersion = rng.normal(0.0, 0.25).expect("normal draw").exp();
        let start = [0.0090, 0.0380, 0.0260][rating] * dispersion;
        let common_beta = 0.7 + 0.6 * rng.uniform();
        let noise = draws(&mut rng, 0.04, n_months);
        let moves = (0..n_months).map(|month| {
            common_beta * common[month]
                + rating_moves[rating][month]
                + region_moves[region][month]
                + sector_moves[sector][month]
                + noise[month]
        });
        let issuer = issuer_id(idx);
        spreads.insert(
            issuer.clone(),
            path(start, moves).into_iter().map(Some).collect(),
        );
        tags.insert(issuer.clone(), issuer_tags(idx, n_levels));
        spread_durations.insert(issuer, [4.0, 4.5, 5.0, 5.5, 6.0][idx % 5]);
    }

    CreditCalibrationInputs::from_panel(
        HistoryPanel {
            observation_cut: "close".into(),
            dates,
            spreads,
        },
        IssuerTagPanel { tags },
        GenericFactorSeries {
            observation_cut: "close".into(),
            spec: GenericFactorSpec {
                name: "CDX IG 5Y".into(),
                series_id: "cdx.ig.5y".into(),
            },
            values: path(0.0060, common.iter().copied()),
        },
        spread_durations,
    )
    .expect("panel has dates")
}

/// Unit issuer loadings over `n_levels`, equal weights and the full sample
/// covariance of monthly changes.
pub(crate) fn credit_config(n_levels: usize) -> CreditCalibrationConfig {
    CreditCalibrationConfig {
        policy: IssuerBetaPolicy::GloballyOff,
        hierarchy: CreditHierarchySpec {
            levels: [
                HierarchyDimension::Rating,
                HierarchyDimension::Region,
                HierarchyDimension::Sector,
            ]
            .into_iter()
            .take(n_levels)
            .collect(),
        },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![2; n_levels],
        },
        covariance_strategy: CovarianceStrategy::FullSampleRepaired,
        bucket_weighting: BucketWeighting::Equal,
        vol_model: VolModelChoice::Sample,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        correlation_repair: finstack_quant_factor::credit::calibration::CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
        daily_calendar: None,
        allow_global_residual_proxy: false,
        min_residual_peers: None,
        allow_unit_beta_proxy: false,
    }
}
