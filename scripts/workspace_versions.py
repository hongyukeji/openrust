"""在项目内隔离副本中验证单点升级及业务应用独立版本，可选运行真实消费者。"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--source', required=True, type=Path)
parser.add_argument('--runtime', action='store_true')
args = parser.parse_args()
source = args.source.resolve()
if source == ROOT / 'target/tmp' or not source.is_relative_to(ROOT / 'target/tmp') or not (source / 'Cargo.toml').is_file():
    parser.error('只能验证项目 target/tmp 内的隔离源码')
logs = source.parent / 'versions'
logs.mkdir(exist_ok=True)
manifest = source / 'Cargo.toml'
lock = source / 'Cargo.lock'
original_manifest = manifest.read_bytes()
original = original_manifest.decode('utf-8')
original_lock = lock.read_bytes()
parsed = tomllib.loads(original)
canonical = parsed['workspace']['package']['version']
application_version = parsed['package']['version']
independent = application_version if isinstance(application_version, str) else None
probe = '999.0.0-workspace-probe' if canonical != '999.0.0-workspace-probe' else '999.0.1-workspace-probe'
results = {'canonical': canonical, 'probe': probe, 'business': '9.8.7', 'checks': []}
# 本地派生包和补丁包随工作区构建，保留各自的上游版本。
upstream_versions = {
    'openrust-inertia': '0.1.1',
    'openrust-inertia-macros': '0.1.0',
    'imgalifier-avif': '0.1.0',
    'mysql_async': '0.37.1',
}


def run(name, command):
    result = subprocess.run(command, cwd=source, capture_output=True, encoding='utf-8')
    (logs / (name + '.log')).write_text(result.stdout + result.stderr, encoding='utf-8')
    results['checks'].append({'name': name, 'command': command, 'exit': result.returncode})
    assert result.returncode == 0, (name, (result.stdout + result.stderr)[-6000:])
    print(name, 'PASS', flush=True)
    return result.stdout


def metadata(name, expected, business=None):
    data = json.loads(run(name, ['cargo', 'metadata', '--offline', '--format-version', '1']))
    members = set(data['workspace_members'])
    packages = [p for p in data['packages'] if p['id'] in members]
    expected_paths = {manifest, *(source / 'vendor').glob('openrust-*/Cargo.toml')}
    expected_paths.update((source / 'modules').glob('*/Cargo.toml'))
    expected_paths.update(source / 'vendor' / name / 'Cargo.toml' for name in upstream_versions)
    actual_paths = {Path(p['manifest_path']) for p in packages}
    assert actual_paths == expected_paths, actual_paths ^ expected_paths
    assert upstream_versions.keys() <= {p['name'] for p in packages}
    assert data['workspace_default_members'] == [data['resolve']['root']]
    framework = next(p for p in packages if p['name'] == 'openrust-framework')
    inertia = next(dep for dep in framework['dependencies'] if dep['name'] == 'openrust-inertia')
    assert inertia['optional'] and 'dep:inertia' in framework['features']['inertia']
    for package in packages:
        value = upstream_versions.get(package['name'], expected)
        if business and Path(package['manifest_path']) == manifest:
            value = business
        assert package['version'] == value, (package['name'], package['version'], value)
    results[name] = {p['name']: p['version'] for p in packages}


try:
    metadata('default', canonical, independent)
    header = original.index('[workspace.package]')
    tail = original.find('\n[', header + 1)
    tail = len(original) if tail == -1 else tail
    section = original[header:tail]
    section, count = re.subn(r'(?m)^version[ \t]*=[^\r\n]+', f'version = "{probe}"', section)
    assert count == 1
    bumped = original[:header] + section + original[tail:]
    manifest.write_bytes(bumped.encode('utf-8'))
    metadata('single_change', probe, independent)
    start = bumped.index('[package]')
    end = bumped.find('\n[', start + 1)
    end = len(bumped) if end == -1 else end
    package, count = re.subn(r'(?m)^version(?:\.workspace)?[ \t]*=[^\r\n]+', 'version = "9.8.7"', bumped[start:end])
    assert count == 1
    manifest.write_bytes((bumped[:start] + package + bumped[end:]).encode('utf-8'))
    metadata('independent_application', probe, '9.8.7')
    if args.runtime:
        run('application', ['cargo', 'test', '--locked', '-p', 'openrust', '--test', 'framework_version', '--test', 'application_skeleton', '--test', 'resource_generator', '--test', 'console', '--test', 'init', '--test', 'startup', '--', '--test-threads=1'])
        run('framework', ['cargo', 'test', '--locked', '-p', 'openrust-framework', '--test', 'application_version', '--test', 'installer_user_model'])
        run('socialite', ['cargo', 'test', '--locked', '-p', 'openrust-socialite', '--test', 'github'])
        run('settings', ['cargo', 'test', '--locked', '-p', 'openrust-settings', '--test', 'provider'])
finally:
    manifest.write_bytes(original_manifest)
    lock.write_bytes(original_lock)
    (logs / 'results.json').write_text(json.dumps(results, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
