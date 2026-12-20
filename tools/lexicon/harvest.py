"""Harvest beresta's default lexicon from Wikidata.

Wikidata's data is public domain (CC0), so the words it yields may ship with
beresta. Three lists are made, a word to a line, each with the endings it takes
after a slash in the en_US dictionary's own letters:

- ``mathematics.txt``: words of the English labels of theorems, concepts, and
  objects of mathematics, and of the items its branches study;
- ``physics.txt``: the same for laws, quantities, phenomena, and particles of
  physics, and the items its branches study;
- ``scientists.txt``: the family names of physicists, mathematicians, and
  astronomers.

The verbs a subject's nouns come from are added too, renormalize from
renormalization, since the prose says renormalized as often as the noun.

Only items with an English Wikipedia article are taken, which keeps out the
long tail of entries no reader would meet, and only words beresta's English
dictionary does not already know are kept. The dictionary is asked through
the engine's ``unknown_words`` example, so the lists are judged against
exactly the dictionary beresta spells with.

Run from the repository root, with the network:

    uv run python tools/lexicon/harvest.py [labels.json]

Given a file, the labels harvested are kept in it, and read from it on the
next run, so the filters can be refined without asking Wikidata again.

and review the lists before committing them.
"""

import json
import re
import subprocess
import sys
import time
import unicodedata
import urllib.parse
import urllib.request
from collections import Counter
from pathlib import Path

ENDPOINT = "https://query.wikidata.org/sparql"
AGENT = "beresta-lexicon/0.1 (a spelling word list; run by hand)"
FOLDER = Path("assets/lexicon/defaults")

# An item counts when it has an English Wikipedia article.
ENGLISH_ARTICLE = """
  ?article schema:about ?item ;
           schema:isPartOf <https://en.wikipedia.org/> .
"""

# The kinds of item whose names are the words of a subject, by the classes
# they are instances of, and the branches whose studied items count too.
SUBJECTS = {
    "mathematics": {
        "classes": [
            "Q65943",  # theorem
            "Q24034552",  # mathematical concept
            "Q17736",  # axiom
            "Q246672",  # mathematical object
            "Q1936384",  # branch of mathematics
            "Q11348",  # function
            "Q319141",  # conjecture
            "Q748349",  # mathematical structure
            "Q205464",  # algebraic structure
            "Q11345",  # equation
            "Q11214",  # differential equation
            "Q186509",  # mathematical constant
        ],
        "fields": [
            "Q395",  # mathematics
            "Q1936384",  # branch of mathematics
        ],
        # An item the reference works of mathematics have an entry for.
        "references": [
            "P2812",  # MathWorld
            "P4215",  # nLab
            "P7554",  # Encyclopedia of Mathematics
            "P7726",  # PlanetMath
            "P6781",  # ProofWiki
        ],
    },
    "physics": {
        "classes": [
            "Q107715",  # physical quantity
            "Q214070",  # physical law
            "Q1293220",  # physical phenomenon
            "Q22675015",  # type of quantum particle
            "Q43116",  # elementary particle
            "Q177013",  # subatomic particle
            "Q3366856",  # composite particle
            "Q10888573",  # hypothetical particle
            "Q1047683",  # quasiparticle
            "Q173227",  # physical constant
            "Q9357058",  # physical theory
            "Q4162444",  # branch of physics
        ],
        "fields": [
            "Q413",  # physics
            "Q4162444",  # branch of physics
        ],
        "references": [],
    },
}

# Words a review of the harvest found to be no term of the subject: foreign
# words that slipped in through a label, British spellings the American
# dictionary rightly flags, and oddities.
EXCLUDED = {
    "boehmians",
    "channelling",
    "clélies",
    "desservant",
    "equaliser",
    "glugging",
    "cauchy",
    "kamea",
    "kundalini",
    "maxddbs",
    "modus",
    "neighbourhood",
    "quippian",
    "stufe",
    "tollens",
    "washboarding",
}

