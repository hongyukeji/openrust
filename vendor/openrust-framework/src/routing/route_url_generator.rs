use std::{borrow::Cow, collections::HashMap};

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

use super::{
    RouteParameter, UrlError, UrlResult, UrlValue,
    route_pattern::{literal_text, placeholders, split_parameter, split_separator},
    url_generator::query_string,
};

const ROUTE_ENCODE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'$')
    .add(b'\'')
    .add(b'\x7f')
    .add(b'(')
    .add(b')')
    .add(b'<')
    .add(b'>')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'}');

const SEGMENT_ENCODE: &AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

const DESTINATION_PATH_ENCODE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'}');

#[derive(Clone, Copy, PartialEq, Eq)]
enum Parameters {
    NamedRoute,
    Handler,
}

pub(crate) fn encode_path_text(path: &str) -> Cow<'_, str> {
    utf8_percent_encode(path, DESTINATION_PATH_ENCODE).into()
}

pub(crate) fn append_segment(output: &mut String, segment: &str) {
    match segment {
        "." => output.push_str("%2E"),
        ".." => output.push_str("%2E%2E"),
        _ => output.extend(utf8_percent_encode(segment, SEGMENT_ENCODE)),
    }
}

pub(super) fn append_path(output: &mut String, path: &str) {
    for (index, segment) in path.split('/').enumerate() {
        if index > 0 {
            output.push('/');
        }
        append_segment(output, segment);
    }
}

/// Generates a URL from a registered route pattern and defaults.
pub struct RouteUrlGenerator {
    path: String,
    domain: Option<String>,
    defaults: HashMap<String, String>,
}

impl RouteUrlGenerator {
    pub(super) fn new(
        path: String,
        domain: Option<String>,
        defaults: HashMap<String, String>,
    ) -> Self {
        Self {
            path,
            domain,
            defaults,
        }
    }

    pub(super) fn to(
        &self,
        root: &::url::Url,
        parameters: &[RouteParameter],
        absolute: bool,
        defaults: &HashMap<String, String>,
        formatter: Option<&super::UrlGenerator>,
    ) -> UrlResult<String> {
        self.build(
            root,
            parameters,
            absolute,
            defaults,
            formatter,
            Parameters::NamedRoute,
        )
    }

