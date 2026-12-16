import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { createRequire } from 'node:module';

const require = createRequire(resolve(process.argv[2], 'package.json'));
const { chromium } = require('playwright');
const { build } = require('esbuild');
const bundle = await build({
    stdin: {
        contents: 'import { client } from "openrust-precognition-client"; window.client = client;',
        resolveDir: resolve('resources/js'),
    },
    write: false, bundle: true, platform: 'browser',
});
const browser = await chromium.launch({ executablePath: process.env.DOCS_BROWSER_PATH });
try {
    const page = await browser.newPage();
    const requests = [];
    await page.route('https://form.test/**', async route => {
        const request = route.request();
        if (request.method() === 'GET') return route.fulfill({ body: '<form></form>', contentType: 'text/html' });
        const headers = request.headers();
        requests.push([headers.precognition, headers['precognition-validate-only']]);
        if (!headers.precognition) return route.fulfill({ json: { saved: true } });
        const name = request.postDataJSON().name;
        if (name === 'slow') return;
        return route.fulfill(name
            ? { status: 204, headers: { Precognition: 'true', 'Precognition-Success': 'true' } }
            : { status: 422, headers: { Precognition: 'true' }, json: { errors: { name: ['required'] } } });
    });
    await page.goto('https://form.test/');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    const outcomes = await page.evaluate(async () => {
        const events = [];
        const validate = (name, signal) => client.post('/form', { name }, {
            only: ['name'], signal,
            onPrecognitionSuccess: r => events.push(r.status),
            onValidationError: r => events.push(r.data.errors.name[0]),
        });
        await validate('Ada');
        await validate('');
        const controller = new AbortController();
        const pending = validate('slow', controller.signal);
        setTimeout(() => controller.abort(), 200);
        await pending.catch(() => events.push(controller.signal.aborted));
        const result = await client.post('/form', { name: 'Ada' }, { precognitive: false });
        return [...events, result.data.saved];
    });
    assert.deepEqual(outcomes, [204, 'required', true, true]);
    assert.deepEqual(requests, [...Array(3).fill(['true', 'name']), [undefined, undefined]]);
    console.log('Precognition OK');
} finally {
    await browser.close();
}
