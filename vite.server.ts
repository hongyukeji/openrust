import { existsSync, readFileSync, unlinkSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';

const server = {
    watch: {
        ignored: ['storage', 'target'].map((directory) =>
            `${fileURLToPath(new URL(directory, import.meta.url)).replaceAll('\\', '/')}/**`,
        ),
    },
};

export function assets(input: string): Plugin {
    return {
        name: 'application-assets',
        config(config, { command, isSsrBuild }) {
            const ssr = isSsrBuild || Boolean(config.build?.ssr);
            return {
                server,
                publicDir: false,
                base: command === 'serve' ? '/' : '/build/',
                build: {
                    outDir: ssr ? 'bootstrap/ssr' : 'public/build',
                    manifest: ssr ? false : 'manifest.json',
                    assetsInlineLimit: 0,
                    rollupOptions: { input },
                },
            };
        },
        configureServer(dev) {
            const hot = resolve(dev.config.root, 'public/hot');
            const views = resolve(dev.config.root, 'resources/views').replaceAll('\\', '/') + '/';
            dev.watcher.on('all', (event, path) => {
                if (['change', 'add', 'unlink'].includes(event) && resolve(path).replaceAll('\\', '/').startsWith(views)) {
                    dev.ws.send({ type: 'full-reload', path: '*' });
                }
            });
            dev.httpServer?.once('listening', () => {
                const address = dev.httpServer?.address();
                if (!address || typeof address === 'string') return;
                const { host, https, origin: configured } = dev.config.server;
                const hostname = typeof host === 'string' && host && !['0.0.0.0', '::'].includes(host)
                    ? host : 'localhost';
                const authority = hostname.includes(':') ? `[${hostname}]` : hostname;
                const origin = configured ?? `${https ? 'https' : 'http'}://${authority}:${address.port}`;
                writeFileSync(hot, origin);
                function cleanup() {
                    process.off('exit', cleanup);
                    if (existsSync(hot) && readFileSync(hot, 'utf8') === origin) unlinkSync(hot);
                }
                process.once('exit', cleanup);
                dev.httpServer?.once('close', cleanup);
            });
        },
    };
}
