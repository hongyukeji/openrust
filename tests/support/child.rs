use std::{
    process::Child,
    thread,
    time::{Duration, Instant},
};
pub fn wait(child: &mut Child, seconds: u64) -> std::process::ExitStatus {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("等待子进程超时");
        }
        thread::sleep(Duration::from_millis(20));
    }
}
