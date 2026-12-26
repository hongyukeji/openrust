"""通过分批调用 rustfmt，在 Windows 检查工作区和本地依赖的格式。"""

import json
import os
from pathlib import Path
import subprocess


# CreateProcess 限制为 32,767 个 UTF-16 单元，预留可执行文件路径的空间。
WINDOWS_ARGUMENT_LIMIT = 30_000


def cargo_targets(root):
    pending = [root / 'Cargo.toml']
    loaded = set()
    targets = {}
    while pending:
        manifest = pending.pop().resolve()
        if manifest in loaded:
            continue
        loaded.add(manifest)
        command = ['cargo', 'metadata', '--no-deps', '--format-version=1',
                   '--manifest-path', str(manifest)]
        metadata = json.loads(subprocess.check_output(command, cwd=root, encoding='utf-8'))
        for package in metadata['packages']:
            loaded.add(Path(package['manifest_path']).resolve())
            for target in package['targets']:
                source = Path(target['src_path'])
                source = source.relative_to(root) if source.is_relative_to(root) else source
                targets.setdefault(target['edition'], set()).add(str(source))
            for dependency in package['dependencies']:
                if path := dependency.get('path'):
                    dependency_manifest = Path(path) / 'Cargo.toml'
                    if dependency_manifest.is_file():
                        pending.append(dependency_manifest)
    return targets


def argument_units(arguments):
    return len(subprocess.list2cmdline(arguments).encode('utf-16-le')) // 2


def commands(targets, rustfmt):
    for edition, files in sorted(targets.items()):
        base = [rustfmt, '--check', '--edition', edition]
        overhead = argument_units(base)
        batch = base.copy()
        units = overhead
        for file in sorted(files):
            size = argument_units([file]) + 1
            if overhead + size > WINDOWS_ARGUMENT_LIMIT:
                raise ValueError(f'文件 {file} 的 rustfmt 参数超过 Windows 命令行长度限制')
            if units + size > WINDOWS_ARGUMENT_LIMIT:
                yield batch
                batch = base.copy()
                units = overhead
            batch.append(file)
            units += size
        yield batch


def main():
    root = Path.cwd()
    targets = cargo_targets(root)
    for command in commands(targets, os.environ.get('RUSTFMT') or 'rustfmt'):
        status = subprocess.run(command, cwd=root).returncode
        if status:
            return status
    print(f'已核对 {sum(map(len, targets.values()))} 个 Cargo 目标的格式')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
