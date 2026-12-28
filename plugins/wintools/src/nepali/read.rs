//! The ways a word typed in Roman letters can be read in Nepali, each with a cost: `a` may be अ or आ, `t` त or ट, two consonants
//! may or may not form a conjunct. Taken from NepType's engine/src/fallback.rs (https://github.com/anuphunt/nep-type),
//! Copyright (c) 2026 Anup Dhakal and NepType contributors, MIT licence: data/NOTICES.md.
use std::{cmp::Reverse, collections::BinaryHeap};

type Options = &'static [(&'static str, u32)];

/// Cost of a reading that ordinary Nepali romanization rarely intends.
const UNUSUAL: u32 = 20;
const HALANT_INITIAL: u32 = 0;
const HALANT_GLIDE: u32 = 2;
const HALANT_MID: u32 = 0;
const BARE_INITIAL: u32 = 12;
const BARE_GLIDE: u32 = 7;
const BARE_MID: u32 = 3;
const ANUSVARA: u32 = 1;
const CHANDRABINDU: u32 = 4;
const DOUBLE_AS_SINGLE: u32 = 3;
/// A final e that is not pronounced, as in "kane" → केन.
const FINAL_SILENT_E: u32 = 20;
const YA_AFTER_I: u32 = 3;
const YA_AFTER_OTHER: u32 = 18;
const WA_AFTER_U: u32 = 3;
const SPLIT_DIGRAPH: u32 = 5;
const FINAL_HALANT: u32 = 8;
/// A vowel letter written directly after another vowel.
const HIATUS: u32 = 2;
/// "aau" is आउ, not अ followed by औ.
const HIATUS_AFTER_INHERENT: u32 = 6;
/// A chandrabindu nobody typed, as in "jadai" for जाँदै.
const UNTYPED_CANDRA: u32 = 5;
/// "ye" after a vowel written as the vowel ए, as in "gaye" for गए.
const YE_AS_E: u32 = 3;
/// m written as ं before य, र, ल, व, श, स or ह, as in "samvidhan" for संविधान.
const ANUSVARA_BEFORE_GLIDE: u32 = 2;
/// न written before a velar instead of ङ or a nasal mark.
const DENTAL_BEFORE_VELAR: u32 = 3;
/// x read as छ where no vowel follows, as in "garxn".
const X_AS_CHHA: u32 = 6;
/// x read as क्स before a vowel at the start of a word or after a consonant, where
/// chat Nepali means छ (xa, garxu).
const X_BEFORE_VOWEL: u32 = 3;
/// Stop once readings cost this much more than the best word found.
const MARGIN: u32 = 30;
const SEARCH_LIMIT: usize = 6000;
const BEAM_WIDTH: usize = 12;
const GLIDES: &str = "रयवल";

fn consonant(chunk: &[u8]) -> Option<Options> {
    Some(match chunk {
        b"ksh" => &[("क्ष", 0)],
        // "shh" may be typed for ष, but it also occurs in compounds (desh + haru), so it
        // is only an extra reading, never forced.
        b"shh" => &[("ष", 3)],
        b"chh" => &[("छ", 0), ("च्छ", 8)],
        b"tch" => &[("च", 4)],
        b"kh" => &[("ख", 0)],
        b"gh" => &[("घ", 0)],
        b"ch" => &[("च", 0), ("छ", 4)],
        b"jh" => &[("झ", 0)],
        b"th" => &[("थ", 0), ("ठ", 3)],
        b"dh" => &[("ध", 0), ("ढ", 3)],
        b"ph" => &[("फ", 0)],
        b"bh" => &[("भ", 0)],
        b"sh" => &[("श", 0), ("ष", 3)],
        b"ng" => &[("ङ", 2)],
        b"ny" => &[("ञ", 6)],
        b"gy" => &[("ज्ञ", 0)],
        b"jn" => &[("ज्ञ", 0)],
        b"gn" => &[("ज्ञ", 4)],
        b"ck" => &[("क", 0)],
        b"rh" => &[("ढ", 6)],
        b"wh" => &[("व", 2)],
        b"k" => &[("क", 0)],
        b"g" => &[("ग", 0)],
        b"c" => &[("क", 1), ("स", 6), ("च", 7)],
        b"j" => &[("ज", 0)],
        b"t" => &[("त", 0), ("ट", 3)],
        b"d" => &[("द", 0), ("ड", 3)],
        b"n" => &[("न", 0), ("ण", 4), ("ङ", 5)],
        b"p" => &[("प", 0)],
        b"b" => &[("ब", 0), ("व", 6)],
        b"m" => &[("म", 0)],
        b"y" => &[("य", 0)],
        b"r" => &[("र", 0)],
        b"l" => &[("ल", 0)],
        b"w" => &[("व", 0)],
        b"v" => &[("व", 0), ("भ", 20)],
        b"s" => &[("स", 0), ("श", 4), ("ष", 8), ("ज", 21)],
        b"h" => &[("ह", 0)],
        b"f" => &[("फ", 0)],
        b"q" => &[("क", 0)],
        b"x" => &[("क्स", 0), ("छ", X_AS_CHHA), ("क्ष", 6)],
        b"z" => &[("ज", 0)],
        _ => return None,
    })
}

