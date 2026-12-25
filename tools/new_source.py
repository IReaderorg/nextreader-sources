#!/usr/bin/env python3
"""Legacy Python entry point for the same unregistered ABI 1 templates."""
from __future__ import annotations

import argparse
import json
import re
import sys
import unicodedata

from build_repo import ROOT, bounded_file, redirected, validate_origin


def main() -> int:
    parser = argparse.ArgumentParser(description="Scaffold a NextReader source without publishing it.")
    parser.add_argument("lang")
    parser.add_argument("slug")
    parser.add_argument("name")
    parser.add_argument("origin")
    parser.add_argument("--nsfw", action="store_true")
    parser.add_argument("--template", choices=("simple_html", "direct"), default="simple_html")
    args = parser.parse_args()
    lang, slug, name = args.lang.lower(), args.slug.lower(), args.name
    reserved = re.compile(r"(?:con|aux|nul|prn|com[0-9]|lpt[0-9])")
    if (not re.fullmatch(r"[a-z]{2,3}", lang) or reserved.fullmatch(lang)
            or not re.fullmatch(r"[a-z][a-z0-9_]{1,40}", slug) or reserved.fullmatch(slug)):
        parser.error("Use a language code and a lowercase source slug starting with a letter.")
    if (not name or name.strip() != name or len(name.encode()) > 120
            or any(unicodedata.category(c) in {"Cc", "Zp", "Zl"}
                   or c in "\u061c\u200e\u200f\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069"
                   for c in name)):
        parser.error("Use a display name up to 120 bytes without control characters.")
    try:
        validate_origin(args.origin)
    except ValueError as error:
        parser.error(str(error))

    source = ROOT / "sources" / lang / slug
    templates = ROOT / "tools" / "templates"
    if any(redirected(p) for p in (source, source.parent, source.parent.parent,
                                    templates, templates.parent)):
        parser.error("Choose source and template directories in this checkout.")
    metadata = {
        "id": f"org.nextreader.{lang}.{slug}", "name": name, "lang": lang, "version": 1,
        "abi": 1, "nsfw": args.nsfw, "origins": [args.origin], "cover_origins": [],
        "description": "",
    }
    manifest = "".join(f"{key} = {json.dumps(value, ensure_ascii=False)}\n"
                       for key, value in metadata.items())
    template = bounded_file(templates / f"{args.template}.rs.in", 128 * 1024).decode("utf-8")
    fields = {**metadata, "origin": args.origin}
    code = re.sub(r"@(ID|NAME|LANG|NSFW|ORIGIN)@",
                  lambda m: json.dumps(fields[m[1].lower()], ensure_ascii=False), template)
    package = f"source_{lang}_{slug}"
    cargo = (
        f'[package]\nname = "{package}"\nversion = "1.0.0"\n'
        'edition.workspace = true\nlicense.workspace = true\npublish = false\n\n'
        '[lib]\ncrate-type = ["cdylib"]\n\n[dependencies]\nnextreader_source_sdk.workspace = true\n'
    )
    if args.template == "simple_html":
        cargo += 'nextreader_template_simple_html = { path = "../../../templates/simple_html" }\n'
    cargo += "\n[lints]\nworkspace = true\n"
    try:
        source.mkdir(parents=True, exist_ok=False)
    except FileExistsError:
        parser.error("Source already exists. Choose a different ID.")
    (source / "src").mkdir()
    for path, data in (("source.toml", manifest), ("src/lib.rs", code), ("Cargo.toml", cargo)):
        with (source / path).open("x", encoding="utf-8", newline="\n") as f:
            f.write(data)
    print(f"Created {metadata['id']} in sources/{lang}/{slug}. Customize the routes and selectors.")
    print("Record the new local workspace member with cargo metadata --offline --format-version 1")
    return 0


if __name__ == "__main__":
    sys.exit(main())
