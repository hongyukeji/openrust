import { defineConfig } from 'vite'

export default defineConfig({
    base: './',
    build: {
        outDir: '../assets',
        emptyOutDir: true,
        license: { fileName: 'THIRD_PARTY_LICENSES.json' },
        rollupOptions: {
            input: 'app.tsx',
            output: { entryFileNames: 'admin.js', assetFileNames: '[name][extname]' },
        },
    },
})
