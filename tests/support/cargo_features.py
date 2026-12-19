"""解析根清单中预设引入的本地特性和可选依赖。"""


def feature_entries(features, selected):
    pending = list(selected)
    visited = set()
    while pending:
        name = pending.pop()
        if name in visited:
            continue
        visited.add(name)
        for entry in features[name]:
            yield entry
            if entry in features:
                pending.append(entry)
