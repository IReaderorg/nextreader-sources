use nextreader_source_sdk::export_source;
use nextreader_source_sdk::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterDef,
    FilterValue, Listing, SourceManifest,
};
use nextreader_template_simple_html::factory::{Definition, Factory, Site, page_window};

const ORIGIN: &str = "https://testsource.nextreader.dev";

struct DummyBook {
    slug: &'static str,
    title: &'static str,
    author: &'static str,
    summary: &'static str,
    status: &'static str,
    genres: &'static [&'static str],
    chapters: &'static [(&'static str, &'static [&'static str])],
}

const CATALOG: &[DummyBook] = &[
    DummyBook {
        slug: "lanterns-of-the-salt-sea",
        title: "Lanterns of the Salt Sea",
        author: "Elena Vance",
        summary: "A lighthouse cartographer maps a vanishing archipelago whose tides carry fragments of forgotten chronicles.",
        status: "Ongoing",
        genres: &["Fantasy", "Adventure", "Mystery"],
        chapters: &[
            (
                "Chapter 1: The Glass Compass",
                &[
                    "At low tide the harbor stones smelled of kelp and cold iron. Mara lifted the brass shutter of the lantern room and watched the outer reef emerge like the spine of a sleeping leviathan.",
                    "On the chart table behind her lay three notebooks bound in waxed sailcloth. Every entry ended on the same latitude, where the sea had no bottom and the compass needle pointed straight down.",
                    "When the ferry bell rang from the lower quay, she folded the newest map into her coat and stepped out into the salt wind.",
                ],
            ),
            (
                "Chapter 2: Harbor of Quiet Bells",
                &[
                    "The quay was empty except for an old skiff painted the dull blue of winter rain. Its oarsman did not ask where Mara was bound; he only tapped the brass barometer strapped to his wrist.",
                    "\"Pressure dropped four points since dawn,\" he said. \"If you want the inner channel before fog closes the mouth, climb aboard.\"",
                    "As they pulled clear of the breakwater, the town's lamps shrank into amber sparks along the cliff.",
                ],
            ),
            (
                "Chapter 3: The Sunken Archive",
                &[
                    "Beneath the basalt arch, seawater pooled across marble steps carved centuries before the harbor wall existed.",
                    "Mara held her oil lamp close to the lintel. The incised letters were dry above the tide line, telling of seven beacon towers built to keep the horizon anchored.",
                ],
            ),
            (
                "Chapter 4: Salt and Starlight",
                &[
                    "Night arrived without clouds. Every crest of the swell reflected a pinpoint of silver, making it impossible to tell where water ended and sky began.",
                    "She copied the final coordinates onto the margin of her cuff before the incoming tide reclaimed the lower stairs.",
                ],
            ),
            (
                "Chapter 5: The Seventh Beacon",
                &[
                    "Far beyond the reef, a pale green light blinked twice and held steady.",
                    "Mara smiled, steadied the tiller, and turned the prow toward an island that appeared on no living captain's chart.",
                ],
            ),
        ],
    },
    DummyBook {
        slug: "clockwork-orchard",
        title: "The Clockwork Orchard",
        author: "Kenji Sato",
        summary: "In a mountain valley powered by waterwheels, an apprentice horologist discovers trees that bloom in mechanical seasons.",
        status: "Completed",
        genres: &["Sci-Fi", "Slice of Life"],
        chapters: &[
            (
                "Chapter 1: Brass Blossoms",
                &[
                    "Every spring the valley's gears were oiled with cedar resin, and the orchard woke with a soft chorus of escapements.",
                    "Ren checked the tension on the third terrace, listening for the crisp tick that meant the peach boughs would open by noon.",
                ],
            ),
            (
                "Chapter 2: The Quiet Pendulum",
                &[
                    "High above the reservoir stood the master clockhouse, silent since the winter avalanche.",
                    "Inside, dust hung in shafts of amber sunlight, and a single unfinished blueprint lay pinned beneath a river stone.",
                ],
            ),
            (
                "Chapter 3: Harvest of Gears",
                &[
                    "By autumn the fruit fell right on the chime of six, rolling down wooden troughs into baskets lined with straw.",
                    "The valley had kept time for two hundred years, and now it was Ren's turn to wind the mainspring.",
                ],
            ),
        ],
    },
    DummyBook {
        slug: "chronicles-of-ash-and-ink",
        title: "Chronicles of Ash and Ink",
        author: "Nadia Al-Mansoor",
        summary: "A royal archivist uncovers a ledger written in disappearing ink that rewrites the history of a desert empire.",
        status: "Ongoing",
        genres: &["Historical", "Fantasy", "Mystery"],
        chapters: &[
            (
                "Chapter 1: The Seventh Vault",
                &[
                    "No candle was permitted past the cedar doors of the Seventh Vault. Readers carried mirrors instead, bouncing noon sunlight down long whitewashed corridors.",
                    "Tariq angled his copper reflector over the iron desk and froze: the blank parchment he had cataloged yesterday was now filled with tight indigo script.",
                ],
            ),
            (
                "Chapter 2: Ink of the Oasis",
                &[
                    "Only three scribes in the capital knew how to grind desert lapis with gum arabic so that words surfaced only in dry air.",
                    "Tariq sealed the folio in linen and hurried toward the spice quarter before the evening winds could erase a single line.",
                ],
            ),
        ],
    },
    DummyBook {
        slug: "orbit-station-nine",
        title: "Orbit Station Nine",
        author: "Soren Lindqvist",
        summary: "An orbital botanist tends the last heirloom seed vault circling a quiet red dwarf while waiting for a delayed relief ship.",
        status: "Completed",
        genres: &["Sci-Fi", "Drama"],
        chapters: &[
            (
                "Chapter 1: Greenhouse in Vacuum",
                &[
                    "Outside the triple-glazed dome, the red star hung like a coal on black velvet. Inside, rosemary and ryegrass rustled gently in the recirculation breeze.",
                    "Lin logged the humidity reading, tapped the cracked glass of the telemetry console, and checked the long-range beacon one more time.",
                ],
            ),
            (
                "Chapter 2: Signal From Perigee",
                &[
                    "Three hours before orbital sunrise, the receiver printed a single clean line of telemetry: relief shuttle approaching on schedule.",
                    "Lin clipped a sprig of mint for the crew and turned up the dome lights to full morning spectrum.",
                ],
            ),
        ],
    },
];

