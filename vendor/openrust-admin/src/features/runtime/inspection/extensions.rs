//! 从实际编译特性和宿主清单生成安装说明，不在 Web 请求中执行安装命令。
use crate::operations::unavailable;
use openrust::{
    contracts::foundation::Application as _,
    foundation::console::extension_statuses,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{App, Config, Facade},
};
use serde_json::json;
use std::{fs, io, path::Path};

fn read_manifest(path: &Path) -> io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
        Ok(meta) if !meta.is_file() || meta.len() > 1_048_576 => {
            Err(io::Error::other("安装清单必须为小于等于 1 MiB 的普通文件"))
        }
        Ok(_) => fs::read_to_string(path).map(Some),
    }
}

pub(super) fn index(_request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let app = App::get_facade_root()?;
        let path = app.base_path().join("Cargo.toml");
        let packages = app.package_manifest();
        let entries = tokio::task::spawn_blocking(move || {
            let source = read_manifest(&path).map_err(unavailable)?;
            extension_statuses(packages, source.as_deref()).map_err(unavailable)
        })
        .await
        .map_err(unavailable)??;
        let config = Config::get_facade_root()?;
        let items = entries.into_iter().map(|entry| {
            let name = entry.name;
            let package = if entry.module {
                format!("module-{name}")
            } else if name == "admin-api" {
                "openrust-admin".to_owned()
            } else {
                format!("openrust-{name}")
            };
            let found = packages.packages().iter().find(|item| item.name == package);
            // 只说明命名空间是否已加载，不读取密钥，也不把存在配置等同于服务在线。
            let key = match name {
                "admin-api" => "admin".to_owned(),
                _ => name.replace('-', "_"),
            };
            json!({
                "name": name, "module": entry.module, "selected": entry.selected,
                "compiled": entry.compiled, "requires": entry.selected.map(|_| entry.requires),
                "package": found.map(|item| item.name), "version": found.map(|item| item.version),
                "configuration": config.has(&key).then_some(key)
            })
        }).collect::<Vec<_>>();
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}
