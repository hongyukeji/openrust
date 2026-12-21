use openrust::{
    contracts::{container::Container as _, validation::Validator as _},
    database::{
        Row, Transaction, Value as DbValue,
        query::{Builder, Values},
    },
    http::{ApiResult, HttpError, HttpFuture, PageMeta, Request, Response, StatusCode},
    pagination::Cursor,
    routing::{Router, RoutingError},
    support::facades::{App, Gate, Validator},
    validation::{Data, Rule, RuleSet},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod autosave;
pub(crate) mod children;
mod collections;
mod conditions;
mod hooks;
pub mod transfer;
pub use hooks::ResourceHook;
mod identity;
mod layout;
pub(crate) mod rich_text;
pub use layout::{FormLayout, FormSection};
#[cfg(feature = "excel")]
pub(super) mod excel;
mod select;
pub use children::HasMany;
pub use select::{Link, MediaKind, RelationSelect};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Text,
    Email,
    /// 仅允许带主机的 HTTP、HTTPS 绝对地址。
    Url,
    /// 不做时区换算的日历日期，YYYY-MM-DD。
    Date,
    /// 不含日期和时区的时刻，HH:mm:ss。
    Time,
    /// 秒精度的 UTC 时间点，YYYY-MM-DDTHH:mm:ssZ。
    UtcDateTime,
    Textarea,
    Integer,
    Boolean,
}

