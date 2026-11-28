use std::collections::BTreeMap;
use std::sync::LazyLock;
#[cfg(feature = "standalone")]
use std::sync::OnceLock;

macro_rules! resources {
    ($($locale:literal),* $(,)?) => {
        &[$((concat!($locale, "/messages.json"), include_str!(concat!("../lang/", $locale, "/messages.json")))),*]
    };
}

pub(crate) const RESOURCES: &[(&str, &str)] = resources!(
    "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr", "vi",
    "zh-Hans", "zh-Hant"
);

static CATALOGS: LazyLock<BTreeMap<&str, BTreeMap<String, String>>> = LazyLock::new(|| {
    RESOURCES
        .iter()
        .map(|(path, contents)| {
            let (locale, _) = path.split_once('/').expect("语言资源路径");
            (
                locale,
                serde_json::from_str(contents).expect("内置语言资源格式"),
            )
        })
        .collect()
});

#[cfg(feature = "standalone")]
static LOCALE: OnceLock<String> = OnceLock::new();

#[cfg(feature = "standalone")]
pub(crate) fn supports(locale: &str) -> bool {
    standalone_catalog(locale).is_some()
}

#[cfg(feature = "standalone")]
pub(crate) fn set_locale(locale: String) {
    let _ = LOCALE.set(locale);
}

#[cfg(feature = "standalone")]
fn standalone_catalog(locale: &str) -> Option<&'static BTreeMap<String, String>> {
    // 兼容终端环境变量中的地区、编码和中文别名。
    let normalized = locale
        .split(['.', '@'])
        .next()?
        .replace('_', "-")
        .to_ascii_lowercase();
    let language = normalized.split('-').next()?;
    let chinese = normalized
        .split('-')
        .skip(1)
        .find(|part| matches!(*part, "hans" | "hant" | "cn" | "sg" | "tw" | "hk" | "mo"));
    let locale = match (language, chinese) {
        ("zh", Some("hant" | "tw" | "hk" | "mo")) => "zh-Hant",
        ("zh", _) => "zh-Hans",
        (other, _) => other,
    };
    CATALOGS.get(locale)
}

pub(crate) fn text(key: &str) -> String {
    #[cfg(feature = "framework")]
    {
        let qualified = format!("evm-wallet-vanity::messages.{key}");
        if let Ok(line) = openrust::support::facades::Lang::get(&qualified, &BTreeMap::new(), None)
            && line != qualified
        {
            return line;
        }
    }
    #[cfg(feature = "standalone")]
    if let Some(line) = LOCALE
        .get()
        .and_then(|locale| standalone_catalog(locale))
        .and_then(|catalog| catalog.get(key))
    {
        return line.clone();
    }
    CATALOGS["zh-Hans"]
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}