/// Vowel signs after a consonant, then the independent forms.
fn vowel(chunk: &[u8]) -> Option<(Options, Options)> {
    Some(match chunk {
        b"aa" => (&[("ा", 0)], &[("आ", 0)]),
        b"ai" => (
            &[("ै", 0), ("ाइ", 3), ("ाई", 3), ("ाय", 8), ("े", 24)],
            &[("ऐ", 0), ("आइ", 3), ("आई", 3)],
        ),
        b"au" => (&[("ौ", 0), ("ाउ", 3), ("ाऊ", 6), ("ो", 22)], &[("औ", 0), ("आउ", 3)]),
        b"ee" | b"ii" => (&[("ी", 0), ("ि", 4)], &[("ई", 0), ("इ", 4)]),
        b"oo" | b"uu" => (&[("ू", 0), ("ु", 2)], &[("ऊ", 0), ("उ", 2)]),
        b"ei" => (&[("ै", 5)], &[("ऐ", 5)]),
        b"ou" => (&[("ौ", 3), ("ाउ", 6), ("ु", 20)], &[("औ", 3)]),
        b"ea" => (&[("ी", 6)], &[("ई", 6)]),
        b"ie" => (&[("ी", 5), ("ाइ", 20)], &[]),
        b"ri" => (&[("ृ", 4)], &[("ऋ", 4)]),
        b"ey" => (&[("े", 3), ("ी", 4)], &[("ए", 3)]),
        b"ay" => (&[("े", 4)], &[("ए", 4)]),
        b"ew" => (&[("्यू", 20), ("्यु", 20)], &[]),
        b"ye" => (&[], &[("ए", YE_AS_E)]),
        b"a" => (&[("", 0), ("ा", 4), ("े", 24), ("्या", 26)], &[("अ", 0), ("आ", 3), ("ए", 24)]),
        b"i" => (&[("ि", 0), ("ी", 3), ("ाइ", 24)], &[("इ", 0), ("ई", 2), ("आइ", 24)]),
        b"u" => (
            &[("ु", 0), ("ू", 3), ("", 24), ("्यु", 22), ("्यू", 22)],
            &[("उ", 0), ("ऊ", 3), ("अ", 24)],
        ),
        b"e" => (&[("े", 0), ("", 22), ("ि", 22)], &[("ए", 0), ("इ", 22)]),
        b"o" => (&[("ो", 0), ("", 20), ("ा", 24)], &[("ओ", 0)]),
        b"y" => (&[("ी", 5)], &[]),
        _ => return None,
    })
}

/// What the output ends with.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Last {
    Start,
    /// A consonant written from the first letter of the word.
    First,
    Consonant,
    Vowel,
    /// The unwritten vowel of a consonant, typed as "a".
    Inherent,
    VowelI,
    VowelU,
    Nasal,
    Halant,
}

struct Step {
    next: usize,
    text: String,
    cost: u32,
    /// The output ends in a consonant that still carries its inherent vowel.
    pending: bool,
    last: Last,
}

fn is_vowel_last(last: Last) -> bool {
    matches!(last, Last::Vowel | Last::Inherent | Last::VowelI | Last::VowelU)
}

