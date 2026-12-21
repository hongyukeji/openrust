//! 从登记的资源导出数据接口。导出过程不查询业务表，也不执行用户请求。
use crate::{Field, FieldControl, FieldType, Resource, resources::Registry};
use openrust::{
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    foundation::Application,
    support::facades::{Artisan, Url},
};
use serde_json::{Value, json};

mod announcements;
mod deliveries;
mod dictionaries;
mod inbox;
mod jobs;
mod media;
mod message_templates;
mod navigation;
mod organization;
mod roles;
mod session;
mod team_tasks;
#[cfg(feature = "excel")]
mod transfers;

fn bearer_document(doc: &mut Value, me: &str) -> Result<(), ConsoleError> {
    let base = me
        .strip_suffix("/admin/v1/me")
        .ok_or_else(|| ConsoleError::new("无法解析后台路由前缀"))?;
    doc["servers"][0]["url"] = json!(format!("{base}/admin/token/v1"));
    doc["components"]["securitySchemes"]["personalToken"] =
        json!({"type":"http","scheme":"bearer"});
    doc["security"] = json!([{"personalToken":[]}]);
    let paths = doc["paths"]
        .as_object_mut()
        .ok_or_else(|| ConsoleError::new("后台契约路径无效"))?;
    if paths.is_empty() {
        return Err(ConsoleError::new("没有开放个人令牌访问的管理资源"));
    }
    for group in paths.values_mut().filter_map(Value::as_object_mut) {
        for op in group.values_mut().filter(|v| v.is_object()) {
            if let Some(parameters) = op.get_mut("parameters").and_then(Value::as_array_mut) {
                parameters.retain(|p| p["in"] != "header" || p["name"] != "X-CSRF-TOKEN");
            }
        }
    }
    Ok(())
}

struct Export(CommandDefinition);

pub fn commands() -> Result<(), ConsoleError> {
    Artisan::add(Box::new(Export(CommandDefinition::new(
        clap::Command::new("admin:openapi")
            .arg(
                clap::Arg::new("bearer")
                    .long("bearer")
                    .action(clap::ArgAction::SetTrue)
                    .help("仅导出允许 Sanctum 个人令牌访问的资源"),
            )
            .about("将管理资源的 OpenAPI 3.1 契约输出到标准输出"),
    ))))
}

impl ArtisanCommand for Export {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let registry = app
                .make::<Registry>()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let me = Url::route("admin.api.me", &[], false)
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let bearer = input.option("bearer") == Some(json!(true));
            let mut document = json!({
                "openapi":"3.1.0", "info":{"title":"OpenRust Admin", "version":"1"},
                "servers":[{"url":me.trim_end_matches("/me")}], "paths":registry.paths(bearer),
                "components":{"schemas":{"PageMeta":{
                    "type":"object","required":["page","per_page","total","total_pages"],
                    "properties":{"page":{"type":"integer"},"per_page":{"type":"integer"},
                        "total":{"type":"integer"},"total_pages":{"type":"integer"}}
                }}}
            });
            if bearer {
                bearer_document(&mut document, &me)?;
            } else {
                let host =
                    crate::session::host_login().map_err(|e| ConsoleError::new(e.to_string()))?;
                session::describe(&mut document, host);
                media::describe(&mut document["paths"]);
                navigation::describe(&mut document);
                roles::describe(&mut document);
                team_tasks::describe(&mut document["paths"]);
                announcements::describe(&mut document["paths"]);
                message_templates::describe(&mut document["paths"]);
                deliveries::describe(&mut document["paths"]);
                #[cfg(feature = "excel")]
                transfers::history(&mut document["paths"]);
                organization::describe(&mut document);
                dictionaries::describe(&mut document);
                inbox::describe(&mut document["paths"]);
                describe_cache(&mut document["paths"]);
                jobs::describe(&mut document["paths"]);
            }
            describe_errors(&mut document);
            output
                .write_raw(&format!("{document}\n"))
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            Ok(0)
        })
    }
}

/// 为所有已声明的失败状态补齐框架 JSON 契约，保留端点自己的响应格式。
fn describe_errors(document: &mut Value) {
    document["components"]["schemas"]["ApiError"] = json!({
        "type":"object", "required":["success","code","message"],
        "properties":{
            "success":{"type":"boolean","const":false},
            "code":{"type":"string"},
            "message":{"type":"string"},
            "errors":{"type":"object","additionalProperties":{"type":"array","items":{"type":"string"}}}
        }
    });
    let Some(paths) = document["paths"].as_object_mut() else {
        return;
    };
    for operation in paths
        .values_mut()
        .filter_map(Value::as_object_mut)
        .flat_map(|path| path.values_mut())
    {
        let Some(responses) = operation
            .get_mut("responses")
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        for (status, response) in responses {
            if matches!(status.parse::<u16>(), Ok(400..=599))
                && response.get("content").is_none()
                && response.get("description").is_some()
            {
                response["content"] =
                    json!({"application/json":{"schema":{"$ref":"#/components/schemas/ApiError"}}});
            }
        }
    }
}

