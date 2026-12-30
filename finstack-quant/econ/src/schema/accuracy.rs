pub(super) fn forecast_accuracy() -> crate::AccuracySpec {
    crate::AccuracySpec {
        evaluation: super::evaluation::evaluation_example(),
        season: 1,
        nested: vec![["management".into(), "challenger".into()]],
    }
}