/// Every way to read the letters starting at `i`.
fn steps(word: &[u8], i: usize, pending: bool, last: Last, out: &mut Vec<Step>) {
    let n = word.len();
    let after_consonant = matches!(last, Last::First | Last::Consonant);
    // A chandrabindu after a vowel, before a consonant, that was not typed.
    if i > 0 && i < n && !pending && is_vowel_last(last) && !b"aeiouy".contains(&word[i]) {
        out.push(Step { next: i, text: "ँ".into(), cost: UNTYPED_CANDRA, pending: false, last: Last::Nasal });
    }
    for size in [3, 2, 1] {
        if i + size > n {
            continue;
        }
        let chunk = &word[i..i + size];
        let end = i + size == n;
        if let Some(options) = consonant(chunk) {
            for &(dev, base) in options {
                let mut cost = base;
                if chunk == b"c" && i + 1 < n && b"eiy".contains(&word[i + 1]) {
                    // Before e, i and y the letter c usually sounds like s.
                    match dev {
                        "स" => cost -= 5,
                        "क" => cost += 5,
                        _ => {}
                    }
                }
                if chunk == b"x" && i + 1 < n && b"aeiou".contains(&word[i + 1]) {
                    // Nepali chat writes छ as x before a vowel at the start of a word or
                    // after a consonant: xa, xoro, garxas. Between vowels x is usually
                    // English क्स (taxi, dixon, laxer), so छ is not offered there.
                    let chat = i == 0 || !b"aeiouy".contains(&word[i - 1]);
                    match dev {
                        "छ" if !chat => continue,
                        "छ" => cost = 0,
                        "क्स" if chat => cost += X_BEFORE_VOWEL,
                        _ => {}
                    }
                }
                if chunk == b"n" {
                    let velar = !end && b"kg".contains(&word[i + 1]);
                    match dev {
                        "न" if velar => cost += DENTAL_BEFORE_VELAR,
                        "ङ" if !velar => cost = UNUSUAL,
                        _ => {}
                    }
                }
                if chunk == b"h" && i > 0 && b"kgcjtdpbsh".contains(&word[i - 1]) && after_consonant {
                    cost += SPLIT_DIGRAPH;
                }
                if pending {
                    let glide = GLIDES.contains(dev.chars().next().unwrap());
                    let initial = last == Last::First;
                    // The infinitive ending -नु always joins its stem: बुझ्नु, गर्नु.
                    let infinitive = chunk == b"n" && &word[i + 1..] == b"u";
                    let (halant, bare) = if infinitive {
                        (0, UNUSUAL)
                    } else if initial {
                        (HALANT_INITIAL, BARE_INITIAL)
                    } else if glide {
                        (HALANT_GLIDE, BARE_GLIDE)
                    } else {
                        (HALANT_MID, BARE_MID)
                    };
                    out.push(Step { next: i + size, text: format!("्{dev}"), cost: cost + halant, pending: true, last: Last::Consonant });
                    out.push(Step { next: i + size, text: dev.into(), cost: cost + bare, pending: true, last: Last::Consonant });
                } else {
                    let last = if i == 0 { Last::First } else { Last::Consonant };
                    out.push(Step { next: i + size, text: dev.into(), cost, pending: true, last });
                }
            }
        }
        // A doubled letter may stand for a single consonant, as in "cotton".
        if size == 2 && chunk[0] == chunk[1] && consonant(chunk).is_none() {
            if let Some(options) = consonant(&chunk[..1]) {
                for &(dev, base) in options {
                    let cost = base + DOUBLE_AS_SINGLE;
                    if pending {
                        out.push(Step { next: i + 2, text: format!("्{dev}"), cost: cost + HALANT_MID, pending: true, last: Last::Consonant });
                        out.push(Step { next: i + 2, text: dev.into(), cost: cost + BARE_MID, pending: true, last: Last::Consonant });
                    } else {
                        out.push(Step { next: i + 2, text: dev.into(), cost, pending: true, last: Last::Consonant });
                    }
                }
            }
        }
        if let Some((matra, independent)) = vowel(chunk).filter(|_| chunk != b"ye" || is_vowel_last(last)) {
            let final_letter = chunk[size - 1];
            let vowel_last = if b"iey".contains(&final_letter) {
                Last::VowelI
            } else if b"uo".contains(&final_letter) {
                Last::VowelU
            } else {
                Last::Vowel
            };
            for &(dev, base) in if pending { matra } else { independent } {
                let mut cost = base;
                if !pending && last != Last::Start && chunk != b"ye" {
                    cost += if last == Last::Inherent { HIATUS_AFTER_INHERENT } else { HIATUS };
                }
                if end {
                    // Word-final vowels are usually written long, and a final e is often silent.
                    match (chunk, dev) {
                        (b"a", "ा") => cost = 1,
                        (b"i", "ी") => cost = 0,
                        (b"i", "ि") => cost = 1,
                        (b"e", "") => cost = FINAL_SILENT_E,
                        _ => {}
                    }
                }
                let last = if dev.is_empty() && chunk == b"a" { Last::Inherent } else { vowel_last };
                out.push(Step { next: i + size, text: dev.into(), cost, pending: false, last });
            }
            // A vowel after a vowel may be joined by य or व, as in "tapia" → टापिया.
            if !pending
                && is_vowel_last(last)
                && matches!(chunk, b"a" | b"aa" | b"o" | b"u" | b"e" | b"oo")
            {
                let mut glides = vec![("य", if last == Last::VowelI { YA_AFTER_I } else { YA_AFTER_OTHER })];
                if last == Last::VowelU && matches!(chunk, b"a" | b"aa" | b"e") {
                    glides.push(("व", WA_AFTER_U));
                }
                for (glide, glide_cost) in glides {
                    for &(dev, base) in matra {
                        if dev.chars().count() <= 1 {
                            out.push(Step {
                                next: i + size,
                                text: format!("{glide}{dev}"),
                                cost: base + glide_cost,
                                pending: dev.is_empty(),
                                last: if dev.is_empty() { Last::Consonant } else { Last::Vowel },
                            });
                        }
                    }
                }
            }
        }
        // n (or m before a labial) written as a nasal mark instead of a letter.
        if size == 1
            && i > 0
            && (after_consonant || is_vowel_last(last))
            && !end
            && !b"aeiouynm".contains(&word[i + 1])
            && (chunk == b"n" || (chunk == b"m" && b"pbf".contains(&word[i + 1])))
        {
            out.push(Step { next: i + 1, text: "ं".into(), cost: ANUSVARA, pending: false, last: Last::Nasal });
            out.push(Step { next: i + 1, text: "ँ".into(), cost: CHANDRABINDU, pending: false, last: Last::Nasal });
        }
        if size == 1 && chunk == b"m" && i > 0 && is_vowel_last(last) && !end && b"yrlvwsh".contains(&word[i + 1]) {
            out.push(Step { next: i + 1, text: "ं".into(), cost: ANUSVARA_BEFORE_GLIDE, pending: false, last: Last::Nasal });
        }
    }
}

