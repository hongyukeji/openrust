"""剩余 Webhook 路由场景启动和关闭应用。协议和签名覆盖已迁入 Rust。"""
import argparse
from pathlib import Path
import socket
import subprocess
import time

def parse_fixture_binary():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    return parser.parse_args().binary.resolve()


def serve(binary,env,log):
    process=subprocess.Popen([str(binary)],env=env|{"WEBHOOK_HTTP":"1"},stdout=log,stderr=log)
    deadline=time.monotonic()+20
    try:
        while True:
            assert process.poll() is None,"HTTP 进程提前退出"
            try:
                # 可连接后不依赖业务端点成功作为启动探针。
                with socket.create_connection(("127.0.0.1",int(env["APP_PORT"])),timeout=.3):
                    return process
            except OSError:
                assert time.monotonic()<deadline,"等待 HTTP 就绪超时"
                time.sleep(.05)
    except BaseException:
        process.terminate();process.wait(timeout=5)
        raise


def stop(process):
    process.terminate()
    try:process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill();process.wait(timeout=5)
