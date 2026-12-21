use super::*;
const MENU: &str = "2026_12_20_000026_add_admin_menu_options";
const SIBLINGS: &str = "2026_12_19_000020_unique_admin_department_siblings";
impl Site {
    fn rollback_steps(&self, migration: &str) -> [String; 4] {
        let steps=one(&self.db,&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')")).parse::<usize>().unwrap();
        assert!(steps > 0);
        [
            "migrate:rollback".to_owned(),
            "--force".to_owned(),
            format!("--step={steps}"),
            format!("--path=vendor/openrust-admin/database/migrations/{migration}.rs"),
        ]
    }
    fn rejected(&self, args: &[&str], migration: &str) {
        let log = acceptance::Scratch::new("migration-refusal");
        let out = log.path().join("out");
        let err = log.path().join("err");
        let result = acceptance::run(
            self.command()
                .arg("artisan")
                .args(args)
                .stdout(std::fs::File::create(&out).unwrap())
                .stderr(std::fs::File::create(&err).unwrap()),
            45,
        );
        assert!(!result.success());
        if migration == MENU {
            let output =
                std::fs::read_to_string(out).unwrap() + &std::fs::read_to_string(err).unwrap();
            assert!(output.contains("清空个性化显示选项"));
        }
        assert_eq!(
            one(
                &self.db,
                &format!("SELECT migration FROM migrations WHERE migration='{migration}'")
            ),
            migration
        );
    }
    fn rollback(&self, args: &[&str], migration: &str) {
        self.cli(args);
        assert!(
            self.db
                .column(&format!(
                    "SELECT migration FROM migrations WHERE migration='{migration}'"
                ))
                .is_empty()
        );
    }
    pub(super) fn migrate(&self, modules: bool) {
        let mut expected = vec![
            "admin_media",
            "admin_roles",
            "admin_role_users",
            "admin_role_permissions",
            "admin_menus",
            "admin_departments",
            "admin_positions",
            "admin_assignments",
            "admin_suspensions",
            "admin_todos",
            "admin_organizations",
            "admin_user_groups",
            "admin_group_members",
            "admin_data_scopes",
            "admin_scope_departments",
        ];
        if modules {
            expected.extend([
                "blog_articles",
                "blog_references",
                "blog_tags",
                "blog_categories",
                "blog_article_tag",
                "blog_article_revisions",
                "forum_topics",
                "forum_boards",
                "forum_moderators",
                "forum_replies",
            ]);
        }
        let check = |installed| {
            let tables = self.tables();
            for &name in &expected {
                assert_eq!(tables.iter().any(|s| s == name), installed, "{name}");
            }
        };
        assert!(self.tables().is_empty());
        let migrate = || self.cli(&["migrate", "--force"]);
        migrate();
        migrate();
        check(true);
        let db = &self.db;
        db.fixture_write("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data) VALUES ('00000000-0000-4000-8000-000000000001','host','users',1,'{}')");
        self.cli(&["migrate:rollback", "--force"]);
        check(false);
        migrate();
        check(true);
        assert_eq!(one(db, "SELECT type FROM notifications"), "host");
        let rollback = self.rollback_steps(MENU);
        let args = rollback.each_ref().map(String::as_str);
        self.rollback(&args, MENU);
        db.fixture_write("INSERT INTO admin_menus(name) VALUES('菜单升级测试')");
        let folder = one(db, "SELECT id FROM admin_menus WHERE name='菜单升级测试'");
        db.fixture_write(&format!("INSERT INTO admin_menus(name,resource,parent_id,position) VALUES ('附件升级测试','media',{folder},8)"));
        migrate();
        migrate();
        assert_eq!(
            one(
                db,
                &format!(
                    "SELECT name FROM admin_menus WHERE resource='media' AND parent_id={folder} AND position=8 AND options IS NULL"
                )
            ),
            "附件升级测试"
        );
        db.fixture_write(
            r#"UPDATE admin_menus SET options='{"hidden":true}' WHERE resource='media'"#,
        );
        self.rejected(&args, MENU);
        assert_eq!(
            serde_json::from_str::<Value>(&one(
                db,
                "SELECT options FROM admin_menus WHERE resource='media'"
            ))
            .unwrap(),
            json!({"hidden":true})
        );
        db.fixture_write("DELETE FROM admin_menus WHERE resource='media'");
        db.fixture_write(&format!("DELETE FROM admin_menus WHERE id={folder}"));
        db.fixture_write(site::ACCOUNT);
        self.cli(&["admin:user", "1"]);
        db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1");
    }
}
pub(super) struct Siblings {
    pub left: u64,
    pub right: u64,
    pub branch: u64,
    pub job: u64,
    pub sibling: Value,
    pub path: String,
    pub item: String,
}
impl Siblings {
    pub(super) fn finish(self, site: &Site) {
        let rollback = site.rollback_steps(SIBLINGS);
        let args = rollback.each_ref().map(String::as_str);
        site.rejected(&args, SIBLINGS);
        assert_eq!(
            site.db
                .column("SELECT id FROM admin_departments WHERE name='支持组' ORDER BY id"),
            [self.left.to_string(), self.right.to_string()]
        );
        assert_eq!(
            one(
                &site.db,
                &format!("SELECT code FROM admin_positions WHERE id={}", self.job)
            ),
            "lead_it"
        );
        {
            let server = http::Server::launch(site.command().env("CACHE_STORE", "array"));
            site.cli(&["admin:user", "1"]);
            let mut admin = Session::login(&server, "admin");
            admin.call("POST", &self.path, self.sibling, 409);
            admin.call("PUT", &self.item, json!({"name":"客户支持组"}), 200);
        }
        site.rollback(&args, SIBLINGS);
        site.cli(&["migrate", "--force"]);
        assert_eq!(
            one(
                &site.db,
                &format!(
                    "SELECT parent_id FROM admin_departments WHERE id={}",
                    self.right
                )
            ),
            self.branch.to_string()
        );
    }
}
