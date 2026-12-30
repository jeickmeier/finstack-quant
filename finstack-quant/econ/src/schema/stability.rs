//! Stability monitoring on a first-release three-regime sample.

pub(super) fn stability() -> crate::StabilitySpec {
    crate::StabilitySpec {
        data: super::series::breaks_example(),
        known_period: Some(106),
        confidence_breaks: Some(2),
        factors: None,
    }
}
