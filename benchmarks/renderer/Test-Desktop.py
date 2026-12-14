"""Exercise Rove Desktop through its real Win32 startup and extraction path.

Run from any directory after cargo build --release. Only project-local,
temporary fixtures are touched. No UI automation or external files required.
"""
from hashlib import sha256
from pathlib import Path
import secrets
import subprocess
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[2]
DESKTOP = ROOT / "target" / "release" / "rove-desktop.exe"
CLI = DESKTOP.with_name("rove.exe")
QA = ROOT / "target" / "qa"


class Desktop(unittest.TestCase):
    def setUp(self):
        QA.mkdir(exist_ok=True)
        folder = tempfile.TemporaryDirectory(dir=QA)
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)
        self.archive = self.path / "archive Ω.zip"
        self.out = self.path / "new folder"

    def extract(self, *args, data=None, expected=0):
        command = [DESKTOP, "--benchmark-extract", self.archive, self.out, *args]
        proc = subprocess.run(
            command,
            input=data,
            stdin=subprocess.DEVNULL if data is None else None,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(proc.returncode, expected, proc.stderr)
        if data:
            self.assertNotIn(data.strip(), proc.stdout + proc.stderr)

    def test_complete_and_never_replace(self):
        with zipfile.ZipFile(self.archive, "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr("folder/hello Ω.txt", b"Hello!" * 200_000)
            z.writestr("empty", b"")
        original = sha256(self.archive.read_bytes()).digest()
        self.extract("--threads", "2")
        extracted = self.out / "folder" / "hello Ω.txt"
        self.assertEqual(extracted.read_bytes(), b"Hello!" * 200_000)
        self.assertEqual((self.out / "empty").read_bytes(), b"")
        extracted.write_bytes(b"original")
        self.extract(expected=1)
        self.assertEqual(extracted.read_bytes(), b"original")
        self.assertEqual(original, sha256(self.archive.read_bytes()).digest())

    def test_private_pipe(self):
        password = secrets.token_hex(24).encode() + b"\r\n"
        source = self.path / "sample.txt"
        source.write_bytes(secrets.token_bytes(50_000))
        subprocess.run(
            [CLI, "create", self.archive, source, "--password-stdin"],
            input=password,
            capture_output=True,
            check=True,
            timeout=30,
        )
        self.extract(expected=1)
        self.extract("--password-stdin", expected=1)
        self.extract("--password-stdin", data=b"incorrect\n", expected=1)
        self.assertFalse(self.out.exists())
        self.extract("--threads", "1", "--password-stdin", data=password)
        self.assertEqual(source.read_bytes(), (self.out / source.name).read_bytes())

    def test_errors(self):
        with zipfile.ZipFile(self.archive, "w", zipfile.ZIP_STORED) as z:
            z.writestr("sample", b"sample payload")
        self.archive.write_bytes(
            self.archive.read_bytes().replace(b"sample payload", b"broken payload")
        )
        self.extract(expected=1)
        self.assertFalse(self.out.exists())
        with zipfile.ZipFile(self.archive, "w") as z:
            z.writestr("../outside", b"fail")
        self.extract(expected=1)
        self.assertFalse(self.out.exists())
        self.assertFalse((self.path / "outside").exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
