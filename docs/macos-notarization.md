# Notarizing the macOS build

This page writes down how a notarized macOS disk image *would* be made, so the maintainer can decide whether to do it. **Nothing
described here has been run:** no build was signed with a Developer ID, nothing was submitted to Apple and no ticket was stapled.
Every command below is the documented one, but the parts marked "to be checked on a real Mac" are exactly that.

Today's build is the one [`packaging/build-dmg.sh`](../packaging/build-dmg.sh) makes: a universal binary, ad-hoc signed
(`codesign --force --deep --sign - "$APP"`), not notarized, released as `PutiaCNC-<version>-macos.dmg` by the `macos-dmg` job in
[`.github/workflows/release.yml`](../.github/workflows/release.yml). The README says it in one line: "The released disk image is
ad-hoc signed but not notarized, so on first launch right-click the app and choose Open (or allow it in System Settings → Privacy
& Security)."

## What notarization is and why it matters here

macOS checks an app the first time it is opened from Finder (Gatekeeper). For a download that arrived with the quarantine
attribute, it wants a signature it recognises *and* a notarization ticket from Apple. An ad-hoc signature (`-`) has no identity
behind it, so Gatekeeper refuses the app: "PutiaCNC cannot be opened because the developer cannot be verified" (the exact wording
differs between macOS versions — to be checked on a real Mac). The user then has to right-click the app and choose Open, or clear
the quarantine attribute by hand, or allow it in System Settings → Privacy & Security.

Notarization is the two-part answer: the app is signed with a **Developer ID Application** certificate (Apple-issued, tied to a
team), and Apple's notary service scans the signed app and issues a ticket that macOS finds. With the ticket stapled to the dmg,
the download opens with a double click on a stock macOS, with no right-click and no warning. Notarization does not change what the
program does: the same universal binary, the same bundle id `io.github.jelmerv.putiacnc`, the same `Info.plist` from
`build-dmg.sh`. It only changes who signs it and whether Apple has seen it.

## What is needed

- **An Apple Developer Program membership.** A paid, annual subscription. A free Apple account can sign in to a Mac but cannot
  make a Developer ID certificate, so it cannot be used for distribution outside the App Store. This is a cost the maintainer has
  to accept; the amount is under "What it costs" below.
- **A "Developer ID Application" certificate** for that team, in the login keychain of the Mac that builds (Xcode → Settings →
  Accounts → Manage Certificates, or the developer portal). Its common name is the string `codesign --sign` takes; list the ones
  you have with:
  ```sh
  security find-identity -v -p codesigning
  ```
- **Credentials for the notary service** (`notarytool`): either the Apple ID, the team id and an **app-specific password** (made
  at appleid.apple.com; it needs two-factor authentication on the account), or an **API key** (a `.p8` key from the developer
  portal, with its key id and the issuer id). The app-specific password is the shorter route for a single machine; the API key is
  the one that suits CI, because it does not tie the release to one person's account password.
- **A Mac** with the Xcode command line tools (the build script already needs them) and network access to Apple's service.

Nothing else: no extra library, no change to the program, no unsigned code inside the bundle. The app is one executable plus
resources, which is the easy case.

## The steps, as they would be

The order matters: sign first, notarize, staple, and only then check the download. Paths and the version variable are the ones
`build-dmg.sh` already uses; keep them so the rest of the release stays the same.

1. **Build the app as today.** `sh ./packaging/build-dmg.sh` up to (and including) the `lipo` step produces
   `target/dmg/PutiaCNC.app`. In a real change the script would stop before its `codesign … --sign -` line, or that line would be
   replaced by step 2. Version and paths:

   ```sh
   VER=$(sed -n 's/^version = "\(.*\)"/\1/p' gui/Cargo.toml | head -1)
   APP=target/dmg/PutiaCNC.app
   OUT="PutiaCNC-$VER-macos.dmg"
   ```

