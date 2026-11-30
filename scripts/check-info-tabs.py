#!/usr/bin/env python3
"""Fail when an info panel's tab strip is wider than the modal that holds it.

SECTIONS ARE PERMITTED. Until 2026-11-30 this script enforced "no sections at
all": any panel whose `InfoSection` bodies were string literals failed and was
told to fold them into the body. That prohibition is lifted. What is kept is
the only part of it that was about rendering rather than taste - a strip that
does not fit the modal - and that now governs every panel again rather than
just the one exempted from the ban.

The argument the ban rested on is still worth knowing, because it is the
reason to think before adding a strip rather than a reason the check should
stop you: a tab hides text the reader could already see, so it is a click
that buys nothing unless the panel genuinely has more to say than a screen
holds. Measured when the ban went in, the largest panel held 2009 characters
across its tabs - about eighteen lines at the modal's width - so none of the
53 then in the corpus needed a strip. That is an argument for writing short
panels, not for the component's `sections` being unreachable.

THE BUDGET IS DERIVED FROM THE MODAL'S GEOMETRY, not from the worst panel
that happens to exist. `InfoButton`'s strip is `flex-nowrap overflow-x-auto`:
too many tabs, or headings written as sentences, and it scrolls sideways. The
component keeps its own scroller so the tabs stay reachable, but a strip that
needs scrolling is a panel the reader has to work to see all of, and the
headings are the cheap thing to change.

From the generated stylesheet, `.tab` is `--tab-p: .75rem` (24px of padding
per tab) at `font-size: .875rem`, and the modal is
`max-w-lg sm:max-w-2xl lg:max-w-3xl` with `p-5`, so its content box is
472 / 632 / 728px. Taking the middle one - below `sm` the window is genuinely
narrow and scrolling is the acknowledged fallback - and ~7px per character at
14px:

    width ~= 7 * cost - 11 * tabs      where cost = chars + 5 per tab

632px lands at cost ~95 for three to five tabs, which is the cap below. The
corpus median was 62 when it was last measured, so this is a CEILING AND NOT
A TARGET: a panel sitting at 94 is one heading away from failing and reads as
a scroll bar waiting to happen.

The 7px figure is an ESTIMATE from the font size, not a measurement; the
docstring says so rather than pretending otherwise. To check it, paste
scripts/measure-info-tabs.js into the console on a page with an info panel.

NOT RESTORED WITH THE SECTIONS: MIN_TABS and FLOOR, which failed a strip for
being too thin rather than too wide, and GRANDFATHERED, whose eleven names
all lost their strips before the ban and which would be a list of nothing.
Those were separate prohibitions on tabs and lifting the ban does not bring
them back. A body that is not a string literal is measured like any other -
it has headings, which is all the width budget reads.
"""

import re
import sys
from pathlib import Path

BUDGET = 95
PER_TAB = 5
ROOT = Path(__file__).resolve().parent.parent / "frontend" / "fro" / "src"


# Heading, then either a string-literal body or anything else (an expression,
# which cannot be measured). re.DOTALL is REQUIRED and is not decoration:
# `\\.` has to match a backslash followed by a newline, which is how every
# multi-line literal in this corpus is wrapped. Without it the match stops at
# the first line continuation and every long body measures as its first line -
# a mistake already made once while auditing this prose.
SECTION = re.compile(
    r'InfoSection::new\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*'
    r'(?:"((?:[^"\\]|\\.)*)"|([^,)]+))',
    re.DOTALL,
)


def unwrap(literal):
    """The rendered text of a Rust string literal, for length only."""
    # A line continuation and the indent that follows it render as nothing.
    text = re.sub(r"\\\n\s*", "", literal)
    text = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m.group(1), 16)), text)
    return text.replace('\\"', '"').replace("\\'", "'").replace("\\\\", "\\")


def panels():
    """Every `sections: vec![...]` block, as (file, line, [(heading, body)]).

    `body` is None where the section's text is an expression rather than a
    literal, so a caller can tell "nothing there" from "not measurable".
    """
    for path in sorted(ROOT.rglob("*.rs")):
        text = path.read_text()
        for match in re.finditer(r"sections:\s*vec!\[", text):
            depth, i = 1, match.end()
            while depth and i < len(text):
                if text[i] == "[":
                    depth += 1
                elif text[i] == "]":
                    depth -= 1
                i += 1
            block = text[match.end() : i]
            sections = [
                (unwrap(m.group(1)), None if m.group(2) is None else unwrap(m.group(2)))
                for m in SECTION.finditer(block)
            ]
            if sections:
                line = text.count("\n", 0, match.start()) + 1
                yield path, line, sections


def main() -> int:
    over = []
    measured = 0
    worst = 0
    for path, line, sections in panels():
        headings = [h for h, _ in sections]
        cost = sum(len(h) for h in headings) + PER_TAB * len(headings)
        measured += 1
        if cost <= BUDGET:
            worst = max(worst, cost)
        else:
            over.append((cost, path, line, headings))

    if not over:
        print(
            f"info tabs: ok - {measured} tabbed panel(s), "
            f"worst {worst} against budget {BUDGET}"
        )
        return 0

    for cost, path, line, headings in sorted(over, reverse=True):
        rel = path.relative_to(ROOT.parent.parent.parent)
        print(f"{rel}:{line}: tab strip costs {cost}, budget {BUDGET}")
        for h in sorted(headings, key=len, reverse=True):
            print(f"    {len(h):3}  {h}")
        print("    shorten the headings - the explanation belongs in the body")

    return 1


if __name__ == "__main__":
    sys.exit(main())
