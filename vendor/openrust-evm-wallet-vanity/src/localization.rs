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

static DEFAULT_MESSAGES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../lang/zh-Hans/messages.json")).expect("内置语言资源格式")
});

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
    DEFAULT_MESSAGES
        .get(key)
        .map_or(key, String::as_str)
        .to_owned()
}
