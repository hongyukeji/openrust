use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub struct Server {
    pub(super) child: Child,
    pub address: SocketAddr,
}

impl Server {
    pub fn launch(command: &mut Command) -> Self {
        Self::launch_with_output(command, Stdio::null())
    }

    pub fn launch_with_output(command: &mut Command, output: Stdio) -> Self {
        // 预先缓存过配置时，必须使用写入缓存的同一个端口。
        let port = command
            .get_envs()
            .find(|(name, _)| *name == "APP_PORT")
            .and_then(|(_, port)| port)
            .map_or(0, |value| value.to_str().unwrap().parse::<u16>().unwrap());
        let address = TcpListener::bind(("127.0.0.1", port))
            .unwrap()
            .local_addr()
            .unwrap();
        let child = command
            .env("APP_HOST", "127.0.0.1")
            .env("APP_URL", format!("http://{address}"))
            .env("APP_PORT", address.port().to_string())
            .stdout(output)
            .spawn()
            .unwrap();
        let mut server = Self { child, address };
        let deadline = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect_timeout(&server.address, Duration::from_millis(50)).is_err() {
            assert!(server.child.try_wait().unwrap().is_none(), "server exited");
            assert!(Instant::now() < deadline, "server did not listen");
            thread::sleep(Duration::from_millis(20));
        }
        server
    }

    pub fn send(
        &self,
        method: &str,
        path: &str,
        accept: &str,
        header: Option<(&str, &str)>,
    ) -> Reply {
        self.send_headers(method, path, accept, header)
    }

    pub fn send_headers<'a>(
        &self,
        method: &str,
        path: &str,
        accept: &str,
        headers: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Reply {
        self.send_body(method, path, accept, headers, "")
    }

    pub fn send_body<'a>(
        &self,
        method: &str,
        path: &str,
        accept: &str,
        headers: impl IntoIterator<Item = (&'a str, &'a str)>,
        body: &str,
    ) -> Reply {
        request(
            self.address,
            method,
            path,
            accept,
            headers,
            body,
            Duration::from_secs(5),
        )
        .unwrap()
    }
}

/// 区分请求发出后对端断开与 HTTP 错误响应。连接或写入失败仍按夹具错误处理。
pub fn request<'a>(
    address: SocketAddr,
    method: &str,
    path: &str,
    accept: &str,
    headers: impl IntoIterator<Item = (&'a str, &'a str)>,
    body: &str,
    timeout: Duration,
) -> std::io::Result<Reply> {
    request_bytes(
        address,
        method,
        path,
        accept,
        headers,
        body.as_bytes(),
        timeout,
    )
}

pub fn request_bytes<'a>(
    address: SocketAddr,
    method: &str,
    path: &str,
    accept: &str,
    headers: impl IntoIterator<Item = (&'a str, &'a str)>,
    body: &[u8],
    timeout: Duration,
) -> std::io::Result<Reply> {
    let mut stream = TcpStream::connect_timeout(&address, timeout).unwrap();
    stream.set_read_timeout(Some(timeout)).unwrap();
    stream.set_write_timeout(Some(timeout)).unwrap();
    // 连接地址始终由夹具分配。按调用方指定的虚拟主机测试域名校验，只发送一个 Host。
    let headers: Vec<_> = headers.into_iter().collect();
    let mut hosts = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("host"));
    let fallback = address.to_string();
    let host = hosts.next().map_or(fallback.as_str(), |(_, value)| *value);
    assert!(hosts.next().is_none() && !host.is_empty() && !host.contains(['\r', '\n']));
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nAccept: {accept}\r\nConnection: close\r\n",
        host
    )
    .unwrap();
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("host") {
            continue;
        }
        write!(stream, "{name}: {value}\r\n").unwrap();
    }
    if !body.is_empty() {
        write!(stream, "Content-Length: {}\r\n", body.len()).unwrap();
    }
    stream.write_all(b"\r\n")?;
    stream.write_all(body)?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    if response.is_empty() {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    Ok(Reply {
        headers: headers.into(),
        body: body.into(),
    })
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Reply {
    headers: String,
    pub body: String,
}

impl Reply {
    pub fn status(&self) -> u16 {
        self.headers
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.values(name).next()
    }
    pub fn values<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a str> {
        self.headers
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    }
}
