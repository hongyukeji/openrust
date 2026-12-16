import { fileURLToPath } from 'node:url';
import inertia from 'openrust-inertia-vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import { assets } from '../../vite.server';

export default defineConfig(({ command }) => ({
    resolve: {
        alias: Object.fromEntries(['react', 'react-dom'].map(name => [
            name, fileURLToPath(new URL(`./node_modules/${name}`, import.meta.url)),
        ])),
    },
    plugins: [
        assets('resources/js/app.tsx'),
        inertia({ ssr: { host: '127.0.0.1' } }),
        react(),
    ],
    ssr: {
        noExternal: true,
        optimizeDeps: {
            include: command === 'serve' ? ['react', 'react/jsx-runtime', 'react/jsx-dev-runtime', 'react-dom', 'react-dom/server', 'react-dom/client'] : [],
        },
    },
}));