/// 编辑控件只改变呈现，存储类型、可选值和写入权限仍由字段定义决定。
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldControl {
    Component(&'static str),
    Radio,
    IconPicker,
    Mobile,
    IdCard,
    Password,
    Hidden,
    TreeSelect(&'static [(&'static str, &'static str)]),
    Cascader(&'static [(&'static str, &'static str)]),
    Region(&'static [(&'static str, &'static str)]),
    Checkbox,
    Code,
    Json,
    RichText,
    Color,
    Tags(u8),
    Repeater(u8),
    Transfer {
        max: u8,
        choices: &'static [(&'static str, &'static str)],
    },
    MultiSelect {
        max: u8,
        choices: &'static [(&'static str, &'static str)],
    },
    KeyValue(u8),
    AfterOrEqual(&'static str),
    Decimal(u8),
    Money {
        currency: &'static str,
        places: u8,
    },
    Percent(u8),
    Slider {
        min: i32,
        max: i32,
    },
    Rating,
}

impl FieldControl {
    pub(crate) fn integer_range(self) -> Option<(i32, i32)> {
        match self {
            Self::Slider { min, max } => Some((min, max)),
            Self::Rating => Some((1, 5)),
            _ => None,
        }
    }

    pub(crate) fn decimal_places(self) -> Option<u8> {
        match self {
            Self::Decimal(n) | Self::Percent(n) | Self::Money { places: n, .. } => Some(n),
            Self::Component(_)
            | Self::Checkbox
            | Self::Radio
            | Self::IconPicker
            | Self::TreeSelect(_)
            | Self::Cascader(_)
            | Self::Region(_)
            | Self::Code
            | Self::AfterOrEqual(_)
            | Self::Tags(_)
            | Self::Repeater(_)
            | Self::KeyValue(_)
            | Self::Transfer { .. }
            | Self::MultiSelect { .. }
            | Self::Mobile
            | Self::IdCard
            | Self::Password
            | Self::Hidden
            | Self::Color
            | Self::RichText
            | Self::Json
            | Self::Slider { .. }
            | Self::Rating => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Field {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<FieldControl>,
    pub name: &'static str,
    pub label: &'static str,
    pub sortable: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub copyable: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_when_required: bool,
    pub filterable: bool,
    pub kind: FieldType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<&'static [(&'static str, &'static str)]>,
    #[serde(skip)]
    pub write_rules: Option<&'static str>,
}

impl Field {
    pub(crate) fn allows_null(&self) -> bool {
        self.write_rules.is_some_and(|rules| {
            rules.split('|').any(|rule| rule == "nullable")
                && !rules.split('|').any(|rule| rule == "required")
        })
    }
    pub const fn new(name: &'static str, label: &'static str) -> Self {
        Self {
            name,
            label,
            sortable: false,
            copyable: false,
            only_when_required: false,
            control: None,
            filterable: false,
            kind: FieldType::Text,
            initial: None,
            options: None,
            write_rules: None,
        }
    }
    /// 在列表和详情中复制当前已授权字段的展示值。
    pub const fn copyable(mut self) -> Self {
        self.copyable = true;
        self
    }

    /// 任一 required_if 的条件成立时显示。条件不成立时字段必须为空。
    pub const fn only_when_required(mut self) -> Self {
        self.only_when_required = true;
        self
    }

    pub const fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }
    /// 文本字段的固定字典，按声明顺序提供存储值和显示名称。
    pub const fn options(mut self, options: &'static [(&'static str, &'static str)]) -> Self {
        self.options = Some(options);
        self
    }
    /// 仅在新建表单中预选一个固定选项，服务端仍校验请求原值。
    pub const fn initial_option(mut self, value: &'static str) -> Self {
        self.initial = Some(value);
        self
    }
    /// 为固定文本选项提供单选按钮组。
    pub const fn radio(mut self) -> Self {
        self.control = Some(FieldControl::Radio);
        self
    }

    /// 从固定选项中选用工作区图标。只保存选项键，显示名称仍由资源提供。
    pub const fn icon_picker(mut self) -> Self {
        self.control = Some(FieldControl::IconPicker);
        self
    }

    /// 固定选项树。每项为（子键，父键），未指定父键的选项在根层。
    pub const fn tree_select(mut self, parents: &'static [(&'static str, &'static str)]) -> Self {
        self.control = Some(FieldControl::TreeSelect(parents));
        self
    }

    /// 逐层选择固定选项。任一层均可选，表单只提交当前节点的键。
    pub const fn cascader(mut self, parents: &'static [(&'static str, &'static str)]) -> Self {
        self.control = Some(FieldControl::Cascader(parents));
        self
    }

    /// 地区使用应用维护的代码和父级关系。只允许保存最末级代码。
    pub const fn region(mut self, parents: &'static [(&'static str, &'static str)]) -> Self {
        self.control = Some(FieldControl::Region(parents));
        self
    }

    pub(crate) fn selectable_options(
        &self,
    ) -> impl Iterator<Item = &'static (&'static str, &'static str)> {
        let parents: std::collections::BTreeSet<_> = match self.control {
            Some(FieldControl::Region(edges)) => edges.iter().map(|&(_, parent)| parent).collect(),
            _ => Default::default(),
        };
        self.options
            .unwrap_or_default()
            .iter()
            .filter(move |(key, _)| !parents.contains(key))
    }

    fn allows_option(&self, key: &str) -> bool {
        self.options.is_none() || self.selectable_options().any(|(k, _)| *k == key)
    }

    /// 创建时由服务端填充的固定业务标记。会公开在表单元数据中，不能用于传递密钥或权限。
    pub const fn hidden(mut self, initial: &'static str) -> Self {
        self.control = Some(FieldControl::Hidden);
        self.initial = Some(initial);
        self.writable("sometimes|string")
    }

    pub(super) fn hidden_input(&self) -> bool {
        self.control == Some(FieldControl::Hidden)
    }

    /// 显式勾选的布尔值，不能表示空值。
    pub const fn checkbox(mut self) -> Self {
        self.control = Some(FieldControl::Checkbox);
        self.kind = FieldType::Boolean;
        self
    }

    /// 指定包含两端的整数范围，可用滑块或键盘精确输入。
    pub const fn slider(mut self, min: i32, max: i32) -> Self {
        self.kind = FieldType::Integer;
        self.control = Some(FieldControl::Slider { min, max });
        self
    }

    /// 一至五星。未评分的可空字段保存为空值。
    pub const fn rating(mut self) -> Self {
        self.kind = FieldType::Integer;
        self.control = Some(FieldControl::Rating);
        self
    }

    /// 结束日期、同日时刻或 UTC 时间点须与同一表单中的开始字段配对，允许相等。
    pub const fn after_or_equal(mut self, start: &'static str) -> Self {
        self.control = Some(FieldControl::AfterOrEqual(start));
        self
    }

    pub(crate) fn range_start(&self) -> Option<&'static str> {
        match self.control {
            Some(FieldControl::AfterOrEqual(start)) => Some(start),
            _ => None,
        }
    }

    /// 六位 RGB 颜色，保留井号和输入的大小写。
    pub const fn color(mut self) -> Self {
        self.control = Some(FieldControl::Color);
        self
    }

    /// 用等宽纯文本编辑和展示，不执行内容或渲染 HTML。
    pub const fn code(mut self) -> Self {
        self.control = Some(FieldControl::Code);
        self
    }

    /// 保存原始 JSON 字符串，提交时检查语法，详情仅在不改变数据时缩进。
    pub const fn json(mut self) -> Self {
        self.control = Some(FieldControl::Json);
        self
    }

    /// 固定小数位的精确文本。使用字符串列，避免在浏览器或 SQLite 中经过浮点转换。
    pub const fn decimal(mut self, places: u8) -> Self {
        self.control = Some(FieldControl::Decimal(places));
        self
    }

    /// 金额使用固定的三位大写货币代码，单位不进入写入值。
    pub const fn money(mut self, currency: &'static str, places: u8) -> Self {
        self.control = Some(FieldControl::Money { currency, places });
        self
    }

    /// 百分数取值为 0 到 100，包含两端。
    pub const fn percent(mut self, places: u8) -> Self {
        self.control = Some(FieldControl::Percent(places));
        self
    }

    /// 用宿主同源模块中已注册的自定义元素编辑文本，仍按字段规则验证和存储。
    pub const fn component(mut self, name: &'static str) -> Self {
        self.control = Some(FieldControl::Component(name));
        self
    }

    pub(crate) fn valid_options(&self) -> bool {
        if let Some(control) = self.control {
            if let Some((min, max)) = control.integer_range() {
                return min < max
                    && self.kind == FieldType::Integer
                    && self.name != "id"
                    && self.initial.is_none()
                    && self.options.is_none();
            }
            match control {
                FieldControl::Component(name) => {
                    return name.strip_prefix("admin-").is_some_and(|key| {
                        !key.is_empty()
                            && key
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    }) && self.kind == FieldType::Text
                        && !matches!(self.name, "id" | "password")
                        && self
                            .write_rules
                            .is_some_and(|r| r.split('|').any(|rule| rule == "string"))
                        && self.options.is_none()
                        && self.initial.is_none();
                }
                FieldControl::Hidden => {
                    return self.kind == FieldType::Text
                        && self.name != "id"
                        && self.name != "password"
                        && self.options.is_none()
                        && self.write_rules == Some("sometimes|string")
                        && self.initial.is_some_and(|v| {
                            !v.is_empty()
                                && v.trim() == v
                                && v.len() <= 255
                                && !v.chars().any(char::is_control)
                        })
                        && !self.copyable
                        && !self.filterable
                        && !self.sortable
                        && !self.only_when_required;
                }
                FieldControl::Password
                    if self.name != "password" || self.write_rules != Some("sometimes|string") =>
                {
                    return false;
                }
                FieldControl::Password | FieldControl::Mobile | FieldControl::IdCard => {
                    return self.kind == FieldType::Text
                        && self.write_rules.is_some()
                        && self.options.is_none()
                        && self.initial.is_none()
                        && !self.copyable
                        && !self.filterable
                        && !self.sortable
                        && !self.only_when_required;
                }
                FieldControl::Tags(_)
                | FieldControl::Repeater(_)
                | FieldControl::KeyValue(_)
                | FieldControl::Transfer { .. }
                | FieldControl::MultiSelect { .. } => return self.valid_collection(),
                FieldControl::AfterOrEqual(_) => {
                    return self.write_rules.is_some()
                        && matches!(
                            self.kind,
                            FieldType::Date | FieldType::Time | FieldType::UtcDateTime
                        )
                        && self.options.is_none()
                        && self.initial.is_none()
                        && !self.only_when_required;
                }
                FieldControl::TreeSelect(parents)
                | FieldControl::Cascader(parents)
                | FieldControl::Region(parents) => {
                    let Some(options) = self.options else {
                        return false;
                    };
                    let nodes = options
                        .iter()
                        .map(|(name, _)| *name)
                        .collect::<std::collections::BTreeSet<_>>();
                    let mut links = BTreeMap::new();
                    if self.write_rules.is_none()
                        || parents.is_empty()
                        || parents.iter().any(|&(child, parent)| {
                            !nodes.contains(child)
                                || !nodes.contains(parent)
                                || links.insert(child, parent).is_some()
                        })
                    {
                        return false;
                    }
                    // 限制深度并拒绝循环，客户端不需要修补有歧义的层级。
                    for &child in links.keys() {
                        let mut current = child;
                        let mut depth = 1;
                        while let Some(&parent) = links.get(current) {
                            depth += 1;
                            if depth > 32 {
                                return false;
                            }
                            current = parent;
                        }
                    }
                }
                FieldControl::Radio | FieldControl::IconPicker
                    if self.write_rules.is_none() || self.options.is_none() =>
                {
                    return false;
                }
                FieldControl::Checkbox
                    if self.write_rules.is_none()
                        || self.kind != FieldType::Boolean
                        || self.allows_null() =>
                {
                    return false;
                }
                FieldControl::Radio | FieldControl::IconPicker | FieldControl::Checkbox => {}
                FieldControl::Money { currency, .. }
                    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) =>
                {
                    return false;
                }
                _ => {
                    return self.kind == FieldType::Text
                        && self.name != "id"
                        && self.initial.is_none()
                        && self.options.is_none()
                        && !self.sortable;
                }
            }
        }
        let Some(options) = self.options else {
            return self.initial.is_none();
        };
        let mut keys = std::collections::BTreeSet::new();
        self.name != "id"
            && self.kind == FieldType::Text
            && !options.is_empty()
            && self
                .initial
                .is_none_or(|key| self.write_rules.is_some() && self.allows_option(key))
            && options.iter().all(|(value, label)| {
                !value.trim().is_empty() && !label.trim().is_empty() && keys.insert(value)
            })
    }
    pub(crate) fn with_constraints(
        &self,
        mut rules: RuleSet,
        partial: Option<&serde_json::Map<String, Value>>,
    ) -> Result<RuleSet, HttpError> {
        if let Some(limit) = self.collection_limit() {
            return Ok(rules.append_field(
                self.name,
                [
                    Rule::list(),
                    Rule::max_items(usize::from(limit)),
                    self.collection_rule(),
                ],
            )?);
        }
        if let Some(start) = self.range_start()
            && partial.is_none_or(|fields| fields.contains_key(start))
        {
            rules = rules.append_field(self.name, [self.end_rule(start)])?;
        }
        if let Some(rule) = self.inactive_rule(partial) {
            rules = rules.append_field(self.name, [rule])?;
        }
        if let Some((min, max)) = self.control.and_then(FieldControl::integer_range) {
            return Ok(
                rules.append_field(self.name, [Rule::integer_strict(), Rule::between(min, max)])?
            );
        }
        if let Some(places) = self.control.and_then(FieldControl::decimal_places) {
            rules = rules.append_field(
                self.name,
                [Rule::string(), Rule::decimal(usize::from(places))],
            )?;
            if matches!(self.control, Some(FieldControl::Percent(_))) {
                rules = rules.append_field(self.name, [Rule::between(0, 100)])?;
            }
            return Ok(rules);
        }
        match self.control {
            Some(FieldControl::Mobile | FieldControl::IdCard) => {
                return Ok(rules.append_field(self.name, [Rule::string(), self.identity_rule()])?);
            }
            Some(FieldControl::Color) => {
                return Ok(rules.append_field(
                    self.name,
                    [
                        Rule::string(),
                        Rule::min_length(7),
                        Rule::max_length(7),
                        Rule::hex_color(),
                    ],
                )?);
            }
            Some(FieldControl::RichText) => {
                return Ok(rules.append_field(self.name, [Rule::string(), rich_text::rule()])?);
            }
            Some(FieldControl::Json) => {
                return Ok(rules.append_field(self.name, [Rule::string(), Rule::json()])?);
            }
            Some(FieldControl::Code) => return Ok(rules.append_field(self.name, [Rule::string()])?),
            _ => {}
        }
        let format = match self.kind {
            FieldType::Date => Some(Rule::calendar_date()),
            FieldType::Time => Some(Rule::date_format(["%H:%M:%S"])),
            FieldType::UtcDateTime => {
                rules = rules.append_field(self.name, [Rule::datetime()])?;
                Some(Rule::date_format(["%Y-%m-%dT%H:%M:%SZ"]))
            }
            FieldType::Email => Some(Rule::email()),
            FieldType::Url => Some(Rule::url_schemes(["http", "https"])),
            _ => None,
        };
        if let Some(rule) = format {
            return Ok(rules.append_field(self.name, [Rule::string(), rule])?);
        }
        if self.options.is_none() {
            return Ok(rules);
        }
        Ok(rules.append_field(
            self.name,
            [
                Rule::string(),
                Rule::r#in(self.selectable_options().map(|(key, _)| *key)).into(),
            ],
        )?)
    }
    pub const fn kind(mut self, kind: FieldType) -> Self {
        self.kind = kind;
        self
    }
    pub const fn filterable(mut self) -> Self {
        self.filterable = true;
        self
    }
    pub const fn writable(mut self, rules: &'static str) -> Self {
        self.write_rules = Some(rules);
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Index,
    Show,
    Create,
    Update,
    Delete,
    ViewTrashed,
    MoveToTrash,
    RestoreDeleted,
    ForceDelete,
    Action(&'static str),
}

/// 资源级的展示位置。详情和表单只在对应操作获准后组装。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceSlot {
    Header,
    Toolbar,
    Create,
    Edit,
    Detail,
}

/// 动作适用的当前状态。只允许引用列表中可公开读取的文本列。
#[derive(Serialize)]
pub struct ActionState {
    #[serde(skip)]
    pub action: &'static str,
    pub field: &'static str,
    pub values: &'static [&'static str],
}

impl ActionState {
    pub(crate) fn for_action<R: Resource>(name: &str) -> Option<&'static Self> {
        R::ACTION_STATES.iter().find(|s| s.action == name)
    }

    fn valid<R: Resource>(grid: &[&Field]) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        R::ACTION_STATES.iter().all(|s| {
            let mut values = std::collections::BTreeSet::new();
            seen.insert(s.action)
                && R::ACTIONS.iter().any(|a| a.name == s.action)
                && !R::PROTECTED_FIELDS.contains(&s.field)
                && !R::BELONGS_TO.iter().any(|r| r.field == s.field)
                && !s.values.is_empty()
                && grid.iter().any(|f| {
                    f.name == s.field
                        && f.kind == FieldType::Text
                        && f.collection_limit().is_none()
                        && s.values.iter().all(|value| {
                            !value.trim().is_empty()
                                && values.insert(value)
                                && f.allows_option(value)
                        })
                })
        })
    }
}

/// 已授权动作的界面选项。只控制展示，不参与服务端授权或记录状态判定。
pub struct ActionDisplay {
    pub action: &'static str,
    /// 使用后台图标库的键，不解析来自模块的 HTML。
    pub icon: Option<&'static str>,
    /// 可通过资源翻译前缀下的 actions.<名称>.confirmation 覆盖。
    pub confirmation: Option<&'static str>,
    /// 允许从尚未修改的编辑表单执行。新建表单没有已保存的目标记录。
    pub on_edit: bool,
}

impl ActionDisplay {
    fn valid<R: Resource>() -> bool {
        let mut names = std::collections::BTreeSet::new();
        R::ACTION_DISPLAY.iter().all(|display| {
            names.insert(display.action)
                && R::ACTIONS.iter().any(|a| a.name == display.action)
                && display.icon.is_none_or(|icon| !icon.trim().is_empty())
                && display
                    .confirmation
                    .is_none_or(|text| !text.trim().is_empty())
        })
    }
}

/// 动作接收已限定数据范围及主键的查询，由应用处理状态转换。
pub struct Action {
    pub name: &'static str,
    pub label: &'static str,
    /// 动作独有的输入，不能借此写入未声明的业务字段。
    pub fields: &'static [Field],
    pub handle: fn(Builder<'static>, ActionInput) -> HttpFuture<'static, Result<(), HttpError>>,
}

/// 行动作或批量动作当前处理的记录与本次验证通过的参数。
pub struct ActionInput {
    pub actor: Value,
    pub id: i64,
    pub values: Value,
}

fn valid_inputs(fields: &[Field], valid: impl Fn(&str) -> bool) -> bool {
    let mut names = std::collections::BTreeSet::new();
    conditions::valid(&fields.iter().collect::<Vec<_>>(), &[])
        && fields.iter().all(|f| {
            valid(f.name)
                && names.insert(f.name)
                && f.write_rules.is_some()
                && !f.identity()
                && !f.hidden_input()
                && f.valid_options()
        })
}

impl Action {
    fn translated_label(&self, prefix: Option<&str>) -> Result<String, HttpError> {
        match prefix {
            Some(key) => translated(&format!("{key}.actions.{}.label", self.name), self.label),
            None => Ok(self.label.to_owned()),
        }
    }

    pub(crate) fn form<R: Resource>(&self) -> Value {
        let mut schema = super::openapi::fields::<R>(self.fields.iter().collect(), true, false);
        // 同名的简单外键沿用编辑控件和授权目录，不把多选或联动字段当作普通单选。
        if R::EDIT_ACTIONS.contains(&self.name) {
            for field in self.fields {
                if field.kind == FieldType::Integer
                    && let Some(relation) = R::SELECTS.iter().find(|s| {
                        s.name == field.name
                            && s.dependency.is_none()
                            && matches!(s.link, Link::BelongsTo)
                    })
                {
                    schema["properties"][field.name]["x-related-ability"] =
                        json!(relation.ability());
                }
            }
        }
        // 全为可选参数时，动作允许以空对象执行。
        if let Some(object) = schema.as_object_mut() {
            object.remove("minProperties");
        }
        schema
    }

    fn valid_fields<R: Resource>(&self, valid: impl Fn(&str) -> bool) -> bool {
        valid_inputs(self.fields, valid)
            && self.fields.iter().all(|f| {
                !matches!(f.name, "id" | "ids")
                    && (R::VERSION_COLUMN.is_none() || f.name != "versions")
                    && !R::PROTECTED_FIELDS.contains(&f.name)
                    && !R::BELONGS_TO.iter().any(|item| item.field == f.name)
                    && !R::DICTIONARIES.iter().any(|(name, _)| *name == f.name)
            })
    }
}

/// 应用提供按当前身份限定的查询。更新和删除也直接在这个查询上执行。
pub trait Resource: Send + Sync + 'static {
    const PATH: &'static str;
    const LABEL: &'static str = Self::PATH;
    /// 当前请求的菜单、字段和固定选项翻译前缀，如 blog::admin.articles。
    const TRANSLATIONS: Option<&'static str> = None;
    /// 首次生成菜单时的默认分组。已保存的菜单优先。
    const MENU_GROUP: Option<&'static str> = None;
    const ABILITY: &'static str;
    /// 在工作台统计当前用户能列出的记录数。
    const DASHBOARD_COUNT: bool = false;
    /// 仅由业务动作维护的资源可关闭通用删除。不能与回收站一起使用。
    const DELETABLE: bool = true;
    /// 显式允许批量删除。要求启用版本列和单条删除，软删资源只移入回收站。
    const BULK_DELETE: bool = false;
    /// 为移动端或服务账号单独开放 Sanctum 个人令牌访问，不包含会话及队列入口。
    const BEARER: bool = false;
    /// 启用分支移动、叶节点删除及完整树查询。
    const TREE: Option<Tree> = None;
    /// 可选的只读正整数版本列。修改、删除、动作须提交所见版本。
    const VERSION_COLUMN: Option<&'static str> = None;
    /// 启用角色数据范围。列为服务器维护的用户编号，新增记录固定归当前用户。
    const OWNER_COLUMN: Option<&'static str> = None;
    /// 额外的角色范围，标识为 custom: 加 1～9 位小写字母、数字或下划线。
    const OWNER_SCOPES: &'static [crate::organization::OwnerScope] = &[];
    /// 字段名与动态字典标识。固定 options 仍是业务允许值的上限。
    const DICTIONARIES: &'static [(&'static str, &'static str)] = &[];
    const EXPORT: bool = false;
    const IMPORT: bool = false;
    /// 仅为可暂存源文件、与后台使用同一数据库的资源启用后台导入。
    const QUEUED_IMPORT: bool = false;
    const FIELDS: &'static [Field];
    /// 组织表单分区，不改变可写字段、验证顺序和权限。未分组的控件自动追加。
    const FORM_SECTIONS: &'static [FormSection] = &[];
    /// 默认沿用表单分区，省略详情未授权或未投影的项。Some(&[]) 显式使用平铺详情。
    const DETAIL_SECTIONS: Option<&'static [FormSection]> = None;
    const CREATE_LAYOUT: FormLayout = FormLayout::Sections;
    const EDIT_LAYOUT: FormLayout = Self::CREATE_LAYOUT;
    /// 为列出的字段单独登记读写能力；写入还要求可读。主键不可隐藏。
    const PROTECTED_FIELDS: &'static [&'static str] = &[];
    /// 在版本化资源的列表中编辑单个字段。仍通过同一 PATCH 入口和字段授权。
    const INLINE_EDIT: &'static [&'static str] = &[];
    /// 仅在当前账号可见的文本列表列中搜索，任意列命中即可。
    const SEARCH: &'static [&'static str] = &[];
    /// 开放包含边界的整数和日历日期范围筛选。只接受声明过的可见列表列。
    const RANGE_FILTERS: &'static [&'static str] = &[];
    const ACTIONS: &'static [Action] = &[];
    /// 可单独为已有动作设置图标、确认说明和编辑页入口。
    const ACTION_DISPLAY: &'static [ActionDisplay] = &[];
    /// 同步单条动作成功后前往的资源列表。返回目标资源的 PATH，默认留在当前页。
    fn action_destination(_action: &str) -> Option<&'static str> {
        None
    }
    /// 在当前事务中按锁定的原值检查全部目标，检查通过后才调用动作。
    const ACTION_STATES: &'static [ActionState] = &[];
    /// 改写整张表单的动作还需要更新权限、更新范围和全部表单字段的读写权限。
    const EDIT_ACTIONS: &'static [&'static str] = &[];
    /// 仅登记能在同一数据库事务中逐条执行的动作。
    const BULK_ACTIONS: &'static [&'static str] = &[];
    /// 允许追加排队执行的批量操作。要求版本列，且不能复用编辑表单操作。
    const QUEUED_ACTIONS: &'static [&'static str] = &[];
    /// 完全随主表授权、保存和删除的有序子表。
    /// 可空的 Unix 秒时间列。启用回收站必须同时提供版本列。
    const DELETED_AT: Option<&'static str> = None;
    const SELECTS: &'static [RelationSelect] = &[];
    const HAS_MANY: &'static [HasMany] = &[];
    const BELONGS_TO: &'static [crate::BelongsTo] = &[];
    /// 可暂存的纯文本字段。默认关闭，不接收文件、密码或关联数据。
    const AUTOSAVE_FIELDS: &'static [&'static str] = &[];
    /// 详情区块引用其他资源时，对当前请求追加权限检查。
    const BLOCK_ABILITIES: &'static [&'static str] = &[];
    /// 跨资源动作所需的已有权限。表单、执行入口和队列消费共用。
    fn action_abilities(_action: &str) -> &'static [&'static str] {
        &[]
    }
    /// 在已授权的候选范围内继续筛选。提交关联时在同一范围内加锁复查。
    fn selectable(query: Builder<'static>) -> Builder<'static> {
        query
    }
    /// 仅返回可向当前账号公开的资源级说明或组件，记录数据仍由详情接口授权。
    fn blocks(_slot: ResourceSlot, _actor: &Value) -> Vec<crate::Block> {
        Vec::new()
    }
    /// 仅在详情显式请求区块时执行。record 已经过行范围、关联和可读字段投影。
    fn record_blocks(
        _actor: &Value,
        _record: &Value,
    ) -> impl Future<Output = Result<Vec<crate::Block>, HttpError>> + Send {
        std::future::ready(Ok(Vec::new()))
    }
    /// 按当前可读记录续取区块。未声明分页的资源拒绝游标，避免重复首屏。
    fn record_block_page(
        actor: &Value,
        record: &Value,
        cursor: Option<Cursor>,
    ) -> impl Future<Output = Result<(Vec<crate::Block>, Option<String>), HttpError>> + Send {
        async move {
            if cursor.is_some() {
                return Err(invalid("block_cursor"));
            }
            Ok((Self::record_blocks(actor, record).await?, None))
        }
    }
    /// 只为列表和详情生成纯文本。参数限当前可读列及其非空原值。
    /// 返回 None 时使用内置格式。不要在逐行回调中执行查询。
    fn display(_field: &Field, _value: &Value) -> Option<String> {
        None
    }
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| !f.identity() && !f.hidden_input())
            .collect()
    }
    fn form() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.write_rules.is_some())
            .collect()
    }
    fn detail() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.control != Some(FieldControl::Password) && !f.hidden_input())
            .collect()
    }
    fn scope(actor: &Value, operation: Operation) -> Result<Builder<'static>, HttpError>;
    /// 仅收到已授权且实际提交的单个表单字段，规范化后的值仍须通过配置的规则。
    fn before_validate(
        _actor: &Value,
        _operation: Operation,
        _field: &'static Field,
        _value: &mut Value,
    ) -> Result<(), HttpError> {
        Ok(())
    }

    /// 按主键生成编辑动作的更新内容。同步批量动作逐条调用，事务前只读取当前账号可见的数据。
    /// 返回的字段仍经表单验证、权限、版本、关联和保存钩子检查，不接受树资源。
    fn action_patch(
        _actor: &Value,
        _id: i64,
        _action: &'static str,
        _parameters: &Value,
    ) -> impl Future<Output = Result<Option<Value>, HttpError>> + Send {
        std::future::ready(Ok(None))
    }

    /// 单条更新时在事务内协调资源间的锁顺序。此时还未锁定或确认目标行，不能据此授权。
    fn before_update_lock(
        _actor: &Value,
        _input: &Value,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        std::future::ready(Ok(()))
    }

    /// 在写入事务中复核已验证的输入。新增时没有记录编号，更新时已锁定有权操作的记录。
    fn before_save(
        _actor: &Value,
        _id: Option<i64>,
        _input: &Value,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        std::future::ready(Ok(()))
    }

    /// 只指定服务端控制的初始值。所有者由框架最后写入。
    fn creating(_actor: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }

    /// 只映射主表插入失败。默认保留原错误，返回的错误仍会回滚整个事务。
    fn insert_error(error: openrust::database::DatabaseError) -> HttpError {
        error.into()
    }

    /// 在已锁定的回收站记录上复查恢复条件。
    fn before_restore(
        _actor: &Value,
        _id: i64,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        std::future::ready(Ok(()))
    }
    /// 移入回收站及最终删除前均在事务中复查关联等约束。
    fn before_delete(
        _actor: &Value,
        _id: i64,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        std::future::ready(Ok(()))
    }

    /// 所有记录通过范围、状态和版本检查后，按主键顺序复核动作。拒绝任意一条都不会执行处理器。
    fn before_action(
        _actor: &Value,
        _id: i64,
        _action: &'static str,
        _values: &Value,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        std::future::ready(Ok(()))
    }

    /// 借用当前写入事务。可用同库队列原子派发任务，返回错误会撤销整次写入。
    fn after_write(
        _change: &Change,
        _tx: &mut Transaction,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        std::future::ready(Ok(()))
    }

    /// 只在最外层事务成功后执行。可靠任务应在 after_write 中持久化。
    fn after_commit(_change: Change) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

