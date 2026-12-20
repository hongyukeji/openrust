use super::*;
impl Case {
    fn reject(&self, bad: &str) {
        self.write(bad);
        self.artisan(&["model:fields", MODEL], false);
        assert_eq!(self.text(), bad);
    }
    fn refresh_source(&self, before: &str) -> String {
        self.write(before);
        self.refresh();
        self.text()
    }
    fn source_boundaries(&self, s: &str) {
        let start = s.find(MAC).unwrap();
        let end = s.find(TY).unwrap();
        for broken in [
            format!("{s}{}", &s[start..end]),
            s.replacen("#[generated(command =", "#[generated(unknown =", 1),
            s.replacen("    FieldReferenceProbe {", "    AnotherProbe {", 1),
            format!("{s}\nopenrust::model_fields! {{ FieldReferenceProbe {{ ID = \"id\"; }} }}\n"),
            s.replacen(
                "    #[generated(",
                "    #[generated(command = \"duplicate\")]\n    #[generated(",
                1,
            ),
            s.replacen("#[generated(command =", "#[generated(broken =", 1),
            s.replacen(MAC, "openrust::missing_fields!", 1),
            s.replace(MAC, "openrust::other_fields!"),
            format!("{s}\nfn incomplete(\n"),
        ] {
            assert_ne!(broken, s);
            self.reject(&broken);
        }
        let edited = s
            .replace("| 模型表与字段", "| 我的模型字段")
            .replace("FULL_NAME = \"full_name\";", "FULL_NAME = \"edited_name\";");
        assert_eq!(self.refresh_source(&edited), s);
        self.check(true);
        assert_eq!(
            self.refresh_source(&s.replace(&format!("    {ATTR}\n"), "")),
            s
        );
        let before = &s[..start];
        let after = &s[end..];
        let business = format!("{before}{after}");
        let reference = REF.replace("::NAME", "::FULL_NAME");
        self.write(&business);
        self.compile("deleted", &(business.clone() + &reference), LIB, false);
        self.refresh();
        assert_eq!(self.text(), s);
        self.compile("recovered", &(self.text() + &reference), LIB, true);
        self.check(true);
        let neighbor = format!(
            "{before}/* 业务说明，不能被生成器删除或移动。 */\n{}",
            &s[start..]
        );
        assert_eq!(self.refresh_source(&neighbor), neighbor);
        assert_eq!(
            self.refresh_source(&s.replace(ATTR, &ATTR.replace(")]", ",)]"))),
            s
        );
        let header = "//! 模型模块说明\n#![allow(dead_code)]\n";
        let decorated=format!("{header}{business}").replace(TY,"pub const EXAMPLE: &str = r###\"括号 } { 与 \"引号\"\"###;\n/// 模型类型说明\n#[derive(Default)]\npub struct FieldReferenceProbe");
        let text = self.refresh_source(&decorated);
        assert!(text.starts_with(header));
        order(&text, &[MAC, "pub const EXAMPLE"]);
        assert!(
            text.contains("/// 模型类型说明\n#[derive(Default)]\npub struct FieldReferenceProbe")
        );
        self.compile("decorated", &(text.clone() + &reference), STRICT, true);
        self.refresh();
        assert_eq!(self.text(), text);
        let shebang = "\u{feff}#!/usr/bin/env rust-script\n";
        let text = self.refresh_source(&format!("{shebang}{text}"));
        assert!(text.starts_with(&format!("{shebang}//! 模型模块说明")));
        self.compile("shebang", &(text + &reference), STRICT, true);
        let windows = self.refresh_source(&s.replace('\n', "\r\n"));
        assert!(windows.ends_with(&after.replace('\n', "\r\n")));
        self.refresh();
        assert_eq!(self.text(), windows);
        let inline = self.refresh_source(&business.replacen(";\n\npub struct", "; pub struct", 1));
        order(&inline, &[MAC, "pub struct"]);
        self.compile("inline", &(inline + &reference), STRICT, true);
        let no_import = regex::Regex::new(r"\b(ModelState|ModelMetadata|Model)\b")
            .unwrap()
            .replace_all(
                business.split_once(";\n").unwrap().1.trim_start(),
                "openrust::database::eloquent::$0",
            );
        let text = self.refresh_source(&format!("{header}/// 模型类型说明\n{no_import}"));
        assert!(text.contains("/// 模型类型说明\npub struct"));
        self.compile("no_import", &(text + &reference), STRICT, true);
        let raw = r####"
pub const MARKER_EXAMPLE: &str = r###"
// openrust:model-fields begin
保留示例文本
// openrust:model-fields end
// @auto-generated:model-fields:begin
保留新标记示例
// @auto-generated:model-fields:end
"###;
"####;
        let text = self.refresh_source(&(business + raw));
        assert!(text.contains(raw));
        self.compile("raw_markers", &(text + &reference), STRICT, true);
        self.write(s);
    }
    fn table_names(&self, s: &str) {
        let q = self.quote;
        for (name, cols) in [
            ("collision", format!("{q}a-b{q} integer, a_b integer")),
            ("unicode", format!("{q}姓名{q} integer")),
            (
                "table_collision",
                format!("{q}table{q} integer, column_table integer"),
            ),
        ] {
            let table = format!("field_{name}");
            self.sql(&format!("create table {table} ({cols})"));
            let arg = format!("--table={table}");
            self.artisan(&["model:fields", MODEL, &arg], false);
            assert_eq!(self.text(), s);
            if name == "collision" {
                self.artisan(&["make:model", "CollisionProbe", "--fields", &arg], false);
                assert!(!self.root.join("app/models/collision_probe.rs").exists());
            }
            self.sql(&format!("drop table {table}"));
        }
        let odd = "field\"custom";
        let identifier = format!("{q}{}{q}", odd.replace(q, &format!("{q}{q}")));
        self.sql(&format!("create table {identifier} (id integer)"));
        let quoted = self.make("QuotedProbe", odd);
        self.compile(
            "quoted",
            &(quoted + "\npub fn reference() -> &'static str { QuotedProbe::ID }\n"),
            LIB,
            true,
        );
        self.sql(&format!("drop table {identifier}"));
        let src = format!(
            "use openrust::database::eloquent::{{Model, ModelMetadata, ModelState}};\n\n{}",
            &s[s.find(TY).unwrap()..]
        )
        .replace(MODEL, "SourceTableProbe")
        .replace(
            "ModelMetadata::new(SourceTableProbe::TABLE)",
            &format!("ModelMetadata::new(\"{TABLE}\")"),
        );
        let path = self.root.join("app/models/source_table_probe.rs");
        fs::write(&path, &src).unwrap();
        self.artisan(&["model:fields", "SourceTableProbe"], true);
        let text = read(&path);
        assert!(
            text.contains(&format!("TABLE = \"{TABLE}\";"))
                && text.contains("ModelMetadata::new(SourceTableProbe::TABLE)")
        );
        self.compile("source_table", &text, STRICT, true);
        let getter=src.replace("impl Model for SourceTableProbe {",&format!("impl Model for SourceTableProbe {{\n    fn get_table(&self) -> &'static str {{ \"{TABLE}\" }}")).replace(&format!("ModelMetadata::new(\"{TABLE}\")"),"ModelMetadata::new(\"fallback\")");
        fs::write(&path, getter).unwrap();
        self.artisan(
            &[
                "model:fields",
                "SourceTableProbe",
                &format!("--table={TABLE}"),
            ],
            true,
        );
        let text = read(&path);
        assert!(text.contains("ModelMetadata::new(\"fallback\")"));
        self.compile("getter", &text, STRICT, true);
        fs::remove_file(path).unwrap();
        self.sql(&format!("create table field_table_column (zeta integer, {q}table{q} integer, id integer primary key, alpha integer)"));
        let probe = self.make("TableColumnProbe", "field_table_column");
        assert_eq!(
            declarations(&probe),
            [
                ("TABLE", "field_table_column"),
                ("ZETA", "zeta"),
                ("COLUMN_TABLE", "table"),
                ("ID", "id"),
                ("ALPHA", "alpha")
            ]
            .map(|(k, v)| (k, v.to_owned()))
        );
        self.compile(
            "table_column",
            &(probe + "\npub fn reference() -> &'static str { TableColumnProbe::COLUMN_TABLE }\n"),
            STRICT,
            true,
        );
        self.artisan(&["model:fields", MODEL, "--table=field_table_column"], true);
        let text = self.text();
        assert!(
            text.contains("TABLE = \"field_table_column\";")
                && text.contains(META)
                && !text.contains(TABLE)
        );
        self.compile(
            "table_override",
            &(text + "\npub fn reference() -> &'static str { FieldReferenceProbe::TABLE }\n"),
            STRICT,
            true,
        );
        self.sql("drop table field_table_column");
        self.reject(&format!(
            "{s}\nimpl FieldReferenceProbe {{ pub const TABLE: &str = \"manual\"; }}\n"
        ));
        self.write(s);
    }
    fn schema_changes(&mut self) {
        self.sql(
            "create table field_order_probes (zeta integer, id integer primary key, alpha integer)",
        );
        self.make("OrderProbe", "field_order_probes");
        self.sql("drop table field_order_probes");
        self.sql(
            "create table field_order_probes (alpha integer, zeta integer, id integer primary key)",
        );
        let file = self.root.join("app/models/order_probe.rs");
        let before = snapshot(&file);
        let check = ["model:fields", "OrderProbe", "--check"];
        assert_eq!(self.artisan(&check, false).status.code(), Some(1));
        assert_eq!(before, snapshot(&file));
        self.artisan(&check[..2], true);
        let text = read(&file);
        assert_eq!(
            declarations(&text).iter().map(|v| v.0).collect::<Vec<_>>(),
            ["TABLE", "ALPHA", "ZETA", "ID"]
        );
        self.compile("order", &text, STRICT, true);
        self.artisan(&check, true);
        self.sql("drop table field_order_probes");
        fs::remove_file(file).unwrap();
        self.sql(
            "create table tenant_field_prefix_probes (id integer primary key, title varchar(80))",
        );
        self.sql("insert into tenant_field_prefix_probes (id, title) values (1, '前缀表')");
        match self.db.driver {
            "mysql" => self.sql("alter table tenant_field_prefix_probes comment = '租户记录'"),
            "pgsql" => self.sql("comment on table tenant_field_prefix_probes is '租户记录'"),
            _ => {}
        }
        self.prefix = "tenant_";
        let text = self.make("PrefixProbe", "field_prefix_probes");
        assert!(text.contains("TABLE = \"field_prefix_probes\";"));
        assert_eq!(text.contains("/// 租户记录"), self.db.driver != "sqlite");
        let consumer = self.compile(
            "prefix",
            &(text + SETUP + include_str!("prefix.stub")),
            BIN,
            true,
        );
        self.exec("prefix-consumer", &mut self.cmd(&consumer), true);
        self.artisan(&["model:fields", "PrefixProbe", "--check"], true);
        self.prefix = "";
        self.sql("drop table tenant_field_prefix_probes");
    }
    pub(super) fn templates(&mut self, s: &str) {
        self.table_names(s);
        self.source_boundaries(s);
        self.schema_changes();
        self.artisan(&["make:model", MODEL, "--fields"], false);
        assert_eq!(self.text(), s);
        self.artisan(&["make:model", "PlainProbe", "--force"], true);
        assert!(!read(self.root.join("app/models/plain_probe.rs")).contains("model_fields!"));
        self.artisan(&["make:model", "NoFields", "--database=sqlite"], false);
        assert!(!self.root.join("app/models/no_fields.rs").exists());
        self.artisan(&["model:fields", "../User"], false);
        let stub = self.root.join("stubs/model.rs.stub");
        fs::create_dir_all(stub.parent().unwrap()).unwrap();
        let model = self.root.join("app/models/stub_probe.rs");
        let template = read(
            self.root
                .join("vendor/openrust-framework/src/foundation/console/stubs/model.rs.stub"),
        );
        let table = format!("--table={TABLE}");
        let connection = format!("--database={}", self.db.driver);
        let make = ["make:model", "StubProbe", "--fields", &table, &connection];
        fs::write(&stub, template.replace("{{connection}}", "")).unwrap();
        self.artisan(&make, false);
        assert!(!model.exists());
        fs::write(&stub, &template).unwrap();
        self.artisan(&make, true);
        let text = read(&model);
        assert!(text.contains(&format!(".connection(\"{}\")", self.db.driver)));
        self.compile("custom_stub", &text, STRICT, true);
        fs::remove_file(&model).unwrap();
        fs::write(
            &stub,
            template.replace("{{table_reference}}", "\"{{table}}\""),
        )
        .unwrap();
        self.artisan(&make, true);
        let text = read(&model);
        assert!(text.contains("ModelMetadata::new(StubProbe::TABLE)"));
        assert_eq!(text.matches(&format!("\"{TABLE}\"")).count(), 1);
        self.compile("legacy_stub", &text, STRICT, true);
    }
}
