---
name: prepare-release
description: Prepare a TillyOS release - check readiness, check package versions, turn CHANGELOG Unreleased into release notes - and only start the Release workflow after the owner confirms. Only when the owner explicitly asks to prepare or cut a release.
disable-model-invocation: true
---

# Prepare a TillyOS release

[docs/RELEASING.md](../../../docs/RELEASING.md) is the procedure. This skill prepares everything, then **stops and asks the owner before anything is built, tagged or published.**

1. Confirm the version with the owner: `X.Y.Z-beta.N` for a beta (pre-release, keeps the `TILLYOSLOG` log volume, never latest) or `X.Y.Z` for stable (signed, latest). A new version starts at `beta.1`; a beta of `X.Y.Z` is refused once `X.Y.Z` is released.
2. Readiness: list open issues in the release's milestone (`gh issue list --milestone …`) and the hardware smoke test evidence for the image to be released (install, boot, log in, Wi-Fi, sound, suspend, kernel update). Missing evidence blocks a 1.0+ release; for a beta it must appear under *Known issues*.
3. On `main` (no pull request):
   - `debian/changelog`: bump the independent `YYYY.M.D.N` core package version if package contents changed.
   - `CHANGELOG.md`: rename `## Unreleased` to `## VERSION`, add a new empty `## Unreleased` above it, write a short user-facing summary with *Known issues*, and use absolute `https://github.com/macg4dave/TillyOS/blob/vVERSION/…` links. A stable section sums up all changes since the previous stable release, including its betas.
   - Check redistribution notices for anything new on the medium.
4. Run `cargo run --locked --bin tillyos -- release check VERSION` and the `run-checks` skill. Commit and push to `main`: the release is built from `main` as it is when the workflow starts.
5. **Ask the owner** before running `gh workflow run release.yml -f version=VERSION`. It only creates a draft release. Follow it with `gh run watch`, then give the owner the draft's download and hardware test steps.
6. **Ask the owner again**, after they report the draft's image passed on the hardware, before running `gh workflow run release-publish.yml -f version=VERSION`. Never publish a draft that has not passed.
7. After the release, list the *After the release* steps from RELEASING.md and do the documentation ones, committed to `main`. Starting the next `~dev1` version is part of that.
