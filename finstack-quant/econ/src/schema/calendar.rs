pub(super) fn calendar_sample() -> crate::CalendarSpec {
    crate::CalendarSpec {
        frequency: 4,
        origin: 2,
        sample: super::causal::sample_example(),
    }
}
