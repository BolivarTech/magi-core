#!/usr/bin/env python3
# Author: Julian Bolivar
# Version: 1.0.0
# Date: 2026-09-23
#
# Every SILENT change must be named in the CHANGELOG section of its own version.
#
# A silent change is one that COMPILES the same and behaves differently, so the
# compiler cannot warn and the rustdoc only reaches whoever reads it. The
# CHANGELOG entry is then the ONLY channel that reaches a consumer who matches by
# name -- which is why this floor exists and why it goes ROW BY ROW.
#
# ROW BY ROW, never a bag of tokens: a grep over a flat list lets one row HIDE
# BEHIND another's token. Each row is an independent condition, and a failure
# names the row it failed.
#
# SCOPED to the current version's section. Without scoping, the tokens are found
# in any older entry and the floor passes while THIS version says nothing -- a
# guard approving by looking at the past.
#
# EVERY TOKEN IS AN IDENTIFIER, never a common word. `window` and `finish` would
# be satisfied by ordinary prose ("the context window", "we finish by"), so a
# floor built from them is satisfied by accident.
#
# WHAT THIS DOES NOT DO, said so the floor is not read as wider than it is: a grep
# catches the total omission, not a mention that fails to EXPLAIN. That half stays
# with the person writing the release.
import re
import sys
import tempfile
from pathlib import Path

# (row, kind, tokens)
#   "all"     -> every token must appear somewhere in the version section
#   "cooccur" -> every token must appear inside the SAME subsection
#
# The row LABEL deliberately avoids its own tokens: the self-test builds its
# fixture from these labels, and a label carrying its own token would satisfy the
# search after the token was removed -- a fixture that cannot go red. The
# self-test asserts this for every row.
DISCLOSURES = [
    ("R-9  the http error text stops carrying the body",  "all", ["ProviderError::Http"]),
    ("R-7  redirects are refused, never followed",         "all", ["RedirectRefused"]),
    ("R-10 account refusals are classified apart",         "all", ["RotationKind::AccountRefused"]),
    ("D6   the emitted-side summary key is renamed",       "all", ["emitted_side_summary", "majority_summary"]),
    ("R-12 the CLI provider reads the prompt from a file", "all", ["--system-prompt-file"]),
    ("U2   the auth error text stops carrying the server body", "all", ["ProviderError::Auth"]),
    ("R-10 a lost quorum under an account refusal changes variant", "all", ["MagiError::AccountRefused"]),
    ("R-19 header neutralization moves its two spaces",   "all", ["neutralize_headers"]),
    ("R-23 findings carry and compare a quoted line",     "all", ["Finding::quote"]),
    ("R-21 the strict guard counts the output cap",       "all", ["WindowBelowInputPlusCap"]),
    ("R-22 a context-length 400 stops arriving as http",  "all", ["ProviderError::ContextLengthExceeded"]),
    ("R-24 the default request dialect is renamed",        "all", ["Dialect::MaxCompletionTokens"]),
    ("R-9b an unreadable retry hint is shown by length",   "all", ["RetryAfterUnintelligible"]),
    ("R-9c debug output hides third-party text",           "all", ["body_len"]),
    ("R-16 a configuration error stops arriving as a network error", "all", ["ProviderError::InvalidConfig"]),
]

# Not silent -- the compiler announces them -- but they BREAK a strict build, so
# they reach a consumer as a broken build rather than as a warning. Scoped to the
# `### Deprecated` subsection, which is what keeps a token from satisfying both
# its content row and its deprecation with one mention.
#
# EMPTY for 4.2.0: the release deprecates nothing. The `### Deprecated` heading is
# required ONLY when this list is non-empty; demanding an empty heading would make
# every release without deprecations write a hollow section to satisfy the floor.
DEPRECATIONS = []

DEPRECATED_HEADING = "### Deprecated"