2. **Sign with the Developer ID certificate instead of `-`**, with the hardened runtime and a secure timestamp:

   ```sh
   codesign --force --deep --options runtime --timestamp \
     --sign "Developer ID Application: <TEAM NAME> (<TEAMID>)" "$APP"
   ```

   `--options runtime` turns on the **hardened runtime**, which Apple requires for notarization. It blocks a set of things a
   program could otherwise do at run time: loading unsigned libraries, injecting code with `DYLD_*` variables, writing executable
   memory, and a few more. A Rust/egui (`eframe`/`glow`) app does none of that on its own: it draws through the system OpenGL
   framework and opens files the user picks, so **no special entitlement is needed for the current feature set**. The exceptions
   that exist (`com.apple.security.cs.allow-jit` and friends) are for programs that generate machine code at run time; this app
   does not, so it should not declare them. If a future feature loads a third-party dynamic library, it would need
   `com.apple.security.cs.disable-library-validation`; that is not the case today (and worth re-checking on a real Mac, since a
   missing entitlement shows as a crash or a refused dylib, not as a build error). `--deep` signs nested code as well; the bundle
   holds no frameworks or helpers, so it is a convenience here rather than a requirement, and Apple generally prefers signing
   inner code first.

3. **Verify the signature:**

   ```sh
   codesign --verify --deep --strict --verbose=2 "$APP"
   spctl --assess --type execute --verbose=4 "$APP"
   ```

   The first checks the signature against the code. The second is the Gatekeeper check. On a current macOS `spctl` also asks for
   the notarization ticket, so it can still report `rejected` at this point; that is expected before step 6/7 and is the reason
   the check is repeated on the dmg at the end (the exact output before and after notarization is to be checked on a real Mac).

4. **Notarize the app itself as well as the dmg.** Two things can carry the ticket: the dmg the user downloads, and the app inside
   it. Stapling both is the robust choice, because an app dragged out of the dmg keeps its own ticket. The notary service takes an
   archive, not a folder:

   ```sh
   ditto -c -k --keepParent "$APP" "PutiaCNC-$VER-macos.zip"
   xcrun notarytool submit "PutiaCNC-$VER-macos.zip" \
     --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
     --password "$APPLE_APP_SPECIFIC_PASSWORD" --wait
   xcrun stapler staple "$APP"
   ```

   `--wait` blocks until Apple answers, and the result is `status: Accepted` (or `Invalid`, with a log id). To read why a submit
   failed: `xcrun notarytool log <id> --apple-id … --team-id … --password …`. With an API key instead of a password the flags are
   the key file and its two ids (key, key id, issuer id) rather than `--apple-id`/`--password`; the exact spelling of those flags
   is **to be checked on a real Mac** before it goes into a workflow.

   If the dmg alone is accepted, this step can be skipped; notarizing the app first is the safer route and costs one more minute.

5. **Create the dmg as the script does**, from the stapled app, so the copy inside carries the ticket:

   ```sh
   cp LICENSE THIRD-PARTY-LICENSES.txt target/dmg/
   ln -s /Applications target/dmg/Applications
   rm -f "$OUT"
   hdiutil create -volname "PutiaCNC $VER" -srcfolder target/dmg -ov -format UDZO "$OUT"
   ```

   The dmg does not carry the app's signature, so signing the dmg itself with the same certificate is the recommended extra step
   before submitting it (and harmless):

   ```sh
   codesign --sign "Developer ID Application: <TEAM NAME> (<TEAMID>)" "$OUT"
   ```

6. **Submit the dmg to the notary service:**

   ```sh
   xcrun notarytool submit "$OUT" \
     --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
     --password "$APPLE_APP_SPECIFIC_PASSWORD" --wait
   ```

