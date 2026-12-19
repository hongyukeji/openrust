import { defineConfig } from 'vite'
import { readFileSync } from 'node:fs'

export default defineConfig({
    base: './',
    plugins: [{
        name: 'admin-passkeys-notice',
        generateBundle() {
            this.emitFile({type:'asset',fileName:'passkeys.NOTICE',source:readFileSync(new URL('../../../../vendor/openrust-fortify/stubs/starter/passkeys.NOTICE',import.meta.url))})
        },
    }],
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
