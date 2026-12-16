import { accessSync, cpSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { languages, siteMarker } from "./landing.mjs";

export function publishVersions(outDir, versions, snapshots) {
    // 先固定主线文件清单，避免把前一个版本的目录复制到下一个版本。
    const entries = readdirSync(outDir);
    for (const version of versions.slice(1)) {
        const target = path.join(outDir, version);
        if (snapshots) {
            const snapshot = path.join(snapshots, version);
            for (const lang of Object.keys(languages)) accessSync(path.join(snapshot, lang, "index.html"));
            cpSync(snapshot, target, { recursive: true });
        } else {
            for (const entry of entries) cpSync(path.join(outDir, entry), path.join(target, entry), { recursive: true });
        }
        writeFileSync(path.join(target, "docs-site.json"), siteMarker(versions, version));
    }
    writeFileSync(path.join(outDir, "docs-site.json"), siteMarker(versions));
}
