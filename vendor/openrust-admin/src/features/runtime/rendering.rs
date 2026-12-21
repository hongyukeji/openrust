use crate::{Block, Page};
use openrust::http::{HttpError, HttpFuture, Request};
use std::marker::PhantomData;

/// 只登记部署方自己的资源入口与诊断视图。
pub trait RenderingScope: Send + Sync + 'static {
    const PATH: &'static str = "rendering-status";
    const INERTIA_ENTRY: Option<&'static str> = None;
    const JINJA_VIEW: Option<&'static str> = None;
}

pub struct RenderingStatus<S>(PhantomData<S>);

impl<S: RenderingScope> Page for RenderingStatus<S> {
    const PATH: &'static str = S::PATH;
    const LABEL: &'static str = "视图与前端资源";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            Ok(vec![
                #[cfg(feature = "inertia")]
                inertia::<S>()?,
                #[cfg(feature = "minijinja")]
                jinja::<S>(),
            ])
        })
    }
}

#[cfg(feature = "inertia")]
fn inertia<S: RenderingScope>() -> Result<Block, HttpError> {
    use openrust::{foundation::vite::ViteFacade, support::facades::Config};

    let home = Config::deserialize_or("inertia.home", false)?;
    let ssr = Config::deserialize_or("inertia.ssr", false)?;
    let assets = match ViteFacade::is_running_hot() {
        Ok(true) => "开发服务器已登记",
        Ok(false) => match S::INERTIA_ENTRY {
            Some(entry) if ViteFacade::asset(entry, None).is_ok() => "可解析构建入口",
            Some(_) => "构建入口不可用",
            None => "未登记入口",
        },
        Err(_) => "资源配置不可用",
    };
    Ok(Block::Details {
        title: "Inertia".into(),
        items: vec![
            ("默认首页".into(), enabled(home)),
            ("服务端渲染配置".into(), enabled(ssr)),
            ("Vite 资源".into(), assets.into()),
        ],
    })
}

#[cfg(feature = "inertia")]
fn enabled(value: bool) -> String {
    if value { "已启用" } else { "已停用" }.into()
}

#[cfg(feature = "minijinja")]
fn jinja<S: RenderingScope>() -> Block {
    use openrust::{support::facades::View, view::ViewData};

    let values = ViewData::new();
    let state = match S::JINJA_VIEW {
        Some(name) => match View::exists(name) {
            Ok(true) => match View::render(name, &values) {
                Ok(_) => "渲染成功",
                Err(_) => "渲染失败",
            },
            Ok(false) => "视图不存在",
            Err(_) => "视图不可用",
        },
        None => "未登记诊断视图",
    };
    Block::Details {
        title: "MiniJinja".into(),
        items: vec![("检查结果".into(), state.into())],
    }
}
