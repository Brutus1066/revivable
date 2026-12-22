//! What a licence allows, in one line. A summary, not legal advice.

pub fn meaning(spdx: &str) -> Option<&'static str> {
    Some(match spdx {
        "MIT" | "Apache-2.0" | "BSD-2-Clause" | "BSD-3-Clause" | "BSD-3-Clause-Clear"
        | "BSD-4-Clause" | "ISC" | "Zlib" | "BSL-1.0" | "NCSA" | "MIT-0" | "PostgreSQL" => {
            "free to use, change and sell, also in closed products"
        }
        "0BSD" | "Unlicense" | "CC0-1.0" | "WTFPL" => "free to use for anything",
        "GPL-2.0" | "GPL-3.0" => {
            "you may sell it, but whoever gets your version may have its source"
        }
        "AGPL-3.0" => "as the GPL, and people who use it over a network may have the source too",
        "LGPL-2.1" | "LGPL-3.0" | "MPL-2.0" | "EPL-1.0" | "EPL-2.0" => {
            "changes to it stay open; it may be part of a closed product"
        }
        name if name.starts_with("CC-BY") => "made for texts and pictures, not for code",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_nothing_about_the_unknown() {
        assert!(meaning("AGPL-3.0").unwrap().contains("network"));
        assert!(meaning("CC-BY-SA-4.0").unwrap().contains("not for code"));
        assert_eq!(meaning("NOASSERTION"), None);
        assert_eq!(meaning("OSL-3.0"), None);
    }
}
