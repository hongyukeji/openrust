use super::{
    SchemaError, Type,
    types::{Kind, UnionType},
};
use indexmap::IndexMap;
use serde_json::{Map, Value};

type ResolvedBranches = (Vec<(Value, Vec<String>)>, bool);
const TYPE_CONSTRAINTS: &[&str] = &[
    "minLength",
    "maxLength",
    "pattern",
    "format",
    "minimum",
    "maximum",
    "multipleOf",
    "items",
    "minItems",
    "maxItems",
    "uniqueItems",
    "properties",
    "required",
    "additionalProperties",
];

/// 解析模式子集，只展开根模式中的本地引用，不访问网络。
pub struct Deserializer {
    root: Value,
    nodes: usize,
    reference_fallback: bool,
}

impl Deserializer {
    pub const MAX_NODES: usize = 20_000;
    /// 限制 Rust 调用栈深度，超过时返回错误。
    pub const MAX_DEPTH: usize = 128;

    pub fn deserialize(schema: Value) -> Result<Type, SchemaError> {
        Self::parse(schema, false)
    }

    /// 工具参数 Schema 展开 allOf 和对象 oneOf，无效引用保留同级字段。
    pub fn deserialize_with_reference_fallback(schema: Value) -> Result<Type, SchemaError> {
        Self::parse(schema, true)
    }

    fn parse(schema: Value, reference_fallback: bool) -> Result<Type, SchemaError> {
        let mut parser = Self {
            root: schema.clone(),
            nodes: 0,
            reference_fallback,
        };
        parser.build(schema, Vec::new(), 0)
    }