type DashboardScope = fn(&Value) -> Result<Builder<'static>, HttpError>;
type RecordScope = fn(&Value, Operation) -> Result<Builder<'static>, HttpError>;

fn scoped<R: Resource>(actor: &Value, operation: Operation) -> Result<Builder<'static>, HttpError> {
    let mut query = R::scope(actor, operation)?;
    if operation == Operation::Create {
        return Ok(query);
    }
    // 自定义范围可以含 OR。主键、版本及软删除条件必须作用于整个范围。
    query = query.group_predicates();
    if let Some(column) = R::DELETED_AT {
        query = if matches!(
            operation,
            Operation::ViewTrashed | Operation::RestoreDeleted | Operation::ForceDelete
        ) {
            query.where_not_null(column)
        } else {
            query.where_null(column)
        };
    }
    let Some(owner) = R::OWNER_COLUMN else {
        return Ok(query);
    };
    let user = actor
        .as_i64()
        .filter(|v| *v > 0)
        .ok_or_else(|| openrust::abort(403))?;
    let mode = if matches!(
        operation,
        Operation::Index | Operation::Show | Operation::ViewTrashed
    ) {
        "read"
    } else {
        "write"
    };
    let mut allowed = crate::organization::permitted_owners(user, R::PATH, mode)?;
    Ok(query.where_in_sub(owner, &mut allowed)?)
}

async fn creating<R: Resource>(actor: &Value, values: Values) -> Result<Values, HttpError> {
    let values = R::creating(actor, values)?;
    let Some(owner) = R::OWNER_COLUMN else {
        return Ok(values);
    };
    let user = actor
        .as_i64()
        .filter(|v| *v > 0)
        .ok_or_else(|| openrust::abort(403))?;
    let mut allowed = crate::organization::permitted_owners(user, R::PATH, "write")?;
    if !openrust::support::facades::Db::table("users")?
        .r#where("id", "=", user)
        .where_in_sub("id", &mut allowed)?
        .exists()
        .await?
    {
        return Err(openrust::abort(403).into());
    }
    Ok(values.set(owner, user))
}

#[derive(Clone)]
struct Entry {
    bearer: bool,
    protected: Vec<String>,
    dictionaries: &'static [(&'static str, &'static str)],
    fields: &'static [Field],
    record_scope: Option<RecordScope>,
    owner_scopes: &'static [crate::organization::OwnerScope],
    personal_tasks: bool,
    describe: fn(&mut Value, bool),
    dashboard: Option<DashboardScope>,
    label: &'static str,
    translations: Option<&'static str>,
    menu_group: Option<&'static str>,
    ability: &'static str,
    trash: bool,
    deletable: bool,
    writable: bool,
    export: bool,
    import: bool,
    #[cfg(feature = "excel")]
    queued_import: bool,
    actions: &'static [Action],
}

const STANDARD_ACTIONS: [&str; 5] = ["view_any", "view", "create", "update", "delete"];

pub(crate) fn reserved_action(key: &str) -> bool {
    STANDARD_ACTIONS.contains(&key)
        || TRASH_ACTIONS.contains(&key)
        || matches!(key, "export" | "import")
}

const TRASH_ACTIONS: [&str; 3] = ["view_trashed", "restore_deleted", "force_delete"];

impl Entry {
    fn display_label(&self) -> Result<String, HttpError> {
        match self.translations {
            Some(prefix) => translated(&format!("{prefix}.label"), self.label),
            None => Ok(self.label.to_owned()),
        }
    }

    fn names(&self) -> impl Iterator<Item = String> + '_ {
        STANDARD_ACTIONS
            .into_iter()
            .filter(|op| self.writable || !matches!(*op, "create" | "update"))
            .filter(|op| self.deletable || *op != "delete")
            .chain(TRASH_ACTIONS.into_iter().filter(|_| self.trash))
            .chain(self.export.then_some("export"))
            .chain(self.import.then_some("import"))
            .chain(self.actions.iter().map(|a| a.name))
            .map(|action| format!("{}.{action}", self.ability))
            .chain(self.protected.iter().cloned())
    }
}

#[derive(Default)]
pub struct Registry {
    hooks: std::sync::OnceLock<hooks::Hooks>,
    pages: std::sync::RwLock<BTreeMap<&'static str, page::PageInfo>>,
    entries: std::sync::RwLock<BTreeMap<&'static str, Entry>>,
    #[cfg(feature = "settings")]
    pub(crate) settings: std::sync::RwLock<BTreeMap<&'static str, super::settings::Page>>,
}

fn valid_menu_group(group: Option<&str>) -> bool {
    group.is_none_or(|label| !label.trim().is_empty() && label.chars().count() <= 100)
}

pub(crate) fn register_hooks() -> Result<(), RoutingError> {
    let registry = App::get_container()?.make::<Registry>()?;
    let hooks = hooks::Hooks::build(&registry)?;
    registry
        .hooks
        .set(hooks)
        .map_err(|_| RoutingError::ExtensionRegistration {
            source: "后台资源插槽重复装配".into(),
        })
}

