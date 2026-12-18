use openrust::http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Uploads {
    pub directory: String,
    pub max_kib: u64,
    jpeg: bool,
    png: bool,
    webp: bool,
    pdf: bool,
}

impl Default for Uploads {
    fn default() -> Self {
        Self {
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

pub(super) async fn current() -> Result<Uploads, HttpError> {
    #[cfg(feature = "settings")]
    {
        use openrust::{contracts::container::Container as _, support::facades::App};
        use openrust_settings::Settings;
        if App::get_container()?.bound::<Settings<Uploads>>() {
            return Ok(App::make::<Settings<Uploads>>().await?.get().await);
        }
    }
    Ok(Uploads::default())
}

pub(super) fn policy(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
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
    use openrust::support::{Str, facades::Storage};
    use openrust_admin::{Field, FieldType, SettingsPage};
    use openrust_settings::{SettingsError, SettingsGroup, SettingsResult};

    impl SettingsGroup for Uploads {
        fn group() -> &'static str {
            "ui_uploads"
        }
        fn defaults(_: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
            Ok(Self::default())
        }
        fn validate(&self) -> SettingsResult<()> {
            if !(1..=5120).contains(&self.max_kib)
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
        const PARAMETER_SCOPE: Option<&'static str> = Some("私有媒体库的新上传文件");
        const PREFLIGHT: bool = true;
        const FIELDS: &'static [Field] = &[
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
                let disk = Storage::disk(Some("local")).map_err(|_| failed())?;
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