    fn build(
        &mut self,
        schema: Value,
        refs: Vec<String>,
        depth: usize,
    ) -> Result<Type, SchemaError> {
        self.visit(depth)?;
        let (mut schema, mut refs) = self.resolve(schema, refs)?;
        if self.reference_fallback {
            schema = self.flatten_all_of(schema, &mut refs, depth)?;
            if let Some(result) = self.normalize_tool_any_of(&mut schema, &refs, depth)? {
                return Ok(result);
            }
            self.merge_one_of(&mut schema, &refs, depth)?;
            if let Some(value) = schema.remove("const") {
                schema.insert("enum".into(), Value::Array(vec![value]));
            }
            if schema.get("default") == Some(&Value::Null) {
                schema.remove("default");
            }
        }
        if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
            let (branches, nullable) = self.branches(branches, &refs, true)?;
            if !(nullable && branches.len() == 1) {
                let schemas = branches
                    .into_iter()
                    .map(|(branch, refs)| self.build(branch, refs, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut result = Type::new(Kind::AnyOf(schemas)).nullable(nullable);
                self.common(&mut result, &schema)?;
                return Ok(result);
            }
        }
        let mut nullable_from_union = false;
        for keyword in ["anyOf", "oneOf"] {
            let Some(branches) = schema.get(keyword).and_then(Value::as_array) else {
                continue;
            };
            let (mut branches, nullable) = self.branches(branches, &refs, false)?;
            if !nullable || branches.len() != 1 {
                return Err(SchemaError::new(format!(
                    "{keyword} 仅支持一个模式加 null 分支"
                )));
            }
            let (branch, branch_refs) = branches.remove(0);
            let branch = Self::object(&branch)?.clone();
            schema.remove(keyword);
            for (key, value) in branch {
                if schema.get(&key).is_some_and(|sibling| sibling != &value) {
                    return Err(SchemaError::new(format!(
                        "{keyword} 分支与同级字段 {key} 冲突"
                    )));
                }
                schema.insert(key, value);
            }
            refs = branch_refs;
            nullable_from_union = true;
            break;
        }
        let (names, nullable_from_type, union) = self.names(&schema)?;
        let mut result = if union {
            if TYPE_CONSTRAINTS.iter().any(|key| schema.contains_key(*key)) {
                return Err(SchemaError::new("多类型联合模式不支持类型专有约束"));
            }
            Type::from(UnionType::new(names)?)
        } else {
            let name = names
                .first()
                .ok_or_else(|| SchemaError::new("无法确定 JSON Schema 类型"))?;
            match name.as_str() {
                "object" => {
                    let mut properties = IndexMap::new();
                    if let Some(values) = schema.get("properties").and_then(Value::as_object) {
                        let required = schema
                            .get("required")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        for (key, value) in values {
                            let mut property =
                                self.build(value.clone(), refs.clone(), depth + 1)?;
                            property.required =
                                required.iter().any(|value| scalar_string(value) == *key);
                            properties.insert(key.clone(), property);
                        }
                    }
                    let mut result = Type::new(Kind::Object(properties));
                    if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
                        result
                            .attributes
                            .insert("additionalProperties".into(), false.into());
                    }
                    result
                }
                "array" => {
                    let items = match schema.get("items") {
                        None | Some(Value::Null) => None,
                        Some(Value::Array(values)) if values.is_empty() => None,
                        Some(Value::Object(values)) if values.is_empty() => None,
                        Some(value @ Value::Object(_)) => Some(Box::new(self.build(
                            value.clone(),
                            refs.clone(),
                            depth + 1,
                        )?)),
                        _ => return Err(SchemaError::new("不支持元组或布尔类型的 items 模式")),
                    };
                    let mut result = Type::new(Kind::Array(items));
                    for key in ["minItems", "maxItems"] {
                        if let Some(value) = schema.get(key).filter(|value| !value.is_null()) {
                            result
                                .attributes
                                .insert(key.into(), integer_cast(value).into());
                        }
                    }
                    if schema.get("uniqueItems").is_some_and(php_bool) {
                        result.attributes.insert("uniqueItems".into(), true.into());
                    }
                    result
                }
                "string" => {
                    let mut result = Type::new(Kind::String);
                    for key in ["minLength", "maxLength"] {
                        if let Some(value) = schema.get(key).filter(|value| !value.is_null()) {
                            result
                                .attributes
                                .insert(key.into(), integer_cast(value).into());
                        }
                    }
                    for key in ["pattern", "format"] {
                        if let Some(value) = schema.get(key).filter(|value| !value.is_null()) {
                            result
                                .attributes
                                .insert(key.into(), scalar_string(value).into());
                        }
                    }
                    result
                }
                "integer" | "number" => {
                    let mut result = Type::new(if name == "integer" {
                        Kind::Integer
                    } else {
                        Kind::Number
                    });
                    for key in ["minimum", "maximum", "multipleOf"] {
                        if let Some(value) = schema.get(key).filter(|value| !value.is_null()) {
                            let value = numeric(value)
                                .ok_or_else(|| SchemaError::new(format!("{key} 约束必须是数值")))?;
                            let value = if name == "integer" {
                                let n = value
                                    .as_f64()
                                    .ok_or_else(|| SchemaError::new("整数约束无效"))?;
                                if n.fract() != 0.0 {
                                    return Err(SchemaError::new("整数约束不能包含小数"));
                                }
                                // 优先保留可精确表示的整数，避免经 f64 损失高位。
                                if value.is_i64() || value.is_u64() {
                                    value
                                } else {
                                    Value::from(n as i64)
                                }
                            } else {
                                value
                            };
                            result.attributes.insert(key.into(), value);
                        }
                    }
                    result
                }
                "boolean" => Type::new(Kind::Boolean),
                _ => {
                    return Err(SchemaError::new(format!(
                        "不支持的 JSON Schema 类型：{name}"
                    )));
                }
            }
        };
        self.common(&mut result, &schema)?;
        result.nullable |= nullable_from_union || nullable_from_type;
        Ok(result)
    }

    fn object(value: &Value) -> Result<&Map<String, Value>, SchemaError> {
        value
            .as_object()
            .ok_or_else(|| SchemaError::new("JSON Schema 必须是对象，布尔模式不受支持"))
    }

    fn visit(&mut self, depth: usize) -> Result<(), SchemaError> {
        self.nodes += 1;
        if self.nodes > Self::MAX_NODES {
            return Err(SchemaError::new("JSON Schema 展开超过 20000 个片段"));
        }
        if depth > Self::MAX_DEPTH {
            return Err(SchemaError::new("JSON Schema 嵌套超过 128 层"));
        }
        Ok(())
    }

