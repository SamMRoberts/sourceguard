use serde_json::Value;
use sourceguard::domain::ScanResult;
#[test]
fn version_one_schema_is_frozen() {
    let saved: Value = serde_json::from_str(include_str!("../docs/report-v1.schema.json")).unwrap();
    assert_eq!(
        saved,
        serde_json::to_value(schemars::schema_for!(ScanResult)).unwrap()
    );
}
#[test]
fn rejects_unrecognized_versions_and_roundtrips_current_result() {
    let report = ScanResult::incomplete(
        sourceguard::domain::ErrorCode::Configuration,
        "invalid policy".into(),
    );
    let mut value = serde_json::to_value(report).unwrap();
    let parsed: ScanResult = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), value);
    value["schema_version"] = 2.into();
    assert!(serde_json::from_value::<ScanResult>(value).is_err());
}
