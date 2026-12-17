import { cpSync, readdirSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { languages, siteMarker } from "./landing.mjs";

export function publishVersions(outDir, versions, snapshots) {
    const archiveVersions = versions.slice(1);
    if (snapshots) {
        const entrypoints = ["index.html", ...Object.keys(languages).map(lang => `${lang}/index.html`)];
        for (const version of archiveVersions) {
            const snapshot = path.join(snapshots, version);
            for (const entry of entrypoints) {
                const file = path.join(snapshot, entry);
                if (!statSync(file).isFile()) throw new Error(`Expected a documentation page: ${file}`);
            }
            const assets = path.join(snapshot, "assets");
            if (!statSync(assets).isDirectory()) throw new Error(`Expected a documentation assets directory: ${assets}`);
        }
    }
    // 先固定主线文件清单，避免把前一个版本的目录复制到下一个版本。
    const entries = readdirSync(outDir);
    for (const version of archiveVersions) {
        const target = path.join(outDir, version);
        if (snapshots) {
            const snapshot = path.join(snapshots, version);
            cpSync(snapshot, target, { recursive: true });
        } else {
            for (const entry of entries) cpSync(path.join(outDir, entry), path.join(target, entry), { recursive: true });
        }
        writeFileSync(path.join(target, "docs-site.json"), siteMarker(versions, version));
    }
    writeFileSync(path.join(outDir, "docs-site.json"), siteMarker(versions));
}
