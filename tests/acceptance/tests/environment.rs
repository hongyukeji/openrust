use openrust_acceptance::{Scratch, build, run, source};
use std::{env, fs, process::Command};

#[test]
fn portable_editor_uses_the_original_sources_and_process_tests() {
    assert!(
        run(
            &mut Command::new(env!("CARGO_BIN_EXE_prepare-environment-file")),
            360
        )
        .success()
    );
}

#[test]
fn install_preserves_environment_references_and_generates_one_key() {
    let source = source();
    let binary = build(&source, &[]);
    let tmp = Scratch::new("environment-install");
    let app = tmp.application(&source);
    let path = app.join(".env");
    assert!(!path.try_exists().unwrap());
    fs::write(
        &path,
        concat!(
            "APP_ENV=local\nAPP_NAME=\"Environment init\"\nAPP_KEY=\n",
            "DB_CONNECTION=sqlite\nDB_DATABASE=target/tmp/init.sqlite\n",
            "CACHE_STORE=array\nSESSION_DRIVER=array\nQUEUE_CONNECTION=sync\n",
            "MAIL_FROM_NAME=\"${APP_NAME}\" # preserve reference\n",
        ),
    )
    .unwrap();
    let mut installer = Command::new(binary);
    for (key, _) in env::vars_os() {
        if [
            "APP_", "DB_", "MAIL_", "CACHE_", "SESSION_", "QUEUE_", "GRPC_", "REVERB_",
        ]
        .iter()
        .any(|prefix| key.to_string_lossy().starts_with(prefix))
        {
            installer.env_remove(key);
        }
    }
    installer
        .current_dir(&app)
        .env("APP_BASE_PATH", &app)
        .args([
            "artisan",
            "install:init",
            "--extensions=grpc",
            "--without-migration",
            "--no-interaction",
        ]);
    assert!(run(&mut installer, 900).success());
    let text = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert!(text.contains("MAIL_FROM_NAME=\"${APP_NAME}\" # preserve reference\n"));
    assert!(text.contains("APP_NAME=\"Environment init\"\n"));
    assert_eq!(text.matches("APP_KEY=base64:").count(), 1);
    assert!(app.join(".env.lock").is_file());
}
