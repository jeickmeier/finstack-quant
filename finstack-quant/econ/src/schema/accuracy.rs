//! Forecast accuracy example using the evaluation sample. A seasonal lag of one sets the
//! scale and the nested comparison names management first and challenger second.

pub(super) fn forecast_accuracy() -> crate::AccuracySpec {
    crate::AccuracySpec {
        evaluation: super::evaluation::evaluation_example(),
        season: 1,
        nested: vec![["management".into(), "challenger".into()]],
    }
}