    pub(super) fn resolve_params(
        &self,
        params: crate::url::Params<'_>,
    ) -> UrlResult<Vec<RouteParameter<'static>>> {
        let mut remaining = params.0;
        let mut values = Vec::with_capacity(remaining.len());
        // 按占位符顺序取值，未消费的具名参数按原顺序进入查询字符串。
        for (host, pattern) in self
            .domain
            .iter()
            .map(|domain| (true, domain))
            .chain([(false, &self.path)])
        {
            let mut omitted = false;
            for slot in placeholders(pattern) {
                let optional = slot.ends_with('?');
                let slot = slot.trim_end_matches('?').trim_start_matches('*');
                let (name, field) = slot
                    .split_once(':')
                    .map_or((slot, None), |(name, field)| (name, Some(field)));
                let index = remaining
                    .iter()
                    .position(|p| p.name.as_deref() == Some(name))
                    .or_else(|| remaining.iter().position(|p| p.name.is_none()));
                if let Some(index) = index {
                    let param = remaining.remove(index);
                    let value = if host {
                        param.value.to_route_param()
                    } else {
                        param
                            .value
                            .__to_route_field(field)
                            .map_err(UrlError::ModelRouteField)?
                    };
                    if value.is_empty() {
                        if host {
                            return Err(UrlError::InvalidParameter);
                        }
                        if !optional {
                            return Err(UrlError::MissingParameter);
                        }
                        omitted = true;
                    } else if omitted || (host && !valid_label(&value, Parameters::Handler)) {
                        return Err(UrlError::InvalidParameter);
                    }
                    values.push(match param.name {
                        Some(name) => RouteParameter::named(name, value),
                        None => RouteParameter::positional(value),
                    });
                } else if optional {
                    omitted = true;
                } else {
                    return Err(UrlError::MissingParameter);
                }
            }
        }
        for param in remaining {
            let name = param.name.ok_or(UrlError::InvalidParameter)?;
            values.push(RouteParameter::named(name, param.value.to_route_param()));
        }
        Ok(values)
    }

    pub(super) fn to_handler(
        &self,
        root: &::url::Url,
        parameters: &[RouteParameter],
        formatter: &super::UrlGenerator,
    ) -> UrlResult<String> {
        self.build(
            root,
            parameters,
            true,
            &HashMap::new(),
            Some(formatter),
            Parameters::Handler,
        )
    }

    pub(super) fn same_path(&self, other: &Self) -> bool {
        self.path == other.path && self.domain == other.domain
    }

    pub(super) fn destination(
        &self,
        origin: &str,
        mut remaining: Vec<RouteParameter<'_>>,
    ) -> UrlResult<super::table::Destination> {
        let (domain, path) = self.fill(&mut remaining, &HashMap::new(), Parameters::Handler)?;
        let origin = if let Some(mut host) = domain {
            let uri: http::Uri = origin.parse().map_err(|_| UrlError::InvalidOrigin)?;
            let scheme = uri.scheme_str().unwrap_or("http");
            let port = uri
                .port_u16()
                .map_or_else(String::new, |port| format!(":{port}"));
            host.make_ascii_lowercase();
            format!("{scheme}://{host}{port}")
        } else {
            origin.to_owned()
        };
        let mut path = encode_path_text(&path).into_owned();
        let query = Self::handler_query(&remaining)?;
        if !query.is_empty() {
            path.push('?');
            path.push_str(&query);
        }
        Ok(super::table::Destination { origin, path })
    }

    fn handler_query(remaining: &[RouteParameter<'_>]) -> UrlResult<String> {
        let mut query = ::url::form_urlencoded::Serializer::new(String::new());
        for parameter in remaining {
            if let RouteParameter::Named(name, value) = parameter {
                query.append_pair(name, &value.scalar()?.unwrap_or_default());
            }
        }
        Ok(query.finish())
    }

    fn build(
        &self,
        root: &::url::Url,
        parameters: &[RouteParameter],
        absolute: bool,
        defaults: &HashMap<String, String>,
        formatter: Option<&super::UrlGenerator>,
        mode: Parameters,
    ) -> UrlResult<String> {
        let mut remaining = parameters.to_vec();
        if !defaults.is_empty() {
            self.map_positional_defaults(&mut remaining, defaults);
        }
        let (domain, path) = self.fill(&mut remaining, defaults, mode)?;
        let root_text = if let Some(domain) = domain {
            let mut origin = root.clone();
            origin
                .set_host(Some(&domain))
                .map_err(|_| UrlError::InvalidParameter)?;
            origin.set_path("/");
            origin.as_str().trim_end_matches('/').to_owned()
        } else {
            root.as_str().trim_end_matches('/').to_owned()
        };
        let output = if let Some(formatter) = formatter {
            formatter.format(
                &root_text,
                &path,
                Some(self),
                mode == Parameters::Handler && self.path.contains("{*"),
            )
        } else {
            format!("{root_text}{path}")
        };
        // 框架 先格式化完整 URL，编码后才移除相对 URL 的源和基础路径。
        let mut output = utf8_percent_encode(&output, ROUTE_ENCODE).to_string();
        if !absolute {
            // 通配符可包含已编码的点路径段，提取相对路径时保留原始编码。
            let uri;
            let url;
            let path = if self.path.contains("{*") {
                uri = output
                    .parse::<http::Uri>()
                    .map_err(|_| UrlError::InvalidParameter)?;
                uri.path()
            } else {
                url = ::url::Url::parse(&output).map_err(|_| UrlError::InvalidParameter)?;
                url.path()
            };
            let base = root.path().trim_end_matches('/');
            output = if !base.is_empty() && path.starts_with(&format!("{base}/")) {
                path[base.len()..].to_owned()
            } else {
                path.to_owned()
            };
        }
        let query = if mode == Parameters::Handler {
            Self::handler_query(&remaining)?
        } else {
            query_string(&remaining, true)?
        };
        if !query.is_empty() {
            output.push(if output.contains('?') { '&' } else { '?' });
            output.push_str(&query);
        }
        Ok(output)
    }

    fn fill(
        &self,
        remaining: &mut Vec<RouteParameter<'_>>,
        defaults: &HashMap<String, String>,
        mode: Parameters,
    ) -> UrlResult<(Option<String>, String)> {
        let domain = self
            .domain
            .as_deref()
            .map(|domain| self.substitute(domain, remaining, defaults, true, mode))
            .transpose()?;
        let path = self.substitute(&self.path, remaining, defaults, false, mode)?;
        if mode == Parameters::Handler
            && remaining
                .iter()
                .any(|item| matches!(item, RouteParameter::Positional(_)))
        {
            return Err(UrlError::InvalidParameter);
        }
        // 通配符值中的空段属于参数，不是路由模板的分隔符。
        if mode == Parameters::Handler && self.path.contains("{*") {
            let path = if self.path.starts_with('/') {
                path
            } else {
                format!("/{path}")
            };
            Ok((domain, path))
        } else {
            Ok((domain, format!("/{}", path.trim_start_matches('/'))))
        }
    }

    fn map_positional_defaults(
        &self,
        parameters: &mut [RouteParameter],
        defaults: &HashMap<String, String>,
    ) {
        let mut has_default = false;
        let mut vacant = Vec::new();
        let mut required = Vec::new();
        let placeholders = self
            .domain
            .iter()
            .chain(std::iter::once(&self.path))
            .flat_map(|pattern| placeholders(pattern));
        for (index, placeholder) in placeholders.enumerate() {
            let default_key = placeholder.trim_end_matches('?').trim_start_matches('*');
            let name = default_key
                .split_once(':')
                .map_or(default_key, |(name, _)| name);
            let has_slot_default = defaults.contains_key(default_key);
            has_default |= has_slot_default;
            if parameters.iter().any(|parameter| {
                matches!(parameter, RouteParameter::Named(key, value) if key == name && !value.empty())
            }) {
                continue;
            }
            vacant.push((index, name));
            if !has_slot_default && !self.defaults.contains_key(name) && !placeholder.ends_with('?')
            {
                required.push(index);
            }
        }
        if !has_default {
            return;
        }
        let count = parameters
            .iter()
            .filter(|item| matches!(item, RouteParameter::Positional(_)))
            .count();
        // the framework assigns an exact positional match to the required slots first.
        // Otherwise it packs supplied values into the available slots from the calculated offset.
        let slots = if count == required.len() {
            vacant
                .into_iter()
                .filter(|(index, _)| required.contains(index))
                .collect::<Vec<_>>()
        } else if required.is_empty() {
            let skip = vacant.len().saturating_sub(count);
            vacant.into_iter().skip(skip).collect()
        } else {
            let start = if count == vacant.len() {
                0
            } else {
                required[0].min(vacant.len().saturating_sub(count))
            };
            vacant
                .into_iter()
                .filter(|(index, _)| *index >= start)
                .collect()
        };
        let values = parameters
            .iter_mut()
            .filter(|item| matches!(item, RouteParameter::Positional(_)));
        for (parameter, (_, name)) in values.zip(slots) {
            let RouteParameter::Positional(value) = parameter else {
                unreachable!()
            };
            *parameter =
                RouteParameter::Named(name.into(), std::mem::replace(value, UrlValue::Null));
        }
    }

    fn substitute(
        &self,
        mut pattern: &str,
        parameters: &mut Vec<RouteParameter>,
        defaults: &HashMap<String, String>,
        host: bool,
        mode: Parameters,
    ) -> UrlResult<String> {
        let mut output = String::new();
        let mut skipped = false;
        while let Some((literal, tail)) = split_parameter(pattern) {
            let (placeholder, rest) = tail.split_once('}').ok_or(UrlError::InvalidParameter)?;
            let (key, optional) = placeholder
                .strip_suffix('?')
                .map_or((placeholder, false), |key| (key, true));
            let (key, wildcard) = key
                .strip_prefix('*')
                .map_or((key, false), |key| (key, true));
            let default_key = key;
            let (key, field) = key
                .split_once(':')
                .map_or((key, None), |(key, field)| (key, Some(field)));
            let named = parameters.iter().position(|parameter| {
                matches!(parameter, RouteParameter::Named(name, value) if name == key && (mode == Parameters::Handler || !value.empty()))
            });
            let value = if let Some(index) = named {
                let RouteParameter::Named(_, value) = parameters.remove(index) else {
                    unreachable!()
                };
                Some(value)
            } else if let Some(default) = defaults.get(default_key).or_else(|| {
                if mode == Parameters::NamedRoute {
                    self.defaults.get(key)
                } else {
                    None
                }
            }) {
                Some(UrlValue::String(default.clone()))
            } else if let Some(index) = parameters
                .iter()
                .position(|item| matches!(item, RouteParameter::Positional(_)))
            {
                let RouteParameter::Positional(value) = parameters.remove(index) else {
                    unreachable!()
                };
                Some(value)
            } else {
                None
            };
            let value = match value {
                Some(value) => value.for_placeholder(field, mode == Parameters::Handler)?,
                None => None,
            };
            if let Some(value) = value.filter(|value| !value.empty()) {
                let value = value.scalar()?.ok_or(UrlError::InvalidParameter)?;
                if skipped && mode == Parameters::Handler {
                    return Err(UrlError::InvalidParameter);
                }
                if host && !valid_label(&value, mode) {
                    return Err(UrlError::InvalidParameter);
                }
                output.push_str(&literal_text(literal));
                if host {
                    output.push_str(&value);
                } else if wildcard {
                    append_path(&mut output, &value);
                } else if mode == Parameters::Handler {
                    append_segment(&mut output, &value);
                } else {
                    output.push_str(
                        &value
                            .replace('%', "%25")
                            .replace('?', "%3F")
                            .replace('#', "%23"),
                    );
                }
            } else if optional {
                skipped = true;
                let (prefix, _) = split_separator(literal);
                output.push_str(&literal_text(prefix));
            } else {
                return Err(UrlError::MissingParameter);
            }
            pattern = rest;
        }
        output.push_str(&literal_text(pattern));
        Ok(output)
    }
}

fn valid_label(value: &str, mode: Parameters) -> bool {
    super::route_pattern::is_host_label(value)
        && (mode == Parameters::Handler
            || !(value.contains('_') || value.starts_with('-') || value.ends_with('-')))
}
