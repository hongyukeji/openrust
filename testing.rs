use std::path::PathBuf;

use openrust::{Application, foundation::configuration::ApplicationBuilder};

/// 以应用骨架的默认测试配置创建新应用。
pub fn create() -> Application {
    configure().create().expect("无法创建测试应用")
}

/// 共享应用的装配流程，并隔离测试所用的服务和数据库。
pub fn configure() -> ApplicationBuilder {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    crate::bootstrap::app::configure(root.clone())
        .for_testing(root)
        .with_envs([
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "null"),
            ("CACHE_STORE", "array"),
            ("DB_CONNECTION", "sqlite"),
            ("DB_DATABASE", ":memory:"),
            ("DB_URL", "null"),
            ("MAIL_MAILER", "log"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "array"),
            ("SMS_DRIVER", "log"),
        ])
        .refresh_database()
}