fn choices(field: &Field, schema: &mut Value) {
    if let Some(options) = field.options {
        if matches!(
            field.control,
            Some(
                FieldControl::TreeSelect(_)
                    | FieldControl::Cascader(_)
                    | FieldControl::Region(_)
                    | FieldControl::IconPicker
            )
        ) {
            schema["x-admin-control"] = json!(field.control);
        }
        if matches!(field.control, Some(FieldControl::Region(_))) {
            schema["x-admin-region-options"] = json!(options);
        }
        let options = field.selectable_options().copied().collect::<Vec<_>>();
        schema["enum"] = json!(options.iter().map(|(key, _)| key).collect::<Vec<_>>());
        schema["x-enum-labels"] = json!(options.iter().map(|(_, label)| label).collect::<Vec<_>>());
    }
}

pub(crate) fn fields<R: Resource>(selection: Vec<&Field>, write: bool, patch: bool) -> Value {
    field_schema::<R>(selection, write, patch, true)
}

pub(crate) fn field_schema<R: Resource>(
    selection: Vec<&Field>,
    write: bool,
    patch: bool,
    parent: bool,
) -> Value {
    schema_for(
        selection,
        write,
        patch,
        parent.then_some(ResourceFields {
            ability: R::ABILITY,
            protected: R::PROTECTED_FIELDS,
            dictionaries: R::DICTIONARIES,
            relations: R::BELONGS_TO,
        }),
    )
}

struct ResourceFields {
    ability: &'static str,
    protected: &'static [&'static str],
    dictionaries: &'static [(&'static str, &'static str)],
    relations: &'static [crate::BelongsTo],
}

pub(crate) fn tool_form(fields: &[Field]) -> Value {
    let mut schema = schema_for(fields.iter().collect(), true, false, None);
    if let Some(obj) = schema.as_object_mut() {
        obj.remove("minProperties");
    }
    schema
}

