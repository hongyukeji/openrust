use super::*;
const NESTED: &str = "Admin/FieldReferenceProbe";
fn files(dir: &Path) -> std::collections::BTreeSet<PathBuf> {
    if !dir.exists() {
        return Default::default();
    }
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect()
}
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in files(from) {
        let dest = to.join(entry.file_name().unwrap());
        if entry.is_dir() {
            copy_tree(&entry, &dest);
        } else {
            fs::copy(entry, dest).unwrap();
        }
    }
}
impl Case {
    pub(super) fn registered(&self, refreshed: &str) {
        for arg in ["--table=not_a_table", "--database=not_a_connection"] {
            self.artisan(&["model:fields", MODEL, arg], false);
            assert_eq!(self.text(), refreshed);
        }
        for name in [NESTED, "LinkedProbe"] {
            self.artisan(
                &[
                    "make:model",
                    name,
                    "--force",
                    "--fields",
                    &format!("--table={TABLE}"),
                    &format!("--database={}", self.db.driver),
                ],
                true,
            );
        }
        let linked = self.root.join("app/models/linked_probe.rs");
        let nested = self.root.join("app/models/admin/field_reference_probe.rs");
        let s = read(&nested);
        self.compile(
            "nested",
            &(s.clone() + &REF.replace("::NAME", "::FULL_NAME")),
            LIB,
            true,
        );
        assert!(s.contains("artisan model:fields Admin/FieldReferenceProbe") && s.contains(META));
        let table_value = format!("TABLE = \"{TABLE}\";");
        assert!(
            s.contains(&table_value) && s.contains(&format!(".connection(\"{}\")", self.db.driver))
        );
        // 默认连接故意不可用，已编译的模型必须使用自身的具名连接。
        let empty = format!("{SETUP}{}", include_str!("registered.stub"));
        let code = format!(
            "mod app {{ pub mod models {{ pub mod linked_probe {{ include!({linked:?}); }} pub mod admin {{ pub mod field_reference_probe {{ include!({nested:?}); }} }} }} }}\n{empty}"
        );
        let runner = self.compile("registered", &code, BIN, true);
        let run = |args: &[&str], ok| {
            self.exec(
                "registered-fields",
                self.cmd(&runner).arg("model:fields").args(args),
                ok,
            )
        };
        let state = || [snapshot(&linked), snapshot(&nested)];
        run(&["--all", "--check"], true);
        let original = read(&linked);
        let stale = original.replace(
            "ModelMetadata::new(LinkedProbe::TABLE)",
            "ModelMetadata::new(\"different_table\")",
        );
        assert_ne!(stale, original);
        fs::write(&linked, &stale).unwrap();
        run(&["LinkedProbe"], false);
        assert_eq!(read(&linked), stale);
        fs::write(&linked, original).unwrap();
        run(&["LinkedProbe", NESTED, "--check"], true);
        run(&["LinkedProbe", "--all"], false);
        let none = self.compile("unregistered", &empty, BIN, true);
        let out = self.exec(
            "empty",
            self.cmd(&none).args(["model:fields", "--all", "--check"]),
            false,
        );
        assert!(
            String::from_utf8([out.stdout, out.stderr].concat())
                .unwrap()
                .contains("没有已编译")
        );
        let check = self.work.join("read-only");
        for path in [&linked, &nested] {
            let dest = check.join(path.strip_prefix(&self.root).unwrap());
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(path, dest).unwrap();
        }
        copy_tree(&self.root.join("lang"), &check.join("lang"));
        assert!(!check.join("tmp").exists());
        self.exec(
            "no-lock",
            self.cmd(&runner).env("APP_BASE_PATH", &check).args([
                "model:fields",
                "--all",
                "--check",
            ]),
            true,
        );
        assert!(!check.join("tmp").exists());
        self.sql(&format!("alter table {TABLE} add registered_extra integer"));
        let before = state();
        let locks = files(&self.root.join("tmp"));
        let result = run(&["--all", "--check"], false);
        assert_eq!(result.status.code(), Some(1));
        let output = String::from_utf8(result.stdout).unwrap();
        for file in [&linked, &nested] {
            assert!(output.contains(file.to_str().unwrap()));
        }
        assert_eq!(before, state());
        assert_eq!(locks, files(&self.root.join("tmp")));
        run(&["LinkedProbe", "UnknownProbe"], false);
        assert_eq!(before, state());
        run(&["LinkedProbe", NESTED, "--table=unused"], false);
        assert_eq!(before, state());
        run(&["--all"], true);
        for file in [&linked, &nested] {
            assert!(read(file).contains("REGISTERED_EXTRA"))
        }
        let after = state();
        run(&["--all"], true);
        run(&["--all", "--check"], true);
        assert_eq!(after, state());
        run(&["LinkedProbe", "--database=not_configured"], false);
        assert_eq!(after, state());
        self.sql("create table field_reference_other (id integer, payload integer)");
        fs::write(
            &nested,
            read(&nested).replace(&table_value, "TABLE = \"field_reference_other\";"),
        )
        .unwrap();
        self.compile("registered", &code, BIN, true);
        run(&[NESTED, "--check"], false);
        run(&[NESTED], true);
        let text = read(&nested);
        assert!(text.contains("PAYLOAD") && !text.contains("REGISTERED_EXTRA"));
        run(&["--all", "--check"], true);
        self.sql("drop table field_reference_other");
        self.sql(&format!("alter table {TABLE} drop column registered_extra"));
    }
}