fn book_url(slug: &str) -> String {
    format!("{ORIGIN}/book/{slug}")
}

fn chapter_url(slug: &str, index: usize) -> String {
    format!("{ORIGIN}/chapter/{slug}/{index}")
}

fn to_book_item(book: &DummyBook) -> BookItem {
    BookItem {
        key: book_url(book.slug),
        title: book.title.into(),
        author: Some(book.author.into()),
        cover_url: None,
    }
}

fn find_book(book_key: &str) -> Option<&'static DummyBook> {
    let slug = book_key
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(book_key);
    CATALOG.iter().find(|b| b.slug == slug)
}

#[derive(Default)]
pub struct TestSource;

impl Site for TestSource {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.testsource".into(),
            name: "Test Source".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true,
            description: "Offline-friendly dummy Rust WASM source for testing NextReader.".into(),
        })
    }

    fn listings(&self) -> Vec<Listing> {
        vec![Listing::popular(), Listing::latest()]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "genre".into(),
            label: "Genre".into(),
            options: vec![
                "All".into(),
                "Fantasy".into(),
                "Sci-Fi".into(),
                "Mystery".into(),
                "Historical".into(),
            ],
        }]
    }

    fn list(
        &self,
        listing_id: &str,
        page: u32,
        filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        let genre_filter = filters
            .iter()
            .find(|f| f.id == "genre")
            .map(|f| f.value.as_str())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("all"));

        let mut items: Vec<&DummyBook> = CATALOG
            .iter()
            .filter(|b| match genre_filter {
                Some(g) => b.genres.iter().any(|bg| bg.eq_ignore_ascii_case(g)),
                None => true,
            })
            .collect();

        if listing_id == "latest" {
            items.reverse();
        }

        let (range, has_next_page) = page_window(items.len(), page, 2)?;
        let books = items[range].iter().map(|b| to_book_item(b)).collect();
        Ok(BookPage {
            books,
            has_next_page,
        })
    }

    fn search(&self, query: &str, page: u32, _filters: &[FilterValue]) -> Result<BookPage, String> {
        if page > 1 {
            return Ok(BookPage {
                books: Vec::new(),
                has_next_page: false,
            });
        }
        let needle = query.trim().to_ascii_lowercase();
        let books = CATALOG
            .iter()
            .filter(|b| {
                needle.is_empty()
                    || b.title.to_ascii_lowercase().contains(&needle)
                    || b.author.to_ascii_lowercase().contains(&needle)
                    || b.summary.to_ascii_lowercase().contains(&needle)
                    || b.genres
                        .iter()
                        .any(|g| g.to_ascii_lowercase().contains(&needle))
            })
            .map(to_book_item)
            .collect();
        Ok(BookPage {
            books,
            has_next_page: false,
        })
    }

    fn details(&self, book_key: &str) -> Result<BookDetails, String> {
        let book = find_book(book_key).ok_or_else(|| format!("unknown book '{book_key}'"))?;
        Ok(BookDetails {
            key: book_url(book.slug),
            title: book.title.into(),
            author: Some(book.author.into()),
            description: Some(book.summary.into()),
            cover_url: None,
            status: Some(book.status.into()),
            genres: book.genres.iter().map(|g| (*g).to_string()).collect(),
        })
    }

    fn chapters(&self, book_key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let book = find_book(book_key).ok_or_else(|| format!("unknown book '{book_key}'"))?;
        let (range, has_next_page) = page_window(book.chapters.len(), page.unwrap_or(1), 3)?;
        let start = range.start;
        let chapters = book.chapters[range]
            .iter()
            .enumerate()
            .map(|(offset, (title, _))| {
                let idx = start + offset;
                ChapterItem {
                    key: chapter_url(book.slug, idx + 1),
                    title: (*title).into(),
                    number: Some((idx + 1) as f32),
                    date_upload: Some(1_734_480_000_000 + (idx as i64) * 86_400_000),
                }
            })
            .collect();
        Ok(ChapterPage {
            chapters,
            has_next_page,
        })
    }

    fn content(&self, chapter_key: &str) -> Result<Vec<ChapterPageContent>, String> {
        let trimmed = chapter_key.trim_end_matches('/');
        let mut parts = trimmed.rsplit('/');
        let num_str = parts
            .next()
            .ok_or_else(|| format!("invalid chapter key '{chapter_key}'"))?;
        let slug = parts
            .next()
            .ok_or_else(|| format!("invalid chapter key '{chapter_key}'"))?;
        let index: usize = num_str
            .parse::<usize>()
            .map_err(|_| format!("invalid chapter index in '{chapter_key}'"))?
            .checked_sub(1)
            .ok_or_else(|| format!("chapter index must be >= 1 in '{chapter_key}'"))?;
        let book = find_book(slug).ok_or_else(|| format!("unknown book '{slug}'"))?;
        let (_, paragraphs) = book
            .chapters
            .get(index)
            .ok_or_else(|| format!("chapter {num_str} not found for '{slug}'"))?;
        Ok(paragraphs
            .iter()
            .map(|p| ChapterPageContent::Text {
                text: (*p).to_string(),
            })
            .collect())
    }
}

