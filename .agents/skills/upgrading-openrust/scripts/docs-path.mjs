import { execFileSync } from "node:child_process";
import { existsSync, realpathSync } from "node:fs";
import path from "node:path";

try {
    const metadata = JSON.parse(execFileSync(
        "cargo",
        ["metadata", "--format-version", "1", "--offline", "--no-deps"],
        { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] },
    ));
    const root = realpathSync(metadata.workspace_root);
    const app = metadata.packages.find((pkg) =>
        realpathSync(pkg.manifest_path) === path.join(root, "Cargo.toml"));
    const framework = app?.dependencies.find((dependency) =>
        dependency.name === "openrust-framework"
        && (dependency.kind === null || dependency.kind === "normal"));
    if (!framework?.path || realpathSync(framework.path) !== realpathSync(path.join(root, "vendor", "openrust-framework"))) {
        throw new Error("当前应用未使用工作区内附带的 OpenRust 框架源码");
    }
    const docs = path.join(root, "docs");
    if (!existsSync(path.join(docs, "en", "prologue", "upgrade.md"))) {
        throw new Error("当前源码缺少 OpenRust 升级文档");
    }
    console.log(docs);
} catch (error) {
    console.error(error.message);
    process.exitCode = 1;
}
