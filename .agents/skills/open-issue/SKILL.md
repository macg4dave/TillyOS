---
name: open-issue
description: Open a TillyOS GitHub issue with the repository's conventions - problem statement, evidence links, a "Done when" line, one type label, area labels and the right milestone. Use when work uncovers a bug, follow-up, test or upstream report, or when issue-like content is found in a doc.
---

# Open a TillyOS issue

Follow [AGENTS.md](../../../AGENTS.md), section *Tracking work*.

1. Search first: `gh issue list --search "<words>" --state all`. If an issue exists, comment on it instead.
2. Write the body:
   - **Problem:** what is wrong or missing, in a few sentences.
   - **Evidence:** links to files and lines on `main` (`https://github.com/macg4dave/TillyOS/blob/main/path#L10`), commits, CI runs or other issues. Summarise logs; never paste passwords, keys, serial numbers, Wi-Fi network names, email addresses or raw logs that may contain them.
   - **Done when:** one line describing the observable result that closes it.
3. Labels: exactly one of `bug`, `enhancement`, `documentation`; one or more `area: …`; `security` or `upstream` where they apply. A new label needs an entry in [docs/REPOSITORY-SETTINGS.md](../../../docs/REPOSITORY-SETTINGS.md).
4. Milestone: `0.5.x beta fixes` (affects beta testers now), `1.0.0` (release gate), or none.
5. Create it: `gh issue create --title "…" --body-file … --label … [--milestone …]`.
6. Security vulnerabilities never go in a public issue: tell the owner to use a [security advisory](https://github.com/macg4dave/TillyOS/security/advisories/new).
7. If the content came from a doc, replace it there with a full-URL link to the issue (`[#N](https://github.com/macg4dave/TillyOS/issues/N)`).
8. Tell the owner the issue number and title.
