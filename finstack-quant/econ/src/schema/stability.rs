//! Stability monitoring on a three-regime sample. The known break uses period label 106 and
//! the confidence calculation requests two breaks.

pub(super) fn stability() -> crate::StabilitySpec {
    crate::StabilitySpec {
        data: super::series::breaks_example(),
        known_period: Some(106),
        confidence_breaks: Some(2),
        factors: None,
    }
}
