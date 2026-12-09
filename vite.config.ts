import { fileURLToPath } from 'node:url';
import inertia from '@inertiajs/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, normalizePath } from 'vite';

export default defineConfig({
    plugins: [
        laravel({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            detectTls: false,
        }),
        inertia(),
        react(),
    ],
    server: {
        host: 'localhost',
        watch: {
            ignored: ['storage', 'target'].map((directory) =>
                `${normalizePath(fileURLToPath(new URL(directory, import.meta.url)))}/**`,
            ),
        },
    },
});
