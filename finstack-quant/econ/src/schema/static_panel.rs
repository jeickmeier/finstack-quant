//! Small panel with one consecutive difference and a gap per entity.

fn data() -> crate::StaticPanelData {
    crate::StaticPanelData {
        names: vec!["x".into()],
        x: vec![
            vec![1.0],
            vec![2.0],
            vec![3.0],
            vec![1.0],
            vec![2.0],
            vec![3.0],
            vec![1.0],
            vec![2.0],
            vec![3.0],
        ],
        y: vec![1.0, 3.0, 4.0, 2.0, 5.0, 6.0, 0.0, 1.0, 4.0],
        entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3],
        periods: vec![1, 2, 4, 1, 2, 4, 1, 2, 4],
    }
}

pub(super) fn static_panel() -> crate::StaticPanelSpec {
    crate::StaticPanelSpec {
        data: data(),
        method: crate::StaticPanelMethod::FirstDifference,
        level: 0.95,
        covariance: None,
        effects: Vec::new(),
    }
}

pub(super) fn panel_test() -> crate::PanelTestSpec {
    crate::PanelTestSpec {
        data: data(),
        method: crate::PanelDiagnostic::FixedF,
    }
}