# Occupations whose holders' family names are kept.
OCCUPATIONS = [
    "Q169470",  # physicist
    "Q19350898",  # theoretical physicist
    "Q170790",  # mathematician
    "Q11063",  # astronomer
    "Q752129",  # astrophysicist
]
# A name is kept only when its bearer is known in this many languages.
NAMES_SITELINKS = 3
# How many names' labels one query asks for.
NAMES_BATCH = 1000

# A word is a run of letters, as a writer's text splits: ``Navier-Stokes``
# into two, and a possessive ``'s`` left off.
WORD = re.compile(r"[^\W\d_]+", re.UNICODE)
POSSESSIVE = re.compile(r"['’]s\b")

# Adjectival and uncountable endings: such words take no plural.
WITHOUT_PLURAL = (
    "ic",
    "ics",
    "al",
    "ous",
    "ive",
    "ary",
    "ar",
    "ed",
    "ing",
    "ly",
    "ness",
    "ism",
    "ity",
    "ogy",
)


def query(text: str) -> list[dict[str, str]]:
    """The rows of a SPARQL query, each a mapping of variable to value."""
    data = urllib.parse.urlencode({"query": text, "format": "json"}).encode()
    request = urllib.request.Request(
        ENDPOINT,
        data=data,
        headers={"User-Agent": AGENT, "Accept": "application/sparql-results+json"},
    )
    rows = None
    started = time.monotonic()
    for attempt in range(4):
        try:
            with urllib.request.urlopen(request, timeout=120) as response:
                bindings = json.load(response)["results"]["bindings"]
            rows = [{key: value["value"] for key, value in row.items()} for row in bindings]
            print(f"  {len(rows)} rows in {time.monotonic() - started:.0f}s", file=sys.stderr)
            break
        except (OSError, ValueError) as error:
            # A query cut short by the service's time limit is cut-off JSON.
            print(f"  retrying after {error}", file=sys.stderr)
            time.sleep(10 * (attempt + 1))
    # A query that never answers would quietly shrink a list; stop instead.
    if rows is None:
        raise SystemExit("Wikidata did not answer a query; nothing was written")

    return rows


def subject_labels(subject: dict[str, list[str]]) -> list[str]:
    """The English labels of the items of a subject: the items of its
    classes and their subclasses, the items its fields study, and the items
    its reference works have an entry for."""
    classes = " ".join(f"wd:{name}" for name in subject["classes"])
    fields = " ".join(f"wd:{name}" for name in subject["fields"])
    by_class = f"""
    SELECT DISTINCT ?label WHERE {{
      VALUES ?class {{ {classes} }}
      {{ ?item wdt:P31 ?class }} UNION {{ ?item wdt:P279 ?class }}
      {ENGLISH_ARTICLE}
      ?item rdfs:label ?label . FILTER (lang(?label) = "en")
    }}"""
    by_field = f"""
    SELECT DISTINCT ?label WHERE {{
      VALUES ?kind {{ {fields} }}
      {{ ?field wdt:P31 ?kind }} UNION {{ ?field wdt:P279 ?kind }} UNION {{ VALUES ?field {{ {fields} }} }}
      ?item wdt:P2579 ?field .
      {ENGLISH_ARTICLE}
      ?item rdfs:label ?label . FILTER (lang(?label) = "en")
    }}"""
    references = " ".join(f"wdt:{name}" for name in subject["references"])
    by_reference = f"""
    SELECT DISTINCT ?label WHERE {{
      VALUES ?reference {{ {references} }}
      ?item ?reference ?entry .
      {ENGLISH_ARTICLE}
      ?item rdfs:label ?label . FILTER (lang(?label) = "en")
    }}"""
    texts = [by_class, by_field] + ([by_reference] if references else [])
    labels = [row["label"] for text in texts for row in query(text)]

    return labels


