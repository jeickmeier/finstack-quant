//! Mean-group ARDL(1,1) example. Three entities share one regressor path across ten periods
//! and each contributes its own outcome series.

use crate::{ArdlOrder, PanelArdlMethod, PanelArdlRow, PanelArdlSpec, PanelArdlTrend};

pub(super) fn panel_ardl() -> PanelArdlSpec {
    let x = [1., 4., 2., 3., 7., 6., 5., 10., 9., 8.];
    let outcomes = [
        [1., 2., 5., 2., 3., 6., 7., 7., 11., 10.],
        [2., 6., 5., 4., 8., 12., 11., 14., 18., 17.],
        [2., 1., 0., 2., 4., 4., 6., 7., 6., 4.],
    ];
    let mut rows = Vec::new();
    for (entity, ys) in (1..).zip(outcomes) {
        for (period, (y, value)) in (1..).zip(ys.into_iter().zip(x)) {
            rows.push(PanelArdlRow {
                entity,
                period,
                y,
                x: vec![value],
            });
        }
    }
    PanelArdlSpec {
        names: vec!["x".into()],
        rows,
        order: ArdlOrder { p: 1, q: 1 },
        method: PanelArdlMethod::Mg,
        trend: PanelArdlTrend::Constant,
        max_iter: 200,
        tolerance: 1e-8,
    }
}
