//! A successful `sd init` must still report and write a complete identity.
use super::recovery::check_recovery;

fn check_incomplete_init(fault: &str, expected_error: &str) {
    // Only init may run: export and import would build a store for a bad identity.
    check_recovery(fault, expected_error, "init\n");
}

#[test]
fn missing_project_id_stops_before_export_and_allows_retry() {
    check_incomplete_init(
        "missing-project-id",
        "sd init did not create the selected project",
    );
}

#[test]
fn missing_project_config_stops_before_export_and_allows_retry() {
    check_incomplete_init(
        "missing-config",
        "sd init did not create the selected project",
    );
}

#[test]
fn wrong_prefix_stops_before_export_and_allows_retry() {
    check_incomplete_init(
        "wrong-prefix",
        "sd init did not create the selected project",
    );
}

#[test]
fn omitted_graph_stops_before_export_and_allows_retry() {
    check_incomplete_init("omitted-graph", "sd init omitted graph");
}