def family_names() -> list[str]:
    """The English labels of the family names of well-known scientists:
    the names asked for one occupation at a time, and their labels in
    batches, so that every query stays within the service's time limit."""
    entities = set()
    for occupation in OCCUPATIONS:
        text = f"""
        SELECT DISTINCT ?name WHERE {{
          ?person wdt:P106 wd:{occupation} ;
                  wikibase:sitelinks ?links ;
                  wdt:P734 ?name .
          FILTER (?links >= {NAMES_SITELINKS})
        }}"""
        entities.update(row["name"].rsplit("/", 1)[-1] for row in query(text))
    ordered = sorted(entities)
    names = []
    for start in range(0, len(ordered), NAMES_BATCH):
        batch = " ".join(f"wd:{entity}" for entity in ordered[start : start + NAMES_BATCH])
        text = f"""
        SELECT ?label WHERE {{
          VALUES ?name {{ {batch} }}
          ?name rdfs:label ?label . FILTER (lang(?label) = "en")
        }}"""
        names.extend(row["label"] for row in query(text))

    return names


def words_of(labels: list[str]) -> Counter:
    """Every word of the labels, counted by how many labels hold it."""
    counts = Counter()
    for label in labels:
        plain = POSSESSIVE.sub("", unicodedata.normalize("NFC", label))
        counts.update(set(WORD.findall(plain)))

    return counts


def is_word(word: str) -> bool:
    """Whether a run is worth a place: four letters or more, letters only,
    not all capitals, and in a Latin script."""
    is_latin = all("LATIN" in unicodedata.name(letter, "") for letter in word if letter.isalpha())

    return len(word) >= 4 and word.isalpha() and not word.isupper() and is_latin


def terms(labels: list[str]) -> set[str]:
    """The words of a subject's labels worth keeping: a label of one word is
    the name of the thing itself, and a word of a longer label must recur."""
    # A label of one word keeps its case: a capitalized one may be a proper
    # noun, and taking it in lowercase would let the lowercase slip pass.
    single = {label for label in labels if WORD.fullmatch(label) and is_word(label)}
    counts = words_of(labels)
    recurring = {word for word, count in counts.items() if count >= 2 and is_word(word)}
    kept = (single | recurring) - EXCLUDED
    lower = {word for word in kept if word.islower()}
    # A word seen both capitalized and in lowercase is kept in lowercase,
    # which also takes the capitalized form; a plural whose singular is kept
    # is taken by the singular's endings.
    folded = {
        word
        for word in kept
        if (word.islower() or word.lower() not in lower)
        and not (word.endswith("s") and word[:-1] in kept)
    }

    return folded


def flagged(word: str, is_surname: bool) -> str:
    """The word with its endings: a surname, or a name of a term, takes the
    possessive, a noun the plural and possessive, an adjective neither. A
    term named for someone, as Lagrangian is, is a noun."""
    lower = word.lower()
    is_name = word[:1].isupper()
    is_noun = not lower.endswith(WITHOUT_PLURAL) and not lower.endswith("s")
    if is_surname:
        flags = "/M"
    elif lower.endswith("ian"):
        flags = "/SM"
    elif is_name:
        flags = "/M"
    elif is_noun:
        flags = "/SM"
    else:
        flags = ""

    return word + flags


# British spellings and their American forms, so a word the dictionary
# knows in its American spelling is not taken in its British one.
AMERICAN = [
    ("metre", "meter"),
    ("our", "or"),
    ("ise", "ize"),
    ("ae", "e"),
    ("oe", "e"),
    ("ll", "l"),
]


# Parts of a word that mark a British spelling outright.
BRITISH = ("metre", "isation")


def unknown(words: set[str]) -> set[str]:
    """The words beresta's English dictionary does not know, in their own
    spelling or in an American one."""
    # Names are left as they are: Noether is no British nether.
    variants = {
        word: {word.replace(british, american) for british, american in AMERICAN} - {word}
        if word.islower()
        else set()
        for word in words
    }
    asked = set(words).union(*variants.values())
    lacking = lacks(asked)
    # A British spelling is left out even when the dictionary lacks both.
    is_british = {
        word for word in words if word.islower() and any(part in word for part in BRITISH)
    }
    kept = {word for word in words if word in lacking and variants[word] <= lacking} - is_british

    return kept


