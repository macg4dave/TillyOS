---
name: hardware-report
description: Post Chromebook hardware test results on the TillyOS GitHub issue they belong to, redacted, in the standard report format, and update HARDWARE.md if a component's state changed. Use when the owner shares device test output or logs, or asks to record a hardware result.
---

# Record a hardware test result

Follow [AGENTS.md](../../../AGENTS.md) (*Hardware and test results*) and [TESTING.md](../../../TESTING.md#tier-3-real-device).

1. Find the issue the test belongs to (`gh issue list --search "<component>" --state all`). If there is none, open one with the `open-issue` skill.
2. **Redact before posting.** Issues are public. Remove passwords, keys, serial numbers, MAC addresses, Wi-Fi network names, IP addresses of private networks, user names and email addresses. Summarise logs instead of pasting them raw. Attach a longer log as a file only after redacting it.
3. Write the comment in the [report template](../../../TESTING.md#report-template) format:
   - Date (absolute), commit or image SHA-256, kernel (`uname -r`)
   - Environment and hardware
   - Tier and exact commands run
   - Observed results: pass, fail, skip, not run or blocked, per check
   - Short redacted log excerpts
   - Remaining risk and recovery
   - Verdict, and the AI tool and model that wrote the report
4. Post it: `gh issue comment N --body-file …`.
5. If the component's state changed, update its one line in [HARDWARE.md](../../../HARDWARE.md) (state plus issue link) in its own commit, pushed directly to `main`.
6. Close the issue only if the owner verified the result on the device and the issue's *Done when* is met. Otherwise leave it open and say what is still needed.
