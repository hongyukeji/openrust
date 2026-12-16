use super::*;

/// A path unique per test, since answers are kept for the whole process.
fn path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("inertia-files-{name}-{}", std::process::id()))
}

#[test]
fn watched_files_are_checked_every_time() {
    let path = path("watched");
    assert_eq!(read(&path, true), None);
    assert!(!exists(&path, true));

    std::fs::write(&path, "http://localhost:5173").unwrap();

    assert_eq!(read(&path, true).as_deref(), Some("http://localhost:5173"));
    assert!(exists(&path, true));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn unwatched_files_keep_their_first_answer() {
    let (missing, present) = (path("missing"), path("present"));
    std::fs::write(&present, "http://localhost:5173").unwrap();
    assert_eq!(read(&missing, false), None);
    assert!(!exists(&missing, false));
    assert!(exists(&present, false));

    std::fs::write(&missing, "http://localhost:5173").unwrap();
    std::fs::remove_file(&present).unwrap();

    assert_eq!(read(&missing, false), None);
    assert!(!exists(&missing, false));
    assert!(exists(&present, false));
    std::fs::remove_file(missing).unwrap();
}
