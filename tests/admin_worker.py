"""在临时应用里生成通知迁移，使用两个独立数据库 Worker 进程验证重试。"""
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tarfile
import tempfile


COMMAND = '''use openrust::{
    console::command,
    notifications::{Notifiable,Notification,NotificationResult,messages::DatabaseMessage},
    queue::{DispatchOptions,JobOptions},
};

openrust_admin::register_notifications!();

struct Ready;
impl Notification for Ready {
    fn via(&self,_:&dyn Notifiable)->NotificationResult<Vec<String>> {Ok(vec!["database".into()])}
    fn to_database(&self,_:&dyn Notifiable)->NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage{data:serde_json::json!({"title":"后台任务完成","body":"请查看结果","internal":"hidden"}),kind:Some("admin.ready".into()),read_at:None}))
    }
    fn queue_options(&self,_:&dyn Notifiable,_:&str)->Option<DispatchOptions> {
        Some(DispatchOptions{queue:Some("admin-inbox".into()),..Default::default()})
    }
    fn queue_job_options(&self,_:&dyn Notifiable,_:&str)->JobOptions {
        JobOptions {max_tries:Some(2),..Default::default()}
    }
}

#[command("fixture:notify")]
async fn send() {openrust_admin::AdminRecipient(1).notify(&Ready).await.unwrap();}
'''


def run():
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        verify(Path(directory).resolve())


def verify(root):
    assert root.is_relative_to(Path.cwd() / 'target/tmp')
    with subprocess.Popen(['git', 'archive', 'HEAD'], stdout=subprocess.PIPE) as archive:
        with tarfile.open(fileobj=archive.stdout, mode='r|') as source:
            source.extractall(root, filter='data')
        assert archive.wait() == 0
    commands = root / 'app/console/commands'
    (commands / 'fixture_notify.rs').write_text(COMMAND)
    with (commands / 'mod.rs').open('a') as modules:
        modules.write('\nmod fixture_notify;\n')
    binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / ('main.exe' if os.name == 'nt' else 'main')
    build = ['cargo', 'build', '-q', '--locked', '-p', 'openrust', '--features', 'admin-api']
    subprocess.run(build, cwd=root, check=True)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a' * 32,
               DB_CONNECTION='sqlite', DB_DATABASE=str(root / 'migration.sqlite'), DB_URL='', DB_PREFIX='')
    (root / 'migration.sqlite').touch()
    subprocess.run([binary, 'artisan', 'make:notifications-table'], cwd=root, env=env, check=True)
    subprocess.run(build, cwd=root, check=True)
    subprocess.run([sys.executable, '-B', 'tests/admin_install.py', '--binary', binary, '--api-only', '--inbox'], check=True)


def retry(artisan, database):
    worker = ['queue:work', 'database', '--queue=admin-inbox', '--once', '--tries=2', '--backoff=0']
    artisan('fixture:notify')
    with sqlite3.connect(database) as db:
        assert db.execute('SELECT queue, attempts FROM jobs').fetchall() == [('admin-inbox', 0)]
        db.execute("CREATE TRIGGER unavailable BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT, 'retry'); END")
    artisan(*worker)
    with sqlite3.connect(database) as db:
        assert db.execute('SELECT attempts FROM jobs').fetchall() == [(1,)]
        assert db.execute('SELECT COUNT(*) FROM notifications').fetchone() == (0,)
        db.execute('DROP TRIGGER unavailable')
    artisan(*worker)
    with sqlite3.connect(database) as db:
        assert db.execute('SELECT COUNT(*) FROM jobs').fetchone() == (0,)
        assert db.execute('SELECT COUNT(*) FROM failed_jobs').fetchone() == (0,)
        assert db.execute('SELECT notifiable_type,notifiable_id FROM notifications').fetchall() == [('openrust.admin', 1)]


if __name__ == '__main__':
    run()