    fn flatten_all_of(
        &mut self,
        mut schema: Map<String, Value>,
        refs: &mut Vec<String>,
        depth: usize,
    ) -> Result<Map<String, Value>, SchemaError> {
        let Some(Value::Array(branches)) = schema.remove("allOf") else {
            return Ok(schema);
        };
        let mut merged = Map::new();
        for branch in branches.into_iter().filter(Value::is_object) {
            self.visit(depth + 1)?;
            let (branch, branch_refs) = self.resolve(branch, refs.clone())?;
            *refs = branch_refs;
            let branch = self.flatten_all_of(branch, refs, depth + 1)?;
            self.overlay_schema(&mut merged, branch, depth + 1)?;
        }
        self.overlay_schema(&mut merged, schema, depth)?;
        Ok(merged)
    }

    fn overlay_schema(
        &mut self,
        base: &mut Map<String, Value>,
        mut overlay: Map<String, Value>,
        depth: usize,
    ) -> Result<(), SchemaError> {
        self.visit(depth)?;
        if let Some(Value::Array(required)) = overlay.remove("required") {
            let entry = base
                .entry("required")
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(existing) = entry {
                for name in required {
                    if !existing.contains(&name) {
                        existing.push(name);
                    }
                }
            }
        }
        if let Some(Value::Object(properties)) = overlay.remove("properties") {
            let entry = base
                .entry("properties")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(existing) = entry {
                for (name, property) in properties {
                    match (existing.get_mut(&name), property) {
                        (Some(Value::Object(base)), Value::Object(overlay)) => {
                            self.overlay_schema(base, overlay, depth + 1)?;
                        }
                        (_, property) => {
                            existing.insert(name, property);
                        }
                    }
                }
            }
        }
        base.extend(overlay);
        Ok(())
    }

    fn normalize_tool_any_of(
        &mut self,
        schema: &mut Map<String, Value>,
        refs: &[String],
        depth: usize,
    ) -> Result<Option<Type>, SchemaError> {
        let Some(Value::Array(branches)) = schema.remove("anyOf") else {
            return Ok(None);
        };
        let mut common = Map::new();
        for key in ["title", "description", "enum", "default"] {
            if let Some(value) = schema.remove(key) {
                common.insert(key.into(), value);
            }
        }
        if common.get("default") == Some(&Value::Null) {
            common.remove("default");
        }
        let (branches, nullable) = self.branches(&branches, refs, false)?;
        let mut variants = Vec::new();
        for (branch, refs) in branches {
            let branch = Self::object(&branch)?;
            if branch.is_empty() {
                continue;
            }
            let mut combined = schema.clone();
            self.overlay_schema(&mut combined, branch.clone(), depth + 1)?;
            variants.push(self.build(Value::Object(combined), refs, depth + 1)?);
        }
        if variants.is_empty() {
            schema.extend(common);
            return Ok(None);
        }
        let mut result = Type::new(Kind::AnyOf(variants)).nullable(nullable);
        self.common(&mut result, &common)?;
        Ok(Some(result))
    }

    fn merge_one_of(
        &mut self,
        schema: &mut Map<String, Value>,
        refs: &[String],
        depth: usize,
    ) -> Result<(), SchemaError> {
        let Some(branches) = schema.get("oneOf").and_then(Value::as_array) else {
            return Ok(());
        };
        let mut objects = Vec::new();
        let mut other = Vec::new();
        let mut nullable = false;
        for branch in branches.iter().filter(|branch| branch.is_object()) {
            self.visit(depth + 1)?;
            let (branch, branch_refs) = self.resolve(branch.clone(), refs.to_vec())?;
            if branch
                .get("type")
                .is_some_and(|kind| kind == "null" || kind == &serde_json::json!(["null"]))
            {
                nullable = true;
                continue;
            }
            if branch.is_empty() {
                continue;
            }
            let branch = self.build(Value::Object(branch), branch_refs, depth + 1)?;
            if matches!(branch.kind, Kind::Object(_)) {
                objects.push(Self::object(&branch.to_array()?)?.clone());
            } else {
                other.push(branch.to_array()?);
            }
        }
        schema.remove("oneOf");
        if objects.is_empty() {
            if let Some(types) = scalar_branch_types(&other, nullable) {
                if types.iter().filter(|kind| *kind != "null").count() > 1 {
                    for key in TYPE_CONSTRAINTS {
                        schema.remove(*key);
                    }
                }
                schema.insert("type".into(), Value::Array(types));
                return Ok(());
            }
            if let Some(Value::Object(first)) = other.into_iter().next() {
                self.overlay_schema(schema, first, depth)?;
            }
        } else if objects.len() == 1 {
            self.overlay_schema(schema, objects.pop().unwrap(), depth)?;
        } else {
            *schema = self.merge_object_variants(objects, std::mem::take(schema), depth)?;
        }
        if nullable {
            let (names, _, _) = self.names(schema)?;
            let mut types: Vec<_> = names.into_iter().map(Value::String).collect();
            types.push(Value::String("null".into()));
            schema.insert("type".into(), Value::Array(types));
        }
        Ok(())
    }

