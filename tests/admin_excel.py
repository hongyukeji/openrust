"""在启用 excel 的文章预览中验证 XLSX 互通，先运行 admin_articles.py 分配角色。"""
import argparse
from io import BytesIO
import json
import urllib.parse
import urllib.request

from openpyxl import Workbook, load_workbook

from admin_articles import Client


def run(port):
    admin = Client(port, 'admin')
    author = Client(port, 'author')
    other = Client(port, 'other')
    role = next(role for role in admin.call('roles')['data'] if role['name'] == '作者')
    path = 'roles/' + str(role['id'])
    original = {'name': role['name'], 'abilities': role['abilities']}
    grant = dict(original, abilities=original['abilities'] + ['article.import', 'article.export'])
    book = Workbook()
    book.active.append(['title', 'content'])
    book.active.append(['跨工具甲', '不应导出'])
    book.active.append(['跨工具乙', '仅在详情展示'])
    content = BytesIO()
    book.save(content)
    body = (b'--admin-sheet\r\nContent-Disposition: form-data; name="file"; filename="import.xlsx"\r\n'
            b'Content-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\r\n'
            + content.getvalue() + b'\r\n--admin-sheet--\r\n')
    ids = []
    author.call('articles/export', 'POST', {}, 403)
    admin.call(path, 'PUT', grant)
    try:
        headers = {'Accept': 'application/json', 'X-CSRF-TOKEN': author.token,
                   'Content-Type': 'multipart/form-data; boundary=admin-sheet'}
        with author.http.open(urllib.request.Request(author.base + 'articles/import', body, headers), timeout=10) as response:
            assert response.status == 201
            ids = json.load(response)['data']['ids']
        assert len(ids) == 2
        assert author.call(f'articles/{ids[0]}')['data']['content'] == '不应导出'
        for client, count in [(author, 2), (other, 0)]:
            headers = {'Accept': 'application/json', 'X-CSRF-TOKEN': client.token}
            url = client.base + 'articles/export?search=' + urllib.parse.quote('跨工具')
            with client.http.open(urllib.request.Request(url, b'', headers), timeout=10) as response:
                assert response.headers.get_filename() == 'articles.xlsx'
                rows = list(load_workbook(BytesIO(response.read()), read_only=True).active.values)
            assert rows[0] == ('id', 'title', 'status', 'author') and len(rows) == count + 1
            if count:
                assert rows[1:] == [(str(i), title, 'draft', 'author') for i, title in zip(ids, ['跨工具甲', '跨工具乙'])]
    finally:
        admin.call(path, 'PUT', original)
        for record in ids:
            author.call(f'articles/{record}', 'DELETE')
    for action in ['import', 'export']:
        author.call('articles/' + action, 'POST', {}, 403)
    print('Admin Excel HTTP PASS')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--port', type=int, required=True)
    run(parser.parse_args().port)
