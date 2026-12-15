// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use std::marker::PhantomData;

use serde_json::{Map, Value, json};

use super::interaction::{Action, Encoded};
use super::text::{IntoMarkdown, Text};

#[derive(Debug, Clone)]
pub struct Block(pub(super) Kind);

#[derive(Debug, Clone)]
pub(super) enum Kind {
    Header(String),
    Section(Section),
    Divider,
    Image(Image),
    Context(Vec<ContextElement>),
    Actions(Vec<Element>),
    Json(Value),
}

impl Block {
    pub(super) fn to_json(&self) -> Value {
        match &self.0 {
            Kind::Header(text) => json!({ "type": "header", "text": Text::plain(text).to_json() }),
            Kind::Section(section) => section.to_json(),
            Kind::Divider => json!({ "type": "divider" }),
            Kind::Image(image) => {
                let mut block = image.to_json();
                if let Some(title) = &image.title {
                    block["title"] = Text::plain(title).to_json();
                }
                block
            }
            Kind::Context(elements) => json!({
                "type": "context",
                "elements": elements.iter().map(ContextElement::to_json).collect::<Vec<_>>(),
            }),
            Kind::Actions(elements) => json!({
                "type": "actions",
                "elements": elements.iter().map(|element| element.0.to_json()).collect::<Vec<_>>(),
            }),
            Kind::Json(block) => block.clone(),
        }
    }
}

impl From<Section> for Block {
    fn from(section: Section) -> Self {
        Self(Kind::Section(section))
    }
}

impl From<Image> for Block {
    fn from(image: Image) -> Self {
        Self(Kind::Image(image))
    }
}

