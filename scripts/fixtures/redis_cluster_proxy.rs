//! 只在上游确认指定 INCR 后丢一次应答，覆盖跨 TCP 分段的请求和确认。
use std::{
    env, fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
const ACK: &[u8] = b":1\r\n";
const COMMAND: &[u8] = b"*2\r\n$4\r\nINCR\r\n$24\r\nfixture:{two}:lost-reply\r\n";

fn requests(mut client: &TcpStream, mut server: &TcpStream, armed: &AtomicBool) -> io::Result<()> {
    let mut buf = vec![0; 65536 + COMMAND.len()];
    let mut tail = 0;
    loop {
        let n = client.read(&mut buf[tail..])?;
        if n == 0 {
            return Ok(());
        }
        let end = tail + n;
        if buf[..end].windows(COMMAND.len()).any(|w| w == COMMAND) {
            armed.store(true, Ordering::Release);
        }
        server.write_all(&buf[tail..end])?;
        tail = end.min(COMMAND.len() - 1);
        buf.copy_within(end - tail..end, 0);
    }
}
fn replies(
    mut client: &TcpStream,
    mut server: &TcpStream,
    armed: &AtomicBool,
    dropped: &AtomicBool,
    dir: &Path,
) -> io::Result<()> {
    let mut buf = vec![0; 65536];
    loop {
        let mut n = server.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        if armed.load(Ordering::Acquire) && !dropped.load(Ordering::Acquire) {
            if n < ACK.len() && ACK.starts_with(&buf[..n]) {
                server.read_exact(&mut buf[n..ACK.len()])?;
                n = ACK.len();
            }
            if buf[..n].starts_with(ACK) && !dropped.swap(true, Ordering::AcqRel) {
                fs::File::create_new(dir.join("acknowledgment-dropped"))?;
                return Ok(());
            }
        }
        client.write_all(&buf[..n])?;
    }
}
fn relay(client: TcpStream, upstream: u16, dropped: &AtomicBool, dir: &Path) -> io::Result<()> {
    let server = TcpStream::connect((Ipv4Addr::LOCALHOST, upstream))?;
    let armed = AtomicBool::new(false);
    let close = || {
        let _ = server.shutdown(Shutdown::Both);
        let _ = client.shutdown(Shutdown::Both);
    };
    thread::scope(|scope| {
        scope.spawn(|| {
            let _ = requests(&client, &server, &armed);
            close();
        });
        let result = replies(&client, &server, &armed, dropped, dir);
        close();
        result
    })
}

fn ports() -> io::Result<()> {
    let mut sockets = Vec::new();
    for _ in 0..200 {
        let mut bytes = [0; 2];
        getrandom::fill(&mut bytes).map_err(|_| io::Error::other("端口选择失败"))?;
        let port = 18000 + u16::from_le_bytes(bytes) % 9000;
        if let Ok(sock) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            sockets.push(sock);
            if sockets.len() == 10 {
                let ports = sockets
                    .iter()
                    .map(|s| s.local_addr().map(|a| a.port().to_string()))
                    .collect::<io::Result<Vec<_>>>()?;
                println!("{}", ports.join(" "));
                return Ok(());
            }
        }
    }
    Err(io::Error::other("缺少十个可用回环端口"))
}
fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let first = args.next().unwrap();
    if first == "--ports" {
        return ports();
    }
    let listener = TcpListener::bind((
        Ipv4Addr::LOCALHOST,
        first.to_str().unwrap().parse::<u16>().unwrap(),
    ))?;
    let upstream = args
        .next()
        .unwrap()
        .to_str()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let directory = PathBuf::from(args.next().unwrap()).canonicalize()?;
    assert!(
        directory.starts_with(env::temp_dir().canonicalize()?)
            && directory
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("redis-cluster.")
    );
    fs::File::create_new(directory.join("ready"))?;
    let dropped = Arc::new(AtomicBool::new(false));
    for stream in listener.incoming() {
        let client = stream?;
        let dropped = Arc::clone(&dropped);
        let dir = directory.clone();
        thread::spawn(move || {
            let _ = relay(client, upstream, &dropped, &dir);
        });
    }
    Ok(())
}

#[test]
fn segmented_command_drops_only_the_first_ack() {
    use std::time::Duration;
    let root = acceptance::Scratch::new("cluster-relay");
    let socket = || TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let backend = socket();
    let proxy = socket();
    let dropped = AtomicBool::new(false);
    let port = backend.local_addr().unwrap().port();
    for first in [true, false] {
        thread::scope(|scope| {
            let mut client = TcpStream::connect(proxy.local_addr().unwrap()).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let (remote, _) = proxy.accept().unwrap();
            let work = scope.spawn(|| relay(remote, port, &dropped, root.path()));
            let (mut server, _) = backend.accept().unwrap();
            server
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            for part in COMMAND.chunks(5) {
                client.write_all(part).unwrap();
                let mut received = vec![0; part.len()];
                server.read_exact(&mut received).unwrap();
                assert_eq!(part, received);
            }
            server.write_all(&ACK[..2]).unwrap();
            thread::sleep(Duration::from_millis(20));
            server.write_all(&ACK[2..]).unwrap();
            let mut received = [0; 4];
            if first {
                assert_eq!(client.read(&mut received).unwrap(), 0);
            } else {
                client.read_exact(&mut received).unwrap();
                assert_eq!(received, ACK);
            }
            drop(client);
            drop(server);
            work.join().unwrap().unwrap();
            assert!(root.path().join("acknowledgment-dropped").is_file());
        });
    }
}
