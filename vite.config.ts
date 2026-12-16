import assetPlugin from 'laravel-vite-plugin';
import { defineConfig } from 'vite';
import { server } from './vite.server';

export default defineConfig({
    plugins: [
        assetPlugin({
            input: 'resources/css/app.css',
            refresh: ['resources/views/**'],
            detectTls: false,
        }),
    ],
    server,
});