fn schema_for(
    selection: Vec<&Field>,
    write: bool,
    patch: bool,
    resource: Option<ResourceFields>,
) -> Value {
    let parent = resource.is_some();
    let mut schema = json!({"type":"object","additionalProperties":false,"properties":{}});
    let mut required = Vec::new();
    let mut cases = Vec::new();
    for f in &selection {
        if f.control == Some(FieldControl::Hidden) {
            if write && !patch {
                schema["properties"][f.name] = json!({"type":"string","const":f.initial,"default":f.initial,
                    "x-admin-control":"hidden","x-admin-initial":f.initial});
            }
            continue;
        }
        let conditions = f.conditions();
        if (write && !patch) || !parent {
            let typed: Vec<_> = conditions
                .iter()
                .filter_map(|(other, value)| {
                    let source = selection.iter().find(|s| s.name == other)?;
                    let expected = match source.kind {
                        FieldType::Integer => Value::from(value.parse::<i64>().ok()?),
                        FieldType::Boolean => Value::from(value.parse::<bool>().ok()?),
                        _ => json!(value),
                    };
                    Some((other, expected))
                })
                .collect();
            let branch = |(key, value): &(&String, Value)| {
                json!({
                    "properties":{(*key):{"const":value}},"required":[key]
                })
            };
            for entry @ (other, _) in &typed {
                let mut case = json!({
                    "if":branch(entry),
                    "then":{"required":[f.name],"properties":{(f.name):{"not":{"type":"null"}}}}
                });
                if f.only_when_required {
                    // 单值、同一来源的多个值及多来源条件共用同一套类型转换。
                    if typed.iter().any(|(key, _)| key != other) {
                        let alternatives = typed.iter().map(branch).collect::<Vec<_>>();
                        case["if"] = json!({"anyOf":alternatives});
                    } else if typed.len() > 1 {
                        let values = typed.iter().map(|(_, v)| v).collect::<Vec<_>>();
                        case["if"]["properties"][*other] = json!({"enum":values});
                    }
                    case["else"] = json!({"properties":{(f.name):{"type":"null"}}});
                    cases.push(case);
                    break;
                }
                cases.push(case);
            }
        }
        let kind = match f.kind {
            _ if f.name == "id" => "integer",
            _ if f.collection_limit().is_some() => "array",
            FieldType::Integer => "integer",
            FieldType::Boolean => "boolean",
            FieldType::Text
            | FieldType::Email
            | FieldType::Url
            | FieldType::Date
            | FieldType::Time
            | FieldType::UtcDateTime
            | FieldType::Textarea => "string",
        };
        schema["properties"][f.name] = json!({"type":kind,"title":f.label});
        match f.kind {
            FieldType::Date => schema["properties"][f.name]["format"] = json!("date"),
            FieldType::Time => {
                // OpenAPI 的 time 包含偏移，这里的本地时刻只约束时分秒。
                schema["properties"][f.name]["pattern"] =
                    json!("^([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]$");
            }
            FieldType::UtcDateTime => {
                schema["properties"][f.name]["format"] = json!("date-time");
                schema["properties"][f.name]["pattern"] =
                    json!("^[0-9]{4}-[0-9]{2}-[0-9]{2}T([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]Z$");
            }
            FieldType::Url => {
                schema["properties"][f.name]["format"] = json!("uri");
                schema["properties"][f.name]["pattern"] = json!("^[Hh][Tt][Tt][Pp][Ss]?://");
            }
            FieldType::Email => schema["properties"][f.name]["format"] = json!("email"),
            _ => {}
        }
        if let Some(control) = f.control
            && let Some(places) = control.decimal_places()
        {
            let property = &mut schema["properties"][f.name];
            property["x-decimal-places"] = json!(places);
            match control {
                FieldControl::Money { currency, .. } => property["x-currency"] = json!(currency),
                FieldControl::Percent(_) => {
                    property["x-percent"] = json!({"minimum":0,"maximum":100})
                }
                _ => {}
            }
        }
        if let Some((min, max)) = f.control.and_then(FieldControl::integer_range) {
            schema["properties"][f.name]["minimum"] = json!(min);
            schema["properties"][f.name]["maximum"] = json!(max);
        }
        if write && matches!(f.control, Some(FieldControl::Component(_))) {
            schema["properties"][f.name]["x-admin-control"] = json!(f.control);
        }
        if f.control == Some(FieldControl::Password) {
            let property = &mut schema["properties"][f.name];
            property["writeOnly"] = json!(true);
            property["x-admin-control"] = json!(f.control);
            property["x-admin-max-bytes"] = json!(72);
        } else if f.identity() {
            let property = &mut schema["properties"][f.name];
            property["x-admin-control"] = json!(f.control);
            property["pattern"] = json!(if f.control == Some(FieldControl::Mobile) {
                r"^[+]?[0-9]{7,15}$"
            } else {
                r"^[1-9][0-9]{16}[0-9X]$"
            });
        }
        if f.control == Some(FieldControl::Color) {
            schema["properties"][f.name]["pattern"] = json!("^#[a-fA-F0-9]{6}$");
        }
        if let Some(max) = f.collection_limit() {
            let property = &mut schema["properties"][f.name];
            property["maxItems"] = json!(max);
            property["uniqueItems"] = json!(true);
            let text = json!({"type":"string","minLength":1,"maxLength":100});
            property["items"] = match f.control {
                Some(FieldControl::Repeater(_)) => {
                    json!({"type":"string","minLength":1,"maxLength":500})
                }
                Some(FieldControl::KeyValue(_)) => {
                    property["x-admin-unique-keys"] = json!(true);
                    json!({"type":"array","minItems":2,"maxItems":2,"prefixItems":[text,{"type":["string","null"],"maxLength":500}]})
                }
                Some(
                    FieldControl::MultiSelect { choices, .. }
                    | FieldControl::Transfer { choices, .. },
                ) => {
                    json!({"type":"string","enum":choices.iter().map(|(key,_)|key).collect::<Vec<_>>(),"x-enum-labels":choices.iter().map(|(_,label)|label).collect::<Vec<_>>()})
                }
                _ => text,
            };
        }
        if let Some(start) = f.range_start() {
            schema["properties"][f.name]["x-admin-after-or-equal"] = json!(start);
        }
        if f.control == Some(FieldControl::RichText) {
            schema["properties"][f.name]["x-admin-delta"] = json!({
                "maxBytes":crate::resources::rich_text::MAX_BYTES,
                "maxOps":crate::resources::rich_text::MAX_OPS,
                "formats":["bold","italic","underline","strike"]
            });
        }
        if matches!(f.control, Some(FieldControl::Json | FieldControl::RichText)) {
            schema["properties"][f.name]["contentMediaType"] = json!("application/json");
        }
        let protected = resource.as_ref().filter(|r| r.protected.contains(&f.name));
        if let Some(r) = protected {
            let prefix = format!("{}.fields.{}", r.ability, f.name);
            schema["properties"][f.name]["x-admin-read"] = json!(format!("{prefix}.read"));
            if write {
                schema["properties"][f.name]["x-admin-write"] = json!(format!("{prefix}.write"));
            }
        }
        if write {
            choices(f, &mut schema["properties"][f.name]);
            if !conditions.is_empty() {
                schema["properties"][f.name]["x-admin-required-if"] = json!(conditions);
                if f.only_when_required {
                    schema["properties"][f.name]["x-admin-only-when-required"] = json!(true);
                }
            }
            if !patch && let Some(initial) = f.initial {
                schema["properties"][f.name]["x-admin-initial"] = json!(initial);
            }
            if let Some(r) = &resource
                && let Some((_, code)) = r.dictionaries.iter().find(|(name, _)| *name == f.name)
            {
                schema["properties"][f.name]["x-admin-dictionary"] = json!(code);
            }
        }
        if resource
            .as_ref()
            .is_some_and(|r| r.relations.iter().any(|item| item.field == f.name))
        {
            schema["properties"][f.name]["type"] = json!(["string", "null"]);
        } else if f.allows_null() {
            let property = &mut schema["properties"][f.name];
            property["type"] = json!([kind, "null"]);
            if let Some(options) = property["enum"].as_array_mut() {
                options.push(Value::Null);
            }
        }
        if write
            && kind == "string"
            && let Some(max) = f.write_rules.and_then(|rules| {
                rules
                    .split('|')
                    .find_map(|r| r.strip_prefix("max:")?.parse::<u64>().ok())
            })
        {
            schema["properties"][f.name]["maxLength"] = json!(max);
        }
        if (!write && protected.is_none())
            || (write
                && !patch
                && f.write_rules.is_some_and(|rules| {
                    // sometimes 允许缺省，提交字段后才应用 required 和类型约束。
                    let mut parts = rules.split('|');
                    !parts.clone().any(|rule| rule == "sometimes")
                        && parts.any(|rule| rule == "required")
                }))
        {
            required.push(f.name);
        }
    }
    if !cases.is_empty() {
        schema["allOf"] = json!(cases);
    }
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    if write {
        schema["minProperties"] = json!(1);
    }
    schema
}