    fn merge_object_variants(
        &mut self,
        variants: Vec<Map<String, Value>>,
        mut outer: Map<String, Value>,
        depth: usize,
    ) -> Result<Map<String, Value>, SchemaError> {
        self.visit(depth)?;
        let nullable = variants
            .iter()
            .any(|variant| variant.get("type").is_some_and(Value::is_array));
        let closed = variants
            .iter()
            .all(|variant| variant.get("additionalProperties") == Some(&Value::Bool(false)));
        let description = variants
            .iter()
            .find_map(|variant| variant.get("description").cloned());
        let mut required_sets = variants
            .iter()
            .filter_map(|variant| variant.get("required").and_then(Value::as_array));
        let mut required = required_sets.next().cloned().unwrap_or_default();
        if let Some(second) = required_sets.next() {
            required.retain(|name| second.contains(name));
            for names in required_sets {
                required.retain(|name| names.contains(name));
            }
        } else {
            required.clear();
        }
        for name in take_array(&mut outer, "required") {
            if !required.contains(&name) {
                required.push(name);
            }
        }
        let mut lists = IndexMap::<String, Vec<Value>>::new();
        for mut variant in variants {
            for (name, property) in take_properties(&mut variant) {
                lists.entry(name).or_default().push(property);
            }
        }
        for (name, property) in take_properties(&mut outer) {
            lists.entry(name).or_default().push(property);
        }
        let mut properties = Map::new();
        for (name, list) in lists {
            properties.insert(name, self.merge_variant_properties(list, depth + 1)?);
        }
        let kind = if nullable {
            serde_json::json!(["object", "null"])
        } else {
            Value::from("object")
        };
        outer.insert("type".into(), kind);
        outer.insert("properties".into(), properties.into());
        if !required.is_empty() {
            outer.insert("required".into(), required.into());
        }
        if let Some(description) = description {
            outer.entry("description").or_insert(description);
        }
        if closed {
            outer
                .entry("additionalProperties")
                .or_insert(Value::Bool(false));
        }
        Ok(outer)
    }

    fn merge_variant_properties(
        &mut self,
        values: Vec<Value>,
        depth: usize,
    ) -> Result<Value, SchemaError> {
        self.visit(depth)?;
        if values.len() == 1 {
            return Ok(values.into_iter().next().unwrap());
        }
        let mut objects = Vec::new();
        let mut merged = Map::new();
        let mut types = Vec::new();
        let mut enums = Vec::new();
        for value in values {
            let Value::Object(mut value) = value else {
                continue;
            };
            if value.get("type").is_some_and(|kind| {
                kind == "object" || kind == &serde_json::json!(["object", "null"])
            }) {
                objects.push(value);
                continue;
            }
            if let Some(kind) = value.get("type") {
                let names = kind
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_else(|| std::slice::from_ref(kind));
                for name in names {
                    if !types.contains(name) {
                        types.push(name.clone());
                    }
                }
            }
            for item in take_array(&mut value, "enum") {
                if !enums.contains(&item) {
                    enums.push(item);
                }
            }
            merged.extend(value);
        }
        match objects.len() {
            0 => {}
            1 => return Ok(objects.pop().unwrap().into()),
            _ => {
                return self
                    .merge_object_variants(objects, Map::new(), depth)
                    .map(Value::Object);
            }
        }
        if !merged.contains_key("items") && !types.is_empty() {
            let nonnull = types.iter().filter(|value| *value != "null").count();
            if nonnull > 1 {
                for key in TYPE_CONSTRAINTS {
                    merged.remove(*key);
                }
            }
            let kind = if types.len() == 1 {
                types.pop().unwrap()
            } else {
                types.into()
            };
            merged.insert("type".into(), kind);
        }
        if !enums.is_empty() {
            merged.insert("enum".into(), enums.into());
        }
        Ok(merged.into())
    }

