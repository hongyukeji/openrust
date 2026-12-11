//! Rust 原生字符串辅助接口。

use std::ops::{Bound, RangeBounds};

use crate::support::{PasswordOptions, Str as SupportStr};
pub use ulid::Ulid;
pub use uuid::Uuid;

pub fn random(length: usize) -> String {
    SupportStr::random(length)
}

pub fn password(length: usize) -> String {
    SupportStr::password(length, PasswordOptions::default()).expect("默认密码字符池不能为空")
}

pub fn uuid() -> Uuid {
    SupportStr::uuid().expect("无法生成随机 UUID")
}

pub fn uuid7() -> Uuid {
    SupportStr::uuid7()
}

pub fn ulid() -> Ulid {
    SupportStr::ulid()
}

/// 字符串转换、编辑、截断和填充方法，长度和位置按 Unicode 标量计数。
pub trait Str: sealed::Sealed {
    fn snake(&self) -> String;
    fn kebab(&self) -> String;
    fn studly(&self) -> String;
    fn camel(&self) -> String;
    fn slug(&self) -> String;
    fn slug_with(&self, separator: &str) -> String;
    fn title(&self) -> String;
    fn headline(&self) -> String;
    fn upper_first(&self) -> String;
    fn lower_first(&self) -> String;
    fn split_upper(&self) -> Vec<&str>;
    fn plural(&self) -> String;
    fn singular(&self) -> String;
    fn ascii(&self) -> String;
    fn after(&self, search: &str) -> &str;
    fn after_last(&self, search: &str) -> &str;
    fn before(&self, search: &str) -> &str;
    fn before_last(&self, search: &str) -> &str;
    fn between(&self, from: &str, to: &str) -> &str;
    fn between_first(&self, from: &str, to: &str) -> &str;
    fn chop_start(&self, prefix: &str) -> &str;
    fn chop_end(&self, suffix: &str) -> &str;
    fn take(&self, count: usize) -> &str;
    fn start(&self, prefix: &str) -> String;
    fn finish(&self, cap: &str) -> String;
    fn replace_last(&self, search: &str, replace: &str) -> String;
    fn replace_start(&self, search: &str, replace: &str) -> String;
    fn replace_end(&self, search: &str, replace: &str) -> String;
    fn swap(&self, replacements: &[(&str, &str)]) -> String;
    fn resembles(&self, pattern: &str) -> bool;
    fn limit(&self, limit: usize) -> String;
    fn limit_with(&self, limit: usize, end: &str) -> String;
    fn words(&self, words: usize) -> String;
    fn words_with(&self, words: usize, end: &str) -> String;
    fn word_count(&self) -> usize;
    fn excerpt(&self, phrase: &str, radius: usize) -> Option<String>;
    fn word_wrap(&self, width: usize) -> String;
    fn squish(&self) -> String;
    fn deduplicate(&self, character: char) -> String;
    fn mask(&self, character: char, range: impl RangeBounds<usize>) -> String;
    fn pad_start(&self, width: usize, pad: char) -> String;
    fn pad_end(&self, width: usize, pad: char) -> String;
    fn pad_both(&self, width: usize, pad: char) -> String;
    fn digits(&self) -> String;
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for str {}
}

