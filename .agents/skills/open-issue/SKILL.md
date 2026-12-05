---
name: open-issue
description: Open a TillyOS GitHub issue with the repository's conventions - problem statement, evidence links, a "Done when" line, one type label, area labels and the right milestone. Use when work uncovers a bug, follow-up, test or upstream report, or when issue-like content is found in a doc.
---

# Open a TillyOS issue

Follow [AGENTS.md](../../../AGENTS.md), section *Tracking work*.

1. **Search first:** `gh issue list --search "<words>" --state all`. If an issue covers it, comment there or add a checklist item instead of opening a new one.
2. **Check that it is an issue.** Don't open one when:
   - the check happens during a test run that already has an issue. Add it to that issue's checklist instead (fresh-installation checks go on [#8](https://github.com/macg4dave/TillyOS/issues/8));
   - it has no effect on users and needs no action (log noise with no known effect, a value that is already correct). Mention it in the report it came from;
   - it is a question or a design idea with no decision yet. Put it in [Discussions](https://github.com/macg4dave/TillyOS/discussions), or ask the owner.
3. Write the body:
   - **Problem:** what is wrong or missing, in a few sentences. Say who it affects (new installations, upgraded installations, the owner's machine only).
   - **Evidence:** links to files and lines on `main` (`https://github.com/macg4dave/TillyOS/blob/main/path#L10`), commits, CI runs or other issues. Say what the evidence was gathered on (image SHA-256, or the existing installation's date and `tillyos-*` package versions). Summarise logs; never paste passwords, keys, serial numbers, Wi-Fi network names, email addresses or raw logs that may contain them.
   - **Owner decision needed:** if the fix needs one (installer security posture, dropping a feature, a design choice), say so in bold and list the options.
   - **Done when:** one line describing the observable result that closes it, and where it is observed.
4. Labels: exactly one of `bug`, `enhancement`, `documentation`, or `hardware` for a device test that has not found a defect; one or more `area: …`; `security` or `upstream` where they apply. A new label needs an entry in [docs/REPOSITORY-SETTINGS.md](../../../docs/REPOSITORY-SETTINGS.md).
5. Milestone: `0.5.x beta fixes` (affects beta testers now), `1.0.0` (release gate), or none.
6. Create it: `gh issue create --title "…" --body-file … --label … [--milestone …]`.
7. Security vulnerabilities never go in a public issue: tell the owner to use a [security advisory](https://github.com/macg4dave/TillyOS/security/advisories/new).
8. If the content came from a doc, replace it there with a full-URL link to the issue (`[#N](https://github.com/macg4dave/TillyOS/issues/N)`).
9. Tell the owner the issue number and title.
