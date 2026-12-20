fn resolve_relative(base: &str, value: &str) -> String {
    crate::address::resolve(base, value).expect("document link")
}

const DOCUMENT: &str = "https://fixture.invalid/volumes/one/index?view=full";

#[test]
fn joins_against_the_current_document_directory() {
    assert_eq!(
        resolve_relative(DOCUMENT, "../two/./part?a=1&b=2"),
        "https://fixture.invalid/volumes/two/part?a=1&b=2"
    );
}

#[test]
fn root_and_query_links_replace_only_the_intended_components() {
    assert_eq!(
        resolve_relative(DOCUMENT, "?page=2"),
        "https://fixture.invalid/volumes/one/index?page=2"
    );
    assert_eq!(
        resolve_relative(DOCUMENT, "/book"),
        "https://fixture.invalid/book"
    );
}

#[test]
fn resolves_network_path_references_without_changing_their_authority() {
    assert_eq!(
        resolve_relative(DOCUMENT, "//assets.invalid/p.png"),
        "https://assets.invalid/p.png"
    );
}

#[test]
fn document_links_normalize_dots_but_preserve_queries_slashes_and_trailing_directories() {
    assert_eq!(
        resolve_relative(DOCUMENT, "./../%2E%2e/b//c/.."),
        "https://fixture.invalid/b//"
    );
    assert_eq!(
        resolve_relative(DOCUMENT, "part/../?next=/a/../b"),
        "https://fixture.invalid/volumes/one/?next=/a/../b"
    );
    assert_eq!(
        resolve_relative("https://fixture.invalid", "a"),
        "https://fixture.invalid/a"
    );
    assert_eq!(
        resolve_relative(DOCUMENT, "https://assets.invalid/hi/%E2%9C%93"),
        "https://assets.invalid/hi/%E2%9C%93"
    );
}

#[test]
fn malformed_or_unsupported_references_are_refused_without_echoing_input() {
    for raw in [
        "",
        "#fragment",
        "http://bad.invalid",
        "ftp://bad.invalid",
        "data:text/plain,foo",
        "a b",
        "a\\b",
        "a\nb",
        "missing%",
        "//",
        "///x",
        "//a..b/x",
        "//a@bad.invalid/x",
        "//example.invalid:99999/",
        "//example.invalid:443/",
        "//example.invalid:01/",
        &"x".repeat(4097),
    ] {
        assert_eq!(
            crate::address::resolve(DOCUMENT, raw),
            Err("factory.address".to_owned())
        );
    }
}
