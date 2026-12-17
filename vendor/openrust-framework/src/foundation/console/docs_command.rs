use crate::{
    console::{
        Application as Artisan, ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture,
        Input, Output,
    },
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    localization::Localizer,
};
use clap::Arg;

struct DocsCommand(CommandDefinition);

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let syntax = clap::Command::new("docs")
        .about("显示 OpenRust 开发文档链接")
        .arg(Arg::new("page").help("章节名或路径，例如 the-basics/routing"))
        .arg(Arg::new("section").help("章节内的标题锚点"))
        .arg(
            Arg::new("lang")
                .long("lang")
                .value_parser(["en", "zh-Hans", "zh-Hant"])
                .help("文档语言"),
        );
    artisan.add_command(Box::new(DocsCommand(CommandDefinition::new(syntax))))
}

impl ArtisanCommand for DocsCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let args = input.matches();
            let locale = app
                .container()
                .get::<Localizer>("lang")
                .map_err(|error| ConsoleError::new(error.to_string()))?
                .get_locale();
            let language = match args.get_one::<String>("lang").unwrap_or(&locale).as_str() {
                "zh-Hans" | "zh_CN" | "zh-CN" => "zh-Hans",
                "zh-Hant" | "zh_TW" | "zh-TW" => "zh-Hant",
                _ => "en",
            };
            let mut page = "README".to_owned();
            if let Some(topic) = args.get_one::<String>("page") {
                let topic = topic.strip_suffix(".md").unwrap_or(topic);
                let index = app
                    .base_path()
                    .join("docs")
                    .join(language)
                    .join("README.md");
                let navigation = match tokio::fs::read_to_string(index).await {
                    Ok(text) => Some(text),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => return Err(ConsoleError::new(error.to_string())),
                };
                page = resolve(topic, navigation.as_deref())?;
            }
            let mut url = url::Url::parse(&format!(
                "https://github.com/hongyukeji/openrust/blob/main/docs/{language}/{page}.md"
            ))
            .map_err(|error| ConsoleError::new(error.to_string()))?;
            if let Some(section) = args.get_one::<String>("section") {
                let anchor = section
                    .trim_start_matches('#')
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-")
                    .to_lowercase();
                url.set_fragment(Some(&anchor));
            }
            output.stdout.push_str(url.as_str());
            output.stdout.push('\n');
            Ok(0)
        })
    }
}

fn resolve(topic: &str, navigation: Option<&str>) -> Result<String, ConsoleError> {
    let valid = |path: &str| {
        path.split('/').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
    };
    if !valid(topic) {
        return Err(ConsoleError::new("文档路径无效"));
    }
    if matches!(topic, "README" | "index") {
        return Ok(topic.to_owned());
    }
    let Some(navigation) = navigation else {
        if topic.contains('/') {
            return Ok(topic.to_owned());
        }
        return Err(ConsoleError::new(
            "本地缺少文档目录，请使用完整章节路径，例如 the-basics/routing",
        ));
    };
    let mut pages: Vec<_> = navigation
        .lines()
        .filter_map(|line| line.split_once("](")?.1.strip_suffix(".md)"))
        .filter(|path| valid(path) && (*path == topic || path.rsplit('/').next() == Some(topic)))
        .collect();
    pages.sort_unstable();
    pages.dedup();
    match pages.as_slice() {
        [page] => Ok((*page).to_owned()),
        [] => Err(ConsoleError::new(format!("找不到文档章节 {topic}"))),
        _ => Err(ConsoleError::new(format!(
            "请指定完整章节路径 {}",
            pages.join("、")
        ))),
    }
}