7. **Staple the ticket to the dmg and validate it:**

   ```sh
   xcrun stapler staple "$OUT"
   xcrun stapler validate "$OUT"
   ```

   Stapling is what makes the download work offline: without it, macOS asks Apple about the app on first launch, and a machine
   that is offline (or Apple's service being unreachable) falls back to the "cannot be verified" dialog. `stapler validate` prints
   "The validate action worked!" when the ticket is there.

8. **Check the download the way Gatekeeper sees it:**

   ```sh
   spctl --assess --type open --context context:primary-signature -v "$OUT"
   ```

   `--type open` with `context:primary-signature` is the check for a disk image (not for an app bundle, which is
   `--type execute`). A pass shows `accepted` and a source line naming the Developer ID; the exact lines are to be checked on a real
   Mac.

## How it would fit into the release workflow

This is a **proposal**. `.github/workflows/release.yml` is **not changed by this page or by the pull request that adds it**: the
`macos-dmg` job still runs `sh ./packaging/build-dmg.sh` and uploads the ad-hoc signed dmg. Whether to add the steps is the
maintainer's decision, and the workflow belongs to the CI sprint, so the two should agree before it is touched.

If it is done, the shape would be:

- **Secrets** in the repository (Settings → Secrets and variables → Actions), never in the script: either
  `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_SPECIFIC_PASSWORD`, or the API-key trio `APPLE_NOTARY_KEY` (the `.p8` file,
  base64-encoded), `APPLE_NOTARY_KEY_ID` and `APPLE_NOTARY_ISSUER_ID`.
- **The certificate** also has to be on the runner: GitHub's macOS runners do not have it. That means a base64 `.p12` in a secret,
  imported into a temporary keychain with `security create-keychain` / `security import` / `security set-key-partition-list`, and
  deleted again after the build. The exact command sequence is the CI sprint's business; it is the fiddly part of the job.
- **Steps after `build-dmg.sh`**: sign the app with the Developer ID, notarize and staple (the app, or the dmg, or both), and only
  then upload the artifact and attach it to the draft release, so the file on the release is the stapled one. A notarization that
  is still `In Progress` must fail the job rather than publish an unnotarized dmg.
- **`build-dmg.sh` itself** would need one switch: it currently ends the app with the ad-hoc `codesign … --sign -`. Either it takes
  the identity from an environment variable (adhoc when unset) or the workflow re-signs the app after the script ran; the second
  keeps the script as it is for a local build, but signing twice leaves the dmg built from an already-ad-hoc-signed app, which
  works but is untidy.
- **The release path is unchanged otherwise**: same dmg name, same bundle id, same draft release, same version bump.

## What it costs and what it does not fix

- **Cost:** the Apple Developer Program is a paid annual subscription, US$99 a year at the time of writing (check Apple's current
  price and your region's tax before deciding). It is per team, and it also buys the certificate, the notary service and the
  developer portal. There is no free path to a Developer ID.
- **What it does not fix:** notarization is not a fix for "unsigned". It only exists *because* the app is signed with a Developer
  ID; today it is ad-hoc signed, i.e. with no identity at all, and that is the actual cause of the warning. Adding notarization
  without the paid membership and the certificate is not possible.
- It does not sandbox the app, does not review it for malware in the sense a store does, and does not lower the minimum macOS
  (the `Info.plist` keeps `LSMinimumSystemVersion` 11.0).
- It does not stop a user from running the app another way: starting `PutiaCNC.app/Contents/MacOS/putiacnc` from a terminal is not
  a Finder launch, and Gatekeeper's assessment is a Finder/LaunchServices check, so that route keeps working whatever the
  signature says (to be checked on a real Mac).
- It also needs upkeep: the certificate expires and the notary service can reject a build, so a release now has an extra step that
  can fail and a yearly renewal to remember.

## If notarization does not happen: the ad-hoc dmg

The current dmg keeps working for anyone willing to get past one dialog, and that is a complete answer for a hobby project:

1. Open the dmg and drag `PutiaCNC` to Applications (or run it from the dmg).
2. In Finder, **right-click the app and choose Open** (or Control-click → Open), then confirm **Open** in the dialog. This is
   needed once; afterwards the app opens normally.
3. If the dialog does not offer Open, open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to
   the message about PutiaCNC.
4. The alternative for a terminal user is to clear the quarantine attribute on the copy that is installed:
   ```sh
   xattr -dr com.apple.quarantine /Applications/PutiaCNC.app
   ```

The README already documents the right-click route; this page is the longer version, and the reason the app cannot simply be
double-clicked.

## How to check whether a build is notarized

For a dmg you downloaded:

```sh
xcrun stapler validate PutiaCNC-<version>-macos.dmg
spctl --assess --type open --context context:primary-signature -v PutiaCNC-<version>-macos.dmg
```

A pass on the first prints `The validate action worked!` (the ticket is stapled, so it works offline). A pass on the second prints
`accepted` followed by a source line that names the notarized Developer ID; a rejection usually says `source=no usable signature`
or that the code is not signed with a Developer ID. For the app inside the dmg, use `spctl --assess --type execute -v` on
`PutiaCNC.app` and `codesign -dv --verbose=4` (look for `Authority=Developer ID Application:` and `Timestamp=`); ad-hoc shows
`Signature=adhoc` and no authority. An ad-hoc build answers `stapler validate` with an error, because there is no ticket at all.
The exact messages are worth capturing on a real Mac once, so the page can quote them.
