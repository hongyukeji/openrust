//! 直接检查交付的 JSON。运行时的语言回退和重复键覆盖可能掩盖缺失的原文。
use super::{LOCALES, root};
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::Path,
};

#[derive(Debug, PartialEq)]
enum Entry {
    Text(String),
    Group(BTreeMap<String, Entry>),
}

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Catalog;
        impl<'de> Visitor<'de> for Catalog {
            type Value = Entry;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("翻译分组或非空文本")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Entry, E> {
                if text.trim().is_empty() {
                    return Err(E::custom("空译文"));
                }
                Ok(Entry::Text(text.into()))
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Entry, M::Error> {
                let mut entries = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if entries.contains_key(&key) {
                        return Err(de::Error::custom(format!("重复键 {key}")));
                    }
                    entries.insert(key, map.next_value()?);
                }
                Ok(Entry::Group(entries))
            }
        }
        deserializer.deserialize_any(Catalog)
    }
}

fn load(name: &str) -> Entry {
    let data = fs::read(root().join(format!("{name}.json"))).unwrap();
    serde_json::from_slice(&data).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn tokens(text: &str) -> BTreeSet<&str> {
    text.split(':')
        .skip(1)
        .filter_map(|part| {
            let first = part.as_bytes().first()?;
            if !first.is_ascii_alphabetic() && *first != b'_' {
                return None;
            }
            Some(
                part.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .next()
                    .unwrap(),
            )
        })
        .collect()
}

fn compare(key: &str, original: &Entry, translation: &Entry, standard: bool) {
    match (original, translation) {
        (Entry::Text(a), Entry::Text(b)) if standard => {
            assert_eq!(
                tokens(&a.to_lowercase()),
                tokens(&b.to_lowercase()),
                "{key}"
            );
        }
        (Entry::Text(a), Entry::Text(b)) => assert_eq!(tokens(a), tokens(b), "{key}"),
        (Entry::Group(a), Entry::Group(b)) => {
            assert!(a.keys().eq(b.keys()), "翻译键不一致 {key}");
            for (child, item) in a {
                compare(&format!("{key}.{child}"), item, &b[child], standard);
            }
        }
        _ => panic!("翻译层级不一致 {key}"),
    }
}

#[test]
fn rejects_duplicate_keys_and_invalid_leaves() {
    for invalid in [r#"{"x":{"a":"x","a":"y"}}"#, r#"{"a":"  "}"#, r#"{"a":1}"#] {
        assert!(serde_json::from_str::<Entry>(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        tokens(":Name :name :_a1 :9"),
        BTreeSet::from(["Name", "name", "_a1"])
    );
}

#[test]
fn standard_groups_preserve_keys_and_case_insensitive_parameters() {
    for group in ["auth", "passwords", "pagination", "validation"] {
        let baseline = load(&format!("en/{group}"));
        for locale in LOCALES {
            let name = format!("{locale}/{group}");
            let translated = load(&name);
            compare(&name, &baseline, &translated, true);
            if group == "validation" {
                let Entry::Group(entries) = translated else {
                    panic!("{name}")
                };
                for key in ["custom", "attributes"] {
                    assert_eq!(entries[key], Entry::Group(BTreeMap::new()), "{name}.{key}");
                }
            }
        }
    }
}

#[test]
fn application_groups_sentences_and_directions_are_complete() {
    let Entry::Group(english) = load("en") else {
        panic!("en")
    };
    for &locale in LOCALES {
        for group in ["welcome", "console", "schema"] {
            let name = format!("{locale}/{group}");
            compare(&name, &load(&format!("en/{group}")), &load(&name), false);
        }
        let Entry::Group(sentences) = load(locale) else {
            panic!("{locale}")
        };
        assert!(sentences.keys().eq(english.keys()), "{locale}");
        for (key, value) in sentences {
            let Entry::Text(text) = value else {
                panic!("{locale}.{key}")
            };
            assert_eq!(tokens(&key), tokens(&text), "{locale}.{key}");
        }
        let Entry::Group(names) = load(&format!("{locale}/languages")) else {
            panic!("{locale}")
        };
        assert!(matches!(names["name"], Entry::Text(_)));
        let fallback = Entry::Text("ltr".into());
        let direction = if locale == "ar" { "rtl" } else { "ltr" };
        assert_eq!(
            *names.get("direction").unwrap_or(&fallback),
            Entry::Text(direction.into())
        );
    }
}

#[test]
fn bundled_index_lists_each_canonical_file_once() {
    fn collect(dir: &Path, names: &mut BTreeSet<String>) {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                collect(&path, names);
            } else if path.extension().is_some_and(|ext| ext == "json")
                && path.file_name().unwrap() != "standard-resources.source.json"
            {
                names.insert(
                    path.strip_prefix(root())
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut expected = BTreeSet::new();
    collect(&root(), &mut expected);
    let source = fs::read_to_string(root().parent().unwrap().join("bundled.rs")).unwrap();
    let mut actual = BTreeSet::new();
    for part in source.split("include_str!(\"lang/").skip(1) {
        let (name, _) = part.split_once("\")").unwrap();
        assert!(actual.insert(name.to_owned()), "重复资源 {name}");
    }
    assert_eq!(actual, expected);
}

#[test]
fn license_and_source_are_pinned() {
    let notice = fs::read_to_string(root().parent().unwrap().join("stubs/NOTICE")).unwrap();
    assert!(notice.contains("Permission is hereby granted, free of charge"));
    let metadata: serde_json::Value = serde_json::from_slice(
        &fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(".agents/project/audits/03-07/localization-18-source.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let source = &metadata["standard_source"];
    assert_eq!(source["commit"], "3fc62be68ac6d462f6a679944526fbddf5fced09");
    let locales: BTreeSet<_> = source["locales"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(locales, LOCALES.iter().copied().collect());
}
