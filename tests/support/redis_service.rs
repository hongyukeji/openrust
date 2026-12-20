//! 独占临时 Redis 8，等待宿主机映射端口可读写。
use super::service::Service;
use std::{
    thread,
    time::{Duration, Instant},
};
pub fn redis8(timeout: u64) -> Service {
    redis_image("redis:8", timeout)
}
pub fn redis_image(image: &str, timeout: u64) -> Service {
    let server = Service::start(image, &[6379], &[]);
    wait_redis8(&server, 6379, timeout);
    server
}

pub fn wait_redis8(server: &Service, internal: u16, timeout: u64) {
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let port = server.address(internal).port();
    loop {
        if let Ok(mut conn) = redis::Client::open(format!("redis://127.0.0.1:{port}"))
            .unwrap()
            .get_connection_with_timeout(Duration::from_secs(2))
        {
            conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            if redis::cmd("PING")
                .query::<String>(&mut conn)
                .is_ok_and(|s| s == "PONG")
            {
                break;
            }
        }
        assert!(Instant::now() < deadline, "Redis 未就绪");
        thread::sleep(Duration::from_millis(100));
    }
    let redis = |args: &[&str]| server.cli(&internal.to_string(), args);
    assert!(redis(&["INFO", "server"]).contains("redis_version:8."));
}
