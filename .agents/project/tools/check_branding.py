"""检查正式文件中的来源品牌，仅允许已逐项裁决的运行／分发标识。"""
import json
from pathlib import Path
import re
import subprocess

root = Path(__file__).resolve().parents[3]
audits = root / '.agents/project/audits'
records = (
    json.loads((audits / filename).read_text(encoding='utf-8'))['retained']
    for filename in ('branding-2026-11-23.json', 'brand-neutrality-2026-11-23.json',
                     'brand-retentions-2026-11-28.json', 'brand-retentions-2026-12-13.json')
)
allowed = {(entry['file'].removeprefix('./'), ' '.join(entry['text'].split()))
           for record in records for entry in record}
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
paths = subprocess.check_output(['git', 'ls-files', '--cached', '--others', '--exclude-standard', '-z'], cwd=root).decode().split('\0')
errors = []
count = 0
for name in sorted(set(paths)):
    if not name or name.startswith('.agents/project/'):
        continue
    path = root / name
    if not path.is_file():
        continue
    if brands.search(name):
        errors.append(f'{name}：正式文件名带有来源品牌')
    try:
        text = path.read_text(encoding='utf-8')
    except UnicodeError:
        continue
    for number, line in enumerate(text.splitlines(), 1):
        if retired_names.search(line):
            errors.append(f'{name}:{number}：已替换的项目标识重新出现')
        if not brands.search(line):
            continue
        if (name, ' '.join(line.split())) not in allowed:
            errors.append(f'{name}:{number}：未裁决的来源品牌表述')
        count += 1
if errors:
    raise SystemExit('\n'.join(errors))
print(f'正式文件名称及内容检查通过；{count}处必要运行／分发标识已有逐项说明。')