# THE LIST DESCRIBES ONE RELEASE, so it only judges that release. Without this the
# guard demands one release's disclosures from EVERY future version: the next
# release engineer meets a red naming defects that are not theirs, and the two
# cheapest ways out are emptying the list (retiring the guard with no decision) or
# copying the old rows into the new section (a false record). A guard that is red
# by default is a guard that gets ignored.
#
# A DROPPED REQ PRUNES ROWS, and this guard has no mechanism for it -- said here
# because the alternative is a release engineer meeting a red on a CORRECT
# CHANGELOG with nothing in the file to explain it. If a REQ does not land, its
# rows come OUT of this list in the same reported decision that drops it. Pruning
# is mechanical; what is inadmissible is pruning a row whose REQ DID land.
APPLIES_TO = "5.0.0"

# Versions EXAMINED and found to carry no silent change, with the reason. This is
# the deliberate escape from the failure above: a docs-only patch does not need a
# disclosure list, but it does need someone to have said so. An empty mapping is
# the correct state until a release earns an entry.
#
# THE REASON IS REQUIRED, and enforced below rather than requested here. An escape
# that costs one word is the cheapest way to make a red go away, and the cheapest
# escape is the one a hurried person takes at release time -- which is exactly how
# a guard stops guarding. Writing why leaves a record a reviewer can disagree with;
# adding a version to a list leaves nothing.
#
# WHAT THE ENTRY IS CLAIMING, spelled out because the claim is easy to make and hard
# to remember: that this release changes NOTHING a consumer's code would compile
# through unchanged and behave differently under. Not "no API break" -- the compiler
# announces those. A field whose contents change meaning, a count that starts
# excluding duplicates, an error that stops being retryable: those compile fine and
# arrive silently, and this floor exists for them alone.
NO_DISCLOSURES = {}


def version_section(changelog_text, version):
    """The `## [version]` section, up to the next `## [`. ``None`` when absent."""
    start = re.search(r"^## \[%s\]" % re.escape(version), changelog_text, re.M)
    if not start:
        return None
    rest = changelog_text[start.end():]
    nxt = re.search(r"^## \[", rest, re.M)
    return rest[:nxt.start()] if nxt else rest


def present(token, text):
    """Whether ``token`` appears in ``text`` as a whole token, not a substring.

    `in` was the first form and it is a FALSE NEGATIVE waiting to happen: a row
    whose token is `32768` is satisfied by any `327680` anywhere in the section, so
    a release could disclose nothing about the change and the floor would still
    report OK. The tokens are identifiers and numbers, which is exactly the shape
    substring matching gets wrong.

    The boundary is applied per END, not blanket, because several tokens are not
    bare identifiers: `## Completions` starts on a hash and `Retry-After` carries
    a dash. Demanding a word boundary beside a non-word character would never
    match. So each side gets one only when the token's own character there is a
    word character -- which is what `\\b` means, spelled out because `re.escape`
    plus a blanket `\\b` does not survive these tokens.
    """
    pat = re.escape(token)
    if token[:1].isalnum() or token[:1] == "_":
        pat = r"(?<![0-9A-Za-z_])" + pat
    if token[-1:].isalnum() or token[-1:] == "_":
        pat = pat + r"(?![0-9A-Za-z_])"
    return re.search(pat, text) is not None


def subsections(section_text):
    """Split a version section into ``{heading: body}`` by its `###` headings.

    The PREAMBLE -- anything written before the first `###` -- is deliberately not a
    subsection, which puts a structural requirement on whoever writes the CHANGELOG:
    rows and deprecations must live under a heading, not loose at the top. It fails
    CLOSED (the row is reported missing rather than silently accepted), and it is
    said here because an undocumented requirement is one someone meets by accident.
    """
    out = {}
    parts = re.split(r"^(### .*)$", section_text, flags=re.M)
    for i in range(1, len(parts), 2):
        out[parts[i].strip()] = parts[i + 1]
    return out