export_source!(Factory<TestSource>);

#[cfg(test)]
mod tests {
    use super::*;
    use nextreader_source_sdk::Source;

    #[test]
    fn offline_catalog_preserves_order_filters_and_stable_page_keys() {
        let source = <Factory<TestSource>>::default();
        TestSource.definition().validate().expect("definition");
        assert_eq!(source.manifest().id, "org.nextreader.testsource");
        assert_eq!(
            source.listings(),
            vec![Listing::popular(), Listing::latest()]
        );
        let first = source.get_book_list("popular", 0, &[]).expect("first");
        assert_eq!(
            first,
            source.get_book_list("popular", 1, &[]).expect("page one")
        );
        assert_eq!(first.books.len(), 2);
        assert!(first.has_next_page);
        assert_eq!(
            source
                .get_book_list("latest", 1, &[])
                .expect("latest")
                .books[0],
            to_book_item(CATALOG.last().expect("last"))
        );
        let genre = FilterValue {
            id: "genre".into(),
            value: "historical".into(),
        };
        let subset = source
            .get_book_list("popular", 1, &[genre])
            .expect("subset");
        assert_eq!(subset.books.len(), 1);
        assert!(
            source
                .get_book_list("latest", u32::MAX, &[])
                .expect("beyond last")
                .books
                .is_empty()
        );
        assert_eq!(
            source.search("CLOCKWORK", 1, &[]).expect("search").books[0],
            first.books[1]
        );
        assert!(
            source
                .search("", 2, &[])
                .expect("no next search page")
                .books
                .is_empty()
        );
    }

    #[test]
    fn chapter_keys_dates_and_text_keep_their_absolute_positions() {
        let source = <Factory<TestSource>>::default();
        for book in CATALOG {
            let key = book_url(book.slug);
            assert_eq!(
                source.get_book_details(&key).expect("details").title,
                book.title
            );
            let mut rows = vec![];
            for page in 1..=book.chapters.len() + 1 {
                let found = source
                    .get_chapters(&key, Some(page as u32))
                    .expect("chapter page");
                assert!(found.chapters.len() <= 3);
                rows.extend(found.chapters);
                if !found.has_next_page {
                    break;
                }
            }
            assert_eq!(rows.len(), book.chapters.len());
            for (index, row) in rows.iter().enumerate() {
                assert_eq!(row.key, chapter_url(book.slug, index + 1));
                assert_eq!(row.title, book.chapters[index].0);
                assert_eq!(row.number, Some((index + 1) as f32));
                assert_eq!(
                    row.date_upload,
                    Some(1_734_480_000_000 + index as i64 * 86_400_000)
                );
                let parts = source.get_chapter_content(&row.key).expect("text");
                assert_eq!(parts.len(), book.chapters[index].1.len());
                for (part, expected) in parts.iter().zip(book.chapters[index].1) {
                    assert!(matches!(part,ChapterPageContent::Text{text} if text==expected));
                }
            }
        }
        assert!(source.get_chapter_content("/bad/0").is_err());
    }
}
