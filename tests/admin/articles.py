"""其余独立验收共用的会话客户端。"""
import http.cookiejar
import json
import urllib.error
import urllib.request


class Client:
    def __init__(self, port, name, prefix='/service'):
        self.base = f'http://localhost:{port}{prefix}/admin/v1/'
        self.http = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.token = self.call('session')['data']['csrf_token']
        session = self.call('login', 'POST', {'email': f'{name}@example.test', 'password': 'admin-session-fixture'})
        assert session['data']['allowed']
        self.token = session['data']['csrf_token']

    def call(self, path, method='GET', body=None, expected=200):
        headers = {'Accept': 'application/json', 'Content-Type': 'application/json'}
        if method != 'GET':
            headers['X-CSRF-TOKEN'] = self.token
        req = urllib.request.Request(self.base + path, None if body is None else json.dumps(body).encode(), headers, method=method)
        try:
            response = self.http.open(req, timeout=5)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == expected, (method, path, response.status, expected)
            return json.load(response) if response.status != 204 else None
