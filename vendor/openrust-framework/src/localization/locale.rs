use std::{borrow::Cow, collections::HashSet};

use icu_locale::LocaleCanonicalizer;
use icu_locale_core::Locale;

use super::{TranslationError, TranslationResult};

pub(super) fn language_tag(locale: &str) -> TranslationResult<Cow<'_, str>> {
    let tag = canonical_locale(locale)?;
    let locale: Locale = tag.parse().map_err(|_| TranslationError::InvalidLocale)?;
    Ok(Cow::Owned(locale.id.to_string()))
}

/// 规范化 Unicode BCP 47 标签；资源匹配及中文三语选择由消费者负责。
/// 不接受旧下划线形式，也不将地区标签改写为文字体系。
pub fn canonical_locale(locale: &str) -> TranslationResult<String> {
    if !locale
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(TranslationError::InvalidLocale);
    }
    let mut parsed: Locale = locale
        .parse()
        .map_err(|_| TranslationError::InvalidLocale)?;
    if !unique_subtags(locale) {
        return Err(TranslationError::InvalidLocale);
    }
    LocaleCanonicalizer::new_extended().canonicalize(&mut parsed);
    Ok(parsed.to_string())
}

// ICU 会保留第一个重复 Unicode／transform 键；入口显式拒绝，避免静默丢弃参数。
// 语法仍由 ICU 检查，这里只验证不能重复的子标签，不检查 private-use 内容。
fn unique_subtags(input: &str) -> bool {
    let input = input.to_ascii_lowercase();
    let mut extension = None;
    let mut in_keywords = false;
    let mut keys = HashSet::new();
    let mut attributes = HashSet::new();
    let mut variants = HashSet::new();
    for part in input.split('-').skip(1) {
        if part.len() == 1 {
            if part == "x" {
                break;
            }
            extension = Some(part);
            in_keywords = false;
            keys.clear();
            variants.clear();
            continue;
        }
        let key = part.len() == 2
            && (extension == Some("u")
                || (extension == Some("t") && part.as_bytes()[1].is_ascii_digit()));
        if key {
            in_keywords = true;
            if !keys.insert(part) {
                return false;
            }
        } else if extension == Some("u") && !in_keywords {
            if !attributes.insert(part) {
                return false;
            }
        } else if !in_keywords
            && matches!(extension, None | Some("t"))
            && (part.len() >= 5 || (part.len() == 4 && part.as_bytes()[0].is_ascii_digit()))
            && !variants.insert(part)
        {
            return false;
        }
    }
    true
}

pub(crate) fn supported_locale<'a>(locale: &str, supported: &'a [String]) -> Option<&'a str> {
    let locale = canonical_locale(locale).ok()?;
    let base = locale
        .split('-')
        .take_while(|part| part.len() != 1)
        .collect::<Vec<_>>();
    let language = *base.first()?;
    let script = base
        .iter()
        .skip(1)
        .find(|part| part.len() == 4 && part.bytes().all(|byte| byte.is_ascii_alphabetic()));
    // 显式文字体系优先；未知文字体系不再通过地区推断中文资源。
    let chinese = if language == "zh" {
        match script.copied() {
            Some("Hant") => Some("zh-Hant"),
            Some("Hans") => Some("zh-Hans"),
            Some(_) => return None,
            None if base.iter().any(|part| matches!(*part, "TW" | "HK" | "MO")) => Some("zh-Hant"),
            None => Some("zh-Hans"),
        }
    } else {
        None
    };
    let candidate = chinese.unwrap_or(&locale);
    supported
        .iter()
        .find(|item| item.as_str() == candidate)
        .or_else(|| supported.iter().find(|item| **item == locale))
        .or_else(|| supported.iter().find(|item| item.as_str() == language))
        .map(String::as_str)
}

/// 在框架随附的语言资源中匹配系统格式或 BCP 47 语言标签。
pub fn bundled_locale(locale: &str) -> Option<String> {
    let supported: Vec<_> = super::bundled::locales().map(str::to_owned).collect();
    let tag = locale.split(['.', '@']).next()?.replace('_', "-");
    supported_locale(&tag, &supported).map(str::to_owned)
}

/// 从系统语言偏好中选择首个有内置资源的语言，无匹配时使用调用方指定的语言。
pub fn system_locale(fallback: &str) -> String {
    sys_locale::get_locales()
        .find_map(|locale| bundled_locale(&locale))
        .unwrap_or_else(|| fallback.to_owned())
}
