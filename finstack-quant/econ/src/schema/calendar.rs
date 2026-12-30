//! Calendar example on the shared causal sample. A frequency of four and an explicit origin
//! determine how integer dates map to seasonal positions.

pub(super) fn calendar_sample() -> crate::CalendarSpec {
    crate::CalendarSpec {
        frequency: 4,
        origin: 2,
        sample: super::causal::sample_example(),
    }
}
