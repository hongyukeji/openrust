//! 模板解析及检查基于 Laravel Rust v0.1.3 的 routing/redirect.rs。
//! 上游版权和 MIT 许可见同目录的 LICENSE.laravel-redirect。

use crate::http::Request;

use super::{
    UrlError, UrlResult,
    route::Route,
    route_url_generator::{append_path, append_segment},
};

pub(super) struct RedirectTarget {
    origin: String,
    segments: Vec<Vec<Part>>,
    suffix: Vec<Part>,
}

enum Part {
    Text(String),
    Parameter(Parameter),
}

struct Parameter {
    name: String,
    optional: bool,
    wildcard: bool,
}

impl RedirectTarget {
    pub(super) fn parse(target: &str) -> Result<Self, String> {
        let (origin, rest) = target.split_at(path_start(target));
        if origin.contains(['{', '}']) {
            return Err("目标的协议和主机不能包含参数".into());
        }
        let mut template = Self {
            origin: origin.to_owned(),
            segments: vec![Vec::new()],
            suffix: Vec::new(),
        };
        let mut in_suffix = false;
        let mut characters = rest.char_indices().peekable();
        while let Some((index, character)) = characters.next() {
            let part = match character {
                '{' | '}' if characters.next_if(|(_, next)| *next == character).is_some() => {
                    Part::Text(character.into())
                }
                '{' => {
                    let end = rest[index..]
                        .find('}')
                        .map(|end| index + end)
                        .ok_or("缺少参数的右花括号，字面左花括号请写成 `{{`")?;
                    while characters.next_if(|(next, _)| *next <= end).is_some() {}
                    let raw = &rest[index + 1..end];
                    let parameter = Parameter::parse(raw);
                    if parameter.name.is_empty() || parameter.name.contains(['{', '*', '?', '/']) {
                        return Err(format!("无效的目标参数 `{{{raw}}}`"));
                    }
                    Part::Parameter(parameter)
                }
                '}' => return Err("多余的右花括号，字面右花括号请写成 `}}`".into()),
                '/' if !in_suffix => {
                    template.segments.push(Vec::new());
                    continue;
                }
                _ => {
                    in_suffix |= matches!(character, '?' | '#');
                    Part::Text(character.into())
                }
            };
            let parts = if in_suffix {
                &mut template.suffix
            } else {
                template
                    .segments
                    .last_mut()
                    .expect("目标模板至少有一个路径段")
            };
            match (parts.last_mut(), part) {
                (Some(Part::Text(text)), Part::Text(next)) => text.push_str(&next),
                (_, part) => parts.push(part),
            }
        }
        Ok(template)
    }

    pub(super) fn check(&self, route: &Route) -> Result<(), String> {
        // 路由已完成解析，且已合并路由组的域名和前缀。
        let sources: Vec<_> = route
            .domain
            .iter()
            .chain([&route.uri])
            .flat_map(|pattern| pattern.split('{').skip(1))
            .map(|tail| Parameter::parse(tail.split_once('}').expect("路由已解析").0))
            .collect();
        let source_index = |parameter: &Parameter| {
            let index = sources
                .iter()
                .position(|source| source.name == parameter.name)
                .ok_or_else(|| format!("来源路由没有参数 `{}`", parameter.name))?;
            if sources[index].optional && !parameter.optional {
                return Err(format!("可选参数请写成 `{{{}?}}`", parameter.name));
            }
            Ok(index)
        };

        let mut last_omittable: Option<usize> = None;
        for segment in &self.segments {
            for parameter in segment.iter().filter_map(Part::parameter) {
                let index = source_index(parameter)?;
                if let Some(previous) = last_omittable
                    && (!sources[index].optional || index < previous)
                {
                    return Err(format!(
                        "前面的可选段 `{{{}?}}` 可能省略，无法再填入参数 `{}`",
                        sources[previous].name, parameter.name
                    ));
                }
                if segment.len() == 1 && sources[index].optional {
                    last_omittable = Some(index);
                }
            }
        }
        for parameter in self.suffix.iter().filter_map(Part::parameter) {
            source_index(parameter)?;
        }
        Ok(())
    }

    pub(super) fn fill(&self, request: &Request) -> UrlResult<String> {
        let mut path = String::new();
        let mut separator = "";
        let mut expanded_wildcard = false;
        let mut omitted = false;
        for parts in &self.segments {
            if let [Part::Parameter(parameter)] = parts.as_slice()
                && parameter.optional
                && parameter.value(request).is_none()
            {
                omitted = true;
                continue;
            }
            path.push_str(separator);
            separator = "/";
            for part in parts {
                match part {
                    Part::Text(text) => path.push_str(text),
                    Part::Parameter(parameter) => match parameter.value(request) {
                        Some(_) if omitted => return Err(UrlError::MissingParameter),
                        Some(value) if parameter.wildcard => {
                            append_path(&mut path, value);
                            expanded_wildcard = true;
                        }
                        Some(value) => append_segment(&mut path, value),
                        None if parameter.optional => {}
                        None => return Err(UrlError::MissingParameter),
                    },
                }
            }
        }
        if path.is_empty() && self.segments.len() > 1 {
            path.push('/');
        }
        if expanded_wildcard && self.origin.is_empty() && path.starts_with("//") {
            path = format!("/{}", path.trim_start_matches('/'));
        }

        let mut target = format!("{}{path}", self.origin);
        for part in &self.suffix {
            match part {
                Part::Text(text) => target.push_str(text),
                Part::Parameter(parameter) => match parameter.value(request) {
                    Some(value) => append_segment(&mut target, value),
                    None if parameter.optional => {}
                    None => return Err(UrlError::MissingParameter),
                },
            }
        }
        Ok(target)
    }
}

impl Part {
    fn parameter(&self) -> Option<&Parameter> {
        match self {
            Self::Parameter(parameter) => Some(parameter),
            Self::Text(_) => None,
        }
    }
}

impl Parameter {
    fn parse(raw: &str) -> Self {
        let (raw, optional) = raw
            .strip_suffix('?')
            .map_or((raw, false), |raw| (raw, true));
        let (raw, wildcard) = raw
            .strip_prefix('*')
            .map_or((raw, false), |raw| (raw, true));
        let name = raw.split_once(':').map_or(raw, |(name, _)| name);
        Self {
            name: name.to_owned(),
            optional,
            wildcard,
        }
    }

    fn value<'a>(&self, request: &'a Request) -> Option<&'a str> {
        request.route(&self.name).filter(|value| !value.is_empty())
    }
}

fn path_start(target: &str) -> usize {
    let Some(scheme) = target
        .find("://")
        .filter(|scheme| !target[..*scheme].contains(['/', '?', '#', '{']))
    else {
        return 0;
    };
    let authority = scheme + "://".len();
    target[authority..]
        .find(['/', '?', '#'])
        .map_or(target.len(), |end| authority + end)
}
