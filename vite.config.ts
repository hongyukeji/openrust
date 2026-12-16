import { defineConfig } from 'vite';
import { assets } from './vite.server';

export default defineConfig({
    plugins: [assets('resources/css/app.css')],
});
