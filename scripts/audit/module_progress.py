"""复算四模块进度，核对计划、待办与验收记录。只读，不推断验收结论。"""
import re
import sys
from collections import Counter
from graphlib import CycleError, TopologicalSorter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2] / ".agents/project"
STATES = ("功能通过", "待验", "开发中", "待开发", "阻塞")
MODULES = ("Admin", "Blog", "Forum", "CMS")
ID = r"(?:(?:BLOG|FORUM|CMS)-\d{2}|ADM-[A-Z]+\d*)\.\d{2}"


def require(test, reason):
    if not test:
        raise ValueError(reason)


def read_ledger(path):
    return (ROOT / path).read_text(encoding="utf-8")


def rows(text, prefix):
    records = {}
    for line in text.splitlines():
        if not line.startswith("| " + prefix + "-"):
            continue
        key, *cells = (v.strip() for v in line.strip("|").split("|"))
        if not re.fullmatch(ID, key):
            continue
        require(key not in records, f"{key} 重复")
        records[key] = cells
    return records


def summary():
    todo = read_ledger("todo.md")
    tasks = {}
    for mark, key, name, suffix in re.findall(
        rf"^- \[([ x])\] ({ID}) (.+?) · (.+)$", todo, re.M
    ):
        require(key not in tasks, f"{key} 待办重复")
        tasks[key] = mark, name, suffix
    product = read_ledger("plans/admin-product.md")
    pages = set(re.findall(r"^\| ([LWPUJSMTB]\d{2}) \|", product, re.M))
    sources = set()
    labels = set()
    page_owner = {}
    graph = {}
    release = set()
    admin = read_ledger("audits/admin.md")
    output = []
    total = Counter()
    for module in MODULES:
        prefix = "ADM" if module == "Admin" else module.upper()
        file = module.lower() + ".md"
        plan = rows(read_ledger(Path("plans") / file), prefix)
        evidence = rows(read_ledger(Path("audits") / file), prefix)
        require(plan and plan.keys() == evidence.keys(), f"{module} 计划和账本编号不一致")
        counts = Counter()
        for key, cells in plan.items():
            name, state, detail = evidence[key]
            require((module, name) not in labels, f"{module} 子项重名 {name}")
            labels.add((module, name))
            require(key in tasks, f"{key} 缺少独立待办")
            mark, label, suffix = tasks.pop(key)
            require(name == cells[0] == label, f"{key} 子项名称不一致")
            require(state in STATES and (mark == "x") == (state == STATES[0]), f"{key} 勾选不一致")
            require(suffix.startswith(cells[1]), f"{key} 优先级不一致")
            if module == "CMS":
                require("开发前置 " + cells[2] in suffix, f"{key} 开发前置不一致")
                for dep in cells[2].split():
                    if re.fullmatch(r"\d\d\.\d\d", dep):
                        graph.setdefault(key, set()).add("CMS-" + dep)
                graph.setdefault(key, set())
                continue
            require(len(cells) == 9 and all(cells), f"{key} 计划缺列")
            _, priority, progress, source, stage, deps, joint, entry, acceptance = cells
            require(progress == state and suffix.startswith(f"{priority} · {state} · "), f"{key} 进度不一致")
            sources.update(source.split())
            for page in pages.intersection(source.split()):
                expected = ("Blog" if page <= "B05" else "Forum") if page.startswith("B") else "Admin"
                require(module == expected, f"{key} 页面归属错误 {page}")
                page_owner[page] = module
            release.add(stage)
            graph[key] = set() if deps == "—" else set(deps.split())
            require(suffix == f"{priority} · {state} · {stage}", f"{key} 待办阶段或状态错误")
            if mark == "x":
                anchors = re.findall(r"\((?:admin\.md)?#([a-z0-9-]+)\)", detail)
                require(anchors and all("{#" + a + "}" in admin for a in anchors), f"{key} 缺验收锚点")
            counts[state] += 1
        if module == "CMS":
            limits = (4, 4, 5, 3, 3, 3, 4, 4, 3, 4, 4, 2, 2, 5)
            ids = {f"CMS-{i:02}.{j:02}" for i, n in enumerate(limits, 1) for j in range(1, n+1)}
            require(set(plan) == ids, "CMS 14 组 50 项数量或编号异常")
            counts.update(c[1] for c in evidence.values())
        output.append(line(module, counts))
        total.update(counts)
    require(not tasks, f"孤立待办 {list(tasks)}")
    require(len(pages) == 66 and pages == page_owner.keys(), f"页面缺口 {sorted(pages-sources)}")
    require({"R1", "R2", "R3", "R4", "R5", "R6"} <= release, "阶段缺失")
    needed = {f"{owner}-{index:02}" for owner in ("BLOG", "FORUM") for index in range(1, 6)}
    needed |= set(re.findall(r"^\| (\d\d\.\d\d|API\.\d\d) \|", read_ledger("plans/admin-contract.md"), re.M))
    gates = {"10.01", "10.02", "10.03"}
    for gate in gates:
        for file in ("plans/admin.md", "todo.md", "audits/admin.md"):
            require(f"R7-{gate}" in read_ledger(file), f"{file} 缺 R7-{gate}")
    for group, count in [("STORY", 13), ("SITE", 6)]:
        for file in ("plans/admin.md", "todo.md", "audits/admin.md"):
            found = re.findall(rf"^- \[.\] R7-{group}-(\d+)", read_ledger(file), re.M)
            require(sorted(map(int, found)) == list(range(1, count + 1)), f"{file} 联验清单缺失或重复")
    needed -= gates
    require(needed <= sources, f"原任务缺口 {sorted(needed-sources)}")
    unknown = set().union(*graph.values()) - graph.keys()
    require(not unknown, f"开发前置不存在 {sorted(unknown)}")
    try:
        tuple(TopologicalSorter(graph).static_order())
    except CycleError as error:
        sys.exit("开发前置成环 " + " → ".join(error.args[1]))
    output.append(line("合计", total))
    result = "\n".join(output)
    print(result)
    if todo.count(result) != 1:
        sys.exit("待办总览需要更新")


def line(module, counts):
    count = counts.total()
    values = " | ".join(str(counts[k]) for k in STATES)
    return f"| {module} | {count} | {values} | {counts[STATES[0]] / count:.1%} |"


if __name__ == "__main__":
    try:
        summary()
    except ValueError as error:
        sys.exit(str(error))