impl Registry {
    pub(crate) fn menu_defaults(&self, path: &str) -> (Option<&'static str>, Option<u16>) {
        if let Some(page) = self.pages.read().expect("后台页面注册表锁中毒").get(path) {
            return (page.group, page.dashboard_order);
        }
        let group = self
            .entries
            .read()
            .expect("后台资源注册表锁中毒")
            .get(path)
            .and_then(|entry| entry.menu_group);
        (group, None)
    }

    pub fn dictionaries(&self) -> BTreeMap<&'static str, crate::dictionary::Binding> {
        let mut bindings = BTreeMap::new();
        for (path, entry) in self.entries() {
            for &(name, code) in entry.dictionaries {
                let binding = bindings
                    .entry(code)
                    .or_insert_with(crate::dictionary::Binding::default);
                binding.references.push(format!("{path}.{name}"));
                if let Some(options) = entry
                    .fields
                    .iter()
                    .find(|f| f.name == name)
                    .and_then(|f| f.options)
                {
                    binding.options = Some(options);
                }
            }
        }
        bindings
    }
    pub fn owner_scopes(&self, path: &str) -> &'static [crate::organization::OwnerScope] {
        self.entries
            .read()
            .expect("后台资源注册表锁中毒")
            .get(path)
            .map_or(&[], |e| e.owner_scopes)
    }
    pub(crate) fn scoped_labels(&self) -> Result<BTreeMap<&'static str, String>, HttpError> {
        self.entries()
            .into_iter()
            .filter(|(_, e)| e.record_scope.is_some())
            .map(|(path, e)| Ok((path, e.display_label()?)))
            .collect()
    }

    pub fn scoped_resources(&self) -> BTreeMap<&'static str, &'static str> {
        self.entries()
            .into_iter()
            .filter(|(_, e)| e.record_scope.is_some())
            .map(|(path, e)| (path, e.label))
            .collect()
    }

    /// 由数据权限管理端鉴权后调用。仅按目标身份统计，不切换会话或读取记录内容。
    pub async fn scope_counts(
        &self,
        request: &mut Request,
        path: &str,
        user: i64,
        operation: &str,
    ) -> Result<Value, HttpError> {
        use openrust::auth::{Auth, AuthIdentifier};
        let entries = self.entries();
        let (&resource, entry) = entries
            .get_key_value(path)
            .ok_or_else(|| openrust::abort(422))?;
        let scope = entry.record_scope.ok_or_else(|| openrust::abort(422))?;
        let actions: &[(&str, Operation)] = match operation {
            "read" => &[("view_any", Operation::Index), ("view", Operation::Show)],
            "write" => &[("update", Operation::Update), ("delete", Operation::Delete)],
            _ => return Err(openrust::abort(422).into()),
        };
        let viewer = Gate::for_request(request).await?;
        if !viewer
            .allows(&format!("{}.view_any", entry.ability), &[])
            .await?
        {
            return Err(openrust::abort(403).into());
        }
        let provider = Auth::session_guard(request, None)?.get_provider();
        let account = provider
            .retrieve_by_id(&AuthIdentifier::Integer(user))
            .await?
            .ok_or(HttpError::NotFound)?;
        let matches = match account.get_auth_identifier() {
            AuthIdentifier::Integer(id) => id == user,
            AuthIdentifier::UnsignedInteger(id) => id == user as u64,
            _ => false,
        };
        if !matches {
            return Err(HttpError::NotFound);
        }
        let target = Gate::for_user(Some(account.into()))?;
        let access = target.allows("admin.access", &[]).await?
            && !super::session::suspended_id(user).await?;
        let mut counts = json!({});
        for &(name, op) in actions {
            let ability = format!("{}.{name}", entry.ability);
            if (name == "update" && !entry.writable)
                || (name == "delete" && !entry.deletable)
                || !viewer.allows(&ability, &[]).await?
            {
                continue;
            }
            counts[name] = if access && target.allows(&ability, &[]).await? {
                json!(scope(&json!(user), op)?.count_column("*").await?)
            } else {
                Value::Null
            };
        }
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(super::audit::ActionInfo(resource, Vec::new()));
        Ok(json!({"resource":resource,"operation":operation,"access":access,"counts":counts}))
    }

    /// 仅描述当前用户已有的权限。内置操作由界面翻译，业务名称取自注册定义。
    pub(crate) fn permission_labels(&self, allowed: &[String]) -> Result<Value, HttpError> {
        let allowed = allowed.iter().collect::<std::collections::BTreeSet<_>>();
        let mut labels = json!({});
        let mut add = |key: String, group: &str, action: Option<&str>| {
            if allowed.contains(&key) {
                labels[key] = json!({"group":group,"action":action});
            }
        };
        for entry in self.entries().values() {
            let group = entry.display_label()?;
            for key in entry.names().filter(|key| allowed.contains(key)) {
                let suffix = key
                    .strip_prefix(entry.ability)
                    .and_then(|s| s.strip_prefix('.'));
                if let Some((name, _)) = suffix
                    .and_then(|s| s.strip_prefix("fields."))
                    .and_then(|s| s.rsplit_once('.'))
                    && let Some(field) = entry.fields.iter().find(|f| f.name == name)
                {
                    let label = match entry.translations {
                        Some(prefix) => {
                            translated(&format!("{prefix}.fields.{name}"), field.label)?
                        }
                        None => field.label.to_owned(),
                    };
                    add(key, &format!("{group} · {label}"), None);
                    continue;
                }
                let action = entry.actions.iter().find(|a| suffix == Some(a.name));
                let label = action
                    .map(|a| a.translated_label(entry.translations))
                    .transpose()?;
                add(key, &group, label.as_deref());
            }
        }
        for (path, info) in self.pages.read().expect("后台页面注册表锁中毒").iter() {
            add(super::page::ability(path), info.label, None);
            if info.form.is_some() {
                add(page::submit_ability(path), info.label, None);
            }
        }
        #[cfg(feature = "settings")]
        for (group, page) in self.settings.read().expect("后台设置注册表锁中毒").iter() {
            for key in super::settings::abilities(group) {
                add(key, page.label, None);
            }
        }
        Ok(labels)
    }

    pub(crate) fn paths(&self, bearer: bool) -> Value {
        let mut paths = json!({});
        for entry in self.entries().values() {
            if !bearer || entry.bearer {
                (entry.describe)(&mut paths, bearer);
            }
        }
        if bearer {
            return paths;
        }
        for (path, info) in self.pages.read().expect("后台页面注册表锁中毒").iter() {
            if let Some(form) = info.form {
                super::openapi::describe_tool(&mut paths, path, form.fields);
            }
        }
        paths
    }
    fn resource_ability(&self, path: &str) -> Option<&'static str> {
        self.entries
            .read()
            .expect("后台资源注册表锁中毒")
            .get(path)
            .map(|entry| entry.ability)
    }
    pub(crate) fn has_resource(&self, path: &str) -> bool {
        self.resource_ability(path).is_some()
    }
    pub fn personal_tasks(&self) -> bool {
        self.entries
            .read()
            .expect("后台资源注册表锁中毒")
            .get("todos")
            .is_some_and(|entry| entry.personal_tasks)
    }
    fn entries(&self) -> BTreeMap<&'static str, Entry> {
        self.entries.read().expect("后台资源注册表锁中毒").clone()
    }
    pub fn names(&self) -> std::collections::BTreeSet<String> {
        let mut names = super::roles::ABILITIES
            .iter()
            .map(|s| s.to_string())
            .collect::<std::collections::BTreeSet<_>>();
        for entry in self.entries().values() {
            names.extend(entry.names());
        }
        for (path, info) in self.pages.read().expect("后台页面注册表锁中毒").iter() {
            names.insert(page::ability(path));
            if info.form.is_some() {
                names.insert(page::submit_ability(path));
            }
        }
        #[cfg(feature = "settings")]
        for group in self.settings.read().expect("后台设置注册表锁中毒").keys() {
            names.extend(super::settings::abilities(group));
        }
        names
    }
}

pub async fn abilities(request: &mut Request) -> Result<Vec<String>, HttpError> {
    let gate = Gate::for_request(request).await?;
    let names = App::make::<Registry>().await?.names();
    let mut allowed = Vec::new();
    for name in names {
        if matches!(
            name.as_str(),
            "admin.generator.view"
                | "admin.schema.view"
                | "admin.docs.view"
                | "admin.console.view"
                | "admin.routes.inspect"
        ) && !crate::inspection::local_development()?
        {
            continue;
        }
        if gate.allows(&name, &[]).await? {
            allowed.push(name);
        }
    }
    // 调试入口只消费当前成员有权读取的接口契约。
    if !allowed.iter().any(|name| name == "admin.docs.view") {
        allowed.retain(|name| name != "admin.console.view");
    }
    Ok(allowed)
}

pub fn dashboard(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let gate = Gate::for_request(request).await?;
        let mut counts = BTreeMap::new();
        for (path, entry) in App::make::<Registry>().await?.entries() {
            let Some(scope) = entry.dashboard else {
                continue;
            };
            if gate
                .allows(&format!("{}.view_any", entry.ability), &[])
                .await?
            {
                counts.insert(path, scope(&user)?.count_column("*").await?);
            }
        }
        #[cfg(any(
            feature = "pulse",
            feature = "horizon",
            feature = "telescope",
            feature = "chat"
        ))]
        let links = super::monitoring::links(request).await;
        #[cfg(not(any(
            feature = "pulse",
            feature = "horizon",
            feature = "telescope",
            feature = "chat"
        )))]
        let links: Vec<Value> = Vec::new();
        let mut data = json!({"counts":counts,"links":links});
        // 与系统信息页共用授权。欢迎栏无需再次探测数据库、缓存和队列。
        if gate.allows("admin.system.view", &[]).await? {
            data["versions"] =
                json!({"framework":openrust::VERSION,"admin":env!("CARGO_PKG_VERSION")});
        }
        Response::json(StatusCode::OK, ApiResult::success(data))
    })
}

pub async fn visible(request: &mut Request) -> Result<BTreeMap<String, String>, HttpError> {
    let gate = Gate::for_request(request).await?;
    let mut items = BTreeMap::new();
    let pages = App::make::<Registry>()
        .await?
        .pages
        .read()
        .expect("后台页面注册表锁中毒")
        .clone();
    for (path, info) in pages {
        if gate.allows(&super::page::ability(path), &[]).await? {
            items.insert(path.to_owned(), info.label.to_owned());
        }
    }
    if openrust::support::facades::Url::route("admin.api.notifications", &[], false).is_ok() {
        items.insert("notifications".into(), "消息中心".into());
    }
    #[cfg(feature = "settings")]
    if !super::settings::visible(request).await?.is_empty() {
        items.insert("settings".into(), "应用设置".into());
    }
    for (path, entry) in App::make::<Registry>().await?.entries() {
        if gate
            .allows(&format!("{}.view_any", entry.ability), &[])
            .await?
        {
            items.insert(path.to_owned(), entry.display_label()?);
        }
    }
    for (path, label, ability) in [
        ("roles", "角色管理", "admin.roles.manage"),
        ("menus", "菜单设置", "admin.menus.manage"),
        ("media", "附件管理", "admin.media.view"),
        ("organization", "部门岗位", "admin.organization.manage"),
        #[cfg(feature = "activitylog")]
        ("audit", "操作日志", "admin.audit.view"),
    ] {
        if gate.allows(ability, &[]).await? {
            items.insert(path.into(), label.into());
        }
    }
    if !items.contains_key("roles") && gate.allows("admin.users.manage", &[]).await? {
        items.insert("roles".into(), "成员管理".into());
    }
    Ok(items)
}

pub fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        && !matches!(
            path,
            "audit"
                | "avatars"
                | "branding"
                | "dashboard"
                | "maintenance"
                | "media"
                | "notifications"
                | "organization"
                | "pages"
                | "roles"
                | "settings"
                | "permissions"
                | "transfers"
                | "team-tasks"
                | "announcements"
                | "message-templates"
                | "send-message"
                | "deliveries"
                | "assignable-roles"
                | "menus"
                | "login"
                | "logout"
                | "session"
                | "me"
                | "schemas"
        )
}