def check(changelog=Path("CHANGELOG.md"), manifest=Path("Cargo.toml"),
          disclosures=None, deprecations=None):
    """Run the floor. Returns ``(exit_code, lines)``.

    ``disclosures`` and ``deprecations`` default to the module lists; the self-test
    injects synthetic lists to exercise mechanics the current release does not use
    (a "cooccur" row, a non-empty deprecation list).
    """
    disclosures = DISCLOSURES if disclosures is None else disclosures
    deprecations = DEPRECATIONS if deprecations is None else deprecations

    m = re.search(r'^version\s*=\s*"([^"]+)"', manifest.read_text(encoding="utf-8"), re.M) \
        if manifest.is_file() else None
    if not m:
        return 1, ["FAIL: no parseable `version` in %s" % manifest.as_posix()]
    version = m.group(1)

    if version != APPLIES_TO and version not in NO_DISCLOSURES:
        # FAIL, not SKIP. Returning 0 here made this floor DISARM ITSELF on the
        # next version bump: the new version would run it, be told the list
        # describes another release, and pass having checked nothing -- a guard
        # reporting success while the thing it guards is unexamined. It runs on the
        # release path, so the silence would land at the one moment it could not be
        # recovered from.
        #
        # The escape is DELIBERATE rather than silent: a release with no silent
        # changes says so by name in NO_DISCLOSURES.
        return 1, ["FAIL: this disclosure list describes %s and the tree is at %s. "
                   "A release needs its own list: either add one for %s and point "
                   "APPLIES_TO at it, or record %s in NO_DISCLOSURES to state that "
                   "it carries no silent change."
                   % (APPLIES_TO, version, version, version)]
    # THE TWO CANNOT BOTH BE TRUE: with the release's own version in
    # NO_DISCLOSURES, the escape would fire FIRST and return 0 while every
    # disclosure row and deprecation went unchecked. A version that HAS a list
    # cannot simultaneously claim it carries nothing to disclose.
    if APPLIES_TO in NO_DISCLOSURES:
        return 1, ["FAIL: %s is both APPLIES_TO and in NO_DISCLOSURES. A version "
                   "with a disclosure list cannot also declare it has no silent "
                   "change -- one of the two is wrong, and taking the second on "
                   "trust skips every row in the first." % APPLIES_TO]
    if version in NO_DISCLOSURES:
        why = (NO_DISCLOSURES[version] or "").strip()
        if not why:
            return 1, ["FAIL: %s is in NO_DISCLOSURES with no reason. The entry has to "
                       "say WHY the release carries no silent change -- a version added "
                       "to a list is the cheapest way to make this red go away, and an "
                       "escape that costs one word is not a decision." % version]
        return 0, ["OK: %s is recorded as carrying no silent change -- %s"
                   % (version, why)]

    text = changelog.read_text(encoding="utf-8") if changelog.is_file() else ""
    section = version_section(text, version)
    if section is None:
        # FAIL, never PASS by emptiness. An absent section means this version
        # discloses nothing, which is the loudest possible failure of this floor.
        return 1, ["FAIL: %s has no `## [%s]` section -- nothing to check, which is a "
                   "failure and not a pass" % (changelog.as_posix(), version)]

    subs = subsections(section)
    missing = []

    # The disclosure rows are searched against the section MINUS the `### Deprecated`
    # body, so a token that is both a content change and a deprecation cannot satisfy
    # its row from its own deprecation line.
    #
    # BUILT, not subtracted. `section.replace(subs[heading], "")` removes every
    # occurrence of that text, and an EMPTY `### Deprecated` has a body of "\n" --
    # so the subtraction stripped every newline in the section. Concatenation selects
    # what to search instead of deleting what not to, so no content outside the
    # excluded subsection can be touched.
    searchable = [b for h, b in subs.items() if h != DEPRECATED_HEADING]
    body_only = "\n".join(searchable)

    for row, kind, tokens in disclosures:
        if kind == "all":
            gone = [t for t in tokens if not present(t, body_only)]
            if gone:
                missing.append("%s -- missing: %s" % (row, ", ".join(gone)))
        else:
            # The SAME exclusion the `all` rows get: a compound row cannot be
            # satisfied from inside the block that exists to list deprecations.
            if not any(all(present(t, body) for t in tokens)
                       for body in searchable):
                missing.append("%s -- no single subsection carries both: %s"
                               % (row, " AND ".join(tokens)))

    # The heading is required only when there is something to put under it. A
    # release that deprecates nothing is not asked to write a hollow section.
    if deprecations:
        deprecated_body = subs.get(DEPRECATED_HEADING)
        if deprecated_body is None:
            missing.append("`%s` subsection is absent from `## [%s]` -- the %d "
                           "deprecation(s) have nowhere to be named"
                           % (DEPRECATED_HEADING, version, len(deprecations)))
        else:
            for name, token in deprecations:
                # `present`, like the rows above: a deprecation token is an
                # identifier, so the same larger-token false negative applies here.
                if not present(token, deprecated_body):
                    missing.append("deprecation `%s` -- missing `%s` from `%s`"
                                   % (name, token, DEPRECATED_HEADING))

    if missing:
        lines = ["FAIL: %d finding(s) in `## [%s]` -- disclosure rows and deprecations "
                 "are counted together here; each is named below"
                 % (len(missing), version)]
        lines.extend("  " + item for item in missing)
        return 1, lines
    return 0, ["OK: %d disclosure row(s) and %d deprecation(s) named in `## [%s]`"
               % (len(disclosures), len(deprecations), version),
               "NOTE: a grep catches the total omission, not a mention that fails to "
               "explain."]


