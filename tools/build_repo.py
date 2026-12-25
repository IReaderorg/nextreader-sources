#!/usr/bin/env python3
"""Build all Rust WASM sources in `sources/*/*` and publish a NextReader repo directory.

Produces:
  <out-dir>/wasm/<source-id>.wasm
  <out-dir>/wasm/<source-id>.wasm.gz (opt in with --gzip, only when smaller)
  <out-dir>/icons/<source-id>.png   (when icon.png is present)
  <out-dir>/plugins/<plugin-id>.json (when optional plugin data is present)
  <out-dir>/index.json
  <out-dir>/index.min.json

For static servers supporting precompressed assets, serve the .gz sibling
only for clients accepting gzip, on the same .wasm URL with Content-Encoding:
gzip and Vary: Accept-Encoding. Keep the uncompressed fallback and verify the
decoded .wasm bytes against the original index digest.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import ipaddress
import json
import os
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import time
import tomllib
import zlib
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent.parent
SUPPORTED_ABI = 1
DEFAULT_BASE_URL = "https://raw.githubusercontent.com/IReaderorg/nextreader-sources/repo"
DEFAULT_REPO_NAME = "NextReader Official Sources"
SOURCE_ID_RE = re.compile(r"^[A-Za-z0-9._-]{1,120}$")
MAX_INDEX_BYTES = 2 * 1024 * 1024
MAX_WASM_BYTES = 8 * 1024 * 1024
MAX_ICON_BYTES = 128 * 1024
MAX_ICON_SIDE = 256
MAX_PLUGIN_BYTES = 32 * 1024
MAX_PLUGINS = 128
PLUGIN_ID_RE = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9._-]{0,119}")
PLUGIN_FIELDS = {"id", "name", "version", "abi", "kind", "author", "description", "config"}
THEME_FIELDS = {
    "primary", "onPrimary", "primaryContainer", "onPrimaryContainer",
    "secondary", "onSecondary", "secondaryContainer", "onSecondaryContainer",
    "tertiary", "onTertiary", "tertiaryContainer", "onTertiaryContainer",
    "error", "onError", "errorContainer", "onErrorContainer",
    "background", "onBackground", "surface", "onSurface", "surfaceVariant", "onSurfaceVariant",
    "outline", "outlineVariant", "scrim", "inverseSurface", "inverseOnSurface", "inversePrimary",
}


def discover_sources() -> list[Path]:
    sources_dir = ROOT / "sources"
    if not sources_dir.exists():
        return []
    found = sorted(sources_dir.glob("*/*/source.toml"))
    return [p.parent for p in found]


def validate_origin(origin: str) -> None:
    """Reject inconsistent declarations before compiling. DNS stays with the host."""
    invalid = "Expected a canonical public https://host[:port] origin"
    if not isinstance(origin, str) or not origin.isascii() or len(origin) > 267:
        raise ValueError(invalid)
    parsed = urlsplit(origin)
    host = parsed.hostname or ""
    port = parsed.port
    try:
        address = ipaddress.ip_address(host)
    except ValueError:
        if (len(host) > 253 or not host[-1:].isalpha()
                or any(not re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", label)
                       for label in host.split("."))
                or host == "localhost" or host.endswith((".localhost", ".local", ".lan",
                                                         ".home", ".internal", ".home.arpa", ".onion"))):
            raise ValueError(invalid) from None
    else:
        if not address.is_global or address.is_multicast or "%" in host:
            raise ValueError(invalid)
        host = f"[{address}]" if address.version == 6 else str(address)
    suffix = f":{port}" if port is not None else ""
    if port in (0, 443) or origin != f"https://{host}{suffix}":
        raise ValueError(invalid)


def cargo_package_name(source_dir: Path) -> str:
    cargo_toml = source_dir / "Cargo.toml"
    with cargo_toml.open("rb") as f:
        data = tomllib.load(f)
    return data["package"]["name"]


def target_directory() -> Path:
    return ROOT / (os.getenv("CARGO_TARGET_DIR") or "target")


def build_roots() -> list[tuple[Path, str]]:
    home = Path.home()
    cargo = ROOT / (os.getenv("CARGO_HOME") or home / ".cargo")
    roots = {}
    for path, label in (
        (home, "home"), (ROOT, "src"), (cargo, "cargo"), (target_directory(), "target"),
    ):
        for prefix in (path, path.resolve()):
            if prefix.parent != prefix:
                roots[prefix] = label
    # rustc applies the last matching prefix. Prefer the most specific one.
    return sorted(roots.items(), key=lambda item: len(str(item[0])))


def compiler_environment() -> dict[str, str]:
    env = os.environ.copy()
    existing = env.get("CARGO_ENCODED_RUSTFLAGS")
    if existing is None:
        # Preserve Cargo's environment precedence. Use encoded flags so a
        # workspace or dependency cache containing spaces stays one argument.
        keys = ("RUSTFLAGS", "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS")
        flags = next((env[key] for key in keys if key in env), "")
        existing = "\x1f".join(flags.split())
    flags = [existing] if existing else []
    flags.extend(f"--remap-path-prefix={path}={label}" for path, label in build_roots())
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    return env


def compile_source(pkg_name: str, release: bool = True) -> Path:
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--target",
        "wasm32-unknown-unknown",
        "-p",
        pkg_name,
    ]
    if release:
        cmd.append("--release")
    print(f"==> Compiling {pkg_name} ({' '.join(cmd)})")
    subprocess.run(cmd, cwd=ROOT, check=True, env=compiler_environment())
    profile = "release" if release else "debug"
    wasm_name = f"{pkg_name.replace('-', '_')}.wasm"
    built = target_directory() / "wasm32-unknown-unknown" / profile / wasm_name
    if not built.is_file():
        raise FileNotFoundError(f"Expected compiled wasm at {built}")
    return built


WASM_OPT_FLAGS = [
    "-Oz",
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-sign-ext",
    "--enable-multivalue",
    "--enable-mutable-globals",
    "--enable-reference-types",
]

# Fold common instruction sequences exposed by -Oz, simplify the result,
# then assign shorter indices to frequently called functions.
WASM_FINAL_PASSES = ["--code-folding", "--optimize-instructions", "--reorder-functions"]


def optimize_wasm(src: Path, dst: Path) -> None:
    wasm_opt = shutil.which("wasm-opt")
    if wasm_opt:
        print(f"    Optimizing with wasm-opt -Oz -> {dst.name}")
        subprocess.run(
            [wasm_opt, *WASM_OPT_FLAGS, *WASM_FINAL_PASSES, str(src), "-o", str(dst)],
            check=True,
        )
    else:
        shutil.copy2(src, dst)


def precompress(data: bytes) -> bytes:
    output = io.BytesIO()
    with gzip.GzipFile(fileobj=output, filename="", mode="wb", mtime=0, compresslevel=9) as stream:
        stream.write(data)
    return output.getvalue()


def inflate_exact(data: bytes | bytearray, expected: int, *, gzip_file: bool = False) -> bytes:
    decoder = zlib.decompressobj(zlib.MAX_WBITS + (16 if gzip_file else 0))
    try:
        decoded = decoder.decompress(data, expected + 1)
    except zlib.error as exc:
        raise ValueError("Invalid compressed data") from exc
    if len(decoded) != expected or not decoder.eof or decoder.unused_data:
        raise ValueError("Unexpected compressed payload length")
    return decoded


def redirected(path: Path) -> bool:
    try:
        info = path.lstat()
    except FileNotFoundError:
        return False
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


def bounded_file(path: Path, limit: int) -> bytes:
    if redirected(path) or not path.is_file():
        raise ValueError(f"Expected a regular file: {path.name}")
    with path.open("rb") as f:
        data = f.read(limit + 1)
    if not data or len(data) > limit:
        raise ValueError(f"Invalid file size: {path.name}")
    return data


def icon_bytes(path: Path) -> bytes:
    """Check one bounded static PNG without transcoding its packaged bytes."""
    data = bounded_file(path, MAX_ICON_BYTES)
    invalid = "Expected a static PNG up to 256 pixels per side"
    if not data.startswith(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR") or len(data) < 33:
        raise ValueError(invalid)
    w, h, depth, color, compression, filtering, interlace = struct.unpack_from(">IIBBBBB", data, 16)
    depths = {0: (1, 2, 4, 8, 16), 2: (8, 16), 3: (1, 2, 4, 8), 4: (8, 16), 6: (8, 16)}
    if (not 0 < w <= MAX_ICON_SIDE or not 0 < h <= MAX_ICON_SIDE
            or depth not in depths.get(color, ()) or compression or filtering or interlace > 1):
        raise ValueError(invalid)

    encoded = bytearray()
    palette = seen_data = closed = False
    offset = 8
    while offset + 12 <= len(data):
        size, tag = struct.unpack_from(">I4s", data, offset)
        end = offset + 8 + size
        if end + 4 > len(data) or not tag.isalpha():
            raise ValueError(invalid)
        if zlib.crc32(data[offset + 4:end]) != struct.unpack_from(">I", data, end)[0]:
            raise ValueError(invalid)
        if tag == b"IEND":
            if size or end + 4 != len(data) or not encoded:
                raise ValueError(invalid)
            break
        if tag == b"PLTE":
            if (palette or seen_data or color in (0, 4) or size % 3 or not 0 < size <= 768
                    or (color == 3 and size // 3 > 1 << depth)):
                raise ValueError(invalid)
            palette = True
        elif tag == b"IDAT":
            if closed or (color == 3 and not palette):
                raise ValueError(invalid)
            seen_data = True
            encoded.extend(data[offset + 8:end])
        elif offset != 8:
            if tag[0:1].isupper() or tag in (b"acTL", b"fcTL", b"fdAT"):
                raise ValueError(invalid)
            closed = seen_data
        offset = end + 4
    else:
        raise ValueError(invalid)

    # One filter byte per scanline, including each nonempty Adam7 pass.
    passes = ((0, 0, 1, 1),) if not interlace else (
        (0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4),
        (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2),
    )
    bits = depth * {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[color]
    rows = []
    for x, y, dx, dy in passes:
        columns = len(range(x, w, dx))
        if columns:
            rows.extend([1 + (columns * bits + 7) // 8] * len(range(y, h, dy)))
    pixels = inflate_exact(encoded, sum(rows))
    cursor = 0
    for length in rows:
        if pixels[cursor] > 4:
            raise ValueError(invalid)
        cursor += length
    return data


def plugin_fields(pairs):
    item = dict(pairs)
    if len(item) != len(pairs):
        raise ValueError("Duplicate plugin field")
    return item


def plugin_config(kind: str, config: dict) -> None:
    """Check packaging shape. Runtime validation and permission decisions stay in the app."""
    invalid = "Invalid plugin configuration"
    if not isinstance(config, dict):
        raise ValueError(invalid)
    if kind == "theme":
        if set(config) != {"light", "dark"}:
            raise ValueError(invalid)
        for scheme in config.values():
            if (not isinstance(scheme, dict) or set(scheme) != THEME_FIELDS
                    or any(not isinstance(value, str) or not re.fullmatch(r"#[a-fA-F0-9]{6}", value)
                           for value in scheme.values())):
                raise ValueError(invalid)
    elif kind == "timer":
        limits = {
            "focusMinutes": (5, 60), "shortBreakMinutes": (1, 15),
            "longBreakMinutes": (5, 30), "rounds": (1, 12),
        }
        if config.keys() != limits.keys() or any(
            type(config[key]) is not int or not low <= config[key] <= high
            for key, (low, high) in limits.items()
        ) or config["longBreakMinutes"] < config["shortBreakMinutes"]:
            raise ValueError(invalid)
    elif kind == "tts":
        if set(config) != {"address", "apiName", "parameters", "speaker", "language", "outputIndex"}:
            raise ValueError(invalid)
        validate_origin(config["address"])
        params = config["parameters"]
        if (not all(isinstance(config[k], str) for k in ("apiName", "speaker", "language"))
                or not re.fullmatch(r"[a-zA-Z0-9_-]{1,128}", config["apiName"])
                or type(config["outputIndex"]) is not int or not 0 <= config["outputIndex"] < 32
                or not isinstance(params, list) or len(params) > 32 or params.count("{text}") != 1
                or any(isinstance(v, (list, dict)) for v in params)):
            raise ValueError(invalid)
    elif kind == "translation":
        if (set(config) != {"provider", "endpoint", "model"}
                or not all(isinstance(v, str) for v in config.values())
                or config["provider"] not in {"openAi", "deepSeek", "libreTranslate", "huggingFace", "ollama"}):
            raise ValueError(invalid)
        if config["provider"] != "ollama" or config["endpoint"] != "http://127.0.0.1:11434":
            validate_origin(config["endpoint"])
    else:
        raise ValueError("Unsupported plugin kind")


def package_plugins(folder: Path, base_url: str, *, destination: Path | None = None) -> list[dict]:
    """Build compact data packages, or reconstruct the index for a previous output."""
    if redirected(folder) or not folder.is_dir():
        raise ValueError("Expected a plugin directory")
    entries, seen = [], set()
    for path in sorted(folder.iterdir(), key=lambda p: p.name):
        if destination is not None and path.name == "NOTICE.md":
            continue
        if (len(entries) == MAX_PLUGINS or not PLUGIN_ID_RE.fullmatch(path.stem)
                or path.suffix != ".json" or path.stem.lower() in seen):
            raise ValueError("Invalid or duplicate plugin filename, or too many plugins")
        seen.add(path.stem.lower())
        raw = bounded_file(path, MAX_PLUGIN_BYTES)
        item = json.loads(raw.decode("utf-8"), object_pairs_hook=plugin_fields)
        if (not isinstance(item, dict) or set(item) != PLUGIN_FIELDS or item["id"] != path.stem
                or type(item["abi"]) is not int or item["abi"] != 1
                or type(item["version"]) is not int or not 1 <= item["version"] <= 0x7FFFFFFF):
            raise ValueError(f"Invalid plugin metadata in {path.name}")
        for key, limit in (("name", 96), ("author", 96), ("description", 512)):
            value = item[key]
            if (not isinstance(value, str) or not value.strip() or value != value.strip()
                    or not value.isprintable() or len(value.encode()) > limit):
                raise ValueError(f"Invalid plugin {key} in {path.name}")
        plugin_config(item["kind"], item["config"])
        body = json.dumps(item, ensure_ascii=False, allow_nan=False, separators=(",", ":")).encode()
        if len(body) > MAX_PLUGIN_BYTES:
            raise ValueError("Plugin package too large")
        if destination is not None:
            destination.mkdir(exist_ok=True)
            (destination / path.name).write_bytes(body)
        elif body != raw:
            raise ValueError("Edited plugin output")
        del item["config"]
        entries.append({
            **item,
            "package_url": f"{base_url}/plugins/{path.name}",
            "sha256": hashlib.sha256(body).hexdigest(),
            "size": len(body),
        })
    return entries


def check_output(path: Path) -> bool:
    """Only replace an empty directory or a complete, unedited package."""
    refused = "Choose a fresh output directory or an intact generated repository"
    if any(redirected(p) for p in (path, *path.parents)) or path.is_mount():
        raise ValueError(refused)
    if path == ROOT or path in ROOT.parents or Path.cwd().is_relative_to(path):
        raise ValueError(refused)
    if path.is_relative_to(ROOT) and path.relative_to(ROOT).parts[0] in {
        ".git", ".github", "sdk", "sources", "templates", "tools", "plugins",
    }:
        raise ValueError(refused)
    if not path.exists():
        return False
    if not path.is_dir():
        raise ValueError(refused)
    names = {p.name for p in path.iterdir()}
    if not names:
        return True
    if names - {"plugins"} != {"index.json", "index.min.json", "wasm", "icons"}:
        raise ValueError(refused)
    if any(redirected(path / d) or not (path / d).is_dir() for d in ("wasm", "icons")):
        raise ValueError(refused)
    index = json.loads(bounded_file(path / "index.json", MAX_INDEX_BYTES))
    compact = json.loads(bounded_file(path / "index.min.json", MAX_INDEX_BYTES))
    if index != compact or not isinstance(index, dict) or index.get("repo_version") != 1:
        raise ValueError(refused)
    entries = index.get("sources")
    if not isinstance(entries, list) or not entries:
        raise ValueError(refused)
    modules, icons = set(), set()
    for entry in entries:
        sid = entry.get("id") if isinstance(entry, dict) else None
        if not isinstance(sid, str) or not SOURCE_ID_RE.fullmatch(sid):
            raise ValueError(refused)
        name = f"{sid}.wasm"
        data = bounded_file(path / "wasm" / name, MAX_WASM_BYTES)
        if name in modules or hashlib.sha256(data).hexdigest() != entry.get("sha256"):
            raise ValueError(refused)
        modules.add(name)
        sidecar = path / "wasm" / f"{name}.gz"
        if os.path.lexists(sidecar):
            packed = bounded_file(sidecar, len(data) - 1)
            if inflate_exact(packed, len(data), gzip_file=True) != data:
                raise ValueError(refused)
            modules.add(sidecar.name)
        if entry.get("icon_url"):
            filename = f"{sid}.png"
            icon = icon_bytes(path / "icons" / filename)
            if "icon_size" in entry or "icon_sha256" in entry:
                if (entry.get("icon_size") != len(icon)
                        or entry.get("icon_sha256") != hashlib.sha256(icon).hexdigest()):
                    raise ValueError(refused)
            icons.add(filename)
        elif "icon_size" in entry or "icon_sha256" in entry:
            raise ValueError(refused)
    if "plugins" in index or "plugins" in names:
        url = entries[0].get("wasm_url")
        if not isinstance(url, str) or "/wasm/" not in url or not index.get("plugins"):
            raise ValueError(refused)
        if package_plugins(path / "plugins", url.rsplit("/wasm/", 1)[0]) != index["plugins"]:
            raise ValueError(refused)
    for folder, expected in (("wasm", modules), ("icons", icons)):
        if {p.name for p in (path / folder).iterdir()} != expected:
            raise ValueError(refused)
    return True


def rename_package(source: Path, destination: Path) -> None:
    # Windows readers can briefly hold a new directory open after validation.
    for attempt in range(4):
        if os.path.lexists(destination):
            raise FileExistsError("Output changed while packaging")
        try:
            source.rename(destination)
            return
        except PermissionError as exc:
            if attempt == 3 or getattr(exc, "winerror", None) not in (5, 32, 33):
                raise
            time.sleep(0.025 * (2**attempt))


def build_repo(out_dir: Path, base_url: str, repo_name: str, *, gzip_transfer: bool = False) -> None:
    out_dir = Path(os.path.abspath(out_dir))
    check_output(out_dir)
    if target_directory().resolve().is_relative_to(out_dir):
        raise ValueError("Cargo target directory must be outside the package output")
    out_dir.parent.mkdir(parents=True, exist_ok=True)
    # Keep both renames on one volume. Leave the backup intact if even
    # restoration fails, rather than deleting it with an automatic cleanup.
    scratch = Path(tempfile.mkdtemp(prefix=".source-build-", dir=out_dir.parent))
    staged, previous = scratch / "new", scratch / "previous"
    try:
        count = write_package(staged, base_url, repo_name, gzip_transfer=gzip_transfer)
        check_output(staged)
        if check_output(out_dir):
            rename_package(out_dir, previous)
        try:
            rename_package(staged, out_dir)
        except BaseException:
            if previous.exists() and not os.path.lexists(out_dir):
                rename_package(previous, out_dir)
            raise
        if previous.exists():
            check_output(previous)
            shutil.rmtree(previous)
    finally:
        if not os.path.lexists(previous):
            shutil.rmtree(scratch)
    print(f"\nBuilt {count} source(s) into {out_dir}")


def write_package(out_dir: Path, base_url: str, repo_name: str, *, gzip_transfer: bool) -> int:
    base_url = base_url.rstrip("/")
    source_dirs = discover_sources()
    if not source_dirs:
        raise RuntimeError("No sources found under sources/*/*/source.toml")

    wasm_out_dir = out_dir / "wasm"
    icons_out_dir = out_dir / "icons"
    wasm_out_dir.mkdir(parents=True, exist_ok=True)
    icons_out_dir.mkdir(parents=True, exist_ok=True)

    plugins = ROOT / "plugins"
    plugin_entries = (
        package_plugins(plugins, base_url, destination=out_dir / "plugins")
        if os.path.lexists(plugins) else []
    )

    seen_ids: set[str] = set()
    entries: list[dict] = []

    for src_dir in source_dirs:
        with (src_dir / "source.toml").open("rb") as f:
            meta = tomllib.load(f)

        source_id = meta["id"]
        if not SOURCE_ID_RE.fullmatch(source_id):
            raise ValueError(f"Invalid source id {source_id!r} in {src_dir}")
        if source_id in seen_ids:
            raise ValueError(f"Duplicate source id {source_id!r}")
        seen_ids.add(source_id)

        abi = int(meta.get("abi", SUPPORTED_ABI))
        if abi != SUPPORTED_ABI:
            raise ValueError(f"{source_id}: unsupported ABI {abi} (expected {SUPPORTED_ABI})")

        origins = meta["origins"]
        cover_origins = meta.get("cover_origins", [])
        if not origins:
            raise ValueError(f"{source_id}: at least one origin is required")
        for group in (origins, cover_origins):
            if not isinstance(group, list) or len(group) > 32:
                raise ValueError(f"{source_id}: expected at most 32 origins per list")
            for origin in group:
                validate_origin(origin)
            if len(set(group)) != len(group):
                raise ValueError(f"{source_id}: duplicate origin")

        pkg = cargo_package_name(src_dir)
        compiled = compile_source(pkg, release=True)

        wasm_filename = f"{source_id}.wasm"
        dest_wasm = wasm_out_dir / wasm_filename
        optimize_wasm(compiled, dest_wasm)
        data = bounded_file(dest_wasm, MAX_WASM_BYTES)
        # Panic locations can retain workstation paths even in stripped WASM.
        if any(
            prefix.encode() in data for path, _ in build_roots()
            for prefix in (str(path), path.as_posix())
        ):
            raise ValueError("Compiled WASM contains a local build path")
        digest = hashlib.sha256(data).hexdigest()
        size = len(data)
        if gzip_transfer:
            packed = precompress(data)
            if len(packed) < size:
                (wasm_out_dir / f"{wasm_filename}.gz").write_bytes(packed)

        icon_url = None
        icon_metadata = {}
        icon_src = src_dir / "icon.png"
        if os.path.lexists(icon_src):
            icon_filename = f"{source_id}.png"
            icon = icon_bytes(icon_src)
            (icons_out_dir / icon_filename).write_bytes(icon)
            icon_metadata = {"icon_sha256": hashlib.sha256(icon).hexdigest(), "icon_size": len(icon)}
            icon_url = f"{base_url}/icons/{icon_filename}"

        entry = {
            "id": source_id,
            "name": meta["name"],
            "lang": meta["lang"],
            "version": int(meta["version"]),
            "abi": abi,
            "nsfw": bool(meta.get("nsfw", False)),
            "origins": origins,
            "cover_origins": cover_origins,
            "wasm_url": f"{base_url}/wasm/{wasm_filename}",
            "sha256": digest,
            "icon_url": icon_url,
            **icon_metadata,
            "description": meta.get("description", ""),
        }
        entries.append(entry)
        print(f"    Packaged {source_id} v{entry['version']} ({size:,} bytes, sha256={digest[:12]}...)")

    index = {
        "repo_version": 1,
        "name": repo_name,
        "sources": entries,
    }
    if plugin_entries:
        index["plugins"] = plugin_entries

    (out_dir / "index.json").write_text(
        json.dumps(index, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    (out_dir / "index.min.json").write_text(
        json.dumps(index, separators=(",", ":"), ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    return len(entries)


def main() -> int:
    parser = argparse.ArgumentParser(description="Package NextReader Rust WASM sources and optional plugins.")
    parser.add_argument("--out-dir", type=Path, default=ROOT / "repo")
    parser.add_argument("--base-url", default=DEFAULT_BASE_URL)
    parser.add_argument("--repo-name", default=DEFAULT_REPO_NAME)
    parser.add_argument(
        "--gzip", action="store_true",
        help="Also write smaller .wasm.gz siblings for servers negotiating Content-Encoding gzip",
    )
    args = parser.parse_args()
    build_repo(args.out_dir, args.base_url, args.repo_name, gzip_transfer=args.gzip)
    return 0


if __name__ == "__main__":
    sys.exit(main())
