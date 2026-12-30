//! Staggered adoption examples for the Bacon decomposition and group-time effects. Two
//! units first receive treatment in period two and the other two remain untreated,
//! providing controls at event time zero.

use crate::{AdoptionMethod, AdoptionSpec, BaconSpec, DidSpec};

pub(super) fn bacon() -> BaconSpec {
    BaconSpec {
        panel: DidSpec {
            entities: vec![1, 1, 2, 2, 3, 3, 4, 4],
            periods: vec![1, 2, 1, 2, 1, 2, 1, 2],
            level: 0.95,
        },
        outcomes: vec![1., 5., 1., 5., 1., 2., 1., 2.],
        treated: vec![false, true, false, true, false, false, false, false],
    }
}

pub(super) fn adoption() -> AdoptionSpec {
    let data = bacon();
    AdoptionSpec {
        panel: data.panel,
        outcomes: data.outcomes,
        treated: data.treated,
        method: AdoptionMethod::GroupTime,
        horizons: vec![0],
        not_yet: false,
        varying_base: false,
        covariates: None,
        projection: None,
        seed: None,
        draws: None,
        sensitivity: None,
    }
}
