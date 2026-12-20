#[path = "../data/bootstrap_controls.rs"]
mod controls;

#[test]
fn bootstrap_public_outputs_match_independent_draws_and_intervals() {
    let cases = controls::cases();
    assert_eq!(cases.len(), 10);
    for case in cases {
        case.verify();
    }
}
