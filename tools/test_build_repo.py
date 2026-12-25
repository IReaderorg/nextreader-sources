"""Offline package checks with an optional wasm-opt comparison of both release guests."""

import contextlib
import gzip
import hashlib
import io
import json
import os
import shutil
import struct
import subprocess
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest.mock import patch

import build_repo as repo

SOURCE_ID = "org.nextreader.testsource"
PACKAGE = "source_en_testsource"
BASE = "https://fixture.invalid"


def chunk(name, body=b""):
    return struct.pack(">I", len(body)) + name + body + struct.pack(">I", zlib.crc32(name + body))


def png(width=1, height=1, *, extra=b"", pixels=None, interlace=0):
    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, interlace)
    if pixels is None:
        pixels = b"\x00" * ((1 + 4 * width) * height)
    return (
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + extra
        + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND")
    )


class CompiledSizeTests(unittest.TestCase):
    """Run after build_repo.py to compare both guests on identical inputs."""

    def test_release_guests_shrink_on_disk_and_over_gzip(self):
        optimizer = shutil.which("wasm-opt")
        target = repo.target_directory() / "wasm32-unknown-unknown" / "release"
        guests = [target / f"{pkg}.wasm" for pkg in (PACKAGE, "source_en_freewebnovel")]
        if optimizer is None or not all(path.is_file() for path in guests):
            self.skipTest("requires wasm-opt and both compiled release guests")
        with tempfile.TemporaryDirectory() as folder:
            for guest in guests:
                with self.subTest(guest=guest.name):
                    base = Path(folder) / "baseline.wasm"
                    candidate = Path(folder) / "candidate.wasm"
                    subprocess.run([optimizer, *repo.WASM_OPT_FLAGS, guest, "-o", base], check=True)
                    repo.optimize_wasm(guest, candidate)
                    before = repo.bounded_file(base, repo.MAX_WASM_BYTES)
                    after = repo.bounded_file(candidate, repo.MAX_WASM_BYTES)
                    self.assertLess(len(after), len(before))
                    self.assertLess(len(repo.precompress(after)), len(repo.precompress(before)))


class PackagingTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.src = self.root / "input"
        self.src.mkdir()
        (self.src / "source.toml").write_text(
            f'id="{SOURCE_ID}"\nname="Test Source"\nlang="en"\nversion=1\norigins=["{BASE}"]\n',
            encoding="utf-8",
        )
        self.out = self.root / "repo"
        self.payload = self.root / "opaque.bin"
        self.payload.write_bytes(b"old payload")
        self.enterContext(patch.object(repo, "ROOT", self.root))
        self.enterContext(patch.object(repo, "discover_sources", return_value=[self.src]))
        self.enterContext(patch.object(repo, "cargo_package_name", return_value=PACKAGE))
        self.enterContext(patch.object(repo.shutil, "which", return_value=None))
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def build(self, **kwargs):
        with patch.object(repo, "compile_source", return_value=self.payload):
            repo.build_repo(self.out, BASE, "Test", **kwargs)

    def contents(self):
        return {p.relative_to(self.out): p.read_bytes() for p in self.out.rglob("*") if p.is_file()}

    def entry(self):
        pretty = json.loads((self.out / "index.json").read_bytes())
        self.assertEqual(pretty, json.loads((self.out / "index.min.json").read_bytes()))
        self.assertEqual(pretty["repo_version"], 1)
        return pretty["sources"][0]

    def add_plugin(self, **changes):
        item = {
            "id": "test.aurora", "name": "Aurora é", "version": 1, "abi": 1,
            "author": "Fixture", "description": "A voice preset", "kind": "tts",
            "config": {
                "address": BASE, "apiName": "speak", "parameters": ["{text}"],
                "speaker": "", "language": "", "outputIndex": 0,
            },
            **changes,
        }
        directory = self.root / "plugins"
        directory.mkdir(exist_ok=True)
        path = directory / (item["id"] + ".json")
        path.write_text(json.dumps(item, indent=2), encoding="utf-8")
        return path, item

    def test_optional_plugin_can_be_added_updated_and_removed_independently(self):
        self.build()
        original = self.contents()
        source = self.entry()
        self.assertNotIn("plugins", json.loads(original[Path("index.json")]))
        for version in (1, 2):
            path, item = self.add_plugin(version=version)
            self.build()
            self.assertEqual(self.entry(), source)
            index = json.loads((self.out / "index.min.json").read_bytes())
            payload = (self.out / "plugins" / path.name).read_bytes()
            self.assertEqual(json.loads(payload), item)
            self.assertEqual(payload, json.dumps(item, ensure_ascii=False, separators=(",", ":")).encode())
            self.assertEqual(index["plugins"], [{
                **{k: v for k, v in item.items() if k != "config"},
                "package_url": f"{BASE}/plugins/{path.name}",
                "sha256": hashlib.sha256(payload).hexdigest(),
                "size": len(payload),
            }])
        path.unlink()
        self.build()
        self.assertEqual(self.contents(), original)

    def test_invalid_plugin_cannot_replace_the_previous_package(self):
        self.build()
        original = self.contents()
        path, item = self.add_plugin()
        for changes in (
            {"name": ""}, {"abi": 2}, {"kind": "code"}, {"version": True},
            {"version": 0}, {"config": {}}, {"description": "é" * 257},
            {"id": "../escape"}, {"id": "other.plugin"}, {"script": "unsupported"},
            {"config": {**item["config"], "address": "http://bad.invalid"}},
            {"config": {**item["config"], "parameters": ["{text}", {}]}},
            {"config": {**item["config"], "apiKey": "fixture"}},
            {"config": {**item["config"], "parameters": ["{text}", "{text}"]}},
        ):
            with self.subTest(fields=list(changes)):
                path.write_text(json.dumps({**item, **changes}), encoding="utf-8")
                with self.assertRaises(ValueError):
                    self.build()
                self.assertEqual(self.contents(), original)
        for payload in [b"{}", b" " * (32 * 1024) + json.dumps(item).encode(),
                        b'{"version":2,' + json.dumps(item).encode()[1:]]:
            path.write_bytes(payload)
            with self.assertRaises(ValueError):
                self.build()
            self.assertEqual(self.contents(), original)

    def test_reject_edited_or_unlisted_plugin_output_and_preserve_inputs(self):
        path, _ = self.add_plugin()
        for name in (path.name, "extra.json"):
            self.out = self.root / ("test-" + name)
            self.build()
            (self.out / "plugins" / name).write_bytes(b"edited")
            previous = self.contents()
            with self.assertRaises(ValueError):
                self.build()
            self.assertEqual(self.contents(), previous)
        self.out = path.parent / "output"
        with self.assertRaises(ValueError):
            self.build()

    def test_plugin_limits_and_linked_data_fail_before_compilation(self):
        path, _ = self.add_plugin()
        redirected = repo.redirected
        with patch.object(repo, "compile_source") as compile_source:
            for link in (path.parent, path):
                with self.subTest(link=link.name), patch.object(
                    repo, "redirected", lambda p: p == link or redirected(p)
                ), self.assertRaises(ValueError):
                    repo.build_repo(self.out, BASE, "Test")
            self.add_plugin(id="test.second")
            with patch.object(repo, "MAX_PLUGINS", 1), self.assertRaises(ValueError):
                repo.build_repo(self.out, BASE, "Test")
            for kind, config in (
                ("theme", {"light": {}, "dark": {}}),
                ("timer", {"focusMinutes": 25, "shortBreakMinutes": 5, "longBreakMinutes": 15, "rounds": 0}),
                ("timer", {"focusMinutes": 25, "shortBreakMinutes": 9, "longBreakMinutes": 7, "rounds": 4}),
                ("timer", {"focusMinutes": 25, "shortBreakMinutes": True, "longBreakMinutes": 15, "rounds": 4}),
                ("translation", {"provider": "ollama", "endpoint": "http://host.invalid", "model": ""}),
                ("translation", {"provider": "custom", "endpoint": BASE, "model": "demo"}),
            ):
                with self.subTest(kind=kind), self.assertRaises(ValueError):
                    self.add_plugin(kind=kind, config=config)
                    repo.build_repo(self.out, BASE, "Test")
            compile_source.assert_not_called()
        self.assertFalse(self.out.exists())

    def test_shipped_plugin_data_builds_offline(self):
        shutil.copytree(Path(__file__).resolve().parents[1] / "plugins", self.root / "plugins")
        self.build()
        first = self.contents()
        plugins = json.loads(first[Path("index.json")])["plugins"]
        self.assertEqual({row["kind"] for row in plugins}, {"theme", "tts", "translation", "timer"})
        self.assertEqual(len({row["id"] for row in plugins}), len(plugins))
        by_id = {}
        for row in plugins:
            body = first[Path("plugins", row["id"] + ".json")]
            self.assertEqual(row["size"], len(body))
            self.assertLessEqual(len(body), 32 * 1024)
            self.assertEqual(row["sha256"], hashlib.sha256(body).hexdigest())
            by_id[row["id"]] = json.loads(body)["config"]
        prefix = "io.github.ireaderorg.plugins."
        self.assertEqual(by_id[prefix + "ocean-theme"]["dark"]["primary"], "#82B1FF")
        self.assertEqual(by_id[prefix + "gradio-edge-tts"]["parameters"],
                         ["{text}", "{studio.voice}", "{studio.speed}"])
        self.assertEqual(by_id[prefix + "ollama-translate"]["model"], "mistral")
        self.assertEqual(by_id[prefix + "reading-timer"], {
            "focusMinutes": 25, "shortBreakMinutes": 5, "longBreakMinutes": 15, "rounds": 4,
        })
        self.build()
        self.assertEqual(self.contents(), first)

    def test_origins_are_checked_before_a_build(self):
        for invalid in (
            "https://usr@fixture.invalid", "https://fixture.invalid/path",
            "https://fixture.invalid?query", "https://fixture.invalid#frag",
            "https://FiXture.invalid", "https://fixture.invalid:443",
            "https://fixture.invalid:99999", "https://fixture.invalid:0", "http://fixture.invalid",
            "https://fixture.invalid\n", "https://localhost", "https://127.0.0.1",
            "https://[::1]", "https://fixture.invalid\\@other.invalid",
        ):
            with self.subTest(origin=invalid), self.assertRaises(ValueError):
                repo.validate_origin(invalid)
        repo.validate_origin(BASE)
        repo.validate_origin(BASE + ":8443")
        with patch.object(repo, "compile_source") as build:
            for invalid in ([BASE, BASE], [f"https://{i}.invalid" for i in range(33)]):
                meta = (self.src / "source.toml").read_text(encoding="utf-8")
                with patch.object(repo.tomllib, "load", return_value=dict(repo.tomllib.loads(meta), origins=invalid)):
                    with self.assertRaises(ValueError):
                        repo.build_repo(self.out, BASE, "Test")
            build.assert_not_called()

    def test_locked_cargo_uses_root_relative_and_absolute_targets(self):
        for target in ["isolated", str(self.root / "separate"), ""]:
            with self.subTest(target=target), patch.dict(os.environ, {"CARGO_TARGET_DIR": target}):
                with patch.object(repo.subprocess, "run") as run, patch.object(
                    Path, "exists", return_value=True
                ), patch.object(Path, "is_file", return_value=True):
                    result = repo.compile_source(PACKAGE)
                self.assertIn("--locked", run.call_args.args[0])
                self.assertEqual(run.call_args.kwargs["cwd"], self.root)
                expected = self.root / (target or "target") / "wasm32-unknown-unknown"
                self.assertEqual(result, expected / "release" / f"{PACKAGE}.wasm")

    def test_failed_build_preserves_previous_then_retry_replaces(self):
        self.build()
        original = self.contents()
        self.payload.write_bytes(b"new")
        with patch.object(repo, "optimize_wasm", side_effect=RuntimeError("test")):
            with self.assertRaises(RuntimeError):
                self.build()
        self.assertEqual(self.contents(), original)
        self.build()
        self.assertNotEqual(self.contents(), original)
        self.assertEqual(self.entry()["id"], SOURCE_ID)

    def test_release_remaps_local_paths_without_splitting_existing_flags(self):
        private = self.root.parent / "private cache"
        target = self.root.parent / "build files"
        controls = [
            ("CARGO_ENCODED_RUSTFLAGS", "-C\x1flink-arg=a b"),
            ("RUSTFLAGS", "-C opt-level=z"),
            ("CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", "-C debug-assertions=no"),
            ("CARGO_BUILD_RUSTFLAGS", "-C overflow-checks=yes"),
        ]
        for key, value in controls:
            with self.subTest(key=key), patch.dict(os.environ, {
                "CARGO_HOME": str(private), "CARGO_TARGET_DIR": str(target), key: value,
            }), patch.object(repo.subprocess, "run") as run, patch.object(
                Path, "is_file", return_value=True
            ):
                for other, _ in controls:
                    if other != key:
                        os.environ.pop(other, None)
                repo.compile_source(PACKAGE)
                env = run.call_args.kwargs.get("env", {})
                flags = env.get("CARGO_ENCODED_RUSTFLAGS", "").split("\x1f")
                expected = value.split("\x1f" if "\x1f" in value else " ")
                self.assertTrue(flags[:2] == expected)
                for path in (self.root, private, target):
                    self.assertTrue(any(f.startswith(f"--remap-path-prefix={path}=") for f in flags))

    def test_local_path_leak_cannot_replace_the_previous_package(self):
        self.build()
        original = self.contents()
        private = self.root.parent / "private cache"
        target = self.root.parent / "build files"
        with patch.dict(os.environ, {"CARGO_HOME": str(private), "CARGO_TARGET_DIR": str(target)}):
            for root in (self.root, private, repo.target_directory()):
                for raw in {str(root), root.as_posix()}:
                    self.payload.write_bytes(b"prefix\0" + raw.encode() + b"/source.rs")
                    with self.assertRaisesRegex(ValueError, "local build path") as error:
                        self.build(gzip_transfer=True)
                    self.assertFalse(raw in str(error.exception))
                    self.assertEqual(self.contents(), original)
        self.payload.write_bytes(b"clean")
        self.build()
        self.assertNotEqual(self.contents(), original)

    def test_unknown_output_and_extra_files_are_preserved(self):
        self.out.mkdir()
        marker = self.out / "readme.txt"
        marker.write_bytes(b"keep")
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(marker.read_bytes(), b"keep")
        self.out = self.root / "valid"
        self.build()
        (self.out / "wasm" / "notes.wasm").write_bytes(b"unlisted")
        previous = self.contents()
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(self.contents(), previous)

    def test_edited_index_or_wasm_never_qualifies_as_disposable_output(self):
        for name in ["index.json", f"wasm/{SOURCE_ID}.wasm"]:
            self.out = self.root / Path(name).stem
            self.build()
            (self.out / name).write_bytes(b"edited")
            previous = self.contents()
            with self.assertRaises(ValueError):
                self.build()
            self.assertEqual(self.contents(), previous)

    def test_replacement_failure_rolls_back(self):
        self.build()
        previous = self.contents()
        self.payload.write_bytes(b"new")
        rename = Path.rename
        failed = False

        def fail_once(path, destination):
            nonlocal failed
            if destination == self.out and not failed:
                failed = True
                raise OSError("test replacement failure")
            return rename(path, destination)

        with patch.object(Path, "rename", fail_once), self.assertRaises(OSError):
            self.build()
        self.assertTrue(failed)
        self.assertEqual(self.contents(), previous)

    def test_icon_metadata_pins_exact_bytes_and_v1_without_hashes_rebuilds(self):
        self.build()
        entry = self.entry()
        self.assertIsNone(entry["icon_url"])
        self.assertNotIn("icon_sha256", entry)
        self.assertNotIn("icon_size", entry)
        data = png(256, 256)
        (self.src / "icon.png").write_bytes(data)
        self.build()
        entry = self.entry()
        self.assertEqual(entry["icon_url"], f"{BASE}/icons/{SOURCE_ID}.png")
        self.assertEqual(entry["icon_sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual(entry["icon_size"], len(data))
        icon = self.out / "icons" / f"{SOURCE_ID}.png"
        self.assertEqual(icon.read_bytes(), data)
        for name in ("index.json", "index.min.json"):
            index = self.out / name
            old = json.loads(index.read_bytes())
            for key in ("icon_size", "icon_sha256"):
                old["sources"][0].pop(key)
            index.write_text(json.dumps(old), encoding="utf-8")
        self.build()
        self.assertEqual(self.entry(), entry)
        icon.write_bytes(png())
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(icon.read_bytes(), png())

    def test_invalid_or_animated_art_never_replaces_a_good_package(self):
        icon = self.src / "icon.png"
        icon.write_bytes(png(interlace=1))
        self.build()
        original = self.contents()
        bad_crc = png()[:-1] + bytes([png()[-1] ^ 1])
        invalid = [
            b"", b"not png", png()[:-1], bad_crc, png() + b"trailing",
            png(0, 1), png(257, 1), png(1, 257), png(extra=chunk(b"acTL", b"\0" * 8)),
            png(extra=chunk(b"fcTL")), png(extra=chunk(b"fdAT")),
            png(extra=chunk(b"tEXt", b"x" * (128 * 1024))),
            png(pixels=b"\x05" + b"x" * 4), png(pixels=b"x" * 100000),
        ]
        for i, data in enumerate(invalid):
            with self.subTest(case=i):
                icon.write_bytes(data)
                with self.assertRaises(ValueError):
                    self.build()
                self.assertEqual(self.contents(), original)
                icon.write_bytes(png(interlace=1))
                self.build()

    def test_precompressed_transfer_is_opt_in_smaller_and_index_invariant(self):
        body = b"test payload" * 1000
        self.payload.write_bytes(body)
        self.build()
        original = self.contents()
        index = self.entry()
        self.assertEqual(index["wasm_url"], f"{BASE}/wasm/{SOURCE_ID}.wasm")
        self.assertEqual(index["sha256"], hashlib.sha256(body).hexdigest())
        self.assertEqual(index["abi"], 1)
        sidecar = self.out / "wasm" / f"{SOURCE_ID}.wasm.gz"
        self.assertFalse(sidecar.exists())
        self.build(gzip_transfer=True)
        packed = sidecar.read_bytes()
        self.assertLess(len(packed), len(body))
        self.assertEqual(gzip.decompress(packed), body)
        self.assertEqual(packed[4:8], b"\0" * 4)
        self.assertEqual(self.entry(), index)
        self.build(gzip_transfer=True)
        self.assertEqual(sidecar.read_bytes(), packed)
        self.build()
        self.assertEqual(self.contents(), original)
        self.payload.write_bytes(b"x")
        self.build(gzip_transfer=True)
        self.assertFalse(sidecar.exists())

    def test_foreign_compressed_sibling_is_never_discarded(self):
        self.payload.write_bytes(b"x" * 8192)
        self.build(gzip_transfer=True)
        sidecar = self.out / "wasm" / f"{SOURCE_ID}.wasm.gz"
        sidecar.write_bytes(gzip.compress(b"z" * 512000, mtime=0))
        previous = self.contents()
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(self.contents(), previous)

    def test_build_target_must_not_write_under_live_output(self):
        self.build()
        previous = self.contents()
        for target in [self.out, self.out / "child", Path("repo") / "nested"]:
            with self.subTest(target=target), patch.dict(os.environ, {"CARGO_TARGET_DIR": str(target)}):
                with patch.object(repo, "compile_source", return_value=self.payload) as compile_source:
                    with self.assertRaises(ValueError):
                        repo.build_repo(self.out, BASE, "Test")
                    compile_source.assert_not_called()
                self.assertEqual(self.contents(), previous)

    def test_if_restore_is_blocked_the_original_remains_recoverable(self):
        self.build()
        original = self.contents()
        self.payload.write_bytes(b"new")
        rename = Path.rename

        def block_destination(path, destination):
            if destination == self.out:
                raise OSError("test replacement and restore failure")
            return rename(path, destination)

        with patch.object(Path, "rename", block_destination), self.assertRaises(OSError):
            self.build()
        previous, = self.root.glob(".source-build-*/previous")
        self.out = previous
        self.assertEqual(self.contents(), original)

    def test_windows_rename_contention_retries_and_stops_before_rollback(self):
        self.build()
        rename = Path.rename
        self.payload.write_bytes(b"retry")

        def blocked(path, destination):
            nonlocal attempts
            if path.name == "new":
                attempts += 1
                if attempts <= failures:
                    error = PermissionError("test busy folder")
                    error.winerror = 5
                    raise error
            return rename(path, destination)

        attempts, failures = 0, 1
        with patch.object(Path, "rename", blocked):
            self.build()
        self.assertEqual(attempts, 2)
        previous = self.contents()
        self.payload.write_bytes(b"blocked")
        attempts, failures = 0, 100
        with patch.object(Path, "rename", blocked), self.assertRaises(PermissionError):
            self.build()
        self.assertLessEqual(attempts, 4)
        self.assertEqual(self.contents(), previous)

    def test_linked_inputs_and_outputs_are_rejected(self):
        # Simulate the filesystem flag on Windows runners without link privileges.
        original = repo.redirected
        linked = self.src / "icon.png"
        linked.write_bytes(png())
        with patch.object(repo, "redirected", lambda path: path == linked or original(path)):
            with self.assertRaises(ValueError):
                self.build()
        self.assertFalse(self.out.exists())
        self.build()
        previous = self.contents()
        linked = self.out / "wasm"
        with patch.object(repo, "redirected", lambda path: path == linked or original(path)):
            with self.assertRaises(ValueError):
                self.build()
        self.assertEqual(self.contents(), previous)
