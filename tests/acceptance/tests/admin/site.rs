use std::{path::Path, process::Command};
pub const ACCOUNT: &str = "INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')";

pub fn command(binary: &Path, root: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.current_dir(root).env("APP_BASE_PATH", root).envs([
        ("APP_ENV", "testing"),
        ("ADMIN_MAILER", "smtp"),
        ("APP_KEY", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        ("APP_URL", "http://127.0.0.1"),
        ("DB_URL", ""),
        ("DATABASE_URL", ""),
        ("DB_PREFIX", ""),
        ("CACHE_STORE", "file"),
        ("QUEUE_CONNECTION", "sync"),
        ("BCRYPT_ROUNDS", "4"),
        ("SESSION_DRIVER", "file"),
        ("SESSION_SECURE_COOKIE", "false"),
    ]);

    cmd
}
