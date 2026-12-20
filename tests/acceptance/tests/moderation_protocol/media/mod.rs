//! 真实 S3 版本管理、签名下载和 multipart 图片上传。核对供应商实际收到的原始字节。
use super::*;
use crate::objects::Bucket;
use serde::Deserialize;

const ORIGIN: &str = "https://moderation-media.fixture.invalid";
const KEY: &str = "/versions/image.png";
const ANIMATION: &[u8] = include_bytes!("../../../../moderation/fixtures/frames.gif");
const UNKNOWN: &str = "00000000-0000-0000-0000-000000000000";

#[derive(Deserialize)]
struct Versions {
    #[serde(rename = "Version")]
    items: Vec<Version>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Version {
    key: String,
    version_id: String,
    is_latest: bool,
}

struct Media<'a> {
    bucket: &'a Bucket,
    ca: Option<&'a std::path::Path>,
    verified: std::cell::Cell<bool>,
    key: &'static str,
    versions: [String; 2],
    files: [&'a [u8]; 2],
}
impl<'a> Media<'a> {
    fn new(
        bucket: &'a Bucket,
        ca: Option<&'a std::path::Path>,
        key: &'static str,
        files: [&'a [u8]; 2],
    ) -> Self {
        bucket.put("?versioning=",br#"<VersioningConfiguration xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Status>Enabled</Status></VersioningConfiguration>"#);
        for bytes in files {
            bucket.put(key, bytes);
        }
        let xml = bucket.request(
            &format!("?versions=&prefix={}", key[1..].replace('/', "%2F")),
            None,
            true,
            200,
        );
        let result: Versions = quick_xml::de::from_reader(&xml[..]).unwrap();
        let versions = [false, true].map(|latest| {
            let mut matches = result
                .items
                .iter()
                .filter(|v| v.key == key[1..] && v.is_latest == latest);
            let id = matches.next().unwrap().version_id.clone();
            assert!(matches.next().is_none() && !id.is_empty() && id != "null");
            id
        });
        assert_ne!(versions[0], versions[1]);
        bucket.request(key, None, false, 403);
        Self {
            bucket,
            key,
            versions,
            files,
            ca,
            verified: std::cell::Cell::new(false),
        }
    }
    fn check_download(&self, url: &str, version: &str) {
        let suffix = url.strip_prefix(ORIGIN).unwrap();
        let (path, query) = suffix.split_once('?').unwrap();
        assert_eq!(path, format!("/{}{}", self.bucket.name, self.key));
        let fields = form(query.as_bytes());
        assert_eq!(fields["versionId"], version);
        assert_eq!(fields["X-Amz-Algorithm"], "AWS4-HMAC-SHA256");
        assert!(!fields["X-Amz-Signature"].is_empty());
        assert!((1..=300).contains(&fields["X-Amz-Expires"].parse::<u32>().unwrap()));
        let status = if version == UNKNOWN { 404 } else { 200 };
        let data = if let Some(ca) = self.ca {
            tls::download(self, url, &fields, ca, status)
        } else {
            self.bucket
                .request(&format!("{}?{query}", self.key), None, false, status)
        };
        if status == 200 {
            let index = self.versions.iter().position(|v| v == version).unwrap();
            assert_eq!(data, self.files[index]);
        }
    }
}

fn multipart(req: &Request, expected: &[u8], filename: bool) -> Form {
    let boundary = multer::parse_boundary(&req.headers["content-type"]).unwrap();
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let source =
                futures_util::stream::once(async { Ok::<_, std::io::Error>(req.body.clone()) });
            let mut multipart = multer::Multipart::new(source, boundary);
            let mut fields = Form::new();
            let mut found = false;
            while let Some(field) = multipart.next_field().await.unwrap() {
                let name = field.name().unwrap().to_owned();
                if name == "media" {
                    assert!(!found);
                    if filename {
                        assert_eq!(field.file_name(), Some("image"));
                    }
                    assert_eq!(&field.bytes().await.unwrap()[..], expected);
                    found = true;
                } else {
                    assert!(
                        fields
                            .insert(
                                name,
                                String::from_utf8(field.bytes().await.unwrap().to_vec()).unwrap()
                            )
                            .is_none()
                    );
                }
            }
            assert!(found);
            fields
        })
}
struct ImageDriver {
    name: &'static str,
    uri: &'static str,
    secrets: Vec<(&'static str, &'static str)>,
    private: &'static str,
    files: [&'static [u8]; 2],
    reply: fn(&str) -> Reply,
}
impl ImageDriver {
    fn verify(&self, images: &Media<'_>, req: &Request, version: Option<&str>, body: &[u8]) {
        assert_eq!(req.method, "POST");
        assert_eq!(req.uri, self.uri);
        if self.name == "aliyun-image" {
            let params = crate::aliyun::verify(req, "ImageModeration", "baselineCheck", false);
            assert_eq!(params.as_object().unwrap().len(), 1);
            images.check_download(params["imageUrl"].as_str().unwrap(), version.unwrap());
            return;
        }
        if self.name == "tencent-image" {
            if let Some(url) = crate::tencent::image(req, body, version.is_some()) {
                images.check_download(&url, version.unwrap());
            }
            return;
        }
        let mut fields = if version.is_some() {
            assert_eq!(
                req.headers["content-type"],
                "application/x-www-form-urlencoded"
            );
            form(&req.body)
        } else {
            multipart(req, body, self.name != "hive-ocr")
        };
        if let Some(version) = version {
            images.check_download(&fields.remove("url").unwrap(), version);
        }
        if self.name == "sightengine-image" {
            assert_eq!(
                fields,
                Form::from([
                    ("api_user".into(), "local-image-user".into()),
                    ("api_secret".into(), self.secrets[0].1.into()),
                    (
                        "models".into(),
                        "violence,nudity-2.1,text-content-2.0".into()
                    ),
                    ("text_categories".into(), "email,insult".into())
                ])
            );
            return;
        }
        assert!(fields.is_empty());
        assert_eq!(
            req.headers["authorization"],
            format!("Token {}", self.secrets[0].1)
        );
    }
    fn exercise(&self, first: &Value, calls: usize, test: impl FnOnce(&mut ImageSession<'_>)) {
        tls::storage(self.name, |bucket, ca| {
            let images = Media::new(bucket, ca, KEY, self.files);
            let root = Scratch::new(self.name);
            let dir = root.path();
            let supplier = Fixture::new();
            let addr = TcpListener::bind(("127.0.0.1", 0))
                .unwrap()
                .local_addr()
                .unwrap();
            let configure = || {
                let mut c = base_command(dir, addr);
                bucket.configure(&mut c);
                if self.name == "sightengine-image" {
                    c.env("FIXTURE_SIGHTENGINE_USER", "local-image-user");
                }
                c.env("AWS_TEMPORARY_URL", ORIGIN)
                    .env("MODERATION_FIXTURE_IMAGE_ORIGIN", ORIGIN)
                    .env(
                        format!(
                            "MODERATION_FIXTURE_{}",
                            self.name
                                .replace("aliyun-image", "aliyun")
                                .replace('-', "_")
                                .to_ascii_uppercase()
                        ),
                        supplier.url(),
                    )
                    .envs(self.secrets.iter().copied());
                c
            };
            let command = format!("drivers:moderation-{}", self.name);
            let args = if matches!(self.name, "tencent-image" | "aliyun-image") {
                vec![
                    command.strip_suffix("-image").unwrap(),
                    "--image",
                    images.versions[0].as_str(),
                ]
            } else {
                vec![command.as_str(), images.versions[0].as_str()]
            };
            let (output, requests) = supplier.exchange(&[(self.reply)("")], || {
                artisan(dir, &mut configure(), &args, true, self.private, 25)
            });
            self.verify(&images, &requests[0], Some(&images.versions[0]), &[]);
            assert_eq!(serde_json::from_str::<Value>(&output).unwrap(), *first);
            supplier.exchange(&[], || {
                let mut invalid = configure();
                if self.name == "hive-ocr" {
                    invalid.env(self.secrets[0].0, "");
                } else {
                    invalid.env("AWS_TEMPORARY_URL", "https://mismatch.fixture.invalid");
                }
                artisan(dir, &mut invalid, &args, false, self.private, 25);
                for op in ["config:cache", "route:cache"] {
                    artisan(dir, &mut configure(), &[op], true, self.private, 25);
                }
            });
            let config = fs::read_to_string(dir.join("config.json")).unwrap();
            for &(key, value) in &self.secrets {
                assert!(config.contains(key) && !config.contains(value));
            }
            let log = dir.join("http.log");
            let output = fs::File::create_new(&log).unwrap();
            let mut cached = configure();
            if self.name == "aliyun-image" {
                cached.env(
                    "AWS_TEMPORARY_URL",
                    "https://ignored-after-cache.fixture.invalid",
                );
            }
            if self.name == "sightengine-image" {
                cached.env("MODERATION_FIXTURE_SIGHTENGINE_IMAGE", "http://127.0.0.1:1");
            }
            let app = http::Server::launch_with_output(
                cached.stderr(output.try_clone().unwrap()),
                output.into(),
            );
            let mut session = ImageSession {
                app,
                driver: self,
                images,
                supplier: &supplier,
                calls: 1,
            };
            test(&mut session);
            assert_eq!(session.calls, calls);
            assert_eq!(session.images.verified.get(), ca.is_some());
            drop(session);
            let trace = fs::read_to_string(log).unwrap();
            for value in [self.private, "X-Amz-Signature"]
                .into_iter()
                .chain(self.secrets.iter().map(|v| v.1))
            {
                assert!(!trace.contains(value));
            }
        })
    }
}
struct ImageSession<'a> {
    app: http::Server,
    images: Media<'a>,
    driver: &'a ImageDriver,
    supplier: &'a Fixture,
    calls: usize,
}
impl ImageSession<'_> {
    fn missing(&mut self) {
        assert_eq!(
            self.post("unknown", Some(UNKNOWN), &[], 400),
            json!({"error":"Rejected"})
        );
    }
    fn invalid(&self) {
        for (version, disk) in [(self.images.versions[0].as_str(), "local"), ("null", "s3")] {
            let (out, _) = self.supplier.exchange(&[], || {
                self.app.send_headers(
                    "POST",
                    &format!("/api/drivers/moderation/{}", self.driver.name),
                    "application/json",
                    [("X-Fixture-Version", version), ("X-Fixture-Disk", disk)],
                )
            });
            assert_eq!(out.status(), 400);
            assert!(!out.body.contains(self.driver.private));
            assert!(
                serde_json::from_str::<Value>(&out.body).unwrap()["error"]
                    .as_str()
                    .unwrap()
                    .starts_with("InvalidInput")
            );
        }
    }
    fn version(&mut self, index: usize) -> Value {
        let version = self.images.versions[index].clone();
        self.post("", Some(&version), &[], 200)
    }
    fn inline(&mut self, mode: &str, body: &[u8], status: u16) -> Value {
        self.post(mode, None, body, status)
    }
    fn post(&mut self, mode: &str, version: Option<&str>, body: &[u8], status: u16) -> Value {
        let mut headers = Vec::new();
        if let Some(value) = version {
            headers.push(("X-Fixture-Version", value));
            if self.driver.name != "hive-ocr" {
                headers.push(("X-Fixture-Disk", "s3"));
            }
        }
        let (response, requests) = self.supplier.exchange(&[(self.driver.reply)(mode)], || {
            http::request_bytes(
                self.app.address,
                "POST",
                &format!("/api/drivers/moderation/{}", self.driver.name),
                "application/json",
                headers,
                body,
                Duration::from_secs(10),
            )
            .unwrap()
        });
        self.driver
            .verify(&self.images, &requests[0], version, body);
        self.calls += 1;
        assert!(!response.body.contains(self.driver.private));
        assert_eq!(response.status(), status, "{}", response.body);
        serde_json::from_str(&response.body).unwrap()
    }
}
mod aliyun;
mod hive;
mod ims;
mod ocr;
mod sightengine;
mod tls;

mod video;
