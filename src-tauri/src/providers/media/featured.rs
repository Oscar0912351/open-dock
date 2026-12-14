//! Medvirkende kunstnere ("feat.") ligger ikke i et eget GSMTC-felt. De står
//! enten i titlen — `Nummer (feat. X)` — eller i kunstnerfeltet — `A feat. B`.
//! Denne fil skiller dem ud, så UI'et kan vise dem for sig.
//!
//! Reglerne er bevidst forsigtige: et markør-ord uden et navn efter sig ændrer
//! intet, og `with` tælles kun som markør inde i parentes/klammer, så titler som
//! "Dancing with Myself" ikke bliver klippet.

const MARKERS: [&str; 5] = ["featuring", "feat", "ft", "with", "w/"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct FeaturedSplit {
    /// Titel uden feature-delen. Tom kun hvis hele titlen var feature-delen.
    pub title_clean: String,
    /// Kunstner uden feature-delen (fx "A" for "A feat. B").
    pub artist_clean: String,
    /// Gæsterne, én streng pr. markør. Vi gætter ikke på opdeling af "A & B".
    pub featuring: Vec<String>,
}

pub(super) fn split_featured(title: &str, artist: &str) -> FeaturedSplit {
    let (title_without_brackets, mut featuring) = strip_brackets(title);
    let (title_clean, title_guest) = match strip_trailing_marker(&title_without_brackets, false) {
        Some((head, guest)) => (head, Some(guest)),
        None => (collapse_spaces(&title_without_brackets), None),
    };
    if let Some(guest) = title_guest {
        featuring.push(guest);
    }

    let (artist_without_brackets, artist_bracket_guests) = strip_brackets(artist);
    featuring.extend(artist_bracket_guests);
    let artist_clean = match strip_trailing_marker(&artist_without_brackets, false) {
        Some((head, guest)) => {
            featuring.push(guest);
            head
        }
        None => collapse_spaces(&artist_without_brackets),
    };

    let title_fallback = collapse_spaces(title);
    let artist_fallback = collapse_spaces(artist);
    let artist_clean = if artist_clean.is_empty() {
        artist_fallback
    } else {
        artist_clean
    };
    let featuring = normalize_guests(featuring, &artist_clean);

    FeaturedSplit {
        title_clean: if title_clean.is_empty() {
            title_fallback
        } else {
            title_clean
        },
        artist_clean,
        featuring,
    }
}

/// Fjerner parentes- og klammer-grupper hvis indhold starter med en markør.
fn strip_brackets(input: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(input.len());
    let mut guests: Vec<String> = Vec::new();
    let mut cursor = 0usize;

    while cursor < input.len() {
        let rest = &input[cursor..];
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if ch == '(' || ch == '[' {
            let close = if ch == '(' { ')' } else { ']' };
            let inner_start = cursor + ch.len_utf8();
            if let Some(offset) = input[inner_start..].find(close) {
                let inner_end = inner_start + offset;
                if let Some(guest) = bracket_guest(&input[inner_start..inner_end]) {
                    guests.push(guest);
                    cursor = inner_end + close.len_utf8();
                    // Bevar et ordmellemrum hvor gruppen stod.
                    if !out.is_empty() && !out.ends_with(' ') {
                        out.push(' ');
                    }
                    continue;
                }
            }
        }
        out.push(ch);
        cursor += ch.len_utf8();
    }

    (out, guests)
}

/// Indholdet i en parentes tæller kun som feature hvis det begynder med en
/// markør — også `with`, som ellers er for tvetydigt uden for parenteser.
fn bracket_guest(inner: &str) -> Option<String> {
    let (idx, guest) = feature_after_marker(inner, true)?;
    // Markøren skal indlede gruppen; ellers er det en almindelig parentes.
    if !inner[..idx].trim().is_empty() {
        return None;
    }
    Some(guest.to_string())
}

/// Finder den første markør og returnerer (position, gæster).
fn feature_after_marker(s: &str, allow_with: bool) -> Option<(usize, &str)> {
    for (idx, _) in s.char_indices() {
        if idx > 0 {
            let prev = s[..idx].chars().next_back().unwrap_or(' ');
            if !is_boundary(prev) {
                continue;
            }
        }
        let rest = &s[idx..];
        for marker in MARKERS {
            // `with` er for tvetydigt uden for parenteser; `w/` er entydigt.
            if marker == "with" && !allow_with {
                continue;
            }
            if rest.len() < marker.len() {
                continue;
            }
            if !rest.as_bytes()[..marker.len()].eq_ignore_ascii_case(marker.as_bytes()) {
                continue;
            }
            let after = &rest[marker.len()..];
            let mut offset = 0usize;
            for ch in after.chars() {
                if ch == '.' || ch == ':' || ch.is_whitespace() {
                    offset += ch.len_utf8();
                } else {
                    break;
                }
            }
            let guest = after[offset..].trim();
            // Et navn skal indeholde mindst ét bogstav eller tal. Ellers er der
            // tale om en tom markør som "(feat.)", og den ændrer intet.
            if !guest.chars().any(char::is_alphanumeric) {
                continue;
            }
            return Some((idx, guest));
        }
    }
    None
}

fn is_boundary(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '-' | '–' | '—' | '(' | '[' | ',' | '/' | '·' | '&')
}

