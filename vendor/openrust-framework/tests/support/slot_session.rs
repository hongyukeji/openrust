use std::sync::Arc;

use openrust::{
    config::Repository,
    database::{Connection, DatabaseManager},
};
use serde_json::json;

// 槽位占用检查需要独立的物理会话，不能复用被测应用的连接池。
pub async fn session(url: &str, database: Option<&str>) -> Connection {
    let mut url = url::Url::parse(url).unwrap();
    if let Some(database) = database {
        url.set_path(database);
    }
    let config = Repository::new(
        [(
            "database".into(),
            json!({"default":"observer","connections":{"observer":{
                "url":url.as_str(),"max_connections":1,"idle_timeout":null,"max_lifetime":null
            }}}),
        )]
        .into(),
    );
    let db = DatabaseManager::new(Arc::new(config), ".")
        .connection(None)
        .unwrap();
    assert!(db.uses_native_driver());
    let probe = if db.get_driver_name() == "pgsql" {
        "SELECT current_database()"
    } else {
        "SELECT DATABASE()"
    };
    let actual = db.query(probe).scalar::<String>().await.unwrap().unwrap();
    if let Some(database) = database {
        assert_eq!(actual, database);
    }
    db
}
