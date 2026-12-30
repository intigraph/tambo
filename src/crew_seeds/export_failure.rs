use super::recovery::check_recovery;

#[test]
fn failed_export_discards_partial_pendant_and_allows_retry() {
    check_recovery(
        "fail-export",
        "sd export failed: interrupted export",
        "init\nexport\n",
    );
}
