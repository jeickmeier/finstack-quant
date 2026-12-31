use super::*;

#[test]
fn wide_intermediate_level_respects_live_storage_limit_below_node_cap() {
    // A single wide layer can fit under ten million nodes while its
    // packed branches plus rollback buffers exceed the live byte limit.
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 3);
    let spacing = [1.0, 1.0, 0.97 / 4_900_000.0, 1.0];
    let err =
        HullWhiteTree::checked_widths(&config, &[1.0; 3], &spacing, &[true; 3], 0).unwrap_err();
    assert!(matches!(err, Error::Validation(ref msg) if msg.contains("byte budget")));
}

#[test]
fn distinct_representable_times_remain_distinct_anchors() {
    let config = HullWhiteTreeConfig::new(0.03, 0.01, 2);
    let mandatory = [0.0, 1.0, 1.0, 1.0_f64.next_up(), 2.0];
    let grid = HullWhiteTree::build_time_grid(&config, 2.0, &mandatory).unwrap();
    assert_eq!(grid, [0.0, 1.0, 1.0_f64.next_up(), 2.0]);
}