impl From<Value> for Block {
    fn from(block: Value) -> Self {
        Self(Kind::Json(block))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    pub(super) text: Option<Text>,
    pub(super) fields: Vec<Text>,
    pub(super) accessory: Option<Control>,
}

impl Section {
    pub fn new(text: impl IntoMarkdown) -> Self {
        Self {
            text: Some(Text::markdown(text)),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn field(mut self, label: impl IntoMarkdown, value: impl IntoMarkdown) -> Self {
        let field = format!(
            "*{}*\n{}",
            label.into_markdown().as_str(),
            value.into_markdown().as_str()
        );
        self.fields.push(Text::Markdown { text: field });
        self
    }

    #[must_use]
    pub fn fields<L: IntoMarkdown, V: IntoMarkdown>(
        self,
        fields: impl IntoIterator<Item = (L, V)>,
    ) -> Self {
        fields
            .into_iter()
            .fold(self, |section, (label, value)| section.field(label, value))
    }

    #[must_use]
    pub fn accessory(mut self, accessory: impl Into<Element>) -> Self {
        self.accessory = Some(accessory.into().0);
        self
    }

    fn to_json(&self) -> Value {
        let mut section = Map::from_iter([("type".into(), "section".into())]);
        if let Some(text) = &self.text {
            section.insert("text".into(), text.to_json());
        }
        if !self.fields.is_empty() {
            section.insert(
                "fields".into(),
                self.fields.iter().map(Text::to_json).collect(),
            );
        }
        if let Some(accessory) = &self.accessory {
            section.insert("accessory".into(), accessory.to_json());
        }

        Value::Object(section)
    }
}

impl<T: IntoMarkdown> From<T> for Section {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}

#[derive(Debug, Clone)]
pub struct Image {
    pub(super) url: String,
    pub(super) alt_text: String,
    pub(super) title: Option<String>,
}

impl Image {
    pub fn new(url: impl Into<String>, alt_text: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            alt_text: alt_text.into(),
            title: None,
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    fn to_json(&self) -> Value {
        json!({ "type": "image", "image_url": self.url, "alt_text": self.alt_text })
    }
}

#[derive(Debug, Clone)]
pub struct ContextElement(pub(super) Context);

#[derive(Debug, Clone)]
pub(super) enum Context {
    Text(Text),
    Image(Image),
}

impl ContextElement {
    fn to_json(&self) -> Value {
        match &self.0 {
            Context::Text(text) => text.to_json(),
            Context::Image(image) => image.to_json(),
        }
    }
}

impl<T: IntoMarkdown> From<T> for ContextElement {
    fn from(text: T) -> Self {
        Self(Context::Text(Text::markdown(text)))
    }
}

impl From<Image> for ContextElement {
    fn from(image: Image) -> Self {
        Self(Context::Image(image))
    }
}

#[derive(Debug, Clone)]
pub struct Element(pub(super) Control);

#[derive(Debug, Clone)]
pub(super) enum Control {
    Button(Button),
    Select(Choices),
    Overflow(Choices),
    Users(Picker),
    Conversations(Picker),
    Image(Image),
}

impl Control {
    fn to_json(&self) -> Value {
        match self {
            Self::Button(button) => button.to_json(),
            Self::Select(select) => select.to_json("static_select"),
            Self::Overflow(overflow) => overflow.to_json("overflow"),
            Self::Users(picker) => picker.to_json("users_select"),
            Self::Conversations(picker) => picker.to_json("conversations_select"),
            Self::Image(image) => image.to_json(),
        }
    }
}

impl From<Button> for Element {
    fn from(button: Button) -> Self {
        Self(Control::Button(button))
    }
}

impl<A: Action> From<Select<A>> for Element {
    fn from(select: Select<A>) -> Self {
        Self(Control::Select(select.choices))
    }
}

impl<A: Action> From<Overflow<A>> for Element {
    fn from(overflow: Overflow<A>) -> Self {
        Self(Control::Overflow(overflow.choices))
    }
}

impl From<UsersSelect> for Element {
    fn from(select: UsersSelect) -> Self {
        Self(Control::Users(select.0))
    }
}

impl From<ConversationsSelect> for Element {
    fn from(select: ConversationsSelect) -> Self {
        Self(Control::Conversations(select.0))
    }
}

impl From<Image> for Element {
    fn from(image: Image) -> Self {
        Self(Control::Image(image))
    }
}

pub trait Elements<T> {
    fn into_elements(self) -> Vec<T>;
}

impl<T, E: Into<T>, const N: usize> Elements<T> for [E; N] {
    fn into_elements(self) -> Vec<T> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<T, E: Into<T>> Elements<T> for Vec<E> {
    fn into_elements(self) -> Vec<T> {
        self.into_iter().map(Into::into).collect()
    }
}

macro_rules! tuples {
    ($($element:ident),+) => {
        impl<T, $($element: Into<T>),+> Elements<T> for ($($element,)+) {
            #[expect(non_snake_case, reason = "the bindings reuse the type parameters' names")]
            fn into_elements(self) -> Vec<T> {
                let ($($element,)+) = self;
                vec![$($element.into()),+]
            }
        }
    };
}

tuples!(A);
tuples!(A, B);
tuples!(A, B, C);
tuples!(A, B, C, D);
tuples!(A, B, C, D, E);
tuples!(A, B, C, D, E, F);
tuples!(A, B, C, D, E, F, G);
tuples!(A, B, C, D, E, F, G, H);

#[derive(Debug, Clone)]
pub struct Button {
    pub(super) label: String,
    pub(super) target: Target,
    pub(super) style: Option<&'static str>,
    pub(super) confirm: Option<Confirm>,
}

impl Button {
    pub fn link(label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            target: Target::Link(url.into()),
            style: None,
            confirm: None,
        }
    }

    pub fn action<A: Action>(label: impl Into<String>, action: A) -> Self {
        Self {
            label: label.into(),
            target: Target::Action(Encoded::new(action)),
            style: None,
            confirm: None,
        }
    }

    #[must_use]
    pub const fn primary(mut self) -> Self {
        self.style = Some("primary");
        self
    }

    #[must_use]
    pub const fn danger(mut self) -> Self {
        self.style = Some("danger");
        self
    }

    #[must_use]
    pub fn confirm(mut self, confirm: impl Into<Confirm>) -> Self {
        self.confirm = Some(confirm.into());
        self
    }

    fn to_json(&self) -> Value {
        let mut button = Map::from_iter([
            ("type".into(), "button".into()),
            ("text".into(), Text::plain(&self.label).to_json()),
        ]);
        match &self.target {
            Target::Link(url) => {
                button.insert("url".into(), url.as_str().into());
            }
            Target::Action(action) => {
                button.insert(
                    "action_id".into(),
                    Encoded::id(action.name, "button", action.json()).into(),
                );
                button.insert("value".into(), action.json().into());
            }
        }
        if let Some(style) = self.style {
            button.insert("style".into(), style.into());
        }
        if let Some(confirm) = &self.confirm {
            button.insert("confirm".into(), confirm.to_json());
        }

        Value::Object(button)
    }
}

#[derive(Debug, Clone)]
pub(super) enum Target {
    Link(String),
    Action(Encoded),
}

#[derive(Debug, Clone)]
pub struct Confirm {
    pub(super) title: String,
    pub(super) text: String,
    pub(super) confirm: String,
    pub(super) deny: String,
}

impl Confirm {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            title: "Are you sure?".into(),
            text: text.into(),
            confirm: "Confirm".into(),
            deny: "Cancel".into(),
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn confirm(mut self, label: impl Into<String>) -> Self {
        self.confirm = label.into();
        self
    }

    #[must_use]
    pub fn deny(mut self, label: impl Into<String>) -> Self {
        self.deny = label.into();
        self
    }

    fn to_json(&self) -> Value {
        json!({
            "title": Text::plain(&self.title).to_json(),
            "text": Text::plain(&self.text).to_json(),
            "confirm": Text::plain(&self.confirm).to_json(),
            "deny": Text::plain(&self.deny).to_json(),
        })
    }
}

impl From<&str> for Confirm {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Confirm {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

#[derive(Debug, Clone)]
pub struct Select<A> {
    choices: Choices,
    action: PhantomData<fn() -> A>,
}

impl<A: Action> Select<A> {
    pub fn new(placeholder: impl Into<String>) -> Self {
        Self {
            choices: Choices::new::<A>(Some(placeholder.into())),
            action: PhantomData,
        }
    }

    #[must_use]
    pub fn option(mut self, label: impl Into<String>, action: A) -> Self {
        self.choices
            .options
            .push((label.into(), Encoded::new(action)));
        self
    }
}

#[derive(Debug, Clone)]
pub struct Overflow<A> {
    choices: Choices,
    action: PhantomData<fn() -> A>,
}

impl<A: Action> Overflow<A> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            choices: Choices::new::<A>(None),
            action: PhantomData,
        }
    }

    #[must_use]
    pub fn option(mut self, label: impl Into<String>, action: A) -> Self {
        self.choices
            .options
            .push((label.into(), Encoded::new(action)));
        self
    }
}

impl<A: Action> Default for Overflow<A> {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub(super) struct Choices {
    pub(super) name: &'static str,
    pub(super) placeholder: Option<String>,
    pub(super) options: Vec<(String, Encoded)>,
}

impl Choices {
    fn new<A: Action>(placeholder: Option<String>) -> Self {
        Self {
            name: A::NAME,
            placeholder,
            options: Vec::new(),
        }
    }

    fn action_id(&self, kind: &str) -> String {
        let values: Vec<&str> = self
            .options
            .iter()
            .map(|(_, action)| action.json())
            .collect();
        Encoded::id(self.name, kind, &values.join("\n"))
    }

    fn to_json(&self, kind: &str) -> Value {
        let options: Vec<Value> = self
            .options
            .iter()
            .map(|(label, action)| json!({ "text": Text::plain(label).to_json(), "value": action.json() }))
            .collect();
        let mut menu = Map::from_iter([
            ("type".into(), kind.into()),
            ("action_id".into(), self.action_id(kind).into()),
            ("options".into(), options.into()),
        ]);
        if let Some(placeholder) = &self.placeholder {
            menu.insert("placeholder".into(), Text::plain(placeholder).to_json());
        }

        Value::Object(menu)
    }
}

#[derive(Debug, Clone)]
pub struct UsersSelect(Picker);

#[derive(Debug, Clone)]
pub struct ConversationsSelect(Picker);

impl UsersSelect {
    pub fn new<A: Action>(placeholder: impl Into<String>, action: A) -> Self {
        Self(Picker::new(placeholder.into(), action))
    }
}

impl ConversationsSelect {
    pub fn new<A: Action>(placeholder: impl Into<String>, action: A) -> Self {
        Self(Picker::new(placeholder.into(), action))
    }
}

#[derive(Debug, Clone)]
pub(super) struct Picker {
    pub(super) placeholder: String,
    pub(super) action: Encoded,
}

impl Picker {
    fn new<A: Action>(placeholder: String, action: A) -> Self {
        Self {
            placeholder,
            action: Encoded::new(action),
        }
    }

    pub(super) fn action_id(&self) -> String {
        format!("{}#{}", self.action.name, self.action.json())
    }

    fn to_json(&self, kind: &str) -> Value {
        json!({
            "type": kind,
            "action_id": self.action_id(),
            "placeholder": Text::plain(&self.placeholder).to_json(),
        })
    }
}
