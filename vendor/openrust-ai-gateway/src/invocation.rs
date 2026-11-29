use http::HeaderMap;
use openrust::support::Str;

pub(crate) struct ClientInvocation {
    pub(crate) id: String,
    pub(crate) model_turn: i64,
    pub(crate) parent: Option<ParentInvocation>,
}

pub(crate) struct ParentInvocation {
    pub(crate) id: String,
    pub(crate) model_turn: i64,
    pub(crate) tool_invocation: String,
}

pub(crate) struct CallIdentity<'a> {
    pub(crate) request_id: &'a str,
    pub(crate) invocation: Option<&'a ClientInvocation>,
}

impl ClientInvocation {
    pub(crate) fn from_headers(headers: &HeaderMap) -> Option<Self> {
        let invocation = single_header(headers, openrust_ai::INVOCATION_HEADER)?;
        if !Str::is_ulid(invocation) {
            return None;
        }
        Some(Self {
            id: invocation.to_ascii_uppercase(),
            model_turn: model_turn(headers, openrust_ai::MODEL_TURN_HEADER)?,
            parent: ParentInvocation::from_headers(headers, invocation),
        })
    }
}

impl ParentInvocation {
    fn from_headers(headers: &HeaderMap, child: &str) -> Option<Self> {
        let parent = single_header(headers, openrust_ai::PARENT_INVOCATION_HEADER)?;
        let tool = single_header(headers, openrust_ai::PARENT_TOOL_INVOCATION_HEADER)?;
        if parent.eq_ignore_ascii_case(child) || !Str::is_ulid(parent) || !Str::is_ulid(tool) {
            return None;
        }
        Some(Self {
            id: parent.to_ascii_uppercase(),
            model_turn: model_turn(headers, openrust_ai::PARENT_MODEL_TURN_HEADER)?,
            tool_invocation: tool.to_ascii_uppercase(),
        })
    }
}

fn model_turn(headers: &HeaderMap, name: &str) -> Option<i64> {
    let raw = single_header(headers, name)?;
    let turn: i64 = raw.parse().ok()?;
    (turn >= 0 && turn.to_string() == raw).then_some(turn)
}

fn single_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}
