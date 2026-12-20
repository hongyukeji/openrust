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
        recovery = before['host_methods']['forgot_password']
        assert recovery == '/forgot-password'
        expect(page.locator('a[href="/forgot-password"]')).to_be_visible()
        assert page.request.get(origin + recovery).status == 200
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
            security=api+'/settings/ui_security'
            headers={'X-CSRF-TOKEN':after['csrf_token'],'Accept':'application/json'}
            def policy():
                response=page.request.get(security,headers=headers)
                assert response.status==200,response.text()[:300]
                return response.json()['data']
            current=policy()
            assert current['context']['registration_routes']==['register.store','user.api.register']
            assert current['values']['allow_registration']
            guest=chromium.new_page()
            guest.goto(origin+'/login')
            expect(guest.locator('a[href$="/register"]')).to_be_visible()
            assert guest.goto(origin+'/register').status==200
            form={'name':'New member','email':'public@example.test','password':'new-user-password-123','password_confirmation':'new-user-password-123'}
            csrf={'X-CSRF-TOKEN':guest.locator('input[name=_token]').first.input_value(),'Accept':'application/json'}
            change=dict(original=current['values'],revision=current['revision'],values={'allow_registration':False})
            assert page.request.patch(security,headers=headers,data=change).status==204
            assert page.request.patch(security,headers=headers,data=change).status==409
            assert guest.request.post(origin+'/register',headers=csrf,data=form).status==403
            assert guest.request.post(origin+'/api/admin/auth/register',data=form).status==403
            assert guest.request.get(origin+'/register').status==403
            guest.goto(origin+'/login')
            expect(guest.locator('a[href$="/register"]')).to_have_count(0)
            guest.goto(origin+'/admin')
            with guest.expect_response(lambda r:'/auth/google/callback?' in r.url):
                guest.locator('a[href="/auth/google/redirect?from_admin=1"]').click()
            assert guest.request.get(api+'/session').json()['data']['allowed']
            events=page.request.get(api+'/audit?event=admin.api.settings.ui_security.update').json()['data']['items']
            assert any(e['status']==204 and e['actor']=='1' and e.get('action')=='allow_registration' for e in events)
            print('Public registration closed; linked OAuth sign-in PASS')
        print('Admin OAuth callback and access PASS', admitted)


CHECK = '''
#[tokio::test]
async fn admin_browser_socialite() {
    let protocol = mock().await;
    let server = server(&protocol, "full", false).await;
    let app = server._kernel.get_application();
    let db = app.make::<openrust::database::DatabaseManager>().await.unwrap().connection(None).unwrap();
    let mut schema = db.get_schema_builder();
    schema.create("settings", |t| {
        t.id(); t.string("group",None); t.string("name",None); t.boolean("locked").default(false);
        t.json("payload"); t.timestamps(); t.unique(&["group","name"],None);
    }).await.unwrap();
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
            for ability in ["admin.access","admin.settings.ui_security.view","admin.settings.ui_security.update","admin.audit.view"] {
                db.table("admin_role_permissions").insert(&[BTreeMap::from([("role_id".into(),1.into()),("ability".into(),ability.into())])]).await.unwrap();
            }
            db.table("admin_role_users").insert(&[BTreeMap::from([("role_id".into(),1.into()),("user_id".into(),1.into())])]).await.unwrap();
        }
        let origin = format!("http://{}",server.address);
        let status = tokio::task::spawn_blocking(move || std::process::Command::new(std::env::var("ADMIN_PYTHON").unwrap())
            .args(["-B", &std::env::var("ADMIN_CHECK").unwrap(), &origin, &granted.to_string()]).status().unwrap()).await.unwrap();
        assert!(status.success());
        assert_eq!(db.table("user_social_identities").count_column("*").await.unwrap(),1);
        let rows = db.table("activity_log").r#where("event","=","admin.api.login").get_rows().await.unwrap();
        assert_eq!(rows.len(),2*usize::from(granted));
        if granted {
            assert_eq!(rows[0].try_get::<i64>("causer_id").unwrap(),1);
            let props = rows[0].try_get::<String>("properties").unwrap();
            assert!(props.contains("socialite") && !props.contains("fixture-code") && !props.contains("state"));
        }
    }
    let mut guest=browser(&server);
    let denied=web_login(&server,&protocol,&mut guest,"google","new-subject").await;
    assert_eq!(denied.0,302);
    assert!(location(&denied.1).ends_with("/login"));
    assert_eq!(db.table("users").count_column("*").await.unwrap(),1);
    assert_eq!(db.table("user_social_identities").count_column("*").await.unwrap(),1);
    App::set_facade_application(Some(app), async {
        let policy=app.make::<openrust_settings::Settings<openrust_admin::security::Security>>().await.unwrap();
        policy.reset("allow_registration").await.unwrap();
        policy.save().await.unwrap();
    }).await;
    register_local(&server).await;
    assert_eq!(db.table("users").count_column("*").await.unwrap(),2);
    assert_eq!(db.table("admin_role_users").count_column("*").await.unwrap(),1);
}
'''


def run(root):
    # 受守卫管理的源码可位于仓库子目录。在该目录直接归档会得到空文件。
    repository = subprocess.check_output(['git', 'rev-parse', '--show-toplevel'], text=True).strip()
    with subprocess.Popen(['git', '-C', repository, 'archive', 'HEAD'], stdout=subprocess.PIPE) as archive:
        with tarfile.open(fileobj=archive.stdout, mode='r|') as files:
            files.extractall(root, filter='data')
    assert archive.returncode == 0
    for package_dir in ('vendor/openrust-admin/src', 'vendor/openrust-admin/resources/assets','vendor/openrust-fortify/src','vendor/openrust-fortify/stubs'):
        shutil.rmtree(root / package_dir)
        shutil.copytree(package_dir, root / package_dir)
    package = root / 'vendor/openrust-fortify'
    def replace(path, old, new):
        text = path.read_text()
        assert text.count(old) == 1, path
        path.write_text(text.replace(old, new))
    replace(package / 'Cargo.toml', '[dev-dependencies]', '''[dev-dependencies]
openrust-activitylog = { path = "../openrust-activitylog" }
openrust-settings = { path = "../openrust-settings" }
openrust-admin = { path = "../openrust-admin", default-features = false, features = ["ui", "activitylog", "settings"] }''')
    replace(package / 'tests/starter_ui.rs', '.with_providers(vec![',
            '.with_providers(openrust_activitylog::package_providers()).with_providers(openrust_settings::package_providers()).with_providers(openrust_admin::package_providers()).with_providers(vec![')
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
