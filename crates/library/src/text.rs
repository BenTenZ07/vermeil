use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Folds case, accents and punctuation so "Beyoncé " and "beyonce" match.
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        } else if c != '\'' && c != '’' {
            gap = true;
        }
    }
    // Names made only of symbols ("!!!") still need a key.
    if out.is_empty() { s.trim().to_lowercase() } else { out }
}

/// The artist a track is filed under: "A feat. B" belongs to A.
pub fn primary_artist(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    let cut = [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " (feat", " (ft", " [feat", ";", "\0"]
        .iter()
        .filter_map(|p| lower.find(p))
        .filter(|&i| i > 0)
        .min()
        .unwrap_or(s.len());
    s[..cut].trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folding() {
        assert_eq!(norm("  Beyoncé! "), "beyonce");
        assert_eq!(norm("AC/DC"), "ac dc");
        assert_eq!(norm("Don't"), norm("Dont"));
        assert_eq!(norm("!!!"), "!!!");
        assert_eq!(norm("椎名林檎"), "椎名林檎");
    }
    #[test]
    fn featuring() {
        assert_eq!(primary_artist("Nas feat. Lauryn Hill"), "Nas");
        assert_eq!(primary_artist("Air; Beck"), "Air");
        assert_eq!(primary_artist("Daft Punk"), "Daft Punk");
        assert_eq!(primary_artist("İ feat. X"), "İ");
    }
}