fn selects<R: Resource>(
    schema: &mut Value,
    write: bool,
    fields: impl IntoIterator<Item = &'static crate::RelationSelect>,
) {
    for field in fields {
        if field.filter_only {
            continue;
        }
        let mut prop = if field.many() {
            json!({"type":"array","items":{"type":"integer","minimum":1},"maxItems":field.max(),"uniqueItems":true})
        } else {
            json!({"type":["integer","null"],"minimum":1})
        };
        if let crate::Link::Media { kind, .. } = field.link {
            prop["x-admin-media"] = json!(kind);
        }
        if let Some((source, _)) = field.dependency {
            prop["x-admin-depends-on"] = json!(source);
        }
        prop["x-related-ability"] = json!(field.ability());
        if R::PROTECTED_FIELDS.contains(&field.name) {
            prop["x-admin-read"] = json!(format!("{}.fields.{}.read", R::ABILITY, field.name));
            if write {
                prop["x-admin-write"] =
                    json!(format!("{}.fields.{}.write", R::ABILITY, field.name));
            }
        }
        schema["properties"][field.name] = prop;
    }
}

fn operation(ability: &str, status: &str, data: Value, paged: bool) -> Value {
    let mut body = json!({"type":"object","required":["data"],"properties":{"data":data}});
    if paged {
        body["required"] = json!(["data", "meta"]);
        body["properties"]["meta"] = json!({"$ref":"#/components/schemas/PageMeta"});
    }
    let success = if status == "204" {
        json!({"description":"成功"})
    } else {
        json!({"description":"成功","content":{"application/json":{"schema":body}}})
    };
    json!({"x-ability":ability,"responses":{
        (status):success,
        "401":{"description":"请先登录"},"403":{"description":"无权操作或 CSRF 校验失败"},
        "404":{"description":"记录不存在或不可见"},"422":{"description":"参数校验失败"}
    }})
}

fn write(mut op: Value, body: Value, conflict: &str) -> Value {
    op["parameters"] = csrf_header();
    if !body.is_null() {
        op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":body}}});
    }
    op["responses"]["409"] = json!({"description":conflict});
    op
}

fn csrf_header() -> Value {
    json!([{"in":"header","name":"X-CSRF-TOKEN","required":true,"schema":{"type":"string"}}])
}

pub(crate) fn describe_tool(paths: &mut Value, path: &str, fields: &[Field]) {
    let ability = crate::page::submit_ability(path);
    let mut op = operation(
        &ability,
        "200",
        json!({"type":"array","items":{"type":"object","required":["type","title"],"properties":{"type":{"type":"string"},"title":{"type":"string"}},"additionalProperties":true}}),
        false,
    );
    op["parameters"] = csrf_header();
    op["x-required-abilities"] = json!([crate::page::ability(path), ability]);
    op["requestBody"] =
        json!({"required":true,"content":{"application/json":{"schema":tool_form(fields)}}});
    paths[format!("/pages/{path}/submit")]["post"] = op;
}

fn query(name: &str, schema: Value) -> Value {
    json!({"in":"query","name":name,"schema":schema})
}

fn batch_ids() -> Value {
    json!({"type":"object","required":["ids"],"additionalProperties":false,"properties":{"ids":{"type":"array","minItems":1,"maxItems":100,"uniqueItems":true,"items":{"type":"integer","minimum":1,"format":"int64"}}}})
}

fn versioned<R: Resource>(op: &mut Value, multiple: bool) {
    let Some(column) = R::VERSION_COLUMN else {
        return;
    };
    op["responses"]["409"] = json!({"description":"记录已被修改"});
    op["requestBody"]["required"] = json!(true);
    let schema = &mut op["requestBody"]["content"]["application/json"]["schema"];
    if schema.is_null() {
        *schema = json!({"type":"object","additionalProperties":false});
    }
    schema["properties"]["versions"] = json!({
        "type":"object","x-version-column":column,
        "minProperties":1,"maxProperties": if multiple {100} else {1},
        "additionalProperties":{"type":"integer","minimum":1,"format":"int64"}
    });
    if let Some(names) = schema["required"].as_array_mut() {
        names.push(json!("versions"));
    } else {
        schema["required"] = json!(["versions"]);
    }
    if schema["minProperties"] == 1 {
        schema["minProperties"] = json!(2);
    }
}

