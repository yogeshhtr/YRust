//! Nepali from Roman letters: "ma office janchu" gives म office जान्छु. No Windows calls. The readings and the word lists come from
//! NepType (MIT; data/NOTICES.md), without its language model and without the lists whose rights are not settled.
mod read;

use std::cmp::Ordering;

/// A Nepali word and one character for how common it is ('0' + twice the logarithm of its count), sorted.
static WORDS: &str = include_str!("../data/ne-words.txt");
/// Everyday spellings: Roman, tab, the Nepali words, the likeliest first. Sorted.
static SPELL: &str = include_str!("../data/ne-spell.txt");
/// English words that stay as they are, sorted.
static ENGLISH: &str = include_str!("../data/en-words.txt");

const MOST: usize = 5;
const MAX_LETTERS: usize = 32;

/// Where the first line of the sorted `list` that is not `less` starts.
fn first_line(list: &str, less: impl Fn(&str) -> bool) -> usize {
    let b = list.as_bytes();
    let (mut lo, mut hi) = (0, b.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        let start = b[lo..mid].iter().rposition(|&c| c == b'\n').map_or(lo, |i| lo + i + 1); // a line, never a part of one
        let end = b[mid..].iter().position(|&c| c == b'\n').map_or(b.len(), |i| mid + i);
        if less(&list[start..end]) { lo = (end + 1).min(b.len()) } else { hi = start }
    }
    lo
}

fn line_at(list: &str, at: usize) -> &str {
    list[at..].split('\n').next().unwrap_or("")
}

/// The word of a line of WORDS, and its count.
fn entry(line: &str) -> (&str, f64) {
    match line.split_at_checked(line.len().saturating_sub(1)) {
        Some((w, n)) if !w.is_empty() => (w, f64::from(n.as_bytes()[0] - b'0') / 2.0),
        _ => ("", 0.0),
    }
}

/// The logarithm of how often `word` was seen; None: not a known word.
fn common(word: &str) -> Option<f64> {
    let (w, n) = entry(line_at(WORDS, first_line(WORDS, |l| entry(l).0.as_bytes() < word.as_bytes())));
    (w == word).then_some(n)
}

fn begins_a_word(start: &str) -> bool {
    line_at(WORDS, first_line(WORDS, |l| entry(l).0.as_bytes() < start.as_bytes())).starts_with(start)
}

fn everyday(roman: &str) -> impl Iterator<Item = &'static str> {
    let key = |l: &'static str| l.split('\t').next().unwrap_or("");
    let line = line_at(SPELL, first_line(SPELL, |l| l.split('\t').next().unwrap_or("").cmp(roman) == Ordering::Less));
    line.split_once('\t').filter(|_| key(line) == roman).map_or("", |(_, words)| words).split(' ').filter(|w| !w.is_empty())
}

fn is_english(roman: &str) -> bool {
    line_at(ENGLISH, first_line(ENGLISH, |l| l < roman)) == roman
}

/// Endings typed joined to a word, with their Roman spellings. हरू also stands before the others.
const ENDINGS: [(&str, &[&str]); 24] = [
    ("लाई", &["lai", "laai"]), ("को", &["ko"]), ("का", &["ka", "kaa"]), ("की", &["ki", "kee"]), ("ले", &["le"]), ("मा", &["ma", "maa"]),
    ("बाट", &["bata", "baata", "baat"]), ("सँग", &["sanga", "saga", "sang"]), ("सँगै", &["sangai", "sagai"]), ("सित", &["sita"]),
    ("देखि", &["dekhi"]), ("सम्म", &["samma"]), ("द्वारा", &["dwara", "dvara", "dwaara", "duwara"]), ("मध्ये", &["madhye"]),
    ("माथि", &["mathi", "maathi"]), ("मुनि", &["muni"]), ("बीच", &["bich", "beech"]), ("भित्र", &["bhitra"]), ("बाहिर", &["bahira", "baahira"]),
    ("तिर", &["tira"]), ("पछि", &["pachhi", "pachi"]), ("बारे", &["bare", "baare"]), ("जस्तो", &["jasto"]), ("भन्दा", &["bhanda"]),
];

/// (what is left of `roman`, the Nepali ending) for each way it can end.
fn endings(roman: &str) -> Vec<(&str, String)> {
    let mut found = vec![];
    for plural in ["haru", "haroo"] {
        found.extend(roman.strip_suffix(plural).map(|s| (s, "हरू".to_string())));
    }
    for (nepali, spellings) in ENDINGS {
        for stem in spellings.iter().filter_map(|r| roman.strip_suffix(r)) {
            found.push((stem, nepali.to_string()));
            for plural in ["haru", "haroo"] {
                found.extend(stem.strip_suffix(plural).map(|s| (s, format!("हरू{nepali}"))));
            }
        }
    }
    found.retain(|f| f.0.len() >= 3);
    found
}

/// Does `nepali` keep what was typed on purpose: a long vowel for every ii, ee, uu and oo, a joined pair for a doubled consonant?
fn keeps_typing(roman: &str, nepali: &str) -> bool {
    let pairs = |a: &str, b: &str| roman.matches(a).count() + roman.matches(b).count();
    let has = |set: &str| nepali.chars().filter(|c| set.contains(*c)).count();
    let doubled = roman.as_bytes().windows(2).any(|w| w[0] == w[1] && !b"aeiouhy".contains(&w[0]));
    has("ीई") >= pairs("ii", "ee") && has("ूऊ") >= pairs("uu", "oo") && (!doubled || nepali.contains('्'))
}

