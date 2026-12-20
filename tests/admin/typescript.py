"""只调用隔离项目导出的客户端，构建和运行过程均不读取界面 Schema。"""
import subprocess
import tempfile
from pathlib import Path


def verify(client,port,spec,source,*args):
    tools=client/'node_modules'/'.bin'
    fixtures=Path(__file__).parent
    with tempfile.TemporaryDirectory(dir=client) as tmp:
        out=Path(tmp)
        (out/'admin.json').write_bytes(spec)
        auth=(fixtures.parent/'fixtures/admin/session.mts').read_text()
        (out/'session.mts').write_text(auth.replace("'18754'",repr(str(port))))
        (out/'consumer.mts').write_bytes((fixtures/source).read_bytes())
        for cmd in ([tools/'openapi-typescript','admin.json','-o','schema.d.ts'],
                    [tools/'tsc','--strict','--noEmit','--allowImportingTsExtensions','--module','nodenext',
                     '--target','es2022','consumer.mts'],
                    ['node','consumer.mts',*map(str,args)]):
            subprocess.run(cmd,cwd=out,check=True,timeout=90)
