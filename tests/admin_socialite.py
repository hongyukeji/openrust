"""在独立源码中复用 Fortify 的 OAuth 协议服务器与迁移，联调后台浏览器入口。"""

import os
import shutil
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile


def browser(origin, admitted):
    from playwright.sync_api import sync_playwright, expect
    with sync_playwright() as pw, pw.chromium.launch() as chromium:
        page = chromium.new_page(viewport={'width': 390, 'height': 820})
        page.goto(origin + '/admin')
        login = page.locator('a[href="/auth/google/redirect?from_admin=1"]')
        expect(login).to_be_visible()
        expect(page.locator('a[href="/auth/github/redirect?from_admin=1"]')).to_be_visible()
        path = page.locator('[data-api]').get_attribute('data-api')
        api = origin + path
        def session():
            return page.request.get(api + '/session').json()['data']
        before = session()
        assert not before['authenticated']
        with page.expect_response(lambda r: '/auth/google/callback?' in r.url) as callback:
            login.click()
        assert callback.value.status == 302
        after = session()
        assert after['authenticated'] and after['allowed'] == admitted
        assert after['csrf_token'] != before['csrf_token']
        me = page.request.get(api + '/me', headers={'Accept': 'application/json'})
        assert me.status == (200 if admitted else 403), me.status
        if admitted:
            assert me.json()['data']['id'] == 1
        print('Admin OAuth callback and access PASS', admitted)


CHECK = '''
#[tokio::test]
async fn admin_browser_socialite() {
    let protocol = mock().await;
    let server = server(&protocol, "full", false).await;
    let app = server._kernel.get_application();
    let db = app.make::<openrust::database::DatabaseManager>().await.unwrap().connection(None).unwrap();
    let mut schema = db.get_schema_builder();
    schema.create("activity_log", |t| {
        t.id(); t.text("log_name"); t.text("description"); t.text("event").nullable();
        t.nullable_morphs("subject", Some("subject"), None); t.nullable_morphs("causer", Some("causer"), None);
        t.text("request_id").nullable(); t.json("properties").nullable(); t.json("attribute_changes").nullable(); t.timestamps();
    }).await.unwrap();
    schema.create("admin_roles", |t| { t.id(); }).await.unwrap();
    schema.create("admin_role_permissions", |t| { t.integer("role_id"); t.text("ability"); }).await.unwrap();
    schema.create("admin_role_users", |t| { t.integer("role_id"); t.integer("user_id"); }).await.unwrap();
    schema.create("admin_suspensions", |t| { t.integer("user_id"); }).await.unwrap();
    for granted in [false, true] {
        if granted {
            db.table("admin_roles").insert(&[BTreeMap::from([("id".into(),1.into())])]).await.unwrap();
            db.table("admin_role_permissions").insert(&[BTreeMap::from([("role_id".into(),1.into()),("ability".into(),"admin.access".into())])]).await.unwrap();
            db.table("admin_role_users").insert(&[BTreeMap::from([("role_id".into(),1.into()),("user_id".into(),1.into())])]).await.unwrap();
        }
        let origin = format!("http://{}",server.address);
        let status = tokio::task::spawn_blocking(move || std::process::Command::new(std::env::var("ADMIN_PYTHON").unwrap())
            .args(["-B", &std::env::var("ADMIN_CHECK").unwrap(), &origin, &granted.to_string()]).status().unwrap()).await.unwrap();
        assert!(status.success());
        assert_eq!(db.table("user_social_identities").count_column("*").await.unwrap(),1);
        let rows = db.table("activity_log").r#where("event","=","admin.api.login").get_rows().await.unwrap();
        assert_eq!(rows.len(),usize::from(granted));
        if granted {
            assert_eq!(rows[0].try_get::<i64>("causer_id").unwrap(),1);
            let props = rows[0].try_get::<String>("properties").unwrap();
            assert!(props.contains("socialite") && !props.contains("fixture-code") && !props.contains("state"));
        }
    }
}
'''


def run(root):
    with subprocess.Popen(['git', 'archive', 'HEAD'], stdout=subprocess.PIPE) as archive:
        with tarfile.open(fileobj=archive.stdout, mode='r|') as files:
            files.extractall(root, filter='data')
    assert archive.returncode == 0
    for package_dir in ('vendor/openrust-admin/src', 'modules/admin/resources/assets'):
        shutil.copytree(package_dir, root / package_dir, dirs_exist_ok=True)
    package = root / 'vendor/openrust-fortify'
    def replace(path, old, new):
        text = path.read_text()
        assert text.count(old) == 1, path
        path.write_text(text.replace(old, new))
    replace(package / 'Cargo.toml', '[dev-dependencies]', '''[dev-dependencies]
openrust-activitylog = { path = "../openrust-activitylog" }
module-admin = { path = "../../modules/admin", default-features = false, features = ["ui", "activitylog"] }''')
    replace(package / 'tests/starter_ui.rs', '.with_providers(vec![',
            '.with_providers(openrust_activitylog::package_providers()).with_providers(module_admin::package_providers()).with_providers(vec![')
    with (package / 'tests/starter_ui/socialite.rs').open('a') as test:
        test.write(CHECK)
    subprocess.run(['cargo', 'test', '-q', '--offline', '-p', 'openrust-fortify', '--features', 'socialite',
                    '--test', 'starter_ui', 'admin_browser_socialite', '--', '--nocapture'], cwd=root,
                   env=dict(os.environ, ADMIN_PYTHON=sys.executable, ADMIN_CHECK=str(Path(__file__).resolve()),
                            USER_KIT_DATABASE='sqlite'), check=True)


if __name__ == '__main__':
    if len(sys.argv) == 3:
        browser(sys.argv[1], sys.argv[2] == 'true')
    else:
        with tempfile.TemporaryDirectory(prefix='admin-socialite-') as directory:
            run(Path(directory))
