---
name: hardware-report
description: Post Chromebook hardware test results on the TillyOS GitHub issue they belong to, redacted, in the standard report format, and update HARDWARE.md if a component's state changed. Use when the owner shares device test output or logs, or asks to record a hardware result.
---

# Record a hardware test result

Follow [AGENTS.md](../../../AGENTS.md) (*Hardware and test results*) and [TESTING.md](../../../TESTING.md#tier-3-real-device).

1. **Find the one issue the result belongs to** (`gh issue list --search "<component>" --state all`) and read its body and comments. Checks made during a fresh installation belong on [#8](https://github.com/macg4dave/TillyOS/issues/8)'s checklist. If no issue fits, open one with the `open-issue` skill.
2. **Decide whether to post.** Post when the result passes or fails an item of the issue's *Done when*, or adds new evidence about a cause. Do not post when:
   - it repeats what the issue or an earlier comment already says ("boot still logs the same warnings");
   - it was run on a setup that cannot meet *Done when*, such as the existing installation for a fresh-installation test, and found nothing new;
   - the same finding is already on another issue. Link that issue instead.
   If you are unsure, tell the owner what you found and ask, rather than posting.
3. **Redact before posting.** Issues are public. Remove passwords, keys, serial numbers, MAC addresses, Wi-Fi network names, IP addresses of private networks, user names and email addresses. Leave out what the owner was doing on the machine beyond what the test needs. Summarise logs instead of pasting them raw. Attach a longer log as a file only after redacting it.
4. **Write the comment** in the [report template](../../../TESTING.md#report-template) format. Keep it short: one line per check, findings before procedure.
   - **Advances:** the *Done when* item this addresses, and whether it is now met. Put this first.
   - Date (absolute) and what was tested: the image SHA-256 for a fresh installation; for an existing installation, its installation date (`stat -c %y /var/log/installer`) and `dpkg-query -W 'tillyos-*'` versions. Never write "digest unavailable" without these.
   - Kernel (`uname -r`), tier and exact commands run.
   - Results: pass, fail, skip, not run or blocked, per check. Short redacted log excerpts.
   - Next step: what the owner runs next, or what remains for *Done when*.
   - The AI tool and model that wrote the report.
5. Post it: `gh issue comment N --body-file …`.
6. **Update the issue** if the result changes the understanding of the problem (a new cause, a corrected trigger, a narrower scope): edit the title and body to match and link the comment. Tick the checklist item if one exists.
7. If the component's state changed, update its one line in [HARDWARE.md](../../../HARDWARE.md) (state plus issue link) in its own commit, pushed directly to `main`.
8. Close the issue only if the owner verified the result on the device and the issue's *Done when* is met. Otherwise leave it open. A failing checklist item gets its own `bug` issue, linked from the checklist.