/// Readings of `word` that `member` accepts, cheapest first. `prefix` prunes readings
/// no accepted word can start with.
pub(super) fn search(word: &str, want: usize, member: impl Fn(&str) -> bool, prefix: impl Fn(&str) -> bool) -> Vec<(u32, String)> {
    let letters = word.as_bytes();
    let mut heap = BinaryHeap::new();
    heap.push(Reverse((0u32, 0usize, String::new(), false, Last::Start)));
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut best = None;
    let mut next = Vec::new();
    let mut visited = 0;
    while let Some(Reverse((cost, i, out, pending, last))) = heap.pop() {
        if visited >= SEARCH_LIMIT || best.is_some_and(|b| cost > b + MARGIN) {
            break;
        }
        visited += 1;
        if i == letters.len() {
            if found.iter().all(|(_, word)| word != &out) && member(&out) {
                found.push((cost, out));
                best.get_or_insert(cost);
                if found.len() >= want {
                    break;
                }
            }
            continue;
        }
        next.clear();
        steps(letters, i, pending, last, &mut next);
        for step in next.drain(..) {
            let text = format!("{out}{}", step.text);
            if !prefix(&text) {
                continue;
            }
            if step.next == letters.len() && step.pending {
                let closed = format!("{text}्");
                if member(&closed) {
                    heap.push(Reverse((cost + step.cost + FINAL_HALANT, step.next, closed, false, Last::Halant)));
                }
            }
            heap.push(Reverse((cost + step.cost, step.next, text, step.pending, step.last)));
        }
    }
    found
}

/// The most likely readings of `word`, whether or not they are known words.
pub(super) fn raw(word: &str, want: usize) -> Vec<(u32, String)> {
    let letters = word.as_bytes();
    let mut beams: Vec<Vec<(u32, String, bool, Last)>> = vec![Vec::new(); letters.len() + 1];
    beams[0].push((0, String::new(), false, Last::Start));
    let mut next = Vec::new();
    for i in 0..letters.len() {
        let mut beam = std::mem::take(&mut beams[i]);
        beam.sort();
        beam.truncate(BEAM_WIDTH);
        for (cost, out, pending, last) in beam {
            next.clear();
            steps(letters, i, pending, last, &mut next);
            for step in next.drain(..) {
                beams[step.next].push((cost + step.cost, format!("{out}{}", step.text), step.pending, step.last));
            }
        }
    }
    let mut finished = std::mem::take(&mut beams[letters.len()]);
    finished.sort();
    let mut result: Vec<(u32, String)> = Vec::new();
    for (cost, out, _, _) in finished {
        if !out.is_empty() && result.iter().all(|(_, word)| word != &out) {
            result.push((cost, out));
            if result.len() >= want {
                break;
            }
        }
    }
    result
}
