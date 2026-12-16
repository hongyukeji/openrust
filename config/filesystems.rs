use std::path::Path;

use openrust::config::{ConfigError, Environment, Value, filesystems::Filesystems};
use serde_json::json;

use super::{
    app,
    env::{get, path},
};

pub(super) fn load(
    base_path: &Path,
    env: &Environment,
    app: &app::Loaded<'_>,
) -> Result<Value, ConfigError> {
    let optional_aws = |key| {
        get(env, key, Value::Null).map(|value| {
            if value.as_str().is_some_and(str::is_empty) {
                Value::Null
            } else {
                value
            }
        })
    };
    let default_url = format!("{}/storage", app.url.trim_end_matches('/'));
    // 外部 CDN 地址不额外暴露本地路径。同源 URL 和站内路径按配置挂载。
    let public_url = env
        .get_utf8("FILESYSTEM_PUBLIC_URL")?
        .unwrap_or(&default_url);
    let public_mount = public_url
        .parse::<openrust::http::Uri>()
        .ok()
        .and_then(|uri| {
            if uri.query().is_some() || public_url.contains('#') || public_url.starts_with("//") {
                return None;
            }
            if !public_url.starts_with('/') {
                let app_url = app.url.parse::<openrust::http::Uri>().ok()?;
                let default = match uri.scheme_str()? {
                    "http" => 80,
                    "https" => 443,
                    _ => return None,
                };
                if uri.scheme() != app_url.scheme()
                    || !uri.host()?.eq_ignore_ascii_case(app_url.host()?)
                    || uri.port_u16().unwrap_or(default) != app_url.port_u16().unwrap_or(default)
                {
                    return None;
                }
            }
            Some(uri.path().trim_end_matches('/').to_owned())
        });
    let local_root = match env.get_utf8("FILESYSTEM_LOCAL_ROOT")? {
        Some(path) => base_path.join(path),
        None => env.storage_path(base_path, "app/private"),
    };
    let public_root = match env.get_utf8("FILESYSTEM_PUBLIC_ROOT")? {
        Some(path) => base_path.join(path),
        None => env.storage_path(base_path, "app/public"),
    };
    let public_path = base_path.join(app.public_path);
    let link = public_path.join("storage");
    let target = &public_root;
    let mut filesystems = Filesystems {
        default: env.get_utf8("FILESYSTEM_DISK")?.unwrap_or("local").into(),
        disks: Default::default(),
    };
    if openrust::foundation::starter::S3_ENABLED {
        filesystems.add_managed_disks(env)?;
    }
    let mut managed = filesystems.into_value()?;
    let mut section = json!({
        /*
        |--------------------------------------------------------------------------
        | 默认存储磁盘
        |--------------------------------------------------------------------------
        |
        | FILESYSTEM_DISK 决定未指定磁盘时使用哪个存储后端。
        |
        */
        "default": managed["default"].take(),

        /*
        |--------------------------------------------------------------------------
        | 本地与远程磁盘
        |--------------------------------------------------------------------------
        |
        | local 用于私有文件，public 用于公开存储文件。
        | FILESYSTEM_LOCAL_ROOT 和 FILESYSTEM_PUBLIC_ROOT 可覆盖对应存储根目录。
        | 相对路径从应用根目录解析；存储根目录未设置时使用存储目录下的默认路径。
        | s3 用于 S3 兼容对象存储。
        |
        */
        "disks": {
            "local": {
                "driver": "local",
                "root": path(&local_root)?,
                "mount": "/storage/private/local",
                "public": false,
                "throw": false,
                "report": false,
            },
            "public": {
                "driver": "local",
                "root": path(&public_root)?,
                "mount": public_mount,
                "public": true,
                "url": public_url,
                "visibility": "public",
                "throw": false,
                "report": false,
            },
        },

        /*
        |--------------------------------------------------------------------------
        | 公共存储链接
        |--------------------------------------------------------------------------
        |
        | artisan storage:link 根据此映射将公共目录下的 storage 指向 public 磁盘根目录。
        |
        */
        "links": {(path(&link)?): path(target)?},
    });
    if openrust::foundation::starter::S3_ENABLED {
        section["disks"]["s3"] = json!({
            "driver": "s3",
            "key": optional_aws("AWS_ACCESS_KEY_ID")?,
            "secret": optional_aws("AWS_SECRET_ACCESS_KEY")?,
            "token": optional_aws("AWS_SESSION_TOKEN")?,
            "region": get(env, "AWS_DEFAULT_REGION", "us-east-1")?,
            "bucket": optional_aws("AWS_BUCKET")?,
            "url": optional_aws("AWS_URL")?,
            "endpoint": optional_aws("AWS_ENDPOINT")?,
            "temporary_url": optional_aws("AWS_TEMPORARY_URL")?,
            "use_path_style_endpoint": get(env, "AWS_USE_PATH_STYLE_ENDPOINT", false)?,
            "throw": false,
            "report": false,
        });
    }
    if let (Some(disks), Some(extra)) = (
        section["disks"].as_object_mut(),
        managed["disks"].as_object_mut(),
    ) {
        disks.append(extra);
    }
    Ok(section)
}