pub fn register<R: Resource>(router: &mut Router) -> Result<(), RoutingError> {
    let grid = R::grid();
    let detail = R::detail();
    let form = R::form();
    let valid = |name: &str| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    let mut names = std::collections::BTreeSet::new();
    let mut relations = std::collections::BTreeSet::new();
    let mut dictionaries = std::collections::BTreeSet::new();
    let mut scope_names = std::collections::BTreeSet::new();
    if !R::AUTOSAVE_FIELDS.is_empty()
        && (R::VERSION_COLUMN.is_none()
            || R::AUTOSAVE_FIELDS.iter().any(|&key| {
                !form.iter().any(|f| {
                    f.name == key
                        && matches!(f.kind, FieldType::Text | FieldType::Textarea)
                        && matches!(f.control, None | Some(FieldControl::Component(_)))
                })
            }))
    {
        return Err(RoutingError::ExtensionRegistration {
            source: format!("管理资源 {} 的自动保存需要版本列和可写的文本字段", R::PATH).into(),
        });
    }
    let mut protected = Vec::new();
    for &name in R::PROTECTED_FIELDS {
        for action in ["read", "write"] {
            if action == "write"
                && !form.iter().any(|f| f.name == name)
                && !R::HAS_MANY.iter().any(|r| r.name == name)
                && !R::SELECTS.iter().any(|r| r.name == name && !r.filter_only)
            {
                continue;
            }
            let key = format!("{}.fields.{name}.{action}", R::ABILITY);
            if name == "id"
                || (!R::FIELDS.iter().any(|f| f.name == name)
                    && !R::HAS_MANY.iter().any(|r| r.name == name)
                    && !R::SELECTS.iter().any(|r| r.name == name))
                || key.len() > 150
                || protected.contains(&key)
            {
                return Err(RoutingError::ExtensionRegistration {
                    source: format!("管理资源 {} 的受保护字段定义无效", R::PATH).into(),
                });
            }
            protected.push(key);
        }
    }
    let mut actions = std::collections::BTreeSet::from(STANDARD_ACTIONS);
    let valid_selection = |fields: &[&Field]| {
        let mut selected = std::collections::BTreeSet::new();
        fields
            .iter()
            .all(|f| R::FIELDS.contains(f) && selected.insert(f.name))
    };
    if R::DELETED_AT.is_some() {
        actions.extend(TRASH_ACTIONS);
    }
    if R::EXPORT {
        actions.insert("export");
    }
    if R::IMPORT {
        actions.insert("import");
    }
    if R::BEARER && !cfg!(feature = "sanctum") {
        return Err(RoutingError::ExtensionRegistration {
            source: format!("管理资源 {} 开放令牌访问需要启用 Sanctum", R::PATH).into(),
        });
    }
    if !valid_path(R::PATH)
        || !valid_menu_group(R::MENU_GROUP)
        || (R::BULK_DELETE && (!R::DELETABLE || R::VERSION_COLUMN.is_none()))
        || R::DELETED_AT.is_some_and(|key| {
            !R::DELETABLE
                || !valid(key)
                || key == "id"
                || R::TREE.is_some()
                || R::VERSION_COLUMN.is_none()
                || Some(key) == R::OWNER_COLUMN
                || Some(key) == R::VERSION_COLUMN
                || R::FIELDS.iter().any(|f| f.name == key)
                || R::SELECTS.iter().any(|s| s.name == key)
                || R::HAS_MANY.iter().any(|s| s.name == key)
        })
        || !layout::valid::<R>(R::FORM_SECTIONS, &form, valid)
        || R::DETAIL_SECTIONS.is_some_and(|sections| !layout::valid::<R>(sections, &detail, valid))
        || R::FIELDS
            .iter()
            .any(|f| f.only_when_required && !form.contains(&f))
        || R::FIELDS.iter().any(|field| {
            field.identity()
                && (!R::PROTECTED_FIELDS.contains(&field.name)
                    || !form.contains(&field)
                    || grid.contains(&field)
                    || if field.control == Some(FieldControl::Password) {
                        detail.contains(&field) || R::IMPORT
                    } else {
                        !detail.contains(&field)
                    }
                    || R::DICTIONARIES.iter().any(|(key, _)| *key == field.name))
        })
        || R::FIELDS.iter().any(|field| {
            field.hidden_input()
                && (!form.contains(&field)
                    || grid.contains(&field)
                    || detail.contains(&field)
                    || R::PROTECTED_FIELDS.contains(&field.name)
                    || R::DICTIONARIES.iter().any(|(name, _)| *name == field.name)
                    || R::FORM_SECTIONS
                        .iter()
                        .any(|s| s.fields.contains(&field.name))
                    || form
                        .iter()
                        .any(|f| f.conditions().iter().any(|(key, _)| key == field.name)))
        })
        || !conditions::valid(&form, R::PROTECTED_FIELDS)
        || !children::valid::<R>(valid)
        || !select::valid::<R>(valid)
        || !version::valid::<R>(&grid, &detail)
        || R::TREE.is_some_and(|tree| !tree.valid::<R>(&grid, &form, &detail))
        || R::OWNER_SCOPES.iter().any(|s| {
            R::OWNER_COLUMN.is_none()
                || s.label.trim().is_empty()
                || !scope_names.insert(s.mode)
                || !s.mode.strip_prefix("custom:").is_some_and(|key| {
                    (1..=9).contains(&key.len())
                        && key
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                })
        })
        || R::DICTIONARIES.iter().any(|&(name, code)| {
            !dictionaries.insert(name)
                || !crate::dictionary::valid_code(code)
                || !R::FIELDS.iter().any(|field| {
                    field.name == name
                        && name != "id"
                        && field.kind == FieldType::Text
                        && !matches!(
                            field.control,
                            Some(
                                FieldControl::Component(_)
                                    | FieldControl::TreeSelect(_)
                                    | FieldControl::Cascader(_)
                                    | FieldControl::Region(_)
                            )
                        )
                        && field.collection_limit().is_none()
                        && field.write_rules.is_some()
                })
        })
        || R::OWNER_COLUMN.is_some_and(|key| {
            !valid(key)
                || key == "id"
                || R::FIELDS
                    .iter()
                    .any(|f| f.name == key && f.write_rules.is_some())
        })
        || R::BELONGS_TO.iter().any(|relation| {
            !relations.insert(relation.field)
                || !valid(relation.foreign_key)
                || !valid(relation.display)
                || relation.field == "id"
                || R::SEARCH.contains(&relation.field)
                || !R::FIELDS.iter().any(|f| {
                    f.name == relation.field
                        && f.kind == FieldType::Text
                        && f.collection_limit().is_none()
                        && f.options.is_none()
                        && !f.sortable
                        && !f.filterable
                        && f.write_rules.is_none()
                })
        })
        || !ActionState::valid::<R>(&grid)
        || !ActionDisplay::valid::<R>()
        || (R::QUEUED_IMPORT
            && (!R::IMPORT
                || form.is_empty()
                || form
                    .iter()
                    .any(|f| f.control == Some(FieldControl::Password))))
        || R::QUEUED_ACTIONS.iter().enumerate().any(|(index, name)| {
            R::VERSION_COLUMN.is_none()
                || !R::BULK_ACTIONS.contains(name)
                || R::EDIT_ACTIONS.contains(name)
                || R::PATH.len() + name.len() > 208
                || R::QUEUED_ACTIONS[..index].contains(name)
        })
        || R::BULK_ACTIONS
            .iter()
            .chain(R::EDIT_ACTIONS)
            .any(|name| !R::ACTIONS.iter().any(|a| a.name == *name))
        || !R::ABILITY.split('.').all(valid)
        || R::ABILITY == "admin"
        || R::ABILITY.starts_with("admin.")
        || R::ACTIONS
            .iter()
            .any(|a| !valid(a.name) || !actions.insert(a.name) || !a.valid_fields::<R>(valid))
        || R::FIELDS
            .iter()
            .any(|f| !valid(f.name) || !names.insert(f.name) || !f.valid_options())
        || !grid.iter().any(|f| f.name == "id")
        || !detail.iter().any(|f| f.name == "id")
        || form
            .iter()
            .any(|f| f.name == "id" || f.write_rules.is_none())
        || R::INLINE_EDIT.iter().enumerate().any(|(i, &name)| {
            R::TREE.is_some()
                || R::VERSION_COLUMN.is_none()
                || R::INLINE_EDIT[..i].contains(&name)
                || !grid.iter().any(|field| {
                    field.name == name
                        && field.collection_limit().is_none()
                        && field.kind != FieldType::Textarea
                        && field.conditions().is_empty()
                        && form.contains(field)
                })
        })
        || R::RANGE_FILTERS.iter().enumerate().any(|(i, &name)| {
            R::TREE.is_some()
                || R::RANGE_FILTERS[..i].contains(&name)
                || !grid.iter().any(|f| {
                    f.name == name && matches!(f.kind, FieldType::Integer | FieldType::Date)
                })
        })
        || R::SEARCH.iter().enumerate().any(|(i, &name)| {
            R::SEARCH[..i].contains(&name)
                || !grid.iter().any(|f| {
                    f.name == name
                        && f.collection_limit().is_none()
                        && matches!(
                            f.kind,
                            FieldType::Text
                                | FieldType::Email
                                | FieldType::Url
                                | FieldType::Textarea
                        )
                })
        })
        || !valid_selection(&grid)
        || !valid_selection(&form)
        || !valid_selection(&detail)
    {
        return Err(RoutingError::ExtensionRegistration {
            source: format!("管理资源 {} 的路径、主键或字段定义无效", R::PATH).into(),
        });
    }
    let registry = App::get_container()?.make::<Registry>()?;
    let mut bindings = registry.dictionaries();
    for &(name, code) in R::DICTIONARIES {
        let options = R::FIELDS
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| f.options);
        let binding = bindings.entry(code).or_default();
        if !binding.references.is_empty() && binding.options != options {
            return Err(RoutingError::ExtensionRegistration {
                source: format!("字典 {code} 绑定的固定选项不一致").into(),
            });
        }
        binding.references.push(name.into());
        binding.options = options;
    }
    if registry.has_resource(R::PATH)
        || registry
            .pages
            .read()
            .expect("后台页面注册表锁中毒")
            .contains_key(R::PATH)
    {
        return Err(RoutingError::ExtensionRegistration {
            source: format!("管理资源路径 {} 重复登记", R::PATH).into(),
        });
    }
    // 权限以资源前缀登记。即使路径不同，复用前缀也会让两个模块共享授权。
    if let Some((path, _)) = registry
        .entries
        .read()
        .expect("后台资源注册表锁中毒")
        .iter()
        .find(|(_, entry)| entry.ability == R::ABILITY)
    {
        return Err(RoutingError::ExtensionRegistration {
            source: format!(
                "管理资源 {} 的权限前缀 {} 已由 {path} 使用，请为每个资源指定独立的 ABILITY",
                R::PATH,
                R::ABILITY
            )
            .into(),
        });
    }
    let entry = Entry {
        protected,
        dictionaries: R::DICTIONARIES,
        fields: R::FIELDS,
        record_scope: R::OWNER_COLUMN.map(|_| scoped::<R> as RecordScope),
        owner_scopes: R::OWNER_SCOPES,
        personal_tasks: super::todos::is_personal::<R>(),
        bearer: R::BEARER,
        describe: super::openapi::describe::<R>,
        dashboard: if R::DASHBOARD_COUNT {
            Some(|actor| scoped::<R>(actor, Operation::Index))
        } else {
            None
        },
        label: R::LABEL,
        translations: R::TRANSLATIONS,
        menu_group: R::MENU_GROUP,
        ability: R::ABILITY,
        trash: R::DELETED_AT.is_some(),
        deletable: R::DELETABLE,
        writable: !form.is_empty(),
        export: cfg!(feature = "excel") && R::EXPORT,
        import: cfg!(feature = "excel") && R::IMPORT && !form.is_empty(),
        #[cfg(feature = "excel")]
        queued_import: R::QUEUED_IMPORT,
        actions: R::ACTIONS,
    };
    let gates = App::get_container()?.make::<openrust::auth::access::GateRegistry>()?;
    super::roles::define(&gates, entry.names());
    registry
        .entries
        .write()
        .expect("后台资源注册表锁中毒")
        .insert(R::PATH, entry);
    resource_routes::<R>(router, super::api_group(), false)?;
    #[cfg(feature = "sanctum")]
    if R::BEARER {
        resource_routes::<R>(router, crate::routes::token::group(), true)?;
    }
    Ok(())
}

