//! The guide to backups: the wiki page "Backing up and moving Rookparcel" in the user's
//! language (`docs/wiki/<code>/`, English where it has no translation), which the wizard's
//! "From another computer" and "From the regular Windows version" choices open. While the
//! wiki has no address ([`crate::help::WIKI_URL`]), the wizard's own steps stand alone.

/// The page's name per wiki language; English first.
pub const PAGES: &[(&str, &str)] = &[
    ("en", "Backing-up-and-moving-Rookparcel"),
    ("de", "Rookparcel-sichern-und-umziehen"),
    ("es", "Copia-de-seguridad-y-traslado-de-Rookparcel"),
    ("fr", "Sauvegarder-et-déplacer-Rookparcel"),
    ("hu", "A-Rookparcel-mentése-és-költöztetése"),
];

/// The page's name in `lang` (a language code such as `de` or `pt-BR`), English when the wiki
/// has no translation.
pub fn page(lang: &str) -> (&'static str, &'static str) {
    let base = lang.split(['-', '_']).next().unwrap_or(lang);
    PAGES.iter().copied().find(|(code, _)| *code == base).unwrap_or(PAGES[0])
}

/// The page's address for the current language, once the wiki has one: [`crate::help::WIKI_URL`]
/// up to its `{lang}`, then the page (`<code>/` before it, but for English).
pub fn url() -> Option<String> {
    url_in(crate::help::WIKI_URL?, crate::lang::current())
}

fn url_in(template: &str, lang: &str) -> Option<String> {
    let (base, _) = template.split_once("{lang}")?;
    let (code, name) = page(lang);
    Some(match code {
        "en" => format!("{base}{name}"),
        _ => format!("{base}{code}/{name}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages() {
        assert_eq!(page("de"), ("de", "Rookparcel-sichern-und-umziehen"));
        assert_eq!(page("pt-BR").0, "en");
        assert_eq!(page("fr_CA").0, "fr");
        let t = "https://example.org/wiki/{lang}/preferences#{anchor}";
        assert_eq!(
            url_in(t, "hu").unwrap(),
            "https://example.org/wiki/hu/A-Rookparcel-mentése-és-költöztetése"
        );
        assert_eq!(url_in(t, "ja").unwrap(), "https://example.org/wiki/Backing-up-and-moving-Rookparcel");
        assert_eq!(url_in("https://example.org/wiki", "de"), None);
    }

    /// Each page the program links to is in `docs/wiki/`.
    #[test]
    fn the_pages_are_written() {
        let wiki = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki");
        for (lang, name) in PAGES {
            let file = if *lang == "en" {
                wiki.join(format!("{name}.md"))
            } else {
                wiki.join(lang).join(format!("{name}.md"))
            };
            assert!(file.is_file(), "{}", file.display());
        }
    }
}
