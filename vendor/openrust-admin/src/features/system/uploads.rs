use openrust::http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Uploads {
    #[serde(default = "local_disk")]
    pub disk: String,
    pub directory: String,
    pub max_kib: u64,
    jpeg: bool,
    png: bool,
    webp: bool,
    pdf: bool,
}

fn local_disk() -> String {
    "local".into()
}

/// 只使用宿主登记的私有盘，配置缺失或改为公开时不回退到其他盘。
pub(crate) fn private_disk(
    name: &str,
) -> Result<std::sync::Arc<openrust::filesystem::FilesystemAdapter>, HttpError> {
    use openrust::support::facades::{Config, Storage};
    let unavailable = || openrust::abort_with(503, "私有存储不可用，请检查磁盘配置");
    if !matches!(name, "local" | "s3") {
        return Err(unavailable().into());
    }
    let config = Config::get(&format!("filesystems.disks.{name}"))?.ok_or_else(unavailable)?;
    if config["driver"] != name
        || config["public"] == true
        || config["visibility"] == "public"
        || (name == "s3"
            && config["bucket"]
                .as_str()
                .is_none_or(|s| s.trim().is_empty()))
    {
        return Err(unavailable().into());
    }
    Ok(Storage::disk(Some(name)).map_err(|_| unavailable())?)
}

impl Default for Uploads {
    fn default() -> Self {
        Self {
            disk: local_disk(),
            directory: "media".into(),
            max_kib: 5120,
            jpeg: true,
            png: true,
            webp: true,
            pdf: true,
        }
    }
}

impl Uploads {
    pub fn extensions(&self) -> Vec<&'static str> {
        let mut types = Vec::new();
        if self.jpeg {
            types.extend(["jpg", "jpeg"]);
        }
        if self.png {
            types.push("png");
        }
        if self.webp {
            types.push("webp");
        }
        if self.pdf {
            types.push("pdf");
        }
        types
    }
}

pub(crate) async fn current() -> Result<Uploads, HttpError> {
    #[cfg(feature = "settings")]
    {
        use openrust::{contracts::container::Container as _, support::facades::App};
        use openrust_settings::Settings;
        if App::get_container()?.bound::<Settings<Uploads>>() {
            return Ok(crate::settings::fresh::<Uploads>().await?.get().await);
        }
    }
    Ok(Uploads::default())
}

pub(crate) fn policy(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let policy = current().await?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                serde_json::json!({"max_kib":policy.max_kib,"extensions":policy.extensions()}),
            ),
        )
    })
}

#[cfg(feature = "settings")]
mod settings {
    use super::*;
    use crate::{Field, FieldType, SettingsPage};
    use openrust::support::Str;
    use openrust_settings::{SettingsError, SettingsGroup, SettingsResult};

    impl SettingsGroup for Uploads {
        fn group() -> &'static str {
            "ui_uploads"
        }
        fn defaults(_: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
            Ok(Self::default())
        }
        fn validate(&self) -> SettingsResult<()> {
            if !matches!(self.disk.as_str(), "local" | "s3")
                || !(1..=5120).contains(&self.max_kib)
                || self.extensions().is_empty()
                || !(1..=48).contains(&self.directory.len())
                || !self
                    .directory
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err(SettingsError::InvalidValue);
            }
            Ok(())
        }
    }

    impl SettingsPage for Uploads {
        const LABEL: &'static str = "上传与存储";
        const RESETTABLE: bool = true;
        const RUNTIME_SWITCHES: &'static [&'static str] = &["jpeg", "png", "webp", "pdf"];
        const PARAMETER_SCOPE: Option<&'static str> = Some("私有媒体库的新上传文件");
        const PREFLIGHT: bool = true;
        const FIELDS: &'static [Field] = &[
            Field::new("disk", "私有磁盘")
                .writable("required|string")
                .options(&[("local", "本地私有盘"), ("s3", "S3 兼容私有桶")]),
            Field::new("directory", "私有目录")
                .writable("required|string|max:48|regex:/^[a-zA-Z0-9_-]+$/"),
            Field::new("max_kib", "单文件上限（1–5120 KiB）")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1|max:5120"),
            Field::new("jpeg", "JPEG / JPG")
                .kind(FieldType::Boolean)
                .writable("required|boolean"),
            Field::new("png", "PNG")
                .kind(FieldType::Boolean)
                .writable("required|boolean"),
            Field::new("webp", "WebP")
                .kind(FieldType::Boolean)
                .writable("required|boolean"),
            Field::new("pdf", "PDF")
                .kind(FieldType::Boolean)
                .writable("required|boolean"),
        ];
        fn preflight(&self) -> HttpFuture<'_, Result<(), HttpError>> {
            Box::pin(async move {
                let failed =
                    || openrust::abort_with(503, "私有存储读写检查失败，请检查磁盘和目录权限");
                let disk = private_disk(&self.disk)?;
                let path = format!("admin/{}/{}.probe", self.directory, Str::random(40));
                let content = Str::random(32);
                let written = disk.put(&path, content.as_bytes()).await.unwrap_or(false);
                let matches = written
                    && disk
                        .get(&path)
                        .await
                        .is_ok_and(|bytes| bytes.as_deref() == Some(content.as_bytes()));
                if !disk.delete(&path).await.unwrap_or(false) || !matches {
                    return Err(failed().into());
                }
                Ok(())
            })
        }
    }
}