    fn common(&self, result: &mut Type, schema: &Map<String, Value>) -> Result<(), SchemaError> {
        for key in ["title", "description"] {
            if let Some(value) = schema.get(key).filter(|value| !value.is_null()) {
                result
                    .attributes
                    .insert(key.into(), scalar_string(value).into());
            }
        }
        if let Some(value) = schema.get("enum").filter(|value| value.is_array()) {
            result.attributes.insert("enum".into(), value.clone());
        }
        if let Some(value) = schema.get("default") {
            if value.is_null() {
                return Err(SchemaError::new("不支持 null 类型的 default"));
            }
            result.attributes.insert("default".into(), value.clone());
        }
        Ok(())
    }

    fn names(&self, schema: &Map<String, Value>) -> Result<(Vec<String>, bool, bool), SchemaError> {
        let mut nullable = false;
        let mut names = Vec::new();
        match schema.get("type") {
            Some(Value::Array(values)) => {
                for value in values {
                    if value == "null" {
                        nullable = true;
                        continue;
                    }
                    let name = scalar_string(value);
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                if names.len() > 1 {
                    return Ok((names, nullable, true));
                }
            }
            Some(Value::String(value)) => names.push(value.clone()),
            None | Some(Value::Null) => {}
            _ => return Err(SchemaError::new("无法确定 JSON Schema 类型")),
        }
        if names.is_empty() {
            let has = |keys: &[&str]| {
                keys.iter()
                    .any(|key| schema.get(*key).is_some_and(|value| !value.is_null()))
            };
            let inferred = if has(&["properties", "additionalProperties", "required"]) {
                Some("object")
            } else if has(&["items", "minItems", "maxItems", "uniqueItems"]) {
                Some("array")
            } else if let Some(values) = schema.get("enum").and_then(Value::as_array) {
                infer_enum(values)
            } else if has(&["minLength", "maxLength", "pattern", "format"]) {
                Some("string")
            } else if has(&["minimum", "maximum", "multipleOf"]) {
                Some("number")
            } else {
                None
            };
            names.push(
                inferred
                    .or(self.reference_fallback.then_some("string"))
                    .ok_or_else(|| SchemaError::new("无法确定 JSON Schema 类型"))?
                    .into(),
            );
        }
        Ok((names, nullable, false))
    }

    fn branches(
        &self,
        branches: &[Value],
        refs: &[String],
        strict: bool,
    ) -> Result<ResolvedBranches, SchemaError> {
        let mut nullable = false;
        let mut schemas = Vec::new();
        for branch in branches {
            if !branch.is_object() {
                if strict {
                    return Err(SchemaError::new("anyOf 分支不支持布尔模式"));
                }
                continue;
            }
            let (branch, refs) = self.resolve(branch.clone(), refs.to_vec())?;
            if branch.get("type") == Some(&Value::String("null".into()))
                || branch.get("type") == Some(&serde_json::json!(["null"]))
            {
                nullable = true;
            } else {
                schemas.push((Value::Object(branch), refs));
            }
        }
        Ok((schemas, nullable))
    }

    fn resolve(
        &self,
        mut value: Value,
        mut refs: Vec<String>,
    ) -> Result<(Map<String, Value>, Vec<String>), SchemaError> {
        loop {
            let schema = Self::object(&value)?;
            let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
                return Ok((schema.clone(), refs));
            };
            if refs.len() > Self::MAX_DEPTH {
                return Err(SchemaError::new("JSON Schema 引用链超过 128 层"));
            }
            let target = if refs.iter().any(|item| item == reference) {
                Err(SchemaError::new(format!(
                    "JSON Schema 存在循环引用：{reference}"
                )))
            } else {
                self.reference_target(reference)
            };
            let mut merged = match target {
                Ok(target) => target.clone(),
                Err(_) if self.reference_fallback => {
                    let mut siblings = schema.clone();
                    siblings.remove("$ref");
                    return Ok((siblings, refs));
                }
                Err(error) => return Err(error),
            };
            refs.push(reference.into());
            for (key, value) in schema {
                if key != "$ref" {
                    merged.insert(key.clone(), value.clone());
                }
            }
            value = merged.into();
        }
    }

