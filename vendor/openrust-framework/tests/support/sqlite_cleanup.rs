use std::{io, time::Duration};

pub async fn remove(mut operation: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    // Windows 上 SQLite 后台线程关闭文件句柄后才能删除测试文件。
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        match operation() {
            Err(error)
                if cfg!(windows)
                    && error.raw_os_error() == Some(32)
                    && tokio::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            result => return result,
        }
    }
}
