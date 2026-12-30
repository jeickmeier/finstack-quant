//! A fixed seasonal origin keeps gaps inside a sample distinct from missing observations at
//! its edges.
//! Exact-date release and endpoint controls.
use finstack_quant_econ::{
    CalendarSpec, SampleReason, SampleRow, SampleSpec, ShiftLoss, calendar_sample,
};

#[test]
fn frozen_origin_distinguishes_holes_and_endpoints() {
    let rows = [
        ("one", 1, 10, 11, Some(1.)),
        ("three", 3, 30, 31, None),
        ("four", 4, 40, 41, Some(0.)),
        ("five", 5, 50, 51, Some(5.)),
    ]
    .into_iter()
    .map(|(id, period, period_end, available, value)| SampleRow {
        id: id.into(),
        entity: "A".into(),
        period,
        period_end,
        available,
        revision: 1,
        values: vec![value],
    })
    .collect();
    let mut spec = CalendarSpec {
        frequency: 4,
        origin: 4,
        sample: SampleSpec {
            names: vec!["x".into()],
            units: vec!["USD".into()],
            peers: vec!["A".into()],
            data_cutoff: 50,
            as_of: 51,
            lag: 1,
            lead: 1,
            rows,
        },
    };
    let fit = calendar_sample(&spec).unwrap();
    assert_eq!(fit.sample.exclusions[0].reason, SampleReason::AfterOrigin);
    assert_eq!(fit.sample.present, [vec![true], vec![false], vec![true]]);
    assert_eq!(
        fit.lag[0],
        ShiftLoss {
            endpoints: 1,
            gaps: 1,
            missing: 1,
            retained: 0
        }
    );
    assert_eq!(
        fit.lead[0],
        ShiftLoss {
            endpoints: 1,
            gaps: 1,
            missing: 0,
            retained: 1
        }
    );
    assert_eq!(
        fit.difference[0],
        ShiftLoss {
            endpoints: 1,
            gaps: 0,
            missing: 2,
            retained: 0
        }
    );
    spec.frequency = 0;
    assert!(calendar_sample(&spec).is_err());
}