/// Known words `roman` can be read as, the lowest score first.
fn known(roman: &str) -> Vec<(f64, String)> {
    let mut v: Vec<(f64, String)> = read::search(roman, 10, |w| common(w).is_some(), begins_a_word)
        .into_iter()
        .filter(|(_, w)| keeps_typing(roman, w))
        .map(|(cost, w)| (f64::from(cost) - 4.0 * common(&w).unwrap_or(0.0), w))
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// "ma" is मा (in, at) after the thing it belongs to and म (I) at the start of a sentence and after these.
const BEFORE_I: [&str; 24] = [
    "अनि", "र", "तर", "कि", "त", "आज", "भोलि", "हिजो", "अब", "अहिले", "पर्सि", "यदि", "किनकि", "होइन", "हो", "हैन", "ल", "अनी", "सायद", "कहिले", "किन", "जब", "तब",
    "पनि",
];

/// `candidates` for a word that follows `before` ("" at the start of a sentence).
pub fn candidates_after(before: &str, typed: &str) -> Vec<String> {
    let mut v = candidates(typed);
    if typed.eq_ignore_ascii_case("ma") && !before.is_empty() && !BEFORE_I.contains(&before) {
        if let Some(i) = v.iter().position(|w| w == "मा") {
            v[..=i].rotate_right(1);
        }
    }
    v
}

/// What the typed word can stand for, the likeliest first; the letters as typed are always among them.
pub fn candidates(typed: &str) -> Vec<String> {
    let roman = typed.to_ascii_lowercase();
    if roman.is_empty() || roman.len() > MAX_LETTERS || !roman.bytes().all(|b| b.is_ascii_lowercase()) {
        return vec![typed.to_string()];
    }
    let mut out: Vec<String> = everyday(&roman).map(String::from).collect();
    let stays = out.is_empty() && is_english(&roman);
    // letters and syllables follow the plain rules: ka is क, whatever common words are close
    let plain = read::raw(&roman, 3).into_iter().map(|(cost, w)| (f64::from(cost) - 4.0 * common(&w).unwrap_or(0.0), w));
    let mut rest: Vec<(f64, String)> = if roman.len() <= 3 { vec![] } else { known(&roman) };
    for (stem, ending) in if rest.is_empty() { endings(&roman) } else { vec![] } {
        let own = everyday(stem).next().map(|w| (-40.0, w.to_string()));
        let stem = own.or_else(|| known(stem).into_iter().find(|(_, w)| common(w).is_some_and(|n| n >= 3.0)));
        rest.extend(stem.map(|(score, w)| (score, w + &ending)));
    }
    rest.extend(plain);
    rest.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, w) in rest {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out.truncate(MOST);
    out.insert(if stays { 0 } else { out.len() }, typed.to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ma_is_in_after_a_place_and_i_at_the_start() {
        for (before, want) in [("", "म"), ("अनि", "म"), ("office", "मा"), ("घर", "मा")] {
            assert_eq!(candidates_after(before, "ma")[0], want, "{before}");
        }
    }

    #[test]
    fn everyday_sentences() {
        for (typed, want) in [
            ("ma office janchu", "म office जान्छु"), ("mero ghar kathmandu ma cha", "मेरो घर काठमाडौँ म छ"), ("tapai lai kasto cha", "तपाईं लाई कस्तो छ"),
            ("nepalma dherai himal chan", "नेपालमा धेरै हिमाल छन्"),
        ] {
            let got: Vec<String> = typed.split(' ').map(|w| candidates(w).swap_remove(0)).collect();
            assert_eq!(got.join(" "), want, "{typed}");
        }
    }

    #[test]
    fn the_typed_letters_can_always_be_chosen() {
        for w in ["janchu", "Office", "xyzzy", "a", "Ram"] {
            assert_eq!(candidates(w).iter().filter(|c| *c == w).count(), 1, "{w}");
        }
        assert_eq!(candidates("Office")[0], "Office");
        assert_eq!(candidates("abc1"), ["abc1"]);
        assert_eq!(candidates(&"k".repeat(200)).len(), 1);
    }

    #[test]
    fn the_lists_are_sorted_and_found_from_end_to_end() {
        for (list, key) in [(WORDS, 1), (SPELL, 0), (ENGLISH, 0)] {
            let lines: Vec<&str> = list.lines().collect();
            assert!(lines.is_sorted_by(|a, b| a.as_bytes() < b.as_bytes()));
            for l in [lines[0], lines[1], lines[lines.len() / 2], lines[lines.len() - 1]] {
                assert_eq!(line_at(list, first_line(list, |x| x.as_bytes() < l.as_bytes())), l, "{key}");
            }
        }
        assert!(common("नेपाल").is_some() && common("नेपालzz").is_none() && common("").is_none());
        assert!(begins_a_word("नेपा") && !begins_a_word("ट्ट्ट्ट"));
    }

    #[test]
    fn endings_join_a_known_word() {
        assert_eq!(candidates("sansthanharuko")[0], "संस्थानहरूको");
        assert!(candidates("ghardekhi")[0].ends_with("देखि"));
    }
}