pub(crate) fn describe<R: Resource>(paths: &mut Value, bearer: bool) {
    let path = format!("/{}", R::PATH);
    let item = format!("{path}/{{record}}");
    if !bearer && !R::AUTOSAVE_FIELDS.is_empty() {
        let url = format!("{path}/drafts/{{draft}}");
        let draft = json!({"type":"object","required":["revision","fields"],"additionalProperties":false,"properties":{
            "revision":{"type":"integer","minimum":0},
            "fields":{"type":"object","minProperties":1,"propertyNames":{"enum":R::AUTOSAVE_FIELDS},"additionalProperties":{"type":["string","null"]}}
        }});
        paths[&url]["parameters"] = json!([
            {"in":"path","name":"draft","required":true,"schema":{"type":"string","pattern":"^[a-fA-F0-9]{32}$"}},
            query("record",json!({"type":"integer","minimum":1}))
        ]);
        for (method, status) in [("get", "200"), ("put", "204"), ("delete", "204")] {
            let mut op = operation(
                &format!("{}.view_any", R::ABILITY),
                status,
                json!({"type":"object","required":["draft"],"properties":{"draft":{"anyOf":[draft,{"type":"null"}]}}}),
                false,
            );
            op["description"] =
                json!("新稿要求创建权限。已有记录要求查看和更新权限。缓存有效期 24 小时。");
            op["responses"]["503"] = json!({"description":"临时缓存不可用"});
            if method != "get" {
                op["parameters"] = csrf_header();
            }
            if method == "put" {
                op["requestBody"] =
                    json!({"required":true,"content":{"application/json":{"schema":draft}}});
            }
            paths[&url][method] = op;
        }
    }
    let record = json!({"in":"path","name":"record","required":true,"schema":{"type":"integer","minimum":1}});
    let id = json!({"type":"object","required":["id"],"properties":{"id":{"type":"integer"}}});
    let ability = |name: &str| format!("{}.{name}", R::ABILITY);
    let mut params = vec![
        query("page", json!({"type":"integer","minimum":1})),
        query(
            "per_page",
            json!({"type":"integer","minimum":1,"maximum":100}),
        ),
    ];
    if let Some(layout) = R::TREE {
        let mut tree = query("tree", json!({"type":"integer","enum":[1]}));
        tree["description"] = json!("返回当前账号可见的完整目录，忽略分页、筛选和排序参数。");
        tree["x-tree"] = json!(layout);
        params.push(tree);
    }
    if !R::SEARCH.is_empty() {
        params.push(query("search", json!({"type":"string"})));
        let mut mode = query("match_mode", json!({"type":"string","enum":["all","any"]}));
        mode["description"] =
            json!("仅组合 match 中的逐列关键词，默认全部匹配。指定时必须提供至少一个逐列关键词。");
        params.push(mode);
    }
    for field in R::SELECTS.iter().filter(|s| s.filterable) {
        params.push(query(
            &format!("related[{}]", field.name),
            json!({"type":"integer","minimum":1,"format":"int64"}),
        ));
    }
    let grid = R::grid();
    let mut sorts = Vec::new();
    for f in &grid {
        if R::SEARCH.contains(&f.name) {
            params.push(query(
                &format!("match[{}]", f.name),
                json!({"type":"string","minLength":1,"x-max-bytes":512}),
            ));
        }
        if R::RANGE_FILTERS.contains(&f.name) {
            for key in ["min", "max"] {
                params.push(query(
                    &format!("{key}[{}]", f.name),
                    if f.kind == FieldType::Date {
                        json!({"type":"string","format":"date"})
                    } else {
                        json!({"type":"integer","format":"int64"})
                    },
                ));
            }
        }
        if f.filterable {
            let mut schema = json!({"type":"string"});
            choices(f, &mut schema);
            params.push(query(&format!("filter[{}]", f.name), schema));
        }
        if f.sortable {
            sorts.extend([f.name.to_owned(), format!("-{}", f.name)]);
        }
    }
    if !sorts.is_empty() {
        params.push(query("sort", json!({"type":"string","enum":sorts})));
    }
    let read = |columns| {
        let mut schema = fields::<R>(columns, false, false);
        schema["properties"]["$display"] =
            json!({"type":"object","readOnly":true,"additionalProperties":{"type":"string"}});
        schema
    };
    let mut row = read(grid);
    selects::<R>(&mut row, false, R::SELECTS.iter().filter(|s| s.thumbnail));
    paths[&path]["get"] = operation(
        &ability("view_any"),
        "200",
        json!({"type":"array","items":row}),
        true,
    );
    paths[&path]["get"]["parameters"] = json!(params);
    if R::TREE.is_some() && R::SELECTS.iter().any(|s| s.filter_only) {
        paths[&path]["get"]["responses"]["200"]["content"]["application/json"]["schema"]["properties"]
            ["matched_ids"] = json!({"type":"array","items":{"type":"integer"},"description":"使用 tree=1 和关联筛选时，列出直接匹配的编号。data 仍返回当前可见的完整目录。"});
    }
    paths[&item]["parameters"] = json!([record]);
    paths[&item]["get"] = operation(&ability("view"), "200", read(R::detail()), false);
    let option = json!({"type":"object","required":["id","label"],"properties":{"id":{"type":"integer","minimum":1},"label":{"type":"string"}}});
    let mut labels = json!({"type":"object","additionalProperties":false,"properties":{}});
    for field in R::SELECTS {
        let mut choice = option.clone();
        if field.hierarchical() {
            choice["properties"]["has_children"] = json!({"type":"boolean"});
        }
        let mut list = operation(
            &ability("view_any"),
            "200",
            json!({"type":"array","items":choice}),
            true,
        );
        list["parameters"] = json!([
            query("page", json!({"type":"integer","minimum":1})),
            query(
                "per_page",
                json!({"type":"integer","minimum":1,"maximum":100})
            ),
            query("search", json!({"type":"string"})),
            query("id", json!({"type":"integer","minimum":1,"format":"int64"}))
        ]);
        if let Some((source, _)) = field.dependency
            && let Some(params) = list["parameters"].as_array_mut()
        {
            let mut key = query(
                "source",
                json!({"type":"integer","minimum":1,"format":"int64"}),
            );
            key["required"] = json!(true);
            key["x-admin-depends-on"] = json!(source);
            params.push(key);
        }
        if field.filterable
            && let Some(params) = list["parameters"].as_array_mut()
        {
            let mut filter = query("filter", json!({"type":"integer","enum":[1]}));
            if field.filter_only {
                filter["required"] = json!(true);
            }
            params.push(filter);
        }
        if field.hierarchical()
            && let Some(params) = list["parameters"].as_array_mut()
        {
            params.push(query("parent", json!({"type":"integer","minimum":0})));
        }
        list["x-related-ability"] = json!(field.ability());
        paths[format!("{path}/options/{}", field.name)]["get"] = list;
        if !field.filter_only {
            labels["properties"][field.name] = json!({"type":"array","items":option});
        }
    }
    let show = &mut paths[&item]["get"];
    let properties =
        &mut show["responses"]["200"]["content"]["application/json"]["schema"]["properties"];
    if !R::SELECTS.is_empty() {
        properties["related"] = labels;
        selects::<R>(&mut properties["data"], false, R::SELECTS);
    }
    #[cfg(feature = "activitylog")]
    {
        properties["history"] = json!({
            "type":"array","maxItems":20,"x-ability":"admin.audit.view",
            "description":"仅在 blocks=1 且允许查阅审计日志时返回。202 仅表示请求已入队。",
            "items":{"type":"object","required":["id","event","created_at","actor","status","action"],
                "properties":{"id":{"type":"integer"},"event":{"type":"string"},
                "actor":{"type":["string","null"]},"created_at":{"type":"integer","format":"int64"},
                "status":{"type":"integer"},"action":{"type":["string","null"]}}}
        });
    }
    crate::resources::children::describe::<R>(
        &mut show["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["data"],
        false,
        false,
    );
    show["parameters"] = json!([
        query("blocks", json!({"type":"integer","enum":[1]})),
        query(
            "block_cursor",
            json!({"type":"string","description":"分页区块的续读游标，须同时指定 blocks=1"})
        )
    ]);
    show["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["next_block_cursor"] =
        json!({"type":"string","description":"仅在还有下一页区块时返回"});
    show["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["blocks"] = json!({
        "type":"array","description":"仅在 blocks=1 时返回当前记录获准显示的区块",
        "items":{"type":"object","required":["type","title"],"properties":{
            "type":{"type":"string","enum":["text","statistic","details","timeline","component"]},
            "title":{"type":"string"},"body":{"type":"string"},"value":{"type":"string"},
            "name":{"type":"string"},"data":{},"items":{"type":"array","items":{
                "type":"array","minItems":2,"maxItems":2,"items":{"type":"string"}
            }}
        }}
    });
    let csrf = csrf_header();
    #[cfg(feature = "excel")]
    {
        let file_format = query(
            "format",
            json!({"type":"string","enum":["xlsx","csv"],"default":"xlsx"}),
        );
        let file_content = json!({"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet":{"schema":{"type":"string","format":"binary"}},"text/csv":{"schema":{"type":"string","format":"binary"}}});
        if R::EXPORT {
            let mut op = operation(&ability("export"), "200", Value::Null, false);
            op["x-required-abilities"] = json!([ability("view_any"), ability("export")]);
            op["parameters"] = json!(
                csrf.as_array()
                    .unwrap()
                    .iter()
                    .chain(params.iter().skip(2))
                    .chain([&file_format])
                    .collect::<Vec<_>>()
            );
            op["responses"]["200"]["content"] = file_content.clone();
            if !bearer {
                transfers::exports::<R>(paths, &op, &record);
            }
            paths[format!("{path}/export")]["post"] = op;
        }
        if R::IMPORT && !R::form().is_empty() {
            let mut op = operation(
                &ability("import"),
                "201",
                json!({"type":"object","required":["ids"],"properties":{"ids":{"type":"array","items":{"type":"integer"}}}}),
                false,
            );
            op["x-required-abilities"] = json!([ability("create"), ability("import")]);
            op["parameters"] = csrf.clone();
            op["requestBody"] = json!({"required":true,"content":{"multipart/form-data":{"schema":{"type":"object","required":["file"],"properties":{"file":{"type":"string","format":"binary","description":"XLSX 或 UTF-8 CSV，最多 2 MiB、100 条记录"}}}}}});
            let mut preview = operation(
                &ability("import"),
                "200",
                json!({"type":"object","required":["total","failures"],"properties":{
                    "total":{"type":"integer","minimum":1,"maximum":100},
                    "failures":{"type":"array","items":{"type":"object","required":["row","fields"],"properties":{
                        "row":{"type":"integer","minimum":2},"fields":{"type":"array","items":{"type":"string"}}
                    }}}
                }}),
                false,
            );
            let mut template = operation(&ability("import"), "200", Value::Null, false);
            for route in [&mut preview, &mut template] {
                route["x-required-abilities"] = op["x-required-abilities"].clone();
                route["parameters"] = csrf.clone();
            }
            preview["requestBody"] = op["requestBody"].clone();
            template["responses"]["200"]["content"] = file_content;
            if let Some(params) = template["parameters"].as_array_mut() {
                params.push(file_format);
            }
            let mut failures = template.clone();
            failures["requestBody"] = op["requestBody"].clone();
            paths[format!("{path}/import/failures")]["post"] = failures;
            paths[format!("{path}/import/template")]["post"] = template;
            paths[format!("{path}/import/preview")]["post"] = preview;
            if !bearer && R::QUEUED_IMPORT {
                transfers::describe::<R>(paths, &op["requestBody"], &record);
            }
            paths[format!("{path}/import")]["post"] = op;
        }
    }
    let write = |name: &str, status: &str| {
        let mut op = operation(&ability(name), status, id.clone(), false);
        op["parameters"] = csrf.clone();
        op
    };
    if !R::form().is_empty() {
        for (uri, method, name, status) in [
            (&path, "post", "create", "201"),
            (&item, "patch", "update", "200"),
        ] {
            let mut op = write(name, status);
            op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":fields::<R>(R::form(),true,method=="patch")}}});
            crate::resources::children::describe::<R>(
                &mut op["requestBody"]["content"]["application/json"]["schema"],
                true,
                method == "post",
            );
            selects::<R>(
                &mut op["requestBody"]["content"]["application/json"]["schema"],
                true,
                R::SELECTS,
            );
            if method == "patch" {
                versioned::<R>(&mut op, false);
            }
            paths[uri][method] = op;
        }
    }
    if R::DELETABLE {
        paths[&item]["delete"] = write("delete", "200");
        versioned::<R>(&mut paths[&item]["delete"], false);
        if R::BULK_DELETE {
            let mut op = operation(&ability("delete"), "200", batch_ids(), false);
            op["parameters"] = csrf.clone();
            op["requestBody"] =
                json!({"required":true,"content":{"application/json":{"schema":batch_ids()}}});
            op["x-admin-soft-delete"] = json!(R::DELETED_AT.is_some());
            versioned::<R>(&mut op, true);
            paths[format!("{path}/bulk/delete")]["post"] = op;
        }
    }
    if R::TREE.and_then(|tree| tree.position).is_some() {
        let ids = json!({"type":"array","minItems":1,"maxItems":100,"uniqueItems":true,"items":{"type":"integer","minimum":1}});
        let mut op = operation(
            &ability("update"),
            "200",
            json!({"type":"object","required":["ids"],"properties":{"ids":ids}}),
            false,
        );
        op["parameters"] = csrf.clone();
        op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{
            "type":"object","additionalProperties":false,"required":["parent","ids"],"properties":{
                "parent":{"type":"integer","minimum":0},"ids":ids
            }
        }}}});
        versioned::<R>(&mut op, true);
        paths[format!("{path}/reorder")]["post"] = op;
    }
    if R::DELETED_AT.is_some() {
        paths[&item]["delete"]["x-admin-soft-delete"] = json!(true);
        let mut list = paths[&path]["get"].clone();
        list["x-ability"] = json!(ability("view_trashed"));
        list["x-required-abilities"] = json!([ability("view_any"), ability("view_trashed")]);
        paths[format!("{path}/trash")]["get"] = list;
        for (suffix, method, name) in [
            ("restore", "post", "restore_deleted"),
            ("force", "delete", "force_delete"),
        ] {
            let mut op = write(name, "200");
            op["x-required-abilities"] = if method == "delete" {
                json!([
                    ability("view_any"),
                    ability("view_trashed"),
                    ability("delete"),
                    ability(name)
                ])
            } else {
                json!([ability("view_any"), ability("view_trashed"), ability(name)])
            };
            versioned::<R>(&mut op, false);
            paths[format!("{item}/{suffix}")] = json!({"parameters":[record],(method):op});
        }
    }
    for action in R::ACTIONS {
        let mut single = write(action.name, "200");
        if !bearer && let Some(path) = R::action_destination(action.name) {
            single["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["data"]
                ["properties"]["redirect_resource"] = json!({"type":"string","const":path});
        }
        let state = crate::ActionState::for_action::<R>(action.name);
        if let Some(state) = state {
            single["x-admin-action-state"] = json!(state);
        }
        let mut body = action.form::<R>();
        if !action.fields.is_empty() {
            single["requestBody"] = json!({"required":body.get("required").is_some(),"content":{"application/json":{"schema":body}}});
        }
        if R::BULK_ACTIONS.contains(&action.name) {
            let ids = batch_ids();
            let mut op = operation(&ability(action.name), "200", ids.clone(), false);
            op["parameters"] = csrf.clone();
            body["properties"]["ids"] = ids["properties"]["ids"].clone();
            let mut required = vec![json!("ids")];
            if let Some(names) = body["required"].as_array() {
                required.extend(names.iter().cloned());
            }
            body["required"] = json!(required);
            op["requestBody"] =
                json!({"required":true,"content":{"application/json":{"schema":body}}});
            if let Some(state) = state {
                op["x-admin-action-state"] = json!(state);
            }
            versioned::<R>(&mut op, true);
            if !bearer && R::QUEUED_ACTIONS.contains(&action.name) {
                let url = format!("{path}/bulk/{}/batches", action.name);
                let receipt = json!({"type":"object","required":["id","status"],"properties":{
                    "id":{"type":"string","format":"uuid"},
                    "status":{"type":"string","enum":["pending","completed","failed","cancelled"]}}});
                let mut submit = operation(&ability(action.name), "202", receipt.clone(), false);
                submit["parameters"] = csrf.clone();
                submit["requestBody"] = op["requestBody"].clone();
                if let Some(state) = state {
                    submit["x-admin-action-state"] = json!(state);
                }
                let mut status = operation(&ability(action.name), "200", receipt, false);
                status["parameters"] = json!([{"in":"path","name":"batch","required":true,"schema":{"type":"string","format":"uuid"}}]);
                for entry in [&mut status, &mut submit] {
                    entry["x-required-abilities"] =
                        json!([ability("view_any"), ability(action.name)]);
                }
                paths[format!("{url}/{{batch}}")] = json!({"get":status});
                paths[url] = json!({"post":submit});
            }
            paths[format!("{path}/bulk/{}", action.name)] = json!({"post":op});
        }
        versioned::<R>(&mut single, false);
        paths[format!("{item}/actions/{}", action.name)] =
            json!({"parameters":[record],"post":single});
    }
}

