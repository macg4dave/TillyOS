# Magneton kernel releases

APT follows the `tillyos-kernel-magneton` metapackage. The signed TillyOS archive
provides the reviewed Debian image, modules, headers and build tools.
The metapackage also carries the matching audio and SVS DKMS sources. APT can
continue updating ordinary Debian packages while a kernel candidate is under
test. Kernel security updates use the same release path.

## Existing installations

After the baseline appears in the signed TillyOS archive, refresh APT and
simulate the transition before applying it. The running kernel and its
versioned image and modules should stay installed.

```sh
sudo apt update
apt -s install tillyos-kernel-magneton linux-base-arm64- linux-image-arm64- linux-modules-arm64- linux-headers-arm64-
sudo apt install tillyos-kernel-magneton linux-base-arm64- linux-image-arm64- linux-modules-arm64- linux-headers-arm64-
sudo rm -f /etc/apt/preferences.d/tillyos-kernel-backports
apt policy tillyos-kernel-magneton
```

On a machine already running a newer kernel than the published baseline,
review the resulting package versions and boot slots before migrating.

## Make a candidate

The release workflow checks the signed Debian and TillyOS APT indexes daily.
It also runs when the kernel inputs change on `main`. A newer Debian build is
reported for review. An unpublished, reviewed version on `main` starts the
candidate pipeline automatically.

1. Update the installer kernel and DVD locks for the Debian build under review.
   Update the exact dependencies in `debian/control`, review the DKMS sources
   against that kernel, and increment the package version in
   `debian/changelog`. Keep fixes whose upstream equivalents are still absent.
   Bump the DKMS module version whenever its source or patches change.
2. Open the **Magneton kernel release** run. It checks the APT policy, builds
   the package, verifies the Debian packages against the DVD lock and builds
   the DKMS modules against the candidate headers. It uploads
   `magneton-test-apt`, a complete APT repository signed with a temporary key
   whose public half is included in the artifact.
3. On the dedicated Magneton, extract the test repository to a world-readable
   directory such as `/srv/magneton-test`. Keep the test key scoped to this
   source on the test machine:

   ```text
   deb [signed-by=/srv/magneton-test/tillyos-archive-keyring.asc] file:/srv/magneton-test trixie main
   ```

   Add that line to `/etc/apt/sources.list.d/magneton-test.list`, then use
   `sudo apt update` and `sudo apt upgrade`. For the first baseline, use the
   migration transaction above with this test source configured. Record the
   package plan, DKMS status and Depthcharge slots before and after reboot.
   Exercise speakers, microphone, Wi-Fi, CPU frequency scaling, SVS and the
   fallback boot. Verify the old kernel can still load its modules after the
   upgrade. An in-place Debian revision can share an ABI with the old kernel,
   so the old boot slot can still share its on-disk modules. Check that case
   explicitly before approving such a release.
4. Approve the **magneton-hardware** deployment in the same run after the
   physical tests pass. Include the test report location in the approval
   comment. The job checks the original candidate's manifest and passes the
   exact packages to the signed archive publisher. Remove the temporary test
   source from the device when the test is over.

The Magneton package checks for the built-in keyboard before Debian's
Depthcharge service marks the boot successful. If the keyboard is missing, the
trial stays unblessed and can fall back on the next reboot. The physical test
also checks the keyboard and returns to the prior slot if hardware validation
fails.

## LAN test controller

From a Windows controller signed in to GitHub CLI with SSH and noninteractive
`sudo` access to the dedicated Magneton, run the following. Install
`mesa-utils` and `v4l-utils` on the test Magneton for the GPU and webcam checks.

```powershell
pwsh -File kernel/Test-MagnetonCandidate.ps1 -Device dave@magneton-test -IdentityFile C:\path\to\magneton_key
```

With no run ID, the controller picks a candidate waiting at the GitHub hardware
gate. It verifies the test packages against the candidate manifest, installs
through APT, checks the trial boot and exercises one-shot firmware fallback.
It records evidence under `build/magneton-hardware/<run-id>/hardware.log`.
The check confirms the audio driver, playback and capture endpoints. For the
attended audio check, play a short tone through the speakers at 100% volume
while capturing from the internal microphone, then restore the previous volume.
The device needs physical recovery if it hangs before SSH returns.
