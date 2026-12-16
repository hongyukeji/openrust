import {
    startAuthentication, startRegistration, browserSupportsWebAuthn,
    browserSupportsWebAuthnAutofill, WebAuthnAbortService,
} from '@simplewebauthn/browser';

export { startAuthentication, startRegistration };
export const defaultRoutes = {
    registerOptions: '/user/passkeys/options', registerStore: '/user/passkeys',
    verifyOptions: '/passkeys/login/options', verifySubmit: '/passkeys/login',
};

let settings = {};
let pending;

async function send(path, signal, data) {
    const url = new URL(path, location.href);
    if (url.origin !== location.origin) throw new Error('通行密钥请求必须同源');
    const headers = new Headers(settings.headers);
    headers.set('Accept', 'application/json');
    if (data) {
        headers.set('Content-Type', 'application/json');
        const token = document.querySelector('meta[name="csrf-token"]')?.content;
        const cookie = document.cookie.split(/;\s*/).find(v => v.startsWith('XSRF-TOKEN='));
        if (!headers.has('X-CSRF-TOKEN') && !headers.has('X-XSRF-TOKEN')) {
            if (token) headers.set('X-CSRF-TOKEN', token);
            else if (cookie) headers.set('X-XSRF-TOKEN', decodeURIComponent(cookie.slice(11)));
        }
    }
    const response = await fetch(url, {
        method: data ? 'POST' : 'GET', body: JSON.stringify(data), headers, signal,
        credentials: settings.credentials ?? 'same-origin', redirect: 'error',
    });
    if (!response.ok) {
        const error = await response.json().catch(() => null);
        throw Object.assign(new Error(error?.message || `HTTP ${response.status}`), { status: response.status });
    }
    return response.json();
}

function cancel() {
    pending?.abort();
    WebAuthnAbortService.cancelCeremony();
}

async function perform(register, { routes = {}, name, remember = false } = {}, autofill = false) {
    if (!browserSupportsWebAuthn()) throw new DOMException('浏览器不支持通行密钥', 'NotSupportedError');
    cancel();
    const controller = new AbortController();
    pending = controller;
    const { signal } = controller;
    try {
        const options = routes.options ?? (register ? defaultRoutes.registerOptions : defaultRoutes.verifyOptions);
        const submit = routes.submit ?? (register ? defaultRoutes.registerStore : defaultRoutes.verifySubmit);
        const { options: optionsJSON } = await send(options, signal);
        signal.throwIfAborted();
        const credential = register
            ? await startRegistration({ optionsJSON })
            : await startAuthentication({ optionsJSON, useBrowserAutofill: autofill });
        signal.throwIfAborted();
        return await send(submit, signal, register ? { name, credential } : {
            credential, remember: typeof remember === 'function' ? remember() : remember,
        });
    } finally {
        if (pending === controller) pending = undefined;
    }
}

export const Passkeys = {
    configure({ fetch = {} }) {
        settings = { ...settings, ...fetch, headers: { ...settings.headers, ...fetch.headers } };
    },
    isSupported: browserSupportsWebAuthn,
    isAutofillSupported: browserSupportsWebAuthnAutofill,
    register: options => perform(true, options),
    verify: options => perform(false, options),
    async autofill(options) {
        if (!browserSupportsWebAuthn() || !(await browserSupportsWebAuthnAutofill())) return;
        try {
            return await perform(false, options, true);
        } catch (error) {
            if (!['AbortError', 'NotAllowedError'].includes(error.name)) throw error;
        }
    },
    cancel,
};
