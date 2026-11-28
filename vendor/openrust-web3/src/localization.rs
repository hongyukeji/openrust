use std::collections::BTreeMap;
use std::sync::LazyLock;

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

pub(crate) fn text(key: &str) -> String {
    #[cfg(feature = "framework")]
    {
        let qualified = format!("web3::messages.{key}");
        if let Ok(line) = openrust::support::facades::Lang::get(&qualified, &BTreeMap::new(), None)
            && line != qualified
        {
            return line;
        }
    }
    CATALOGS["zh-Hans"]
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}
