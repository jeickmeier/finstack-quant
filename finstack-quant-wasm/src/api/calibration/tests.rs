use super::execute::load_result;

#[test]
fn load_result_rejects_malformed_json() {
    let error = load_result("{ not json").expect_err("malformed result");
    assert_eq!(error.details().category, "strict_load");
}