# ---------------------------------------------------------------------------
# Self-test.
# ---------------------------------------------------------------------------

def _full_section(version=APPLIES_TO, disclosures=None, deprecations=None):
    """A CHANGELOG whose `## [version]` section names every row and deprecation."""
    disclosures = DISCLOSURES if disclosures is None else disclosures
    deprecations = DEPRECATIONS if deprecations is None else deprecations
    body = ["## [%s] - 2026-09-23" % version, "", "### Changed", ""]
    for row, kind, tokens in disclosures:
        if kind == "cooccur":
            continue
        body.append("- %s: %s." % (row, " and ".join("`%s`" % t for t in tokens)))
    compound = [r for r in disclosures if r[1] == "cooccur"]
    if compound:
        body += ["", "### Changed content", ""]
        for row, _kind, tokens in compound:
            body.append("- %s: %s." % (row, " together with ".join("`%s`" % t
                                                                   for t in tokens)))
    if deprecations:
        body += ["", DEPRECATED_HEADING, ""]
        for _name, token in deprecations:
            body.append("- `%s` is deprecated and goes away in the next major." % token)
    body += ["", "## [4.1.0] - 2026-09-14", "", "- older entry"]
    return "\n".join(body) + "\n"


def _row_line(row, tokens):
    """The exact line `_full_section` writes for an "all" row."""
    return "- %s: %s.\n" % (row, " and ".join("`%s`" % t for t in tokens))


