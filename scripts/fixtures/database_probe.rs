//! 由夹具启动的独立进程，向生命周期测试报告本次容器，等待放行或取消。
use std::{env, fs, path::PathBuf, process, thread, time::Duration};
fn main() {
    let mut args = env::args_os().skip(1);
    let marker = PathBuf::from(args.next().unwrap());
    let key = args.next().unwrap();
    let outcome = args.next().unwrap();
    fs::write(&marker, env::var(key).unwrap()).unwrap();
    while !marker.with_extension("release").exists() {
        thread::sleep(Duration::from_millis(50));
    }
    process::exit(outcome.to_str().unwrap().parse().unwrap());
}
