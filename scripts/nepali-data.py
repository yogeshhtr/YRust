"""Makes plugins/wintools/data/*.txt, the word lists of Nepali typing in Notepad, from a checkout of
https://github.com/anuphunt/nep-type:  python scripts/nepali-data.py <checkout>

Left out on purpose: its language model and the word lists made from Aksharantar, whose rights are not settled.
Sources and licences: plugins/wintools/data/NOTICES.md"""
import json, math, pathlib, sys

src = pathlib.Path(sys.argv[1]) / "engine/data"
out = pathlib.Path(__file__).resolve().parent.parent / "plugins/wintools/data"
MIN_COUNT = 12   # a Nepali word seen less often in Nepali Wikipedia is not listed
MIN_ENGLISH = 62 # ten times the log10 of the word's count in English books


def rows(name):
    text = (src / name).read_text(encoding="utf-8")
    return [l.split("\t") for l in text.splitlines() if l and not l.startswith("#")]


def write(name, lines):
    (out / name).write_text("\n".join(sorted(lines, key=lambda l: l.encode())) + "\n", encoding="utf-8", newline="\n")


# a word and one character for how common it is: '0' + twice the natural logarithm of its count
write("ne-words.txt", [w + chr(48 + round(2 * math.log(int(n)))) for w, n in rows("trusted-words.tsv") if int(n) >= MIN_COUNT])

pref = json.loads((src / "common-spelling-preferences.json").read_text(encoding="utf-8"))
spell = dict(pref["spellings"])
# the everyday chat words NepType tests itself with come first
for line in (src.parent.parent / "shared/fixtures/common-words.tsv").read_text(encoding="utf-8").splitlines():
    roman, *words = line.split("\t")
    spell[roman] = words + [w for w in spell.get(roman, []) if w not in words]
spell |= {"aaunus": ["आउनुस्"], "janus": ["जानुस्"], "khayena": ["खाएन"]}
write("ne-spell.txt", [k + "\t" + " ".join(v) for k, v in spell.items() if k.isascii() and k.isalpha() and not any(" " in s for s in v)])

common = {r[0] for r in rows("english-common-words.txt")}
seen = {r[0]: int(r[1]) for r in rows("english-suggestions.tsv")}
keep = {w for w in common if seen.get(w, 0) >= MIN_ENGLISH} | {r[0] for r in rows("english-everyday-words.txt")}
write("en-words.txt", [w for w in keep if w.isascii() and w.isalpha() and w not in spell])
