"""检查正式文件中的来源品牌，仅允许已逐项裁决的运行／分发标识。"""
from collections import Counter
import json
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[3]
audits = root / '.agents/project/audits'
brands = re.compile('laravel', re.I)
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
        for number, line in enumerate(text.splitlines(), 1):
            if retired_names.search(line):
                errors.append(f'{name}:{number}：已替换的项目标识重新出现')
            if brands.search(line):
                lines += 1
                consume(name, normalize(line), f'{name}:{number}：未裁决或超出登记次数的来源品牌表述')
    for (name, line), count in remaining.items():
        if count:
            errors.append(f'{name}：登记多出 {count} 处，请复核并更新清单：{line or "文件名"}')
    return errors, filenames, lines


def main():
    groups = json.loads((audits / 'brand-retentions.json').read_text(encoding='utf-8'))
    paths = subprocess.check_output(
        ['git', 'ls-files', '--cached', '--others', '--exclude-standard', '-z'], cwd=root,
    ).decode().split('\0')
    errors, filenames, lines = check(root, paths, groups)
    if errors:
        raise SystemExit('\n'.join(errors))
    print(f'正式文件检查通过，已逐项核对 {filenames} 个文件名和 {lines} 行来源、许可及外部契约。')


if __name__ == '__main__':
    main()
