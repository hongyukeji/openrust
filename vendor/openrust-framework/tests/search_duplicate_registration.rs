use openrust::{foundation::Application, model::model, search::Searchable};

#[model(searchable(index = "duplicate"))]
struct FirstRecord {
    id: i64,
    #[search]
    title: String,
}

impl Searchable for FirstRecord {}

#[model(searchable(index = "duplicate"))]
struct SecondRecord {
    id: i64,
    #[search]
    title: String,
}

impl Searchable for SecondRecord {}

#[tokio::test]
async fn application_boot_rejects_duplicate_search_indexes() {
    let root = tempfile::tempdir().unwrap();
    let mut application = Application::configure(root.path().into()).create().unwrap();
    let error = application.boot().await.unwrap_err().to_string();
    for name in ["duplicate", "FirstRecord", "SecondRecord"] {
        assert!(error.contains(name), "{error}");
    }
}
