//! Distributed lag examples. The bounds test supplies critical values for an ARDL(1,1) with
//! a constant. The MIDAS example separates driver dates from release dates and leaves the
//! final target unobserved.

use crate::distributed::*;

pub(super) fn ardl_bounds() -> ArdlBoundsSpec {
    ArdlBoundsSpec {
        names: vec!["x".into()],
        y: vec![1., 2., 5., 2., 3., 6., 7., 7., 11., 10.],
        x: [1., 4., 2., 3., 7., 6., 5., 10., 9., 8.]
            .into_iter()
            .map(|x| vec![x])
            .collect(),
        orders: vec![DistributedOrder { p: 1, q: vec![1] }],
        case: ArdlCase::Constant,
        criterion: ArdlCriterion::Bic,
        horizon: 3,
        alpha: 0.05,
        known_i2: false,
        asymmetric: Vec::new(),
        reference: ArdlReference::Critical {
            f: [4.94, 5.73],
            t: Some([-2.86, -3.22]),
        },
    }
}

pub(super) fn midas() -> MidasSpec {
    let periods = [
        (1, 2, 3., 3),
        (2, 4, 2., 5),
        (3, 6, 7., 7),
        (4, 8, 5., 9),
        (5, 10, 6., 11),
        (6, 12, 1., 13),
    ]
    .into_iter()
    .map(|(period, anchor, y, day)| MidasPeriod {
        period,
        anchor,
        y: Some(y),
        available: Some(day),
    })
    .chain([MidasPeriod {
        period: 7,
        anchor: 14,
        y: None,
        available: None,
    }])
    .collect();
    let releases = (1..)
        .zip([1., 3., 2., 4., 3., 8., 4., 5., 2., 7., 6., 3., 8., 4.])
        .map(|(period, value)| MidasRelease {
            period,
            available: period,
            value,
        })
        .collect();
    MidasSpec {
        periods,
        drivers: vec![MidasDriver {
            name: "x".into(),
            lags: 2,
            weight: MidasWeight::Unrestricted,
            degree: None,
            releases,
        }],
        ar: 0,
        lead: 1,
        level: 0.95,
        cutoff: 14,
    }
}
