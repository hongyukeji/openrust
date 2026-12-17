"""检查正式文件中的来源品牌，仅允许已逐项裁决的运行／分发标识。"""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[3]
audits = root / '.agents/project/audits'
brands = re.compile(
    r'(?:l[\s._-]*a|g[\s._-]*o)[\s._-]*r[\s._-]*a[\s._-]*v[\s._-]*e[\s._-]*l'
    r'|\b(?:larvel|laravle|l[4@]ravel)\b|拉拉[维維威][爾尔]',
    re.I,
)
# 只禁止已复核过的样本文本，保留真实包名、应用名称及公开协议。
sample_name = re.compile(
    r"""["']open[ ._-]*rust\s+(?:(?:framework|cookbook|example|demo|sample|http)["']"""
    r"""|receipt\b|payment\b)""",
    re.I,
)
stale_copy = re.compile(
    r'框架[A-Za-z]|固定\s+(?:助手|輔助工具)|[一-鿿]\s+上游 Faker'
    r'|(?:按 行为|依 行為|沿用 顺序|沿用 順序|和 的 JSON|與 的 JSON|框架 未)'
    r'|(?:other|complete|fixed|base|Spatie’s)\s+the framework\b'
    r'|Like storage driver,|as in primitive resolver\b|rebinds it, following order\b'
    r'|^There is no built-in installer for .+\. Configure any external tools separately\.$'
    r'|^(?:当前没有内置的 .+ 安装命令。需要外部工具时，请单独配置。|目前沒有內建的 .+ 安裝命令。需要外部工具時，請另行設定。)$'
    r'|OpenRust (?:不提供此(?:集成|整合)的安[装裝]命令|does not provide an installation command for this integration)'
    r'|(?:没有框架 AI agent 运行时|沒有框架 AI agent 執行環境|does not include a framework AI agent runtime)',
    re.I,
)
retired_names = re.compile(
    r'\bx-openrust-(?:token-count|ai-invocation|ai-model-turn)\b'
    r'|\bopenrust_(?:reasoning_replay|token|providers|locale_guard|acceptance|wipe|direct_probe|missing_ledger_replica|(?:query|named|nonexistent)_rowsets|query_no_rows)\b'
    r'|(?-i:OPENRUST_)[A-Z0-9_]*'
    r'|\bopenrust_(?:session|union|fixture_owner|parallel_test_case_process|process_shutdown_pipe)\b'
    r'|\bopenrust_test_(?:[a-f0-9]{32}\b|<id>|\{\}|(?=\x22))|\bopenrust_(?=\{\})'
    r'|\b__openrust_(?:chain|config_write|dev_child|serve_http)\b'
    r'|\bopenrust-(?:stream-|file-|key-probe-|mail-|test-|compact-v1\.|bedrock-v1\.|bedrock-chat-v1\b)'
    r'|\bopenrust_webhook_server\.|\bopenrust-webhook-client:verified:|\bopenrust:(?:pulse|reverb):'
    r'|\bOpenRust (?:Foundation|(?:gRPC )?listening on)\b|\bOpenRust-Socialite/\d'
    r'|\bLARAVEL_PARALLEL_TESTING(?:_|\b)'
    r'|\blaravel_(?:unique_job|maintenance|throttles_exceptions)\b'
    r'|\blaravel-(?:errors|mail|notifications|pagination|sail)\b'
    r'|\blaravel(?:-queue-overlap|:sqs-payloads):|\bset_laravel_session\b',
    re.I,
)

def normalize(line):
    return ' '.join(line.split())


def approvals(groups):
    """只按文件和完整内容登记，次数有上限，路径与内容分别裁决。"""
    allowed = Counter()
    for group in groups:
        if not group['reason'].strip():
            raise ValueError('保留理由不能为空')
        for name, entries in group['files'].items():
            if (Path(name).is_absolute() or '..' in Path(name).parts
                    or name.startswith('.agents/project/') or not entries):
                raise ValueError(f'无效的正式文件登记：{name}')
            for entry in entries:
                line = normalize(entry['line']) if 'line' in entry else None
                if line is None and entry != {'path': True}:
                    raise ValueError(f'无效的文件名登记：{name}')
                count = entry.get('count', 1)
                key = (name, line)
                value = name if line is None else line
                if (key in allowed or type(count) is not int or count < 1
                        or not brands.search(value) or retired_names.search(value)):
                    raise ValueError(f'重复、过期或无效的品牌登记：{name} {value}')
                allowed[key] = count
    return allowed


def check(base, paths, groups):
    remaining = approvals(groups)
    errors = []
    filenames = lines = 0

    def consume(name, line, message):
        key = (name, line)
        if remaining[key]:
            remaining[key] -= 1
        else:
            errors.append(message)

    for name in sorted(set(paths)):
        if not name or name.startswith('.agents/project/'):
            continue
        path = base / name
        if not path.is_file() and not path.is_symlink():
            continue
        if retired_names.search(name):
            errors.append(f'{name}：文件名包含已替换的项目标识')
        if brands.search(name):
            filenames += 1
            consume(name, None, f'{name}：未裁决的来源品牌文件名')
        try:
            text = str(path.readlink()) if path.is_symlink() else path.read_text(encoding='utf-8')
        except UnicodeError:
            continue
        document = name.startswith('docs/') and name.endswith('.md')
        sample = document or any(part in ('tests', 'stubs', 'templates') for part in Path(name).parts)
        for number, line in enumerate(text.splitlines(), 1):
            if document and stale_copy.search(line):
                errors.append(f'{name}:{number}：文档存在机械替换或过期的支持说明')
            if sample and sample_name.search(line):
                errors.append(f'{name}:{number}：请使用中性的示例名称')
            if retired_names.search(line):
                errors.append(f'{name}:{number}：已替换的项目标识重新出现')
            if brands.search(line):
                lines += 1
                consume(name, normalize(line), f'{name}:{number}：未裁决或超出登记次数的来源品牌表述')
    for (name, line), count in remaining.items():
        if count:
            errors.append(f'{name}：登记多出 {count} 处，请复核并更新清单：{line or "文件名"}')
    return errors, filenames, lines