def self_test():
    failures = []
    count = [0]

    def report(name, ok, detail):
        count[0] += 1
        print("  [%s] %-58s" % ("ok" if ok else "FAIL", name))
        if not ok:
            failures.append("%s: %s" % (name, detail))

    def case(name, want_code, changelog, want_text=None,
             manifest='version = "%s"\n' % APPLIES_TO, **lists):
        with tempfile.TemporaryDirectory() as tmp:
            cl = Path(tmp) / "CHANGELOG.md"
            mf = Path(tmp) / "Cargo.toml"
            cl.write_text(changelog, encoding="utf-8")
            mf.write_text(manifest, encoding="utf-8")
            code, lines = check(cl, mf, **lists)
            blob = "\n".join(lines)
            ok = code == want_code and (want_text is None or want_text in blob)
            report(name, ok, "code=%s out=%r" % (code, blob))

    full = _full_section()
    row_spelling = next(r for r in DISCLOSURES if r[2] == ["RedirectRefused"])
    row_defaults = next(r for r in DISCLOSURES if "majority_summary" in r[2])
    row_rotation = next(r for r in DISCLOSURES if r[2] == ["RotationKind::AccountRefused"])

    # 0. No label carries its own token. A label that did would keep the fixture
    #    green after the token was removed from it -- a case that cannot go red.
    leaks = ["%s (%s)" % (row, t) for row, _k, tokens in DISCLOSURES
             for t in tokens if present(t, row)]
    report("0  no row label carries its own token", not leaks, "leaks=%r" % leaks)

    # 1. The complete section passes -- with an EMPTY deprecation list and no
    #    `### Deprecated` heading, which is decision (a) on the real lists.
    case("1  complete section, no deprecations, no heading", 0, full, "OK")

    # 2. One single-token row removed -> FAIL naming it.
    case("2  one row missing is named", 1,
         full.replace(_row_line(row_spelling[0], row_spelling[2]), ""),
         row_spelling[0])

    # 3. A multi-token row needs EVERY token: dropping one of the four defaults is
    #    red even though the other three and every other row are present.
    case("3  a multi-token row needs every token", 1,
         full.replace("`majority_summary`", "the old key"),
         "%s -- missing: majority_summary" % row_defaults[0])

    # 4. Tokens only in an OLD section -> FAIL. Without scoping, the floor
    #    approves by looking at the past.
    old_only = full.replace("## [%s] - 2026-09-23" % APPLIES_TO, "## [3.9.0] - 2026-01-01")
    case("4  tokens only in an older section", 1, old_only,
         "has no `## [%s]`" % APPLIES_TO)

    # 5. No section for the current version -> FAIL, not PASS by emptiness.
    case("5  absent version section is a FAILURE", 1,
         "## [4.1.0] - 2026-09-14\n\n- older entry\n", "nothing to check")

    # 6. WHOLE-TOKEN matching at fixture level: the identifier present only inside a
    #    LONGER identifier does not satisfy its row.
    case("6  a token cannot hide inside a larger one", 1,
         full.replace("`RotationKind::AccountRefused`", "`RotationKind::AccountRefusedV2`"),
         "%s -- missing: RotationKind::AccountRefused" % row_rotation[0])

    # 7. The boundary logic per END, directly. A number inside a larger number does
    #    not count; a token that starts on `#` has no start boundary and still counts
    #    after a backtick, but not when a word character follows it; a token with an
    #    inner dash still matches whole.
    ok = (not present("32768", "the suite grew to 327680 tests")
          and present("32768", "the cap moves to 32768 tokens")
          and present("## Completions", "a `## Completions` section")
          and not present("## Completions", "## CompletionsLog")
          and present("Retry-After", "two honoured `Retry-After` waits")
          and not present("Retry-After", "Retry-AfterCap"))
    report("7  per-end boundaries, incl. a token starting with #", ok,
           "boundary matching wrong")

    # 8. The `### Deprecated` body is EXCLUDED from row search: a row whose only
    #    mention sits under that heading is red, even with no deprecations declared.
    moved = full.replace(_row_line(row_spelling[0], row_spelling[2]), "") \
        .replace("## [4.1.0]", "%s\n\n- `RedirectRefused` noted here only.\n\n## [4.1.0]"
                 % DEPRECATED_HEADING)
    case("8  the Deprecated body does not satisfy a row", 1, moved, row_spelling[0])

    # 9. Another version -> FAIL, never SKIP. A skip would disarm the floor on the
    #    next bump: it would pass having checked nothing, on the release path.
    other = "## [9.9.9] - 2027-01-01\n\n### Added\n\n- An ordinary feature.\n"
    case("9  another version FAILS, not skips", 1, other,
         "A release needs its own list", manifest='version = "9.9.9"\n')

    # 10. The deliberate escape works, and an entry with NO REASON is refused.
    saved = dict(NO_DISCLOSURES)
    NO_DISCLOSURES["9.9.9"] = "docs only"
    try:
        case("10 a declared no-disclosure release passes", 0, other,
             "no silent change", manifest='version = "9.9.9"\n')
        NO_DISCLOSURES["9.9.9"] = "   "
        case("10b a no-disclosure entry needs a reason", 1, other,
             "with no reason", manifest='version = "9.9.9"\n')
    finally:
        NO_DISCLOSURES.clear()
        NO_DISCLOSURES.update(saved)

    # 11. The escape cannot be pointed at the version it is escaping FROM.
    saved = dict(NO_DISCLOSURES)
    NO_DISCLOSURES[APPLIES_TO] = "nothing to see here"
    try:
        case("11 APPLIES_TO cannot also claim no disclosures", 1, full,
             "cannot also declare")
    finally:
        NO_DISCLOSURES.clear()
        NO_DISCLOSURES.update(saved)

    # 12. The searched body is BUILT, not subtracted: an empty `### Deprecated`
    #     must not collapse the line structure of everything else.
    dep = "\n".join(["## [%s] - 2026-09-23" % APPLIES_TO, "", "### Changed", "",
                     "- first line", "- second line", "", DEPRECATED_HEADING, ""])
    parts = subsections(dep)
    rebuilt = "\n".join(b for h, b in parts.items() if h != DEPRECATED_HEADING)
    report("12 an empty Deprecated does not collapse lines",
           "- first line\n- second line" in rebuilt, "rebuilt=%r" % rebuilt)

    # --- Mechanics the 4.2.0 list does not use, exercised on SYNTHETIC lists. ---

    # 13. Decision (a), the other half: a NON-EMPTY deprecation list with no heading
    #     is red. Case 1 is its mirror (empty list, no heading, OK).
    synth_dep = [("old_entry_point", "old_entry_point")]
    case("13 deprecations declared, heading absent -> red", 1, full,
         "subsection is absent", deprecations=synth_dep)

    # 14. ...and with the heading and the line present it passes.
    with_dep = _full_section(deprecations=synth_dep)
    case("14 deprecations declared and named -> OK", 0, with_dep, "OK",
         deprecations=synth_dep)

    # 15. A deprecation named only in the body, not under the heading, is red.
    body_only_dep = with_dep.replace(
        "- `old_entry_point` is deprecated and goes away in the next major.\n", "") \
        .replace("### Changed\n\n", "### Changed\n\n- `old_entry_point` is mentioned.\n")
    case("15 a body mention does not satisfy a deprecation", 1, body_only_dep,
         "deprecation `old_entry_point`", deprecations=synth_dep)

    # 16. A deprecation token cannot hide inside a larger one either.
    case("16 a deprecation cannot hide in a larger token", 1,
         with_dep.replace("`old_entry_point`", "`old_entry_point_v2`"),
         "missing `old_entry_point`", deprecations=synth_dep)

    # 17. COOCCUR mode. A compound row needs every token inside ONE subsection --
    #     same subsection, not same line, so a reflowed paragraph still passes.
    synth_rows = [("X-1  a compound change", "cooccur", ["alpha_field", "beta_marker"])]
    compound = _full_section(disclosures=synth_rows)
    case("17 cooccur row in one subsection -> OK", 0, compound, "OK",
         disclosures=synth_rows)
    reflowed = compound.replace("`alpha_field` together with `beta_marker`",
                                "`alpha_field`\n  together with\n  `beta_marker`")
    case("17b cooccur row reflowed across lines -> OK", 0, reflowed, "OK",
         disclosures=synth_rows)
    split = compound.replace(" together with `beta_marker`", "") \
        .replace("### Changed\n\n", "### Changed\n\n- `beta_marker` elsewhere.\n")
    case("17c cooccur tokens split across subsections -> red", 1, split,
         "no single subsection carries both", disclosures=synth_rows)
    in_dep = compound.replace("### Changed content", DEPRECATED_HEADING)
    case("17d cooccur satisfied only under Deprecated -> red", 1, in_dep,
         "no single subsection carries both", disclosures=synth_rows)

    if failures:
        print("\nSELF-TEST FAILED:")
        for line in failures:
            print("  " + line)
        return 1
    print("\nSELF-TEST OK -- %d cases" % count[0])
    return 0


def main():
    if "--self-test" in sys.argv[1:]:
        return self_test()
    code, lines = check()
    for line in lines:
        print(line)
    return code


if __name__ == "__main__":
    sys.exit(main())
