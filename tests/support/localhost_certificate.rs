//! 独立 CA 和仅允许 localhost 的叶证书，不修改系统信任。
use acceptance::run;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
pub fn certificate(dir: &Path, name: &str, days: &str) {
    let ca = name != "localhost";
    let mut req = Command::new("openssl");
    req.current_dir(dir).stderr(Stdio::null()).args([
        "req",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-subj",
        &format!("/CN={name}"),
        "-keyout",
        &format!("{name}.key"),
        "-out",
        &format!("{name}.{}", if ca { "pem" } else { "csr" }),
    ]);
    if ca {
        req.args([
            "-x509",
            "-days",
            days,
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
        ]);
    }
    assert!(run(&mut req, 60).success());
    if !ca {
        fs::write(dir.join("server.ext"),"subjectAltName=DNS:localhost\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n").unwrap();
        assert!(
            run(
                Command::new("openssl").current_dir(dir).args([
                    "x509",
                    "-req",
                    "-in",
                    "localhost.csr",
                    "-CA",
                    "ca.pem",
                    "-CAkey",
                    "ca.key",
                    "-CAcreateserial",
                    "-days",
                    days,
                    "-extfile",
                    "server.ext",
                    "-out",
                    "localhost.pem"
                ]),
                60
            )
            .success()
        );
    }
}
