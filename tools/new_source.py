#!/usr/bin/env python3
"""Scaffold a new Rust WASM source under sources/<lang>/<slug>/."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    parser = argparse.ArgumentParser(description="Create a new NextReader Rust WASM source.")
    parser.add_argument("lang", help="ISO language code (e.g. en, fr, jp, zh)")
    parser.add_argument("slug", help="Lowercase slug (e.g. mysite)")
    parser.add_argument("name", help="Display name (e.g. 'My Site')")
    parser.add_argument("origin", help="Canonical HTTPS origin (e.g. https://mysite.example)")
    parser.add_argument("--nsfw", action="store_true", help="Mark as 18+ source")
    args = parser.parse_args()

    slug = args.slug.lower()
    lang = args.lang.lower()
    if not re.match(r"^[a-z][a-z0-9_]{1,40}$", slug):
        raise SystemExit("slug must match ^[a-z][a-z0-9_]{1,40}$")
    if not args.origin.startswith("https://") or args.origin.endswith("/"):
        raise SystemExit("origin must be canonical https://host[:port] without trailing slash")

    source_dir = ROOT / "sources" / lang / slug
    if source_dir.exists():
        raise SystemExit(f"Source already exists: {source_dir}")

    source_id = f"org.nextreader.{lang}.{slug}"
    pkg_name = f"source_{lang}_{slug}"
    struct_name = "".join(p.capitalize() for p in slug.split("_"))

    (source_dir / "src").mkdir(parents=True)

    (source_dir / "source.toml").write_text(
        f'id = "{source_id}"\n'
        f'name = "{args.name}"\n'
        f'lang = "{lang}"\n'
        f"version = 1\n"
        f"abi = 1\n"
        f'nsfw = {"true" if args.nsfw else "false"}\n'
        f'origins = ["{args.origin}"]\n'
        f"cover_origins = []\n"
        f'description = "Reads novels from {args.name}."\n',
        encoding="utf-8",
    )

    (source_dir / "Cargo.toml").write_text(
        f"[package]\n"
        f'name = "{pkg_name}"\n'
        f'version = "1.0.0"\n'
        f"edition.workspace = true\n"
        f"license.workspace = true\n"
        f"publish = false\n\n"
        f"[lib]\n"
        f'crate-type = ["cdylib"]\n\n'
        f"[dependencies]\n"
        f"nextreader_source_sdk.workspace = true\n"
        f'nextreader_template_simple_html = {{ path = "../../../templates/simple_html" }}\n\n'
        f"[lints]\n"
        f"workspace = true\n",
        encoding="utf-8",
    )

    (source_dir / "src" / "lib.rs").write_text(
        f"""use nextreader_source_sdk::protocol::{{
    BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterValue, SourceManifest,
}};
use nextreader_source_sdk::{{Source, export_source}};
use nextreader_template_simple_html::HtmlSiteTemplate;

const ORIGIN: &str = "{args.origin}";

const SITE: HtmlSiteTemplate<'static> = HtmlSiteTemplate {{
    base_url: ORIGIN,
    popular_path: "/popular?page={{page}}",
    latest_path: "/latest?page={{page}}",
    search_path: "/search?q={{query}}&page={{page}}",
    item_selector: "article.novel",
    title_selector: "h2",
    link_selector: "a",
    author_selector: Some(".author"),
    cover_selector: Some("img"),
    next_page_selector: Some("a.next"),
    detail_title_selector: "h1",
    detail_author_selector: Some(".author"),
    detail_summary_selector: Some(".summary"),
    detail_cover_selector: Some("img.cover"),
    chapter_selector: "ul.chapters li a",
    chapter_next_selector: None,
    reverse_chapters: false,
    paragraph_selector: ".chapter-content p",
}};

#[derive(Default)]
pub struct {struct_name};

impl Source for {struct_name} {{
    fn manifest(&self) -> SourceManifest {{
        SourceManifest {{
            id: "{source_id}".into(),
            name: "{args.name}".into(),
            lang: "{lang}".into(),
            version: 1,
            nsfw: {"true" if args.nsfw else "false"},
            base_urls: vec![ORIGIN.into()],
            supports_latest: true,
            description: "Reads novels from {args.name}.".into(),
        }}
    }}

    fn get_book_list(
        &self,
        listing_id: &str,
        page: u32,
        _filters: &[FilterValue],
    ) -> Result<BookPage, String> {{
        SITE.list(listing_id, page)
    }}

    fn search(
        &self,
        query: &str,
        page: u32,
        _filters: &[FilterValue],
    ) -> Result<BookPage, String> {{
        SITE.search(query, page)
    }}

    fn get_book_details(&self, book_key: &str) -> Result<BookDetails, String> {{
        SITE.details(book_key)
    }}

    fn get_chapters(&self, book_key: &str, _page: Option<u32>) -> Result<ChapterPage, String> {{
        SITE.chapters(book_key)
    }}

    fn get_chapter_content(&self, chapter_key: &str) -> Result<Vec<ChapterPageContent>, String> {{
        SITE.content(chapter_key)
    }}
}}

export_source!({struct_name});
""",
        encoding="utf-8",
    )

    print(f"Created new source scaffold at {source_dir}")
    print("Next steps:")
    print(f"  1. Edit {source_dir / 'src' / 'lib.rs'} selectors/logic")
    print("  2. Run: python tools/build_repo.py")
    return 0


if __name__ == "__main__":
    sys.exit(main())
