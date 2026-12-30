//! Two-step system GMM example for twelve entities observed for five periods. Instruments
//! use lags two through four and the request enables the Windmeijer correction.

pub(super) fn system_gmm() -> crate::SystemGmmSpec {
    crate::SystemGmmSpec {
        panel: crate::DynamicPanelSpec {
            entities: vec![
                1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 6, 6, 6,
                6, 6, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 11, 11, 11,
                11, 11, 12, 12, 12, 12, 12,
            ],
            periods: vec![
                1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3,
                4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1,
                2, 3, 4, 5,
            ],
            y: vec![
                2.0, 3.0, 7.0, 5.0, 8.0, 4.0, 7.0, 9.0, 6.0, 1.0, 9.0, 4.0, 1.0, 8.0, 5.0, 3.0,
                3.0, 0.0, 1.0, 4.0, 1.0, 5.0, 2.0, 3.0, 2.0, 7.0, 1.0, 4.0, 9.0, 8.0, 2.0, 5.0,
                2.0, 3.0, 8.0, 1.0, 9.0, 7.0, 8.0, 2.0, 5.0, 7.0, 3.0, 8.0, 0.0, 3.0, 4.0, 2.0,
                6.0, 8.0, 0.0, 2.0, 3.0, 5.0, 1.0, 9.0, 3.0, 5.0, 0.0, 7.0,
            ],
            names: vec![],
            x: vec![],
            min_lag: 2,
            max_lag: 4,
            two_step: true,
        },
        system: true,
        collapse: false,
        components: None,
        windmeijer: true,
    }
}