fn describe_cache(paths: &mut Value) {
    let status = json!({"type":"object","required":["store","probe","hit_rate","configuration_cached","routes_cached","scopes","locks"],
    "properties":{
        "store":{"type":"string"},"probe":{"type":"object","required":["status","ms"],"properties":{"status":{"enum":["ok","error","timeout"]},"ms":{"type":"integer","minimum":0}}},
        "hit_rate":{"type":["number","null"]},"configuration_cached":{"type":"boolean"},"routes_cached":{"type":"boolean"},
        "locks":{"type":"array","items":{"type":"string"}},"scopes":{"type":"array","items":{"type":"string"}}
    }});
    let mut read = operation("admin.system.view", "200", status, false);
    let mut write = operation("admin.cache.invalidate", "204", Value::Null, false);
    write["x-required-abilities"] = json!(["admin.system.view", "admin.cache.invalidate"]);
    let mut parameters = csrf_header();
    parameters.as_array_mut().expect("CSRF 请求头为参数列表").push(json!({"in":"path","name":"scope","required":true,"schema":{"type":"string","pattern":"^[A-Za-z0-9_-]{1,64}$"}}));
    let mut lock = operation(
        "admin.system.view",
        "200",
        json!({"type":"object","required":["locked"],"properties":{"locked":{"type":"boolean"}}}),
        false,
    );
    lock["parameters"] = json!([parameters[1]]);
    lock["responses"]["404"] = json!({"description":"未登记该锁"});
    lock["responses"]["503"] = json!({"description":"无法查询锁状态"});
    paths["/dashboard/cache/{scope}/lock"] = json!({"get":lock});
    write["parameters"] = parameters;
    write["responses"]["404"] = json!({"description":"未登记该缓存范围"});
    write["responses"]["429"] = json!({"description":"请求过于频繁"});
    for op in [&mut read, &mut write] {
        op["responses"]["503"] = json!({"description":"缓存不可用或登记配置无效"});
    }
    paths["/dashboard/cache"] = json!({"get":read});
    paths["/dashboard/cache/{scope}/invalidate"] = json!({"post":write});
}
