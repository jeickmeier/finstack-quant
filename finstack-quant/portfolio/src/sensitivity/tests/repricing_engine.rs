use super::ScenarioGrid;

#[test]
fn test_scenario_grid_construction() {
    let grid = ScenarioGrid::new(5).expect("five points form a valid symmetric grid");
    assert_eq!(grid.shifts().len(), 5);
    assert!((grid.shifts()[2]).abs() < 1e-12);
}

#[test]
fn test_scenario_grid_minimum_points() {
    let grid = ScenarioGrid::new(3).expect("three points form the minimum valid grid");
    assert_eq!(grid.shifts(), &[-1.0, 0.0, 1.0]);
}

#[test]
fn test_scenario_grid_rejects_too_few_points() {
    assert!(ScenarioGrid::new(2).is_err());
}

#[test]
fn scenario_grid_rejects_more_than_max_points() {
    assert!(ScenarioGrid::new(ScenarioGrid::MAX_POINTS).is_ok());
    let err = ScenarioGrid::new(ScenarioGrid::MAX_POINTS + 2).expect_err("over the cap");
    assert!(err.to_string().contains("at most 1001 points"));
}

#[test]
fn scenario_grid_rejects_even_point_counts() {
    let result = ScenarioGrid::new(4);
    assert!(
        result.is_err(),
        "scenario grid must reject even point counts"
    );
}
