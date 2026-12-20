import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { randomBytes } from 'node:crypto';
import assert from 'node:assert/strict';
const { chromium } = createRequire(resolve(process.argv[2], 'package.json'))('playwright');
const browser = await chromium.launch({ executablePath: process.env.DOCS_BROWSER_PATH });
try {
    const page = await browser.newPage();
    const dev = await page.context().newCDPSession(page);
    await dev.send('WebAuthn.enable');
    await dev.send('WebAuthn.addVirtualAuthenticator', { options: {
        protocol: 'ctap2', transport: 'internal', hasResidentKey: true,
        hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true,
    } });
    const posts = [];
    await page.route('https://localhost/**', async route => {
        const req = route.request();
        const path = new URL(req.url()).pathname;
        if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<meta name="csrf-token" content="test">' });
        if (path === '/passkeys.js') return route.fulfill({
            path: resolve('vendor/openrust-fortify/stubs/starter/passkeys.js'), contentType: 'text/javascript',
        });
        if (path === '/failed') return route.fulfill({ status: 403, json: { message: 'denied' } });
        if (path === '/pending') return;
        if (req.method() === 'GET') {
            const challenge = randomBytes(32).toString('base64url');
            return route.fulfill({ json: { options: path.startsWith('/user/') ? {
                challenge, rp: { name: 'Test', id: 'localhost' },
                user: { id: 'YWRh', name: 'ada', displayName: 'Ada' },
                pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
                authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
            } : { challenge, rpId: 'localhost', userVerification: 'required' } } });
        }
        posts.push([path, req.headers()['x-csrf-token'], req.postDataJSON()]);
        return route.fulfill({ json: { redirect: '/' } });
    });
    await page.goto('https://localhost/');
    const failures = await page.evaluate(async () => {
        const { Passkeys } = await import('/passkeys.js');
        await Passkeys.register({ name: 'Device' });
        await Passkeys.verify({ remember: true });
        await Passkeys.verify({ routes: { options: '/passkeys/confirm/options', submit: '/passkeys/confirm' } });
        const error = await Passkeys.verify({ routes: { options: '/failed' } }).catch(e => e.status);
        const pending = Passkeys.verify({ routes: { options: '/pending' } });
        setTimeout(() => Passkeys.cancel(), 100);
        return [error, await pending.catch(e => e.name)];
    });
    assert.deepEqual(failures, [403, 'AbortError']);
    assert.deepEqual(posts.map(p => p[0]), ['/user/passkeys', '/passkeys/login', '/passkeys/confirm']);
    assert.equal(posts[0][2].name, 'Device');
    assert.equal(posts[1][2].remember, true);
    for (const [, token, body] of posts) {
        assert.equal(token, 'test');
        assert.ok(body.credential.id);
        assert.equal(body.credential.id, posts[0][2].credential.id);
    }
    console.log('WebAuthn OK');
} finally {
    await browser.close();
}
