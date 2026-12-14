"""Independent Rove interoperability tests. Run from the project root after a release build."""

import hashlib
import io
import os
from pathlib import Path
import random
import secrets
import stat
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / ".tools" / "testdeps"))

import lz4.frame
import pyzipper

QA = ROOT / "target" / "qa"
SUFFIX = ".exe" if os.name == "nt" else ""
CLI = ROOT / "target" / "release" / ("rove" + SUFFIX)
DRIVER = QA / "interop-driver"
BRIDGE = DRIVER / "target" / "debug" / ("rove-test-driver" + SUFFIX)
PAYLOAD = (b"Rove test data\0" * 42_000) + random.Random(8951).randbytes(230_000)


def setUpModule():
    if not CLI.is_file():
        raise RuntimeError("Build archive-cli in release mode first")
    # Keep the test-only executable outside the shipping package and workspace.
    DRIVER.mkdir(parents=True, exist_ok=True)
    (DRIVER / "Cargo.lock").write_bytes((ROOT / "Cargo.lock").read_bytes())
    manifest = DRIVER / "Cargo.toml"
    manifest.write_text(
        """[workspace]
[package]
name="rove-test-driver"
version="0.0.0"
edition="2024"
publish=false
[dependencies]
archive-core={path="../../../archive-core"}
[[bin]]
name="rove-test-driver"
path="../../../tests/driver.rs"
""", encoding="utf-8")
    subprocess.run(
        ["cargo", "build", "--offline", "--manifest-path", manifest,
         "--target-dir", DRIVER / "target"],
        cwd=ROOT, check=True, timeout=360,
    )


def digest(data):
    return hashlib.sha256(data).digest()


