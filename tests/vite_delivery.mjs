// 在独立源码副本运行，避免与本地开发服务器共用热文件。
import assert from 'node:assert/strict';
import { existsSync, readFileSync, writeFileSync, unlinkSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { SourceMap } from 'node:module';
import { setTimeout as delay } from 'node:timers/promises';
import { createServer } from 'vite';

const inertia = process.argv.includes('--inertia');
const entry = inertia ? 'resources/js/app.tsx' : 'resources/css/app.css';
const manifest = JSON.parse(readFileSync('public/build/manifest.json', 'utf8'));
assert.ok(manifest[entry].isEntry);
for (const item of Object.values(manifest)) {
    for (const file of [item.file, ...item.css ?? []]) {
        assert.ok(readFileSync('public/build/' + file).length);
    }
}
assert.ok(!existsSync('public/hot'));
if (!inertia) {
    for (const [host, expected, origin] of [
        ['127.0.0.1', '127.0.0.1'], ['::1', '[::1]'], ['0.0.0.0', 'localhost'],
        ['::', 'localhost'], ['0.0.0.0', null, 'https://assets.example.test'],
    ]) {
        const server = await createServer({
            server: { host, port: 0, origin },
            optimizeDeps: { noDiscovery: true },
        });
        try {
            await server.listen();
            const address = server.httpServer.address();
            assert.equal(address.address, host);
            assert.equal(readFileSync('public/hot', 'utf8'), origin ?? `http://${expected}:${address.port}`);
        } finally {
            await server.close();
        }
        assert.ok(!existsSync('public/hot'));
    }
}
const dev = await createServer({
    configFile: inertia ? 'resources/js/vite.config.ts' : 'vite.config.ts',
    server: { port: 0 },
});
const view = 'resources/views/test-' + process.pid + '.blade.html';
try {
    await dev.listen();
    const origin = readFileSync('public/hot', 'utf8');
    for (const path of ['/@vite/client', '/' + entry]) {
        const response = await fetch(origin + path);
        assert.equal(response.status, 200);
        assert.ok((await response.text()).length);
    }
    if (inertia) {
        for (let i = 0; i < 60; i++) {
            const response = await fetch(origin + '/__inertia_ssr', {
                method: 'POST', headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ component: 'Welcome', props: { heading: 'dev-check' }, url: '/', version: 'test' }),
            });
            const html = await response.text();
            if (html !== 'null') {
                assert.match(html, /<main[^>]*>[\s\S]*dev-check/);
                break;
            }
            assert.ok(i < 59);
            await delay(150);
        }
    }
    const reload = new Promise(resolve => {
        const send = dev.ws.send.bind(dev.ws);
        dev.ws.send = (...args) => {
            if (args[0]?.type === 'full-reload') resolve(true);
            return send(...args);
        };
    });
    writeFileSync(view, 'refresh', { flag: 'wx' });
    try {
        assert.ok(await Promise.race([reload, delay(6000, false, { ref: false })]));
    } finally {
        unlinkSync(view);
    }
} finally {
    await dev.close();
}
assert.ok(!existsSync('public/hot'));
if (inertia) {
    const generated = readFileSync('bootstrap/ssr/app.js', 'utf8').split('\n');
    const line = generated.findIndex(text => text.includes('serverHead: true'));
    assert.ok(line >= 0);
    const map = new SourceMap(JSON.parse(readFileSync('bootstrap/ssr/app.js.map', 'utf8')));
    const source = map.findEntry(line, generated[line].indexOf('serverHead'));
    assert.ok(source.originalSource.endsWith(entry));
    assert.ok(readFileSync(entry, 'utf8').split('\n')[source.originalLine].slice(source.originalColumn).startsWith('serverHead'));
    const renderer = spawn(process.execPath, ['bootstrap/ssr/app.js'], { stdio: 'inherit' });
    const exit = once(renderer, 'exit');
    try {
        for (let i = 0; i < 60; i++) {
            assert.equal(renderer.exitCode, null);
            const response = await fetch('http://127.0.0.1:13714/render', {
                method: 'POST', headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ component: 'Welcome', props: { heading: 'SSR-check' }, url: '/', version: 'test' }),
            }).catch(() => null);
            if (response) {
                assert.match(await response.text(), /<main[^>]*>[\s\S]*SSR-check/);
                assert.ok(response.ok);
                break;
            }
            assert.ok(i < 59);
            await delay(150);
        }
    } finally {
        renderer.kill();
        await exit;
    }
}
console.log(entry, 'OK');