    fn reference_target(&self, reference: &str) -> Result<&Map<String, Value>, SchemaError> {
        let mut target = &self.root;
        if reference == "#" && !self.reference_fallback {
            return Self::object(target);
        }
        let path = reference
            .strip_prefix("#/")
            .ok_or_else(|| SchemaError::new("不支持非本地 JSON Schema 引用"))?;
        for segment in path.split('/') {
            let decoded = percent_encoding::percent_decode_str(segment)
                .decode_utf8()
                .map_err(|_| SchemaError::new("引用路径不是有效 UTF-8"))?;
            let segment = decoded.replace("~1", "/").replace("~0", "~");
            target = match target {
                Value::Array(values) => segment
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| values.get(index)),
                _ => target.get(&segment),
            }
            .ok_or_else(|| SchemaError::new(format!("找不到 JSON Schema 引用：{reference}")))?;
        }
        Self::object(target)
    }
}

fn scalar_branch_types(branches: &[Value], nullable: bool) -> Option<Vec<Value>> {
    if branches.len() < 2 {
        return None;
    }
    let mut types = Vec::new();
    for branch in branches {
        let kind = branch.get("type")?;
        let names = kind
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(kind));
        for name in names {
            if !matches!(
                name.as_str(),
                Some("string" | "integer" | "number" | "boolean")
            ) {
                return None;
            }
            if !types.contains(name) {
                types.push(name.clone());
            }
        }
    }
    if nullable {
        types.push(Value::String("null".into()));
    }
    Some(types)
}

fn take_array(schema: &mut Map<String, Value>, key: &str) -> Vec<Value> {
    match schema.remove(key) {
        Some(Value::Array(values)) => values,
        _ => Vec::new(),
    }
}

fn take_properties(schema: &mut Map<String, Value>) -> Map<String, Value> {
    match schema.remove("properties") {
        Some(Value::Object(properties)) => properties,
        _ => Map::new(),
    }
}

fn scalar_string(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Number(number) => number.to_string(),
        Value::Array(_) | Value::Object(_) => "Array".into(),
    }
}
fn integer_cast(value: &Value) -> i64 {
    match value {
        Value::Bool(value) => i64::from(*value),
        Value::Number(value) => value
            .as_i64()
            .unwrap_or_else(|| value.as_f64().unwrap_or(0.0) as i64),
        Value::String(value) => value.trim().parse::<f64>().unwrap_or(0.0) as i64,
        Value::Array(values) => i64::from(!values.is_empty()),
        Value::Object(values) => i64::from(!values.is_empty()),
        Value::Null => 0,
    }
}
fn numeric(value: &Value) -> Option<Value> {
    if value.is_number() {
        return Some(value.clone());
    }
    let value = value.as_str()?.trim();
    if let Ok(number) = value.parse::<i64>() {
        return Some(number.into());
    }
    value
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map(Value::Number)
}
fn php_bool(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty() && s != "0",
        Value::Array(values) => !values.is_empty(),
        Value::Object(values) => !values.is_empty(),
        Value::Bool(true) => true,
    }
}
fn infer_enum(values: &[Value]) -> Option<&'static str> {
    let mut resolved = None;
    for value in values {
        let current = match value {
            Value::Bool(_) => "boolean",
            Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            _ => return None,
        };
        resolved = match resolved {
            None => Some(current),
            Some(previous) if previous == current => Some(previous),
            Some("integer" | "number") if matches!(current, "integer" | "number") => Some("number"),
            _ => return None,
        };
    }
    resolved
}
