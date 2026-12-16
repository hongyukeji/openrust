import inertia from '@inertiajs/vite';
import react from '@vitejs/plugin-react';
import assetPlugin from 'laravel-vite-plugin';
import { defineConfig } from 'vite';
import { server } from '../../vite.server';

export default defineConfig({
    server,
    plugins: [
        assetPlugin({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            detectTls: false,
        }),
        inertia({ ssr: { host: '127.0.0.1' } }),
        react(),
    ],
    ssr: { noExternal: true },
});