fn resource_routes<R: Resource>(
    router: &mut Router,
    group: openrust::routing::RouteGroup,
    bearer: bool,
) -> Result<(), RoutingError> {
    let form = R::form();
    let path = format!("/{}", R::PATH);
    let item = format!("{path}/{{record}}");
    let ability = |op: &str| format!("{}.{op}", R::ABILITY);
    let prefix = if bearer { "admin.token" } else { "admin.api" };
    let name = |op: &str| format!("{prefix}.{}.{op}", R::PATH);
    router.group_with(group, |router| {
        #[cfg(feature = "excel")]
        if !bearer && (R::QUEUED_IMPORT || R::EXPORT) {
            excel::transfers::register::<R>(router)?;
        }
        #[cfg(feature = "excel")]
        if R::EXPORT {
            router
                .post(&format!("{path}/export"), excel::export::<R>)
                .name(&name("export"))
                .can(&ability("view_any"), &[])
                .can(&ability("export"), &[]);
        }
        #[cfg(feature = "excel")]
        if R::IMPORT && !form.is_empty() {
            router
                .post(&format!("{path}/import"), excel::import::<R>)
                .name(&name("import"))
                .can(&ability("create"), &[])
                .can(&ability("import"), &[]);
            router
                .post(&format!("{path}/import/template"), excel::template::<R>)
                .name(&name("import_template"))
                .can(&ability("create"), &[])
                .can(&ability("import"), &[]);
            router
                .post(&format!("{path}/import/preview"), excel::preview::<R>)
                .name(&name("import_preview"))
                .can(&ability("create"), &[])
                .can(&ability("import"), &[]);
            router
                .post(&format!("{path}/import/failures"), excel::failures::<R>)
                .name(&name("import_failures"))
                .can(&ability("create"), &[])
                .can(&ability("import"), &[]);
        }
        if R::TREE.and_then(|t| t.position).is_some() {
            router
                .post(&format!("{path}/reorder"), tree::reorder::<R>)
                .name(&name("reorder"))
                .can(&ability("view_any"), &[])
                .can(&ability("update"), &[]);
        }
        // Worker 以会话账号重新授权，不能把个人令牌的限制变成长期任务。
        if !bearer && !R::QUEUED_ACTIONS.is_empty() {
            actions::register::<R>()?;
            router
                .post(
                    &format!("{path}/bulk/{{action}}/batches"),
                    actions::enqueue::<R>,
                )
                .name(&name("enqueue"))
                .can(&ability("view_any"), &[]);
            router
                .get(
                    &format!("{path}/bulk/{{action}}/batches/{{batch}}"),
                    actions::status::<R>,
                )
                .name(&name("batch_status"))
                .can(&ability("view_any"), &[]);
        }
        if !R::BULK_ACTIONS.is_empty() {
            router
                .post(&format!("{path}/bulk/{{action}}"), bulk::<R>)
                .name(&name("bulk"));
        }
        if !R::ACTIONS.is_empty() {
            router
                .post(&format!("{item}/actions/{{action}}"), action::<R>)
                .name(&name("action"));
        }
        if R::DELETED_AT.is_some() {
            router
                .get(&format!("{path}/trash"), trash::<R>)
                .name(&name("trash"))
                .can(&ability("view_any"), &[])
                .can(&ability("view_trashed"), &[]);
            router
                .post(&format!("{item}/restore"), write::restore::<R>)
                .name(&name("restore_deleted"))
                .can(&ability("view_any"), &[])
                .can(&ability("view_trashed"), &[])
                .can(&ability("restore_deleted"), &[]);
            router
                .delete(&format!("{item}/force"), write::force::<R>)
                .name(&name("force_delete"))
                .can(&ability("view_any"), &[])
                .can(&ability("view_trashed"), &[])
                .can(&ability("delete"), &[])
                .can(&ability("force_delete"), &[]);
        }
        if !R::SELECTS.is_empty() {
            router
                .get(&format!("{path}/options/{{field}}"), select::options::<R>)
                .name(&name("options"))
                .can(&ability("view_any"), &[]);
        }
        router
            .get(&format!("/schemas{path}"), schema::<R>)
            .name(&name("schema"))
            .can(&ability("view_any"), &[]);
        router
            .get(&path, index::<R>)
            .name(&name("index"))
            .can(&ability("view_any"), &[]);
        router
            .get(&item, show::<R>)
            .name(&name("show"))
            .can(&ability("view"), &[]);
        if !bearer && !R::AUTOSAVE_FIELDS.is_empty() {
            let drafts = format!("{path}/drafts/{{draft}}");
            router
                .get(&drafts, autosave::handle::<R>)
                .name(&name("load_draft"))
                .can(&ability("view_any"), &[]);
            router
                .put(&drafts, autosave::handle::<R>)
                .name(&name("save_draft"))
                .can(&ability("view_any"), &[]);
            router
                .delete(&drafts, autosave::handle::<R>)
                .name(&name("discard_draft"))
                .can(&ability("view_any"), &[]);
        }
        if !form.is_empty() {
            router
                .post(&path, store::<R>)
                .name(&name("store"))
                .can(&ability("create"), &[]);
            router
                .patch(&item, update::<R>)
                .name(&name("update"))
                .can(&ability("update"), &[]);
        }
        if R::BULK_DELETE {
            router
                .post(&format!("{path}/bulk/delete"), write::destroy_many::<R>)
                .name(&name("bulk_delete"))
                .can(&ability("delete"), &[]);
        }
        if R::DELETABLE {
            router
                .delete(&item, destroy::<R>)
                .name(&name("destroy"))
                .can(&ability("delete"), &[]);
        }
        Ok(())
    })
}

pub async fn bulk_ids(request: &mut Request) -> Result<std::collections::BTreeSet<i64>, HttpError> {
    let body = request
        .json_field(None)
        .await?
        .ok_or_else(|| invalid("ids"))?;
    ids_from(
        body.as_object()
            .filter(|o| o.len() == 1)
            .and_then(|o| o.get("ids")),
    )
}

fn ids_from(input: Option<&Value>) -> Result<std::collections::BTreeSet<i64>, HttpError> {
    let values = input
        .and_then(Value::as_array)
        .filter(|v| (1..=100).contains(&v.len()))
        .ok_or_else(|| invalid("ids"))?;
    let mut ids = std::collections::BTreeSet::new();
    for value in values {
        if !ids.insert(
            value
                .as_i64()
                .filter(|v| *v > 0)
                .ok_or_else(|| invalid("ids"))?,
        ) {
            return Err(invalid("ids"));
        }
    }
    Ok(ids)
}

mod actions;
pub use actions::ScheduledAction;
use actions::{action, bulk};
pub(crate) use actions::{queue_identity, worker_gate};

#[derive(Default)]
struct FieldAccess {
    media_upload: bool,
    hidden: std::collections::BTreeSet<&'static str>,
    readonly: std::collections::BTreeSet<&'static str>,
    denies_create: bool,
}

impl FieldAccess {
    async fn for_request<R: Resource>(
        request: &mut Request,
        writing: bool,
    ) -> Result<Self, HttpError> {
        if R::PROTECTED_FIELDS.is_empty() && R::SELECTS.is_empty() {
            return Ok(Self::default());
        }
        Self::for_gate::<R>(&Gate::for_request(request).await?, writing).await
    }

    async fn for_gate<R: Resource>(
        gate: &openrust::auth::access::Gate,
        writing: bool,
    ) -> Result<Self, HttpError> {
        let mut access = Self::default();
        select::restrict::<R>(gate, &mut access).await?;
        if R::PROTECTED_FIELDS.is_empty() {
            return Ok(access);
        }
        let form = R::form();
        for &name in R::PROTECTED_FIELDS {
            let prefix = format!("{}.fields.{name}", R::ABILITY);
            if !gate.allows(&format!("{prefix}.read"), &[]).await? {
                access.hidden.insert(name);
            }
            if writing
                && (form.iter().any(|f| f.name == name)
                    || R::HAS_MANY.iter().any(|r| r.name == name)
                    || R::SELECTS.iter().any(|r| r.name == name))
                && (access.hidden.contains(name)
                    || !gate.allows(&format!("{prefix}.write"), &[]).await?)
            {
                access.readonly.insert(name);
            }
        }
        access.denies_create = writing
            && form.iter().any(|f| {
                access.readonly.contains(f.name)
                    && f.write_rules
                        .is_some_and(|rules| rules.split('|').any(|r| r == "required"))
            });
        Ok(access)
    }

