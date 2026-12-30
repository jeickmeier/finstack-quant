//! Vintage bridge and grouped news examples based on the same release history. The bridge
//! reorders the series and the news request assigns groups in the original series order.

use crate::{GroupedNewsSpec, VintageBridgeSpec};
pub(super) fn vintage_bridge() -> VintageBridgeSpec {
    let mut m = super::forecast::news_example().nowcast.model;
    m.series.rotate_right(1);
    VintageBridgeSpec {
        series: m.series,
        releases: m.releases,
        first_month: 0,
        month: 17,
        cutoff: 500,
        lags: vec![0, 1],
        interpolate: true,
        carry: 1,
        ridge: 1.,
        min_history: 4,
    }
}

pub(super) fn grouped_news() -> GroupedNewsSpec {
    GroupedNewsSpec {
        vintages: super::forecast::news_example(),
        groups: vec!["signals".into(), "signals".into(), "activity".into()],
    }
}
