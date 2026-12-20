import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { once } from 'node:events';
const require = createRequire(resolve(process.argv[2], 'package.json'));
const { WebSocketServer } = require('ws');
const { chromium } = require('playwright');
const examples = ['en', 'zh-Hans', 'zh-Hant'].map(lang =>
    readFileSync(`docs/${lang}/packages/reverb.md`, 'utf8').split('{#echo-client}')[1].split('```js')[1].split('```')[0]);
assert.equal(new Set(examples).size, 1);
const auth = [];
const http = createServer(async (req, res) => {
    if (req.url === '/broadcasting/auth') {
        let body = '';
        for await (const chunk of req) body += chunk;
        const args = new URLSearchParams(body);
        auth.push([args.get('socket_id'), args.get('channel_name'), req.headers['x-csrf-token']]);
        res.setHeader('Content-Type', 'application/json');
        res.end(JSON.stringify({ auth: 'test:signature', channel_data: JSON.stringify({ user_id: '42' }) }));
    } else {
        res.setHeader('Content-Type', 'text/html');
        res.end('<meta name="csrf-token" content="csrf">');
    }
});
const ws = new WebSocketServer({ server: http });
const paths = [];
const subscriptions = [];
ws.on('connection', (socket, request) => {
    paths.push(request.url.split('?')[0]);
    const id = paths.length + '.1';
    const send = (event, data, channel) => socket.send(JSON.stringify({ event, data: JSON.stringify(data), channel }));
    send('pusher:connection_established', { socket_id: id, activity_timeout: 30 });
    socket.on('message', message => {
        const { event, data } = JSON.parse(message);
        if (event !== 'pusher:subscribe') return;
        subscriptions.push([id, data.channel, data.auth]);
        send('pusher_internal:subscription_succeeded', { presence: { count: 1, ids: ['42'], hash: { 42: {} } } }, data.channel);
        if (data.channel === 'news') send('article.updated', { id }, 'news');
        if (subscriptions.length === 3) socket.close(4200);
    });
});
const browser = await chromium.launch({ executablePath: process.env.DOCS_BROWSER_PATH });
try {
    http.listen(0, '127.0.0.1');
    await once(http, 'listening');
    const page = await browser.newPage();
    await page.goto('http://127.0.0.1:' + http.address().port);
    await page.addScriptTag({ path: resolve(process.argv[2], 'node_modules/pusher-js/dist/web/pusher.js') });
    await page.addScriptTag({ content: examples[0].replace('import Pusher from "pusher-js"', 'window.events=[]')
        .replace('8080', String(http.address().port)).replace('console.log(event)', 'events.push(event.id)') });
    await page.waitForFunction(() => events.length >= 2, null, { timeout: 10000 });
    for (let i = 0; i < 50 && subscriptions.length < 6; i++) await new Promise(r => setTimeout(r, 100));
    assert.deepEqual(paths, Array(2).fill('/socket/app/your-public-app-key'));
    for (const id of ['1.1', '2.1']) {
        for (const channel of ['presence-rooms.42', 'private-orders.42']) {
            assert.ok(auth.some(a => a[0] === id && a[1] === channel && a[2] === 'csrf'));
            assert.ok(subscriptions.some(a => a[0] === id && a[1] === channel && a[2] === 'test:signature'));
        }
    }
    console.log('Reverb client OK', paths, auth);
} finally {
    await browser.close();
    ws.close();
    http.close();
}