    fn readable(&self, mut fields: Vec<&'static Field>) -> Vec<&'static Field> {
        fields.retain(|f| !self.hidden.contains(f.name));
        fields
    }

    fn check(&self, data: &Value, patch: bool) -> Result<(), HttpError> {
        if (!patch && self.denies_create)
            || self.readonly.iter().any(|name| data.get(*name).is_some())
        {
            return Err(openrust::abort(403).into());
        }
        Ok(())
    }
}

fn translated(key: &str, fallback: &str) -> Result<String, HttpError> {
    let text = openrust::support::facades::Lang::get(key, &BTreeMap::new(), None)?;
    Ok(if text == key {
        fallback.to_owned()
    } else {
        text
    })
}

/// 只修改当前请求的展示文本。站点字典稍后覆盖模块的默认选项。
fn translate_fields<R: Resource>(
    prefix: &str,
    fields: &mut Value,
    form: &mut Value,
) -> Result<(), HttpError> {
    for (index, field) in R::FIELDS.iter().enumerate() {
        let name = field.name;
        fields[index]["label"] =
            json!(translated(&format!("{prefix}.fields.{name}"), field.label)?);
        if let Some(options) = field.options {
            let mut labels = Vec::with_capacity(options.len());
            for (i, (key, default)) in options.iter().enumerate() {
                let label = translated(&format!("{prefix}.options.{name}.{key}"), default)?;
                fields[index]["options"][i][1] = json!(label);
                labels.push(label);
            }
            if let Some(prop) = form["properties"].get_mut(name) {
                prop["x-enum-labels"] = json!(labels);
            }
        }
    }
    Ok(())
}

async fn permits_all(
    gate: &openrust::auth::access::Gate,
    abilities: &[&str],
) -> Result<bool, HttpError> {
    for ability in abilities {
        if !gate.allows(ability, &[]).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn schema<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let access = FieldAccess::for_request::<R>(request, true).await?;
        let gate = Gate::for_request(request).await?;
        let session = !request
            .route_name()
            .is_some_and(|name| name.starts_with("admin.token."));
        let mut actions = Vec::new();
        let mut custom = Vec::new();
        for action in R::ACTIONS {
            if R::EDIT_ACTIONS.contains(&action.name)
                && (!access.readonly.is_empty()
                    || !gate.allows(&format!("{}.update", R::ABILITY), &[]).await?)
            {
                continue;
            }
            if gate
                .allows(&format!("{}.{}", R::ABILITY, action.name), &[])
                .await?
                && permits_all(&gate, R::action_abilities(action.name)).await?
            {
                let mut item = json!({"name":action.name,"label":action.translated_label(R::TRANSLATIONS)?,"bulk":R::BULK_ACTIONS.contains(&action.name)});
                if session
                    && R::QUEUED_ACTIONS.contains(&action.name)
                    && gate
                        .allows(&format!("{}.view_any", R::ABILITY), &[])
                        .await?
                {
                    item["queued"] = json!(true);
                }
                if let Some(display) = R::ACTION_DISPLAY.iter().find(|d| d.action == action.name) {
                    item["on_edit"] = json!(display.on_edit);
                    if let Some(icon) = display.icon {
                        item["icon"] = json!(icon);
                    }
                    if let Some(default) = display.confirmation {
                        item["confirmation"] = match R::TRANSLATIONS {
                            Some(prefix) => json!(translated(
                                &format!("{prefix}.actions.{}.confirmation", action.name),
                                default
                            )?),
                            None => json!(default),
                        };
                    }
                }
                if let Some(state) = ActionState::for_action::<R>(action.name) {
                    item["state"] = json!(state);
                }
                if !action.fields.is_empty() {
                    item["fields"] = json!(action.fields);
                    item["form"] = action.form::<R>();
                    if let Some(prefix) = R::TRANSLATIONS {
                        for (index, field) in action.fields.iter().enumerate() {
                            let key =
                                format!("{prefix}.actions.{}.fields.{}", action.name, field.name);
                            let text = translated(&key, field.label)?;
                            item["fields"][index]["label"] = json!(text);
                            item["form"]["properties"][field.name]["title"] = json!(text);
                        }
                    }
                }
                custom.push(item);
            }
        }
        if R::DELETED_AT.is_some()
            && gate
                .allows(&format!("{}.view_trashed", R::ABILITY), &[])
                .await?
        {
            actions.push("view_trashed");
            for action in ["restore_deleted", "force_delete"] {
                if gate
                    .allows(&format!("{}.{action}", R::ABILITY), &[])
                    .await?
                    && (action != "force_delete"
                        || gate.allows(&format!("{}.delete", R::ABILITY), &[]).await?)
                {
                    actions.push(action);
                }
            }
        }
        let mut selection = R::form();
        selection.retain(|f| !access.readonly.contains(f.name));
        let writable: Vec<_> = selection.iter().map(|f| f.name).collect();
        for action in ["view", "create", "update", "delete"] {
            if (action == "create" && access.denies_create) || (action == "delete" && !R::DELETABLE)
            {
                continue;
            }
            if writable.is_empty() && matches!(action, "create" | "update") {
                continue;
            }
            if gate
                .allows(&format!("{}.{action}", R::ABILITY), &[])
                .await?
            {
                actions.push(action);
            }
        }
        if cfg!(feature = "excel") {
            for (enabled, op) in [
                (R::EXPORT, "export"),
                (R::IMPORT && actions.contains(&"create"), "import"),
            ] {
                if enabled && gate.allows(&format!("{}.{op}", R::ABILITY), &[]).await? {
                    actions.push(op);
                }
            }
        }
        let user = actor(request).await?;
        let view = actions.contains(&"view");
        let detail: Vec<_> = access
            .readable(R::detail())
            .iter()
            .map(|field| field.name)
            .collect();
        let detail_sections = if view {
            layout::sections::<R>(
                R::DETAIL_SECTIONS.unwrap_or(R::FORM_SECTIONS),
                &detail,
                &access,
            )?
        } else {
            Vec::new()
        };
        let import_history = session
            && R::QUEUED_IMPORT
            && cfg!(feature = "excel")
            && gate
                .allows(&format!("{}.view_any", R::ABILITY), &[])
                .await?
            && gate.allows(&format!("{}.import", R::ABILITY), &[]).await?;
        let queued_export = session
            && cfg!(feature = "excel")
            && R::EXPORT
            && actions.contains(&"export")
            && actions::queued::queue_identity(request).is_ok();
        let queued_import = import_history
            && actions.contains(&"import")
            && actions::queued::queue_identity(request).is_ok();
        let autosave: Vec<_> = R::AUTOSAVE_FIELDS
            .iter()
            .copied()
            .filter(|name| session && writable.contains(name) && !access.hidden.contains(name))
            .collect();
        let inline_edit: Vec<_> = R::INLINE_EDIT
            .iter()
            .copied()
            .filter(|name| {
                view && actions.contains(&"update")
                    && writable.contains(name)
                    && !access.hidden.contains(name)
            })
            .collect();
        let registry = App::make::<Registry>().await?;
        let mut slots = BTreeMap::new();
        for (slot, allowed) in [
            (ResourceSlot::Header, true),
            (ResourceSlot::Toolbar, true),
            (ResourceSlot::Create, actions.contains(&"create")),
            (ResourceSlot::Edit, view && actions.contains(&"update")),
            (ResourceSlot::Detail, view),
        ] {
            if allowed {
                let blocks = registry.blocks::<R>(slot, &user);
                if !blocks.is_empty() {
                    slots.insert(slot, blocks);
                }
            }
        }
        let mut fields = json!(R::FIELDS);
        let mut form = super::openapi::fields::<R>(selection, true, false);
        if let Some(prefix) = R::TRANSLATIONS {
            translate_fields::<R>(prefix, &mut fields, &mut form)?;
        }
        crate::dictionary::project::<R>(&mut fields, &mut form).await?;
        if let Some(fields) = fields.as_array_mut() {
            fields.retain(|field| {
                !access
                    .hidden
                    .contains(field["name"].as_str().unwrap_or_default())
            });
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({
                "version":1,"resource":R::PATH,"soft_deletes":R::DELETED_AT.is_some(),"bulk_delete":R::BULK_DELETE && actions.contains(&"delete"),"fields":fields,"actions":actions,
                "tree":R::TREE,"reorder":R::TREE.and_then(|t|t.position).is_some(),
                "version_column":R::VERSION_COLUMN,"slots":slots,"children":children::metadata::<R>(&access)?,"selects":select::metadata::<R>(&access)?,
                "form":form,"sections":layout::sections::<R>(R::FORM_SECTIONS,&writable,&access)?,
                "create_layout":R::CREATE_LAYOUT,"edit_layout":R::EDIT_LAYOUT,
                "grid":access.readable(R::grid()).iter().map(|f|f.name).collect::<Vec<_>>(),
                "detail":detail,"detail_sections":detail_sections,
                "autosave":autosave,"inline_edit":inline_edit,"queued_import":queued_import,"queued_export":queued_export,"import_history":import_history,
                "writable":writable,"searchable":R::SEARCH.iter().any(|name|!access.hidden.contains(name)),"custom":custom,
                "search_columns":R::SEARCH.iter().copied().filter(|name|!access.hidden.contains(name)).collect::<Vec<_>>(),
                "range_filters":R::RANGE_FILTERS.iter().copied().filter(|name|!access.hidden.contains(name)).collect::<Vec<_>>()
            })),
        ).map(|response| response.with_header("cache-control","private, no-store"))
    })
}

fn invalid(key: &str) -> HttpError {
    openrust::abort_with(422, format!("参数不符合资源定义：{key}")).into()
}

pub(crate) fn project<R: Resource>(row: &Row, fields: &[&Field]) -> Result<Value, HttpError> {
    let mut data = serde_json::Map::new();
    for field in fields {
        if R::BELONGS_TO.iter().any(|r| r.field == field.name) {
            continue;
        }
        // SQLite 与 MySQL 的布尔列可能以整数返回，展示和局部校验统一按声明解码。
        if field.kind == FieldType::Boolean {
            data.insert(
                field.name.into(),
                json!(row.try_get::<Option<bool>>(field.name)?),
            );
            continue;
        }
        let value = match row.get(field.name) {
            Some(DbValue::Integer(n)) => json!(n),
            Some(DbValue::Unsigned(n)) => json!(n),
            Some(DbValue::Text(s)) => json!(s),
            Some(DbValue::Bool(b)) => json!(b),
            Some(DbValue::Null) => Value::Null,
            _ => return Err(openrust::abort_with(500, "资源字段类型不受支持").into()),
        };
        data.insert(field.name.into(), field.decode_column(value)?);
    }
    Ok(Value::Object(data))
}

fn bad_record() -> HttpError {
    openrust::abort(404).into()
}

async fn actor(request: &mut Request) -> Result<Value, HttpError> {
    Ok(openrust::auth::user_id(request)
        .await?
        .ok_or_else(openrust::auth::unauthenticated)?
        .0)
}

fn record(request: &Request) -> Result<i64, HttpError> {
    request
        .route("record")
        .and_then(|s| s.parse().ok())
        .filter(|id| *id > 0)
        .ok_or_else(bad_record)
}

fn listing<R: Resource>(
    mut query: Builder<'static>,
    params: &Value,
    grid: &[&Field],
    user: &Value,
    access: &FieldAccess,
) -> Result<Builder<'static>, HttpError> {
    // 业务范围可以含 OR。先整体分组，所有筛选都要约束每个分支。
    query = query.group_predicates();
    if let Some(filters) = params.get("related") {
        query = select::filter::<R>(query, filters, user, access)?;
    }
    if let Some(value) = params.get("search") {
        let mut columns = R::SEARCH
            .iter()
            .copied()
            .filter(|name| grid.iter().any(|field| field.name == *name));
        let first = columns.next().ok_or_else(|| invalid("search"))?;
        let text = value
            .as_str()
            .filter(|s| s.len() <= 512)
            .ok_or_else(|| invalid("search"))?;
        let pattern = format!("%{text}%");
        // 搜索条件必须位于同一组内，不能用第二列的 OR 越过作者、组织或回收站范围。
        query = query.where_nested(|group| {
            columns.fold(group.where_like(first, &pattern, false), |group, field| {
                group.or_where_like(field, &pattern, false)
            })
        });
    }
    // 仅逐列关键词可切换为并集。先校验每一列的读权限，再将整组附加到授权范围。
    let any = match params.get("match_mode") {
        None => false,
        Some(mode) if params.get("match").is_some() && mode == "all" => false,
        Some(mode) if params.get("match").is_some() && mode == "any" => true,
        Some(_) => return Err(invalid("match_mode")),
    };
    if let Some(terms) = params.get("match") {
        let terms = terms
            .as_object()
            .filter(|terms| !terms.is_empty())
            .ok_or_else(|| invalid("match"))?;
        let mut conditions = Vec::with_capacity(terms.len());
        for (name, term) in terms {
            let field = grid
                .iter()
                .find(|f| f.name == name && R::SEARCH.contains(&f.name))
                .ok_or_else(|| invalid("match"))?;
            let text = term
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 512)
                .ok_or_else(|| invalid("match"))?;
            conditions.push((field.name, format!("%{text}%")));
        }
        query = query.where_nested(|group| {
            conditions
                .into_iter()
                .enumerate()
                .fold(group, |group, (index, (field, pattern))| {
                    if any && index > 0 {
                        group.or_where_like(field, &pattern, false)
                    } else {
                        group.where_like(field, &pattern, false)
                    }
                })
        });
    }
    if let Some(filters) = params.get("filter") {
        for (name, value) in filters.as_object().ok_or_else(|| invalid("filter"))? {
            let field = grid
                .iter()
                .find(|f| f.name == name && f.filterable)
                .ok_or_else(|| invalid("filter"))?;
            let value = value.as_str().ok_or_else(|| invalid("filter"))?;
            if !field.allows_option(value) {
                return Err(invalid("filter"));
            }
            // 查询参数都是文本，按字段声明绑定，避免跨库依赖隐式类型转换。
            query = match field.kind {
                FieldType::Boolean => {
                    let flag = match value {
                        "true" | "1" => true,
                        "false" | "0" => false,
                        _ => return Err(invalid("filter")),
                    };
                    query.r#where(field.name, "=", flag)
                }
                FieldType::Integer => {
                    let number = value.parse::<i64>().map_err(|_| invalid("filter"))?;
                    query.r#where(field.name, "=", number)
                }
                _ => query.r#where(field.name, "=", value),
            };
        }
    }
    let mut minima = BTreeMap::new();
    let mut earliest = BTreeMap::new();
    for (key, op) in [("min", ">="), ("max", "<=")] {
        let Some(bounds) = params.get(key) else {
            continue;
        };
        for (name, value) in bounds.as_object().ok_or_else(|| invalid(key))? {
            let field = grid
                .iter()
                .find(|field| field.name == name && R::RANGE_FILTERS.contains(&field.name))
                .ok_or_else(|| invalid(key))?;
            if field.kind == FieldType::Date {
                let text = value.as_str().ok_or_else(|| invalid(key))?;
                let day = text
                    .parse::<jiff::civil::Date>()
                    .ok()
                    .filter(|day| day.year() > 0 && day.to_string() == text)
                    .ok_or_else(|| invalid(key))?;
                if key == "min" {
                    earliest.insert(field.name, day);
                } else if earliest.get(field.name).is_some_and(|start| *start > day) {
                    return Err(invalid(key));
                }
                query = query.r#where(field.name, op, text);
                continue;
            }
            let bound = value
                .as_str()
                .and_then(|s| s.parse::<i64>().ok().filter(|n| n.to_string() == s))
                .ok_or_else(|| invalid(key))?;
            if key == "min" {
                minima.insert(field.name, bound);
            } else if minima.get(field.name).is_some_and(|min| *min > bound) {
                return Err(invalid(key));
            }
            query = query.r#where(field.name, op, bound);
        }
    }
    let sort = match params.get("sort") {
        Some(v) => v.as_str().ok_or_else(|| invalid("sort"))?,
        None => "id",
    };
    let column = sort.strip_prefix('-').unwrap_or(sort);
    let field = grid
        .iter()
        .find(|f| f.name == column && (f.sortable || params.get("sort").is_none()))
        .ok_or_else(|| invalid("sort"))?;

    query = query.order_by_column(
        field.name,
        if sort.starts_with('-') { "desc" } else { "asc" },
    );
    if column != "id" {
        query = query.order_by_column("id", "asc");
    }
    Ok(query)
}

