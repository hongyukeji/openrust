use crate::{Block, Page};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::Artisan,
};
use std::ffi::OsString;

async fn registered(name: &str) -> bool {
    let result = Artisan::call_captured(
        "help",
        &[OsString::from(name), OsString::from("--format=json")],
    )
    .await;
    let Ok((0, output)) = result else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&output.stdout)
        .is_ok_and(|entry| entry["name"] == name && entry["implemented"] == true)
}

async fn command_status(label: &str, command: &str) -> Block {
    let status = if registered(command).await {
        "已登记"
    } else {
        "不可用"
    };
    Block::Details {
        title: label.into(),
        items: vec![(command.into(), status.into())],
    }
}

#[cfg(feature = "evm-wallet-vanity")]
pub struct VanityStatus;

#[cfg(feature = "evm-wallet-vanity")]
impl Page for VanityStatus {
    const PATH: &'static str = "evm-wallet-vanity";
    const LABEL: &'static str = "EVM 地址工具";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async { Ok(vec![command_status("命令状态", "evm:wallet:vanity").await]) })
    }
}

#[cfg(feature = "tinker")]
pub struct TinkerStatus;

#[cfg(feature = "tinker")]
impl Page for TinkerStatus {
    const PATH: &'static str = "tinker-status";
    const LABEL: &'static str = "Tinker";
    const FORM: Option<crate::ToolForm> = Some(crate::ToolForm {
        fields: &[crate::Field::new("operation", "操作")
            .options(&[("inspire", "检查 Artisan 调用")])
            .writable("required|string|in:inspire")],
        handle: tinker_probe,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async { Ok(vec![command_status("命令状态", "tinker").await]) })
    }
}

#[cfg(feature = "tinker")]
fn tinker_probe(
    _: &mut Request,
    input: serde_json::Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        if input["operation"] != "inspire" {
            return Err(openrust::abort(422).into());
        }
        let mut output = openrust::console::Output::default();
        let code = openrust_tinker::call_artisan("inspire", &[], &mut output)
            .await
            .map_err(super::operations::unavailable)?;
        Ok(vec![Block::Text {
            title: "内置 Artisan 命令".into(),
            body: if code == 0 {
                "执行成功".into()
            } else {
                "执行失败".into()
            },
        }])
    })
}
