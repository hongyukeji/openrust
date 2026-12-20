use super::*;
impl Case {
    fn comment(&self, table: bool, text: &str) {
        let mut escaped = text.replace('\'', "''");
        if self.db.driver == "mysql" {
            escaped = escaped.replace('\\', "\\\\")
        }
        self.sql(&match (self.db.driver, table) {
            ("mysql", true) => format!("alter table {TABLE} comment = '{escaped}'"),
            ("mysql", false) => {
                format!("alter table {TABLE} modify name varchar(80) comment '{escaped}'")
            }
            ("pgsql", true) => format!("comment on table {TABLE} is '{escaped}'"),
            ("pgsql", false) => format!("comment on column {TABLE}.name is '{escaped}'"),
            _ => return,
        });
    }
    fn wrapper(&self, check: bool) {
        let mut cmd = if cfg!(windows) {
            let mut c = self.cmd(Path::new("cmd"));
            c.args(["/d", "/c"]).arg(self.root.join("artisan.bat"));
            c
        } else {
            self.cmd(&self.root.join("artisan"))
        };
        cmd.args(["model:fields", MODEL]);
        if check {
            cmd.arg("--check");
        }
        self.exec("artisan-wrapper", &mut cmd, true);
    }
    fn first(&self) {
        self.artisan(&["make:model", MODEL, "--force"], true);
        let mut plain = self.text();
        for key in [
            "model_fields!",
            "#[generated",
            "@auto-generated",
            "openrust:model-fields",
        ] {
            assert!(!plain.contains(key))
        }
        let extra = "\nimpl FieldReferenceProbe { pub fn business_label(&self) -> &str { \"保留业务方法\" } }\n// 保留首次生成前的业务注释\n";
        plain.push_str(extra);
        self.write(&plain);
        self.compile("plain", &plain, STRICT, true);
        let before = snapshot(&self.model);
        self.artisan(&["model:fields", MODEL, "--check"], false);
        assert_eq!(before, snapshot(&self.model));
        self.wrapper(false);
        let first = self.text();
        assert_eq!(first.matches(MAC).count(), 1);
        assert_eq!(first.matches(ATTR).count(), 1);
        order(&first, &["use openrust::", MAC, TY]);
        assert!(first.ends_with(extra));
        self.compile("first", &first, STRICT, true);
        let before = snapshot(&self.model);
        self.wrapper(false);
        self.wrapper(true);
        assert_eq!(before, snapshot(&self.model));
    }
    fn resources(&mut self) {
        for (locale, label) in [("en", "Table"), ("zh-Hant", "表名"), ("zh-Hans", "表名")] {
            self.locale = locale;
            let needle = format!("/// {label}\n        TABLE");
            self.check(self.text().contains(&needle));
            self.refresh();
            let s = self.text();
            assert!(s.contains(ATTR) && !s.contains("/*\n|---") && s.contains(&needle));
            assert_eq!(s.contains("/// 姓名"), self.db.driver != "sqlite");
            self.compile(&format!("locale-{locale}"), &s, STRICT, true);
            self.check(true);
        }
        let mut resources = BTreeMap::new();
        for locale in [
            "fr", "de", "es", "it", "pt", "ja", "ko", "ru", "ar", "hi", "th", "vi", "tr", "id",
            "nl",
        ] {
            let file = self.root.join(format!("lang/{locale}/console.json"));
            resources.insert(file.clone(), fs::read(&file).ok());
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let data = serde_json::json!({"model_fields":{"title":format!("Fields {locale}"),"notice":"Database schema","sync":"Sync \u{60}./artisan model:fields :model\u{60}.","table":format!("Table-{locale}")}});
            fs::write(file, data.to_string()).unwrap();
            self.locale = locale;
            self.refresh();
            let s = self.text();
            assert!(s.contains(ATTR) && s.contains(&format!("/// Table-{locale}\n        TABLE")));
            assert_eq!(s.matches(MAC).count(), 1);
            self.check(true);
        }
        let file = self.root.join("lang/fr/console.json");
        // 保留末轮荷兰语表名，仅改变标题。切换语言本身不应令字段过期。
        let mut data: Value =
            serde_json::from_str(&read(self.root.join("lang/nl/console.json"))).unwrap();
        data["model_fields"]["title"] = "Nouveau /* titre */".into();
        fs::write(&file, data.to_string()).unwrap();
        self.locale = "fr";
        self.check(true);
        assert!(self.text().contains("/// Table-nl\n        TABLE"));
        self.refresh();
        let s = self.text();
        assert!(!s.contains("Nouveau"));
        assert_eq!(s.matches(MAC).count(), 1);
        self.compile("language", &s, STRICT, true);
        fs::write(file, "{}").unwrap();
        self.refresh();
        assert!(self.text().contains(ATTR));
        for (file, old) in resources {
            if let Some(bytes) = old {
                fs::write(file, bytes).unwrap()
            } else {
                fs::remove_file(file).unwrap()
            }
        }
        self.locale = "zh-Hans";
        self.refresh();
    }
    fn comments(&self) {
        let docs = self.work.join("documentation");
        self.exec(
            "rustdoc",
            self.compiler("rustdoc")
                .args(["--crate-name", "generated", "--document-private-items"])
                .arg(self.work.join("generated.rs"))
                .arg("-o")
                .arg(&docs),
            true,
        );
        let html = read(docs.join("generated/struct.FieldReferenceProbe.html"));
        assert!(html.contains("姓名") && html.contains("associatedconstant.NAME"));
        let old = self.text();
        self.comment(false,"姓名 \"别名\" '引号'\\路径\n第二行 */\r#[allow(dead_code)]\n\"; compile_error!(\"注入\"); //");
        self.check(false);
        self.refresh();
        self.compile("escaped", &(self.text() + REF), STRICT, true);
        assert_ne!(self.text(), old);
        self.check(true);
        let before = snapshot(&self.model);
        self.refresh();
        assert_eq!(snapshot(&self.model), before);
        for empty in [" \t\n", ""] {
            self.comment(false, empty);
            self.refresh();
            let s = self.text();
            assert!(!s.contains("#[doc ="));
            assert_eq!(s.matches("/// ").count(), 1);
        }
        for value in ["测试表", "表 \"注释\"\n第二行\r控制字符", " \t\n", ""] {
            self.comment(true, value);
            self.check(value.is_empty());
            self.refresh();
            let s = self.text();
            if value == "测试表" {
                assert!(s.contains("/// 测试表\n        TABLE"))
            }
            if value.trim().is_empty() {
                assert!(s.contains("/// 表名\n        TABLE"))
            }
            self.compile("description", &(s + REF), STRICT, true);
            self.check(true);
        }
    }
    pub(super) fn structure(&mut self) {
        self.comment(false, "姓名");
        self.first();
        self.artisan(&["make:model", MODEL, "--force", "--fields"], true);
        let s = self.text();
        assert_eq!(
            declarations(&s),
            [
                ("TABLE", TABLE),
                ("NAME", "name"),
                ("ID", "id"),
                ("ORDER", "order"),
                ("PARENT_ID", "parent_id"),
                ("DISPLAY_NAME", "display-name"),
                ("COLUMN_1ST", "1st")
            ]
            .map(|(k, v)| (k, v.to_owned()))
        );
        for term in [
            "/// 表名\n        TABLE",
            META,
            "NAME = \"name\"",
            "DISPLAY_NAME = \"display-name\"",
            "COLUMN_1ST = \"1st\"",
            "ORDER = \"order\"",
        ] {
            assert!(s.contains(term), "{term}")
        }
        assert_eq!(s.matches(&format!("\"{TABLE}\"")).count(), 1);
        assert!(!s.contains("#[allow(dead_code") && !s.contains("@model"));
        order(&s, &["use openrust::", MAC, TY]);
        assert_eq!(s.contains("/// 姓名"), self.db.driver != "sqlite");
        if self.db.driver == "sqlite" {
            assert!(!s.contains("#[doc ="));
            assert_eq!(s.matches("/// ").count(), 1);
        }
        self.resources();
        assert_eq!(self.text(), s);
        self.refresh();
        assert_eq!(self.text(), s);
        self.write(&(s + "\n// 保留业务代码\n"));
        self.refresh();
        assert!(self.text().ends_with("// 保留业务代码\n"));
        self.compile("generated", &(self.text() + REF), STRICT, true);
        self.compile(
            "missing",
            &(self.text() + &REF.replace("::NAME", "::NAEM")),
            LIB,
            false,
        );
        if self.db.driver != "sqlite" {
            self.comments()
        }
    }
}