pub fn pagination(params: &Value) -> Result<(u64, u64, u64), HttpError> {
    let number = |key: &str, default: u64| match params.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid(key)),
    };
    let page = number("page", 1)?;
    let per_page = number("per_page", 20)?;
    if per_page > 100 {
        return Err(invalid("per_page"));
    }
    let offset = (page - 1)
        .checked_mul(per_page)
        .filter(|n| *n <= i64::MAX as u64)
        .ok_or_else(|| invalid("page"))?;
    Ok((page, per_page, offset))
}

fn index<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    list::<R>(request, Operation::Index)
}
fn trash<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    list::<R>(request, Operation::ViewTrashed)
}
// 保持响应原值可编辑，附加的展示值使用业务列名不能包含的 $ 前缀。
fn display<R: Resource>(data: &mut [Value], fields: &[&Field]) {
    for row in data {
        let labels = fields
            .iter()
            .filter_map(|field| {
                let value = row.get(field.name).filter(|v| !v.is_null())?;
                R::display(field, value).map(|label| (field.name.to_owned(), Value::String(label)))
            })
            .collect::<serde_json::Map<_, _>>();
        if !labels.is_empty() {
            row["$display"] = Value::Object(labels);
        }
    }
}

fn list<R: Resource>(
    request: &mut Request,
    operation: Operation,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let query = scoped::<R>(&user, operation)?;
        let access = FieldAccess::for_request::<R>(request, false).await?;
        let grid = access.readable(R::grid());
        let params = request.query(None)?.unwrap_or_default();
        if R::TREE.is_some() && params.get("tree").and_then(Value::as_str) == Some("1") {
            let query = match R::TREE.and_then(|tree| tree.position) {
                Some(column) => query.order_by_column(column, "asc"),
                None => query,
            };
            let rows = query
                .select(crate::relation::columns::<R>(&grid))
                .order_by_column("id", "asc")
                .get_rows()
                .await?;
            let total = rows.len() as u64;
            let mut data = crate::relation::project::<R>(&user, rows, &grid).await?;
            display::<R>(&mut data, &grid);
            let mut response = ApiResult::success(data).with_meta(PageMeta {
                page: 1,
                per_page: total.max(1),
                total,
                total_pages: u64::from(total > 0),
            });
            // 编辑、排序和补全祖先需要完整的可见树。另取直接匹配的主键，不逐行加载关联。
            if let Some(related) = params.get("related")
                && R::SELECTS.iter().any(|s| s.filter_only)
            {
                let ids =
                    select::filter::<R>(scoped::<R>(&user, operation)?, related, &user, &access)?
                        .select(["id"])
                        .order_by("id")
                        .get_rows()
                        .await?
                        .iter()
                        .map(|r| r.try_get::<i64>("id"))
                        .collect::<Result<Vec<_>, _>>()?;
                response = response.with_field("matched_ids", json!(ids));
            }
            return Response::json(StatusCode::OK, response);
        }
        let (page, per_page, offset) = pagination(&params)?;
        let mut query = listing::<R>(query, &params, &grid, &user, &access)?;
        let db = query.get_connection()?;
        let total = query.clone_query().count_column("*").await?;
        let rows = query
            .select(crate::relation::columns::<R>(&grid))
            .offset(offset)
            .limit(per_page)
            .get_rows()
            .await?;
        let mut data = crate::relation::project::<R>(&user, rows, &grid).await?;
        display::<R>(&mut data, &grid);
        select::thumbnails::<R>(&db, &user, &access, &mut data).await?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(data).with_meta(PageMeta {
                page,
                per_page,
                total,
                total_pages: total.div_ceil(per_page),
            }),
        )
    })
}

fn show<R: Resource>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let access = FieldAccess::for_request::<R>(request, false).await?;
        let detail = access.readable(R::detail());
        let user = actor(request).await?;
        let query = scoped::<R>(&user, Operation::Show)?;
        let db = query.get_connection()?;
        let mut columns = crate::relation::columns::<R>(&detail);
        columns.extend(
            R::SELECTS
                .iter()
                .filter(|s| matches!(s.link, Link::BelongsTo) && !access.hidden.contains(s.name))
                .map(|s| s.name),
        );
        let row = query
            .select(columns)
            .r#where("id", "=", record(request)?)
            .first_row()
            .await?
            .ok_or_else(bad_record)?;
        let mut selected = json!({});
        let labels = select::load::<R>(&db, &user, &access, &row, &mut selected).await?;
        let mut data = crate::relation::project::<R>(&user, vec![row], &detail).await?;
        display::<R>(&mut data, &detail);
        #[cfg(feature = "activitylog")]
        let record_id = record(request)?;
        let mut record = data.pop().ok_or_else(bad_record)?;
        if let (Some(out), Value::Object(fields)) = (record.as_object_mut(), selected) {
            out.extend(fields);
        }
        children::load::<R>(&db, &access, &mut record).await?;
        // 避免多条查询之间出现新修订，导致详情混入另一版本的子项。
        if (!R::HAS_MANY.is_empty() || !R::SELECTS.is_empty())
            && let Some(column) = R::VERSION_COLUMN
            && !scoped::<R>(&user, Operation::Show)?
                .r#where("id", "=", record["id"].as_i64().ok_or_else(bad_record)?)
                .r#where(column, "=", record[column].as_i64().ok_or_else(bad_record)?)
                .exists()
                .await?
        {
            return Err(version::conflict());
        }
        let args = request.query(None)?;
        let blocks = args
            .as_ref()
            .and_then(|args| args.get("blocks"))
            .and_then(Value::as_str)
            == Some("1");
        let cursor = args
            .as_ref()
            .and_then(|args| args.get("block_cursor"))
            .map(|raw| {
                if !blocks {
                    return Err(invalid("block_cursor"));
                }
                Cursor::from_encoded(raw.as_str().ok_or_else(|| invalid("block_cursor"))?)
                    .map_err(|_| invalid("block_cursor"))
            })
            .transpose()?;
        let response = if blocks {
            let (blocks, next) = if R::BLOCK_ABILITIES.is_empty()
                || permits_all(&Gate::for_request(request).await?, R::BLOCK_ABILITIES).await?
            {
                R::record_block_page(&user, &record, cursor).await?
            } else if cursor.is_some() {
                return Err(openrust::abort(403).into());
            } else {
                (Vec::new(), None)
            };
            let mut response = ApiResult::success(record).with_field("blocks", json!(blocks));
            if let Some(next) = next {
                response = response.with_field("next_block_cursor", json!(next));
            }
            #[cfg(feature = "activitylog")]
            let response = if Gate::allows(request, "admin.audit.view", &[]).await? {
                response.with_field("history", crate::audit::history::<R>(record_id).await?)
            } else {
                response
            };
            response
        } else {
            ApiResult::success(record)
        };
        let response = if labels != json!({}) {
            response.with_field("related", labels)
        } else {
            response
        };
        Response::json(StatusCode::OK, response)
    })
}

async fn input<R: Resource>(
    request: &mut Request,
    user: &Value,
    data: Value,
    patch: bool,
) -> Result<Prepared, HttpError> {
    let access = FieldAccess::for_request::<R>(request, true).await?;
    prepare_input::<R>(&access, user, data, patch).await
}

async fn prepare_input<R: Resource>(
    access: &FieldAccess,
    user: &Value,
    data: Value,
    patch: bool,
) -> Result<Prepared, HttpError> {
    access.check(&data, patch)?;
    let mut data = data;
    let mut nested = children::extract::<R>(&mut data, patch).await?;
    select::extract::<R>(&mut data, &mut nested)?;
    let mut result = if patch && data == json!({}) && nested != json!({}) {
        Prepared {
            input: data,
            values: Values::new(),
        }
    } else {
        prepare::<R>(user, data, patch).await?
    };
    if let (Some(out), Value::Object(values)) = (result.input.as_object_mut(), nested) {
        out.extend(values);
    }
    Ok(result)
}

struct Prepared {
    input: Value,
    values: Values,
}

async fn prepare<R: Resource>(
    user: &Value,
    mut data: Value,
    patch: bool,
) -> Result<Prepared, HttpError> {
    let fields = data.as_object_mut().ok_or_else(|| invalid("body"))?;
    let empty = fields.is_empty();
    let form = R::form();
    let rules: BTreeMap<_, _> = form
        .iter()
        .filter_map(|f| f.write_rules.map(|r| (f.name, r)))
        .collect();
    if fields.keys().any(|k| !rules.contains_key(k.as_str())) {
        return Err(invalid("body"));
    }
    let operation = if patch {
        Operation::Update
    } else {
        Operation::Create
    };
    for field in &form {
        // 密码只交给内置策略和哈希服务，不能作为普通字段交给资源回调。
        if field.hidden_input() {
            let initial = field.initial.ok_or_else(|| invalid(field.name))?;
            if let Some(value) = fields.get(field.name)
                && (patch || value.as_str() != Some(initial))
            {
                return Err(invalid(field.name));
            }
            if !patch {
                fields.insert(field.name.to_owned(), json!(initial));
            }
            continue;
        }
        if field.control != Some(FieldControl::Password)
            && let Some(value) = fields.get_mut(field.name)
        {
            R::before_validate(user, operation, field, value)?;
        }
    }
    let mut rules = RuleSet::parse(
        rules
            .into_iter()
            .filter(|(key, _)| !patch || fields.contains_key(*key)),
    )?;
    for field in &form {
        if fields.contains_key(field.name) {
            rules = field.with_constraints(rules, patch.then_some(&*fields))?;
            if let Some((_, code)) = R::DICTIONARIES.iter().find(|(name, _)| *name == field.name)
                && !(field.allows_null() && fields[field.name].is_null())
            {
                let key = fields[field.name]
                    .as_str()
                    .ok_or_else(|| invalid(field.name))?;
                if !crate::dictionary::accepts(code, key, field.options.is_some()).await? {
                    return Err(invalid(field.name));
                }
            }
        }
    }
    let password = form
        .iter()
        .any(|f| f.control == Some(FieldControl::Password))
        && fields.contains_key("password");
    if password {
        if fields["password"]
            .as_str()
            .is_none_or(|s| s.is_empty() || s.len() > 72 || s.contains(char::from(0)))
        {
            return Err(invalid("password"));
        }
        rules = rules.append_field(
            "password",
            [crate::security::current().await?.password_rule()],
        )?;
    }
    let mut input = Validator::make(Data::new(data)?, rules)?
        .validate()
        .await?
        .into_value();
    // 先给创建表单返回具体必填项。隐藏字段的默认值不能使空请求变为有效写入。
    if empty {
        return Err(invalid("body"));
    }
    let mut values = Values::new();
    if password {
        let Some(Value::String(secret)) =
            input.as_object_mut().and_then(|map| map.remove("password"))
        else {
            return Err(invalid("password"));
        };
        let hashed = openrust::support::facades::Hash::make(&secret, &Default::default())
            .await
            .map_err(|_| openrust::abort(500))?;
        values = values.set("password", hashed);
    }
    for (name, value) in input.as_object().ok_or_else(|| invalid("body"))? {
        values = match value {
            Value::Null if form.iter().any(|f| f.name == name && f.allows_null()) => {
                values.set(name, DbValue::Null)
            }
            Value::Array(_)
                if form
                    .iter()
                    .any(|f| f.name == name && f.collection_limit().is_some()) =>
            {
                values.set(name, value.to_string())
            }
            Value::String(s) => values.set(name, s.clone()),
            Value::Bool(b) => values.set(name, *b),
            Value::Number(n) => values.set(name, n.as_i64().ok_or_else(|| invalid(name))?),
            _ => return Err(invalid(name)),
        };
    }
    if values.is_empty() {
        return Err(invalid("body"));
    }
    Ok(Prepared { input, values })
}

mod tree;
mod version;
pub use tree::Tree;
mod write;
pub use write::{Change, ResourceChanged};
use write::{destroy, store, update};

pub(crate) mod categories;
pub(crate) mod page;
pub(crate) mod relation;
