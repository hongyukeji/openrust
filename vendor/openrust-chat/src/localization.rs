use openrust::{localization::TranslationResult, support::facades::Lang};

pub(crate) const NAMESPACE: &str = "chat";

macro_rules! resources {
    ($($locale:literal),* $(,)?) => {
        &[$(
            (concat!($locale, "/messages.json"), include_str!(concat!("../lang/", $locale, "/messages.json"))),
            (concat!($locale, "/console.json"), include_str!(concat!("../lang/", $locale, "/console.json"))),
        )*]
    };
}

pub(crate) const RESOURCES: &[(&str, &str)] = resources!(
    "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr", "vi",
    "zh-Hans", "zh-Hant",
);

pub(crate) fn text(key: &str, replacements: &[(&str, &str)]) -> TranslationResult<String> {
    Lang::get(
        &format!("{NAMESPACE}::messages.{key}"),
        &replacements
            .iter()
            .map(|&(key, value)| (key.into(), value.into()))
            .collect(),
        None,
    )
}