fn strip_trailing_marker(s: &str, allow_with: bool) -> Option<(String, String)> {
    let (idx, guest) = feature_after_marker(s, allow_with)?;
    let head = tidy_head(&s[..idx]);
    if head.is_empty() {
        return None;
    }
    Some((head, guest.to_string()))
}

/// Fjerner separatorer der blev tilbage, da feature-delen blev klippet af.
fn tidy_head(raw: &str) -> String {
    let mut head = raw.trim().to_string();
    loop {
        let trimmed = head.trim_end();
        let Some(last) = trimmed.chars().next_back() else {
            return String::new();
        };
        if matches!(
            last,
            '-' | '–' | '—' | ':' | ',' | '/' | '·' | '|' | '&' | '.' | '(' | '['
        ) {
            head = trimmed[..trimmed.len() - last.len_utf8()]
                .trim_end()
                .to_string();
        } else {
            return trimmed.to_string();
        }
    }
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim_end().to_string()
}

/// Deler gæstelister på komma og semikolon, så "Drake, Gunna" bliver to navne,
/// og fjerner navne der allerede står som kunstner. "&" bevares, fordi det kan
/// være en del af et kunstnernavn (fx "Simon & Garfunkel").
fn normalize_guests(guests: Vec<String>, artist: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for guest in guests {
        for part in guest.split([',', ';']) {
            let part = part.trim();
            if part.is_empty() || part.eq_ignore_ascii_case(artist) {
                continue;
            }
            if !out.iter().any(|seen| seen.eq_ignore_ascii_case(part)) {
                out.push(part.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::split_featured;

    #[test]
    fn moves_parenthesised_feature_out_of_title() {
        let split = split_featured("Midnight City (feat. Susanne Sundfør)", "M83");
        assert_eq!(split.title_clean, "Midnight City");
        assert_eq!(split.artist_clean, "M83");
        assert_eq!(split.featuring, vec!["Susanne Sundfør"]);
    }

    #[test]
    fn handles_square_brackets_and_ft_alias() {
        let split = split_featured("Song [ft. A & B]", "Artist");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.featuring, vec!["A & B"]);
    }

    #[test]
    fn splits_guest_list_on_commas() {
        let split = split_featured("Rich Flex (feat. Drake, Gunna)", "21 Savage");
        assert_eq!(split.title_clean, "Rich Flex");
        assert_eq!(split.artist_clean, "21 Savage");
        assert_eq!(split.featuring, vec!["Drake", "Gunna"]);
    }

    #[test]
    fn drops_guest_that_is_already_the_artist() {
        let split = split_featured("Song (feat. Drake)", "Drake");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.artist_clean, "Drake");
        assert!(split.featuring.is_empty());
    }

    #[test]
    fn understands_w_slash_marker() {
        let split = split_featured("Song w/ Drake", "Artist");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.featuring, vec!["Drake"]);
    }

    #[test]
    fn handles_dash_and_plain_marker_after_title() {
        let split = split_featured("Song - feat. Guest", "Artist");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.featuring, vec!["Guest"]);

        let plain = split_featured("Song feat. Guest", "Artist");
        assert_eq!(plain.title_clean, "Song");
        assert_eq!(plain.featuring, vec!["Guest"]);
    }

    #[test]
    fn splits_feature_from_artist_field() {
        let split = split_featured("Song", "Artist feat. Guest");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.artist_clean, "Artist");
        assert_eq!(split.featuring, vec!["Guest"]);
    }

    #[test]
    fn is_case_insensitive_and_knows_featuring() {
        let split = split_featured("Song (FEATURING Someone)", "Artist");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.featuring, vec!["Someone"]);

        let mixed = split_featured("Song (Feat. Someone)", "Artist");
        assert_eq!(mixed.title_clean, "Song");
        assert_eq!(mixed.featuring, vec!["Someone"]);
    }

    #[test]
    fn collects_features_from_title_and_artist_without_duplicates() {
        let split = split_featured("Song (feat. Guest)", "Artist (feat. Guest)");
        assert_eq!(split.title_clean, "Song");
        assert_eq!(split.artist_clean, "Artist");
        assert_eq!(split.featuring, vec!["Guest"]);
    }

    #[test]
    fn leaves_text_untouched_without_a_feature() {
        let split = split_featured("Dancing with Myself", "Billy Idol");
        assert_eq!(split.title_clean, "Dancing with Myself");
        assert_eq!(split.artist_clean, "Billy Idol");
        assert!(split.featuring.is_empty());
    }

    #[test]
    fn ignores_markers_without_a_guest_name() {
        let split = split_featured("Song (feat.)", "Artist feat.");
        assert_eq!(split.title_clean, "Song (feat.)");
        assert_eq!(split.artist_clean, "Artist feat.");
        assert!(split.featuring.is_empty());
    }

    #[test]
    fn keeps_original_title_when_nothing_would_remain() {
        let split = split_featured("(feat. Guest)", "Artist");
        assert_eq!(split.title_clean, "(feat. Guest)");
        assert_eq!(split.featuring, vec!["Guest"]);
    }
}
