"""用独立副本验证缺失的文件不会被本机已安装的包掩盖。"""
import shutil
import tempfile
import unittest
from pathlib import Path

from delivery_dependencies import DERIVED, frontend


class DeliveryTest(unittest.TestCase):
    def test_missing_files(self):
        with tempfile.TemporaryDirectory(prefix="delivery-dependencies-") as tmp:
            root = Path(tmp)
            for name in [*DERIVED, "openrust-passkeys-client", "openrust-fortify/stubs/starter"]:
                shutil.copytree(Path("vendor") / name, root / "vendor" / name,
                                ignore=shutil.ignore_patterns("node_modules"))
            js = root / "resources/js"
            js.mkdir(parents=True)
            for name in (".npmrc", "package.json", "package-lock.json"):
                shutil.copyfile(Path("resources/js") / name, js / name)
            frontend(root)
            core = root / "vendor/openrust-inertia-core"
            for path in (js / ".npmrc", core / "NOTICE.md", core / "LICENSE", core / "dist/index.js",
                         core / "types/server.d.ts", core / "package.json"):
                with self.subTest(file=path):
                    data = path.read_bytes()
                    path.unlink()
                    with self.assertRaisesRegex((FileNotFoundError, ValueError), path.name):
                        frontend(root)
                    path.write_bytes(data)
            (js / ".npmrc").write_text("install-links=true\ninstall-links=false\n", encoding="utf8")
            with self.assertRaisesRegex(ValueError, "install-links"):
                frontend(root)


if __name__ == "__main__":
    unittest.main()
