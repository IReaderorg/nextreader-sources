#!/usr/bin/env python3
"""Build all Rust WASM sources in `sources/*/*` and publish a NextReader repo directory.

Produces:
  <out-dir>/wasm/<source-id>.wasm
  <out-dir>/icons/<source-id>.png   (when icon.png is present)
  <out-dir>/index.json
  <out-dir>/index.min.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SUPPORTED_ABI = 1
DEFAULT_BASE_URL = "https://raw.githubusercontent.com/IReaderorg/nextreader-sources/repo"
DEFAULT_REPO_NAME = "NextReader Official Sources"
SOURCE_ID_RE = re.compile(r"^[A-Za-z0-9._-]{1,120}$")


def discover_sources() -> list[Path]:
    sources_dir = ROOT / "sources"
    if not sources_dir.exists():
        return []
    found = sorted(sources_dir.glob("*/*/source.toml"))
    return [p.parent for p in found]


def validate_origin(origin: str) -> None:
    if not origin.startswith("https://") or origin.endswith("/") or " " in origin:
        raise ValueError(f"origin must be canonical https://host[:port]: {origin!r}")


def cargo_package_name(source_dir: Path) -> str:
    cargo_toml = source_dir / "Cargo.toml"
    with cargo_toml.open("rb") as f:
        data = tomllib.load(f)
    return data["package"]["name"]


def compile_source(pkg_name: str, release: bool = True) -> Path:
    cmd = [
        "cargo",
        "build",
        "--target",
        "wasm32-unknown-unknown",
        "-p",
        pkg_name,
    ]
    if release:
        cmd.append("--release")
    print(f"==> Compiling {pkg_name} ({' '.join(cmd)})")
    subprocess.run(cmd, cwd=ROOT, check=True)
    profile = "release" if release else "debug"
    wasm_name = f"{pkg_name.replace('-', '_')}.wasm"
    built = ROOT / "target" / "wasm32-unknown-unknown" / profile / wasm_name
    if not built.exists():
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


def optimize_wasm(src: Path, dst: Path) -> None:
    wasm_opt = shutil.which("wasm-opt")
    if wasm_opt:
        print(f"    Optimizing with wasm-opt -Oz -> {dst.name}")
        subprocess.run([wasm_opt, *WASM_OPT_FLAGS, str(src), "-o", str(dst)], check=True)
    else:
        shutil.copy2(src, dst)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def build_repo(out_dir: Path, base_url: str, repo_name: str) -> None:
    base_url = base_url.rstrip("/")
    source_dirs = discover_sources()
    if not source_dirs:
        raise RuntimeError("No sources found under sources/*/*/source.toml")

    wasm_out_dir = out_dir / "wasm"
    icons_out_dir = out_dir / "icons"
    if out_dir.exists():
        shutil.rmtree(out_dir)
    wasm_out_dir.mkdir(parents=True, exist_ok=True)
    icons_out_dir.mkdir(parents=True, exist_ok=True)

    seen_ids: set[str] = set()
    entries: list[dict] = []

    for src_dir in source_dirs:
        with (src_dir / "source.toml").open("rb") as f:
            meta = tomllib.load(f)

        source_id = meta["id"]
        if not SOURCE_ID_RE.match(source_id):
            raise ValueError(f"Invalid source id {source_id!r} in {src_dir}")
        if source_id in seen_ids:
            raise ValueError(f"Duplicate source id {source_id!r}")
        seen_ids.add(source_id)

        abi = int(meta.get("abi", SUPPORTED_ABI))
        if abi != SUPPORTED_ABI:
            raise ValueError(f"{source_id}: unsupported ABI {abi} (expected {SUPPORTED_ABI})")

        origins = list(meta["origins"])
        if not origins:
            raise ValueError(f"{source_id}: at least one origin is required")
        for o in origins:
            validate_origin(o)

        cover_origins = list(meta.get("cover_origins", []))
        for o in cover_origins:
            validate_origin(o)

        pkg = cargo_package_name(src_dir)
        compiled = compile_source(pkg, release=True)

        wasm_filename = f"{source_id}.wasm"
        dest_wasm = wasm_out_dir / wasm_filename
        optimize_wasm(compiled, dest_wasm)
        digest = sha256_file(dest_wasm)
        size = dest_wasm.stat().st_size

        icon_url = None
        icon_src = src_dir / "icon.png"
        if icon_src.exists():
            icon_filename = f"{source_id}.png"
            shutil.copy2(icon_src, icons_out_dir / icon_filename)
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
            "description": meta.get("description", ""),
        }
        entries.append(entry)
        print(f"    Packaged {source_id} v{entry['version']} ({size:,} bytes, sha256={digest[:12]}...)")

    index = {
        "repo_version": 1,
        "name": repo_name,
        "sources": entries,
    }

    (out_dir / "index.json").write_text(
        json.dumps(index, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    (out_dir / "index.min.json").write_text(
        json.dumps(index, separators=(",", ":"), ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    print(f"\nBuilt {len(entries)} source(s) into {out_dir}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Build NextReader Rust WASM source repository.")
    parser.add_argument("--out-dir", type=Path, default=ROOT / "repo")
    parser.add_argument("--base-url", default=DEFAULT_BASE_URL)
    parser.add_argument("--repo-name", default=DEFAULT_REPO_NAME)
    args = parser.parse_args()
    build_repo(args.out_dir, args.base_url, args.repo_name)
    return 0


if __name__ == "__main__":
    sys.exit(main())