# 固定上游 MIT 全文，统一换行并忽略首尾空白。仅检查版权行无法发现条款被截断。
MIT_DIGEST = 'ce2711c9bc31bcc81805df77092d52a57f24220563bc2b9fe8dcfc2b6e8d9986'
INDEX = 'THIRD_PARTY_NOTICES.md'
SOURCE_ROW = re.compile(
    r'\| \[`(src/[\w/.-]+\.rs)`\]\(\1\) \| `([a-f0-9]{8,40})` \| [^|]+ \| '
    r'\[MIT\]\(([\w/.-]+)\) \|'
)


def package_file(package, name, files):
    path = package / name
    return (name in files and '..' not in Path(name).parts and not Path(name).is_absolute()
            and path.is_file() and not path.is_symlink() and path.resolve() == path.absolute())


def intact_license(path):
    body = path.read_text(encoding='utf-8').strip()
    return hashlib.sha256(body.encode()).hexdigest() == MIT_DIGEST


def check_sources(package, files):
    """从源码和随包索引双向检查，文件集合也可传入 Cargo 的实际打包清单。"""
    if not package_file(package, INDEX, files):
        return [f'{package.name}：缺少随包来源索引']
    errors = []
    text = (package / INDEX).read_text(encoding='utf-8')
    commits = set(re.findall(
        r'^- \[`([a-f0-9]{8,40})`\]\(https://github.com/laravel/rust-framework/tree/([a-f0-9]{40})\)',
        text, re.M,
    ))
    versions = {short for short, sha in commits if sha.startswith(short)}
    seen = set()
    used = set()
    for number, line in enumerate(text.splitlines(), 1):
        if not line.startswith('| ['):
            continue
        match = SOURCE_ROW.fullmatch(line)
        if not match:
            errors.append(f'{package.name}/{INDEX}:{number}：来源行格式或链接错误')
            continue
        name, version, license_file = match.groups()
        if name in seen or not package_file(package, name, files):
            errors.append(f'{package.name}/{name}：源码重复、缺失或越界')
        seen.add(name)
        used.add(version)
        if (not package_file(package, license_file, files)
                or not intact_license(package / license_file)):
            errors.append(f'{package.name}/{name}：许可缺失、越界或正文不符 {license_file}')
    if not seen or used != versions:
        errors.append(f'{package.name}：索引缺少来源或提交与引用不一致')
    for name in files:
        if not name.startswith('src/') or not name.endswith('.rs'):
            continue
        if not package_file(package, name, files):
            continue
        source = (package / name).read_text(encoding='utf-8')
        prefix = '// 上游来源及许可见 '
        expected = prefix + '../' * name.count('/') + INDEX + '。'
        if name in seen or prefix in source:
            if name not in seen or source.count(prefix) != 1 or expected not in source.splitlines():
                errors.append(f'{package.name}/{name}：源码与来源索引未相互引用')
        # 同目录直接附带完整许可的源码仍可直接引用，须逐条核实目标。
        for link in re.findall(r'[.\w/-]*LICENSE-UPSTREAM\.md', source, re.ASCII):
            target = ((package / name).parent / link).resolve()
            if (not target.is_relative_to(package)
                    or not package_file(package, target.relative_to(package).as_posix(), files)
                    or not intact_license(target)):
                errors.append(f'{package.name}/{name}：上游许可引用无效 {link}')
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cargo-package-list', action='store_true',
                        help='额外核对 Cargo 实际选入源码包的来源和许可文件')
    options = parser.parse_args()
    groups = json.loads((audits / 'brand-retentions.json').read_text(encoding='utf-8'))
    paths = subprocess.check_output(
        ['git', 'ls-files', '--cached', '--others', '--exclude-standard', '-z'], cwd=root,
    ).decode().split('\0')
    errors, filenames, lines = check(root, paths, groups)
    for package in ('vendor/openrust-framework/', 'vendor/openrust-routing-macros/'):
        files = {name.removeprefix(package) for name in paths if name.startswith(package)}
        errors.extend(check_sources(root / package, files))
        if options.cargo_package_list:
            name = Path(package).name
            listing = subprocess.check_output(
                ['cargo', 'package', '--list', '--locked', '--offline', '-p', name],
                cwd=root, encoding='utf-8',
            )
            packaged = set(listing.splitlines())
            errors.extend(check_sources(root / package, packaged))
            print(f'{name} 源码归档清单包含 {len(packaged)} 个条目。')
    fixture = 'tests/upstream/LICENSE.md'
    if not package_file(root, fixture, paths) or not intact_license(root / fixture):
        errors.append(f'{fixture}：固定消费者许可缺失或正文不符')
    if errors:
        raise SystemExit('\n'.join(errors))
    print(f'正式文件检查通过，已逐项核对 {filenames} 个文件名和 {lines} 行来源、许可及外部契约。')


if __name__ == '__main__':
    main()