def lacks(words: set[str]) -> set[str]:
    """The words beresta's English dictionary does not take as written."""
    result = subprocess.run(
        ["cargo", "run", "-q", "-p", "beresta", "--example", "unknown_words"],
        input="\n".join(sorted(words)),
        capture_output=True,
        text=True,
        check=True,
    )

    return set(result.stdout.split())


# Noun endings and the verbs they come from, with the verb's past: the
# nouns of a subject name what its verbs do, and the prose uses the verbs.
VERBS = [
    ("ization", "ize", "ized"),
    ("izable", "ize", "ized"),
    ("ification", "ify", "ified"),
    ("ifiable", "ify", "ified"),
]


def verbs_of(words: set[str]) -> set[str]:
    """The verbs the subject's words come from (quantize from quantization,
    diagonalize from diagonalizable) whose past the dictionary lacks, to be
    taken with their endings. Only the endings that always come from a verb
    are followed: an `-ation` noun may have none, as cryopreservation has
    no cryopreservate."""
    pasts = {}
    for word in (word for word in words if word.islower()):
        ending = next((verb for verb in VERBS if word.endswith(verb[0])), None)
        if ending is not None:
            noun_ending, verb_ending, past_ending = ending
            stem = word[: len(word) - len(noun_ending)]
            pasts[stem + past_ending] = stem + verb_ending
    found = {pasts[past] for past in lacks(set(pasts))}

    return found


def write(
    name: str,
    heading: str,
    words: set[str],
    are_surnames: bool = False,
    verbs: frozenset[str] = frozenset(),
) -> None:
    """Writes a list, sorted without regard to case, under a heading; a verb
    takes the past, the third person, and the present participle."""
    lines = sorted(
        [flagged(word, are_surnames) for word in words - verbs] + [f"{verb}/DSG" for verb in verbs],
        key=lambda line: (line.lower(), line),
    )
    text = f"# {heading}\n# Harvested from Wikidata (CC0) by tools/lexicon/harvest.py.\n"
    (FOLDER / name).write_text(text + "\n".join(lines) + "\n")
    print(f"{name}: {len(lines)} words")


def labels_of(cache: Path | None) -> dict[str, list[str]]:
    """The labels of each subject and the family names, from Wikidata, or
    from `cache` when an earlier run left them there, so the filters can be
    refined without asking again."""
    if cache is not None and cache.is_file():
        labels = json.loads(cache.read_text())
    else:
        labels = {}
        for subject_name, subject in SUBJECTS.items():
            print(f"harvesting {subject_name}", file=sys.stderr)
            labels[subject_name] = subject_labels(subject)
        print("harvesting names", file=sys.stderr)
        labels["names"] = family_names()
        if cache is not None:
            cache.write_text(json.dumps(labels))

    return labels


def main() -> None:
    cache = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    labels = labels_of(cache)
    found = {name: terms(labels[name]) for name in SUBJECTS}
    lists = {name: unknown(found[name]) for name in SUBJECTS}
    verbs = {name: frozenset(verbs_of(found[name])) for name in SUBJECTS}
    verbs["physics"] -= verbs["mathematics"]
    names = {word for word in words_of(labels["names"]) if is_word(word) and word[:1].isupper()}
    # A word already in a subject's list is not repeated among the names.
    taken = lists["mathematics"] | lists["physics"]
    lists["physics"] -= lists["mathematics"]
    lists["scientists"] = unknown(names) - taken

    write(
        "mathematics.txt",
        "The words of mathematics.",
        lists["mathematics"],
        verbs=verbs["mathematics"],
    )
    write("physics.txt", "The words of physics.", lists["physics"], verbs=verbs["physics"])
    write(
        "scientists.txt",
        "The family names of physicists and mathematicians.",
        lists["scientists"],
        are_surnames=True,
    )


if __name__ == "__main__":
    main()
