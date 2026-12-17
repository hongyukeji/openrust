"""核对安装后的应用代码，包含跨行的条件编译属性。"""

import re


def application_files(root):
    for name in ("main.rs", "lib.rs", "build.rs"):
        if (root / name).is_file():
            yield root / name
    for directory in ("app", "bootstrap", "config", "routes", "database"):
        yield from (root / directory).rglob("*.rs")


def check_installed_sources(root):
    conditional = re.compile(r'(?:#\s*!?\s*\[\s*cfg(?:_attr)?|\bcfg\s*!)\s*\([^\];{}]*?\bfeature\s*=')
    # 跳过注释和字符串中的示例，保留行号。
    literals = re.compile(r'//[^\n]*|/\*.*?\*/|r(\#*)".*?"\1|"(?:\\.|[^"\\])*"', re.S)
    for path in application_files(root):
        source = path.read_text(encoding="utf-8")
        code = literals.sub(lambda token: " " + "\n" * token[0].count("\n"), source)
        match = conditional.search(code)
        if match:
            line = code.count("\n", 0, match.start()) + 1
            raise AssertionError(f"应用源码出现功能分支 {path}:{line}")
