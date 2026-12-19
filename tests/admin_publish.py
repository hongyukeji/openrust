"""通过实际 Artisan 与 HTTP 检查管理包的可发布文件及应用覆盖。"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import urllib.error
import urllib.request

from admin_databases import replica
from admin_modes import install


def run(binary, folder, ui, customized):
    root, env, _, _ = install(folder / 'app')
    env.update(APP_LOCALE='en', APP_PUBLIC_PATH='frontend/dist')
    package = Path('vendor/openrust-admin')

    def artisan(*args):
        return subprocess.check_output([binary, 'artisan', *args], cwd=root, env=env, text=True)

    def publish(tag):
        return artisan('vendor:publish', '--tag=admin-'+tag)

    artisan('migrate', '--force')
    config = root / 'config/admin.rs'
    view = root / 'resources/views/vendor/admin/app.blade.html'
    assets = root / 'frontend/dist/vendor/admin'
    translations = root / 'lang/vendor/admin'
    assert not any(p.exists() for p in [config,view,assets,translations])
    for tag in ('config','lang','views','assets'):
        result = publish(tag)
        if not ui and tag in ('views','assets'):
            assert 'No publishable resources' in result
        else:
            assert 'Copying' in result, result
    assert config.read_bytes() == (package/'config/admin.rs').read_bytes()

    def files(base):
        return {p.relative_to(base):p.read_bytes() for p in base.rglob('*') if p.is_file()}

    assert files(translations) == files(package/'lang')
    assert not (root/'public/vendor/admin').exists()
    assert ui == view.is_file() == assets.is_dir()
    language = translations/'en/categories.json'
    language.write_text(json.dumps({'label':'Host category'}))
    config.write_text(config.read_text()+'\n// 保留应用定制\n')
    overrides = [language,config]
    if ui:
        assert view.read_bytes() == (package/'resources/views/app.blade.html').read_bytes()
        assert files(assets) == files(package/'resources/assets')
        style = assets/'app.css'
        style.write_text(style.read_text()+'\n/* local style */')
        view.write_text(view.read_text().replace('</head>',"""<meta name="test" content="{{ __('admin::categories.label') }}"></head>"""))
        overrides.extend([style,view])
    before = [p.read_bytes() for p in overrides]
    for tag in ('config','lang','views','assets'):
        publish(tag)
    assert [p.read_bytes() for p in overrides] == before
    with replica(binary,root,env,cache_config=customized) as port:
        def request(path):
            try:
                with urllib.request.urlopen(f'http://localhost:{port}'+path,timeout=10) as r:
                    assert r.status==200
                    return r.read()
            except urllib.error.HTTPError as error:
                assert error.code==404 and not ui,(path,error.code)
                return None
        assert 'csrf_token' in json.loads(request('/api/admin/v1/session'))['data']
        html = request('/admin?locale=en')
        css = request('/vendor/admin/app.css')
        if ui:
            assert b'content="Host category"' in html,html[:440]
            assert b'id="admin"' in html and b'{{' not in html
            assert css == style.read_bytes()
            if customized:
                from html import unescape
                title = html.decode().split('<title>', 1)[1].split('</title>', 1)[0]
                assert '<' not in title and unescape(title) == 'QA <Admin> & Team', title
                assert b'data-layout="top"' in html and b'data-watermark="true"' in html
            else:
                assert b'<title>OpenRust Admin</title>' in html
        else:
            assert html is None and css is None
    if customized:
        artisan('config:clear')
    print('Admin config, language, views, assets and safe republish PASS', 'ui' if ui else 'api')


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary',type=Path)
    parser.add_argument('--api-only',action='store_true')
    parser.add_argument('--customized',action='store_true')
    options=parser.parse_args()
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        run(options.binary.resolve(),Path(directory),not options.api_only,options.customized)