impl Str for str {
    fn snake(&self) -> String {
        delimited(self, '_')
    }
    fn kebab(&self) -> String {
        delimited(self, '-')
    }
    fn studly(&self) -> String {
        SupportStr::studly(self, false)
    }
    fn camel(&self) -> String {
        SupportStr::camel(self)
    }
    fn slug(&self) -> String {
        self.slug_with("-")
    }
    fn slug_with(&self, separator: &str) -> String {
        let opposite = if separator == "-" { '_' } else { '-' };
        let value = self
            .replace('@', &format!("{separator}at{separator}"))
            .to_lowercase();
        let mut output = String::new();
        let mut separating = false;
        for character in value.chars() {
            if character.is_alphanumeric() {
                if separating && !output.is_empty() {
                    output.push_str(separator);
                }
                output.push(character);
                separating = false;
            } else if character == opposite
                || character.is_whitespace()
                || separator.contains(character)
            {
                separating = true;
            }
        }
        output
    }
    fn title(&self) -> String {
        let mut output = String::new();
        let mut starts_word = true;
        for character in self.chars() {
            if starts_word {
                output.extend(character.to_uppercase());
            } else {
                output.extend(character.to_lowercase());
            }
            starts_word = !character.is_alphanumeric() && !matches!(character, '\'' | '’');
        }
        output
    }
    fn headline(&self) -> String {
        let mut parts: Vec<_> = self.split_whitespace().collect();
        if parts.len() == 1 {
            parts = parts[0].split_upper();
        }
        parts
            .into_iter()
            .map(Str::title)
            .flat_map(|part| {
                part.split(['-', '_'])
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn upper_first(&self) -> String {
        let mut characters = self.chars();
        characters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(characters).collect()
        })
    }
    fn lower_first(&self) -> String {
        SupportStr::lcfirst(self)
    }
    fn split_upper(&self) -> Vec<&str> {
        let mut pieces = Vec::new();
        let mut start = 0;
        for (index, character) in self.char_indices() {
            if character.is_uppercase() && index > start {
                pieces.push(&self[start..index]);
                start = index;
            }
        }
        if start < self.len() {
            pieces.push(&self[start..]);
        }
        pieces
    }
    fn plural(&self) -> String {
        inflect(self, 2)
    }
    fn singular(&self) -> String {
        inflect(self, 1)
    }
    fn ascii(&self) -> String {
        deunicode::deunicode(self)
    }
    fn after(&self, search: &str) -> &str {
        SupportStr::after(self, search)
    }
    fn after_last(&self, search: &str) -> &str {
        SupportStr::after_last(self, search)
    }
    fn before(&self, search: &str) -> &str {
        SupportStr::before(self, search)
    }
    fn before_last(&self, search: &str) -> &str {
        SupportStr::before_last(self, search)
    }
    fn between(&self, from: &str, to: &str) -> &str {
        SupportStr::between(self, from, to)
    }
    fn between_first(&self, from: &str, to: &str) -> &str {
        SupportStr::between_first(self, from, to)
    }
    fn chop_start(&self, prefix: &str) -> &str {
        self.strip_prefix(prefix).unwrap_or(self)
    }
    fn chop_end(&self, suffix: &str) -> &str {
        self.strip_suffix(suffix).unwrap_or(self)
    }
    fn take(&self, count: usize) -> &str {
        self.char_indices()
            .nth(count)
            .map_or(self, |(index, _)| &self[..index])
    }
    fn start(&self, prefix: &str) -> String {
        SupportStr::start(self, prefix)
    }
    fn finish(&self, cap: &str) -> String {
        SupportStr::finish(self, cap)
    }
    fn replace_last(&self, search: &str, replace: &str) -> String {
        SupportStr::replace_last(search, replace, self)
    }
    fn replace_start(&self, search: &str, replace: &str) -> String {
        SupportStr::replace_start(search, replace, self)
    }
    fn replace_end(&self, search: &str, replace: &str) -> String {
        SupportStr::replace_end(search, replace, self)
    }
    fn swap(&self, replacements: &[(&str, &str)]) -> String {
        SupportStr::swap(self, replacements)
    }
    fn resembles(&self, pattern: &str) -> bool {
        let (pattern, value) = (pattern.as_bytes(), self.as_bytes());
        let (mut pattern_index, mut value_index) = (0, 0);
        let mut wildcard = None;
        while value_index < value.len() {
            if pattern.get(pattern_index) == Some(&b'*') {
                wildcard = Some((pattern_index, value_index));
                pattern_index += 1;
            } else if pattern.get(pattern_index) == value.get(value_index) {
                pattern_index += 1;
                value_index += 1;
            } else if let Some((previous_pattern, previous_value)) = wildcard {
                pattern_index = previous_pattern + 1;
                value_index = previous_value + 1;
                wildcard = Some((previous_pattern, value_index));
            } else {
                return false;
            }
        }
        pattern[pattern_index..].iter().all(|byte| *byte == b'*')
    }
    fn limit(&self, limit: usize) -> String {
        self.limit_with(limit, "...")
    }
    fn limit_with(&self, limit: usize, end: &str) -> String {
        self.char_indices().nth(limit).map_or_else(
            || self.to_owned(),
            |(index, _)| format!("{}{end}", self[..index].trim_end()),
        )
    }
    fn words(&self, words: usize) -> String {
        self.words_with(words, "...")
    }
    fn words_with(&self, words: usize, end: &str) -> String {
        SupportStr::words(self, words, end)
    }
    fn word_count(&self) -> usize {
        self.split_whitespace().count()
    }
    fn excerpt(&self, phrase: &str, radius: usize) -> Option<String> {
        excerpt(self, phrase, radius)
    }
    fn word_wrap(&self, width: usize) -> String {
        self.split('\n')
            .map(|line| {
                let mut wrapped = String::new();
                let mut length = 0;
                for (index, word) in line.split(' ').enumerate() {
                    let word_length = word.chars().count();
                    if index > 0 {
                        if length > 0 && length + 1 + word_length > width {
                            wrapped.push('\n');
                            length = 0;
                        } else {
                            wrapped.push(' ');
                            length += 1;
                        }
                    }
                    wrapped.push_str(word);
                    length += word_length;
                }
                wrapped
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn squish(&self) -> String {
        self.split(|character: char| {
            character.is_whitespace() || matches!(character, '\u{3164}' | '\u{1160}')
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
    }
    fn deduplicate(&self, character: char) -> String {
        SupportStr::deduplicate(self, &[character])
    }
    fn mask(&self, character: char, range: impl RangeBounds<usize>) -> String {
        let start = match range.start_bound() {
            Bound::Included(&start) => start,
            Bound::Excluded(&start) => start.saturating_add(1),
            Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            Bound::Included(&end) => end.saturating_add(1),
            Bound::Excluded(&end) => end,
            Bound::Unbounded => usize::MAX,
        };
        self.chars()
            .enumerate()
            .map(|(index, original)| {
                if (start..end).contains(&index) {
                    character
                } else {
                    original
                }
            })
            .collect()
    }
    fn pad_start(&self, width: usize, pad: char) -> String {
        SupportStr::pad_left(self, width, pad.encode_utf8(&mut [0; 4]))
    }
    fn pad_end(&self, width: usize, pad: char) -> String {
        SupportStr::pad_right(self, width, pad.encode_utf8(&mut [0; 4]))
    }
    fn pad_both(&self, width: usize, pad: char) -> String {
        SupportStr::pad_both(self, width, pad.encode_utf8(&mut [0; 4]))
    }
    fn digits(&self) -> String {
        self.chars().filter(char::is_ascii_digit).collect()
    }
}

fn delimited(value: &str, delimiter: char) -> String {
    let mut output = String::new();
    let mut starts_word = true;
    for character in value.chars() {
        if character.is_whitespace() {
            starts_word = true;
            continue;
        }
        let character = if starts_word {
            character.to_ascii_uppercase()
        } else {
            character
        };
        if character.is_ascii_uppercase() && !output.is_empty() {
            output.push(delimiter);
        }
        output.push(character);
        starts_word = false;
    }
    output.to_lowercase()
}

fn inflect(value: &str, count: isize) -> String {
    let word_start = value
        .char_indices()
        .rev()
        .find(|(_, character)| !character.is_alphabetic())
        .map_or(0, |(index, character)| index + character.len_utf8());
    let word = &value[word_start..];
    let (stem, word) = value.split_at(word_start + inflection_suffix_start(word));
    if word.is_empty() {
        return value.to_owned();
    }
    if let Some(acronym) = word.strip_suffix('s')
        && is_acronym(acronym)
    {
        return if count == 1 {
            format!("{stem}{acronym}")
        } else {
            value.to_owned()
        };
    }
    let inflected = pluralizer::pluralize(word, count, false);
    if count != 1
        && is_acronym(word)
        && value.chars().any(char::is_lowercase)
        && inflected.strip_suffix(['s', 'S']) == Some(word)
    {
        return format!("{stem}{word}s");
    }
    format!("{stem}{inflected}")
}

fn inflection_suffix_start(word: &str) -> usize {
    let Some((last_upper, character)) = word.char_indices().rev().find(|(_, ch)| ch.is_uppercase())
    else {
        return 0;
    };
    let tail = &word[last_upper + character.len_utf8()..];
    if !tail.is_empty() && tail != "s" {
        return last_upper;
    }
    word[..last_upper]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_uppercase())
        .last()
        .map_or(last_upper, |(index, _)| index)
}

fn is_acronym(word: &str) -> bool {
    word.chars().count() >= 2 && word.chars().all(char::is_uppercase)
}

fn excerpt(text: &str, phrase: &str, radius: usize) -> Option<String> {
    let lower = |character: char| character.to_lowercase().next().unwrap_or(character);
    let (start, end) = text
        .char_indices()
        .map(|(index, _)| index)
        .chain([text.len()])
        .find_map(|start| {
            let mut rest = text[start..].char_indices();
            for wanted in phrase.chars() {
                let (_, character) = rest.next()?;
                if lower(character) != lower(wanted) {
                    return None;
                }
            }
            Some((
                start,
                rest.next().map_or(text.len(), |(index, _)| start + index),
            ))
        })?;
    let before = text[..start].trim_start();
    let kept = before
        .char_indices()
        .rev()
        .nth(radius.saturating_sub(1))
        .map_or(0, |(index, _)| index);
    let left = if radius == 0 {
        ""
    } else {
        before[kept..].trim_start()
    };
    let after = text[end..].trim_end();
    let right = after.take(radius).trim_end();
    let left_marker = if left == before { "" } else { "..." };
    let right_marker = if right == after { "" } else { "..." };
    Some(format!(
        "{left_marker}{left}{}{right}{right_marker}",
        &text[start..end]
    ))
}