class Interop(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=QA)
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)

    def invoke(self, *args, password=None, reject=False):
        # Tests generate random credentials at runtime. Pass them exclusively via stdin.
        tool = CLI if password is None else BRIDGE
        process = subprocess.run(
            [tool, *args], cwd=self.base, capture_output=True,
            input=b"" if password is None else password + b"\n", timeout=60,
        )
        if password and password in process.stdout + process.stderr:
            self.fail("Password appeared in command output")
        if process.returncode != (1 if reject else 0):
            detail = process.stderr.decode("utf-8", errors="replace")
            self.fail(f"{args} returned {process.returncode} with {detail}")

    def rejected(self, archive, *, password=None):
        # Reject partial extractions too, even if only an earlier safe file was written.
        before = set(self.base.iterdir())
        self.invoke("extract", archive, "rejected-" + secrets.token_hex(5), password=password, reject=True)
        self.assertEqual(set(self.base.iterdir()), before)

    def test_aes_reader(self):
        password = secrets.token_hex(16).encode()
        path = self.base / "peer.zip"
        with pyzipper.AESZipFile(
            path, "w", compression=pyzipper.ZIP_DEFLATED, encryption=pyzipper.WZ_AES
        ) as z:
            z.setpassword(password)
            z.setencryption(pyzipper.WZ_AES, nbits=256)
            z.writestr("secret.bin", PAYLOAD)
        self.invoke("extract", path, "result", password=password)
        self.assertEqual(digest((self.base / "result/secret.bin").read_bytes()), digest(PAYLOAD))
        self.rejected(path, password=secrets.token_hex(16).encode())
        self.rejected(path)
        # The last byte before the central directory belongs to the AE authentication tag.
        with zipfile.ZipFile(path) as z:
            tag = z.start_dir - 1
        data = bytearray(path.read_bytes())
        data[tag] ^= 0x40
        path.write_bytes(data)
        self.rejected(path, password=password)

    def test_aes_writer(self):
        password = secrets.token_hex(16).encode()
        src = self.base / "files"
        src.mkdir()
        samples = {"empty": b"", "short": b"simple", "данные.bin": PAYLOAD}
        for filename, data in samples.items():
            (src / filename).write_bytes(data)
        archive = self.base / "protected.zip"
        self.invoke("create", src, archive, password=password)
        self.invoke("test", archive, password=password)
        self.invoke("list", archive)
        with pyzipper.AESZipFile(archive) as z:
            z.setpassword(password)
            for filename, payload in samples.items():
                member = z.getinfo("files/" + filename)
                self.assertEqual(member.wz_aes_strength, 3)  # 256-bit key
                self.assertEqual(digest(z.read(member)), digest(payload))
            with self.assertRaises(RuntimeError):
                z.read("files/short", pwd=secrets.token_hex(16).encode())
        self.rejected(archive, password=secrets.token_hex(16).encode())

    def test_lz4_frames(self):
        for i, payload in enumerate([b"", b"short", PAYLOAD]):
            with self.subTest(size=len(payload)):
                data = self.base / f"data{i}.bin"
                data.write_bytes(payload)
                archive = data.with_suffix(".bin.lz4")
                self.invoke("create", archive, data)
                self.assertEqual(digest(lz4.frame.decompress(archive.read_bytes())), digest(payload))
                for flags in (True, False):
                    name = f"peer-{i}-{flags}"
                    peer = self.base / f"{name}.lz4"
                    frame = lz4.frame.compress(payload, block_linked=flags, block_checksum=flags,
                                               content_checksum=flags, store_size=flags)
                    peer.write_bytes(frame)
                    self.invoke("extract", peer, f"out-{name}")
                    actual = (self.base / f"out-{name}" / name).read_bytes()
                    self.assertEqual(digest(actual), digest(payload))
                    peer.write_bytes(frame[:-1])
                    self.rejected(peer)

    def test_parallel_zip(self):
        src = self.base / "input"
        nested = src / "東京"
        nested.mkdir(parents=True)
        reference = {}
        for i in range(16):
            data = PAYLOAD if i % 2 else random.Random(i).randbytes(270_000)
            file = (src if i % 3 else nested) / f"{i}.bin"
            file.write_bytes(data)
            reference[file.relative_to(self.base).as_posix()] = digest(data)
        archive = self.base / "parallel.zip"
        self.invoke("create", archive, src, "--threads", "4")
        with zipfile.ZipFile(archive) as z:
            self.assertIsNone(z.testzip())
            members = [m for m in z.infolist() if not m.is_dir()]
            self.assertEqual(len(members), len(reference))
            self.assertEqual({m.filename: digest(z.read(m)) for m in members}, reference)
            self.assertEqual({m.compress_type for m in members},
                             {zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED})

    @unittest.skipUnless(os.name == "nt", "requires Windows junctions")
    def test_junction(self):
        import _winapi
        real = self.base / "real"
        real.mkdir()
        (real / "source.txt").write_bytes(b"protected")
        root = self.base / "tree"
        root.mkdir()
        junction = root / "redirect"
        _winapi.CreateJunction(str(real), str(junction))
        try:
            self.assertTrue(junction.is_junction())
            self.invoke("create", "good.zip", real)
            self.invoke("create", "bad.zip", root, reject=True)
            self.invoke("create", "bad.zip", junction / "source.txt", reject=True)
            self.invoke("create", junction / "bad.zip", real / "source.txt", reject=True)
            self.invoke("extract", "good.zip", junction / "output", reject=True)
            self.assertEqual(list(real.iterdir()), [real / "source.txt"])
            self.assertEqual((real / "source.txt").read_bytes(), b"protected")
            self.assertFalse((self.base / "bad.zip").exists())
        finally:
            junction.rmdir()  # Only remove the temporary junction, never its target.

    def test_tar_links(self):
        for kind in [tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.FIFOTYPE]:
            with self.subTest(kind=kind):
                path = self.base / "linked.tar"
                with tarfile.open(path, "w") as t:
                    first = tarfile.TarInfo("safe")
                    first.size = 1
                    t.addfile(first, io.BytesIO(b"x"))
                    member = tarfile.TarInfo("link")
                    member.type = kind
                    member.linkname = "safe"
                    t.addfile(member)
                self.rejected(path)
                self.invoke("test", path, reject=True)

    def test_zip_links(self):
        for mode in [stat.S_IFLNK, stat.S_IFIFO]:
            with self.subTest(mode=mode):
                archive = self.base / "linked.zip"
                with zipfile.ZipFile(archive, "w") as z:
                    z.writestr("safe.txt", b"hello")
                    member = zipfile.ZipInfo("link")
                    member.create_system = 3  # Unix
                    member.external_attr = (mode | 0o777) << 16
                    z.writestr(member, b"safe.txt")
                self.rejected(archive)
                self.invoke("test", archive, reject=True)

    def test_mismatched_zip_headers(self):
        path = self.base / "inconsistent.zip"
        with zipfile.ZipFile(path, "w") as z:
            z.writestr("file.bin", b"world")
        good = path.read_bytes()
        cases = {
            "name": good.replace(b"file.bin", b"data.bin", 1),
            "method": good[:8] + bytes([zipfile.ZIP_DEFLATED]) + good[9:],
            "crc": good[:14] + bytes(4) + good[18:],
        }
        for defect, data in cases.items():
            with self.subTest(defect=defect):
                path.write_bytes(data)
                self.rejected(path)
                self.invoke("test", path, reject=True)
        with zipfile.ZipFile(path, "w") as z:
            z.writestr("repeated.txt", b"one")
            with self.assertWarns(UserWarning):
                z.writestr("repeated.txt", b"two")
        self.rejected(path)
        self.invoke("test", path, reject=True)

    def test_zip_data_descriptor(self):
        # Non-seekable ZIP writers store some metadata after the member payload.
        class Unseekable(io.BytesIO):
            def seek(self, *args):
                raise io.UnsupportedOperation("non-seekable")

        output = Unseekable()
        with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as z:
            z.writestr("notes.txt", PAYLOAD)
        path = self.base / "streamed.zip"
        path.write_bytes(output.getvalue())
        with zipfile.ZipFile(path) as z:
            self.assertTrue(z.getinfo("notes.txt").flag_bits & 8)
        self.invoke("test", path)
        self.invoke("extract", path, "contents")
        self.assertEqual(digest((self.base / "contents/notes.txt").read_bytes()), digest(PAYLOAD))

    def test_tar_extended_names(self):
        # GNU long names and PAX path overrides must use the same path policy.
        for fmt in [tarfile.GNU_FORMAT, tarfile.PAX_FORMAT]:
            for prefix in ["notes/", "../"]:
                with self.subTest(format=fmt, prefix=prefix):
                    path = self.base / "extended.tar"
                    filename = prefix + "letter" * 24 + ".txt"
                    with tarfile.open(path, "w", format=fmt) as t:
                        record = tarfile.TarInfo(filename)
                        record.size = len(PAYLOAD)
                        t.addfile(record, io.BytesIO(PAYLOAD))
                    if prefix == "../":
                        self.rejected(path)
                    else:
                        result = self.base / f"format-{fmt}"
                        self.invoke("extract", path, result)
                        self.assertEqual(digest((result / filename).read_bytes()), digest(PAYLOAD))

    def test_bad_zip_names(self):
        for name in ("SAFE.TXT", "prn.bin", "bad ", "x/../outside", "a./b"):
            with self.subTest(member=name):
                path = self.base / "bad.zip"
                with zipfile.ZipFile(path, "w") as z:
                    z.writestr("safe.txt", b"hello")
                    z.writestr(name, b"other")
                self.rejected(path)

    def test_truncation(self):
        source = self.base / "file.bin"
        source.write_bytes(PAYLOAD)
        for ext in ["zip", "7z", "tar", "tar.zst", "gz", "lz4", "xz"]:
            with self.subTest(ext=ext):
                archive = self.base / ("file." + ext)
                self.invoke("create", archive, source)
                data = archive.read_bytes()
                archive.write_bytes(data[:len(data) // 2])
                self.rejected(archive)
                self.invoke("test", archive, reject=True)


if __name__ == "__main__":
    unittest.main(verbosity=2)
