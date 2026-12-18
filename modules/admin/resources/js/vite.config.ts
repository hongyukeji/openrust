import { defineConfig } from 'vite'

export default defineConfig({
    base: './',
    build: {
        outDir: '../assets',
        emptyOutDir: true,
        license: { fileName: 'THIRD_PARTY_LICENSES.json' },
        rollupOptions: {
            input: 'app.tsx',
            // 入口携带宿主版本参数，异步组件必须从共享块取依赖，不能再次导入无参数入口。
            preserveEntrySignatures: 'strict',
            output: { entryFileNames: 'admin.js', assetFileNames: '[name][extname]' },
        },
    },
})
