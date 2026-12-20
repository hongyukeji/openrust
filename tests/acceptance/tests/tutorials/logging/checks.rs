fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}
pub fn check_0() {
    assert!(read("storage/logs/app.log").contains("Order 42 created"));
}
pub fn check_1() {
    assert!(read("storage/logs/app.log").contains("Audit ready"));
    assert!(std::fs::read_dir(".").unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("audit-")
    }));
}
pub fn check_2() {
    assert_eq!(read("storage/logs/audit.log"), "Order recorded\n");
}
pub fn check_3() {
    let text = read("storage/logs/audit.log");
    assert!(text.contains("Import started") && text.contains("Import failed"));
}
pub fn check_4() {}
pub fn check_5() {
    let text = read("storage/logs/errors.jsonl");
    let row: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(row["message"], "Import failed");
    assert_eq!(row["context"]["exception"]["message"], "storage offline");
}
