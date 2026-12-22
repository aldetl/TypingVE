# TypingVE

TypingVE is an efficient tool that keeps your hands on the keyboard. It greatly reduces the frequency of switching between the keyboard and mouse while you type. You can use Vim-style command mode or Emacs-style direct shortcuts to move the caret, select text, and run custom commands across applications—without requiring plugins or integration from those applications.

See the [Windows user guide](docs/USER_GUIDE.md) and [Mac user guide](docs/USER_GUIDE_MACOS.md) for configuration and operation.

## Move the cursor without leaving the letter keys.

With the default profile, tap and release **Caps Lock** or **Left Alt** alone to enter command mode, then use the keys below. Tap a mode key again or press **G** to resume typing.

<img src="docs/assets/command-mode-movement.png" width="570" alt="Default command-mode movement keys: U sends Home, I moves up, O sends End, P moves one word right; H moves one word left, J moves left, K moves down, and L moves right; N sends Page Up and M sends Page Down.">

*Default command-mode movement keys.* Home and End follow the application's cursor behavior.

### Command mode

In Vim-style command mode, a single letter performs a movement. **I**, **J**, **K**, and **L** move up, left, down, and right. **H** and **P** move one word left or right, while **U** and **O** send Home and End.

With the default profile, hold **Caps Lock** and press **Space** to toggle capitalization while Caps Lock is used as a mode key.

### Direct shortcuts

Emacs-style shortcuts combine a modifier with a letter, so movement works without entering command mode. For example, **Caps Lock** + **J** moves left.

## Features

- Keyboard navigation, text selection, editing shortcuts, movement counts, and date/time insertion.
- Independent mapping profiles with a visual editor, shortcut recording, and per-mapping enable/disable controls.
- Explicit profile activation: save a profile for later or apply it with **Set as active**.
- Tray controls, cursor feedback for command mode and Caps Lock, and optional startup when you sign in to Windows.
- A Windows app available as per-user Setup and portable ZIP packages, with an interface and user guide in English and Simplified Chinese.

## Get started

Windows direct-download Setup and portable packages have no Authenticode signature. Windows may show an unknown-publisher or SmartScreen warning. Microsoft supplies the Store edition's package signature separately.

Extract the complete portable package into a folder. Keep `TypingVE.exe`, `inputsim.dll`, `configuration.ini`, and the `profiles/` and `languages/` folders together, and quit any other TypingVE or Aldetl instance using the same global shortcut.

1. Run `TypingVE.exe`. It starts enabled in the Windows notification area (the tray).
2. Open a text editor. With the default profile, tap and release **Caps Lock** or **Left Alt** alone to enter command mode.
3. Press **I / J / K / L** to move up / left / down / right. Hold a mode key with a configured shortcut, such as **Caps Lock+J**, to move directly without entering command mode first.
4. Tap a mode key again, or press **G**, to resume ordinary typing. Command mode also exits after inactivity by default.

Use **Ctrl+U** to enable or disable TypingVE. Choose **Show Window** from the tray to open the mapping editor, event diagnostics, settings, and help. Closing the window hides it; choose tray **Exit** to quit.

In **Mapping**, **Save** writes a profile and **Set as active** applies it. **Import** brings in supported profiles or legacy configuration mappings without changing the source file. Review imported mappings before activating them. See the [user guide](docs/USER_GUIDE.md) for the full command list, profile management, preferences, and troubleshooting.

Windows **Help > Check for Updates…** checks on request. Portable installations
read the website's compatible releases; verified Store installations query
Microsoft Store. The result offers a release page or Store link and an explicit
retry. TypingVE does not check in the background or install updates. Setup and
portable editions use the website's published release information; Microsoft
Store provides availability for the Store edition.

On Windows, the main tabs are **Mapping**, **Event**, **State**, **Settings** and **Help**. State displays keyboard-state observations and provides **Freeze/Resume** and lifecycle-owned **Reset state** actions.

## Development

TypingVE is designed for Windows, macOS, and Linux. Windows is currently the only released platform; macOS and Linux support is under development.

### Windows architectures

| Build | Architecture | OS targets |
| --- | --- | --- |
| Windows x86 | 32-bit | Windows 7 SP1, Windows 10, and Windows 11 through WOW64 |
| Windows x64 | 64-bit | Windows 11 |

Development verification runs on Windows 11 x64. Actual Windows 7 SP1/Windows 10 execution and clean-machine deployment remain pending; these OS targets are not claims of completed deployment verification.

### Build from source

The Rust workspace separates command interpretation (`typing-core`), shared host coordination and profiles (`typing-host`), and native Windows integration (`typing-windows`). The separately maintained [InputSim](https://github.com/aldetl/InputSim) DLL supplies input simulation.

Update selection lives in `typing-host/src/updates.rs`; Windows networking and
native presentation live in `update_network.rs` and `update_ui.rs`. Run
`cargo test -p typing-host -p typing-windows --locked --offline` for policy and
Windows unit checks. `tools/build_windows_tests.ps1` builds `update_ui.exe`;
invoke it with `HOST DLL TESTROOT en` (or `zh-CN`) against a debug host for
deterministic native fixtures. Its `--network` mode also works with release
hosts and is included in Windows validation. Fixtures cannot override release
networking. Native tests use isolated local data and normal desktop access.

### macOS profiles, navigation and editing

The `typing-macos` package provides a native AppKit window and menus in Rust.
Keyboard handling enables automatically at launch when the selected profile and input access are ready. Tap Left Option alone to toggle command mode.
The bundled Mac defaults use physical US keyboard positions and the shared engine:

| Keys in command mode | Action |
| --- | --- |
| I / J / K / L | Up / left / down / right |
| A / S / D / F | Movement counts 10 / 5 / 2 / 1 |
| Q / G / V | Inverse movement / exit mode / toggle selection |
| H / P | Previous / next word |
| U / O | Start / end of line |
| N / M | Page up / down |
| Shift + a movement | Select through that movement |
| E / R | Forward delete / backspace |
| C / X / B | Copy / cut / paste |
| Z / W / 0 | Editor undo / redo / select all |

Option+Delete (backspace) and Option+Forward Delete remove words in either mode.
Native Command shortcuts pass through. The updated bundled default also supports
Caps Lock: tap to toggle command mode, hold with movement keys for direct movement,
and use Caps Lock+Space to toggle capitalization. Left Option remains available.
Existing saved profiles keep their mappings; add CapsLock as a Mode key and the
desired CapsLock hotkeys through Mapping Profile. Caps Lock physical observation
requires native input access; unavailable devices or permissions produce an error.
The Mac default profile uses explicit movement intent; literal Control chords and
Home/End keys keep their configured meanings.

The initial **Mapping Profile** tab supports Save, Save As, Rename, New, Copy,
Delete and Import, plus Add/Edit/Delete mappings and shortcut recording. Select a
profile to edit it; **Save** only writes the file. **Set as active** saves and
safely switches the runtime to that revision. Unsupported enabled mappings block
activation and show diagnostics; disable them or replace their actions. Windows
literal Control shortcuts are preserved rather than translated into Command.
Dirty drafts offer Save, Don't Save and Cancel before switching, closing or quitting.
Its initial execution target is Apple Silicon on macOS 26.4.1; the deployment
floor is 26.4, with other systems awaiting validation. See the
[Mac user guide](docs/USER_GUIDE_MACOS.md) for configuration and operation.

**Settings > Show command-mode indicator near pointer** enables an optional
translucent circle in command mode. It defaults off on Mac and hides while
TypingVE is in front or keyboard handling is unavailable. Changes save immediately
without editing or activating mappings. Caps Lock feedback remains later work.

The menu bar mole shows the observed disabled, typing, or command-mode state.
Its menu provides **Show Window**, **Enable/Disable**, the current keyboard
status, and **Quit TypingVE**. Closing the window keeps these controls available.
The **Event diagnostics** tab starts with **Show keyboard events** unchecked.
Check it to view physical key codes and modifiers while that tab is visible and
TypingVE is in front. Choose Enable if capture has not started. Display controls
do not enable handling or request access. Clear removes the history without
changing keyboard state; unchecking display retains the existing rows. History
contains at most 1000 records in memory and is discarded on exit; it does not
decode text or write event logs.

**Settings** offers **System default**, **English**, and **简体中文**. A successful
selection updates the current menus, pages, dialogs, status text and Help, while
preserving unsaved mappings, selection and keyboard state. The separate
`language.txt` preference in Application Support remembers the requested language.
System default follows the Mac's ordered language preferences; unavailable
translations fall back to English with the shared language policy. OS-owned
dialogs follow the system language. Settings shows Accessibility and keyboard-posting access separately. **Open Accessibility Settings…** sits beside its permission state; the login settings button sits beside login startup state. The command-mode indicator checkbox appears above Start at login. Keyboard enablement status remains in the Keyboard and menu bar menus.

**Help** provides **About** and **Open User Guide…**. The application menu also
opens About, and the Help menu opens the Guide. Both actions restore the retained
main window and select Help. The native Guide supports selection, copy, resizing
and scrolling; Close, Escape and title-bar close return to Help. It includes
complete [English Mac instructions](docs/USER_GUIDE_MACOS.md) and a
[Simplified Chinese companion](typing-macos/resources/languages/zh-CN.md).
A missing translated guide uses Mac English. About shows the build version and
fixed Website/GitHub links. Open reading dialogs retain their opening language
and text size; reopen after changing those settings.

**Settings > Start at login** is an opt-in native macOS registration. Its checkmark
reflects enabled registration; a mixed checkmark means approval is required.
Uncheck it to cancel registration, or choose **Open Login Items Settings…** to
manage consent. Registration errors remain independent of language/input access.
Service not found permits an explicit first registration attempt. External changes
do not reverse the enable/disable choice shown when the user clicks.
Login launch keeps the main window hidden with menu bar controls available;
ordinary launch shows the window. Both request keyboard Enable automatically after profile loading; invalid profiles or unavailable input access keep handling off with the existing error.
Keep the signed app at its registered location. Startup registration is owned by
macOS and has no duplicate saved preference in TypingVE.

Provision stable Rust for `aarch64-apple-darwin`, Apple Command Line Tools, and
Python 3. Fetch dependencies once with network access, then build offline:

```sh
cargo fetch --locked --target aarch64-apple-darwin
cargo fetch --manifest-path ../inputsim/Cargo.toml --locked --target aarch64-apple-darwin
cargo test --locked --offline -p typing-core -p typing-host
cargo test --locked --offline -p typing-macos --bin typing-macos
cargo test --locked --offline -p typing-macos --test native_shell
cargo test --locked --offline -p typing-macos --test native_help
cargo test --locked --offline -p typing-macos --test native_startup
python3 tools/build_macos.py
open target/macos-dev/TypingVE.app
```

The build tool works from any directory and retains its output under `target/macos-dev`.
It builds the adjacent InputSim project with its own lockfile, bundles
`Contents/Frameworks/libinputsim.dylib`, records both source identities, and signs
the dylib before the application. Its generated files stay in this checkout's `target`.
The native test checks process-local workspace notification routing, overlapping
pause reasons, observer removal and a balanced Secure Input fixture; it never
locks or sleeps the machine. It opens temporary AppKit windows and checks close/reopen, selection,
wrapping, enlarged text and scrolling. It saves rendered PDFs under
`target/macos-ui-checks`. Profile fixtures use temporary storage and native modal
sheets/prompts, test sorted-row targeting and local recording, and retain layout
captures under `target/macos-m6`. These checks need the desktop session, but no
Accessibility input grant. VoiceOver, physical keys and other systems still
require separate verification.
Menu bar fixtures check the three artwork states, observed status, requested
toggle labels and input isolation. Diagnostics fixtures check bounded history,
Clear, tab/window gates, resizing and enlarged text; their PDF captures are in
`target/macos-m7`. These captures show text/table rendering, but native layered
buttons still require desktop/Accessibility inspection and visual verification.
Milestone 8 fixtures cover English/Chinese switching, unsaved drafts, stable tab
identity, pending results, event history, failed language loading and preference
writes. Settings text/reflow captures and live checks are retained under
`target/macos-m8`; complete desktop visuals, physical keys and VoiceOver remain
manual checks.
Milestone 9's `native_help` fixture checks bilingual Help-action wrapping,
Guide tables/reflow/selection/copy, exact native font sizes, modal snapshots,
Close/Escape/title-bar dismissal, About links and launch-error presentation.
It uses a private pasteboard and intercepts browser dispatch. Its fixtures,
PDF/PNG text/table renders and complete logs remain under `target/macos-m9`;
actual browser launching, full desktop/layered-button visuals and VoiceOver
still require manual checks.
Milestone 10's native startup fixture validates Apple-event classification; native
Settings fixtures inject enabled/approval/unavailable/error states and preserve
runtime state. Isolated signed registration/rebuild/removal evidence is retained
under `target/macos-m10`. These checks do not log out or reboot the Mac. Verify an
actual login launch separately: opt in, deliberately log out/in when convenient,
check the hidden main window and disabled keyboard state, then use Show Window.
Use `--release` for an optimized development build. The builder requires one
valid **Apple Development** identity in Keychain. Create it in Xcode → Settings →
Apple Accounts → Manage Certificates. If several identities exist, select one
with `--sign-identity 'Apple Development: …'` (or its SHA-1 fingerprint), or set
`TYPING_MACOS_SIGN_IDENTITY` in your local environment. The same identity signs
InputSim and the app. Identity selection and signature checks fail before the
existing bundle is replaced; private keys stay in Keychain. The bundle is not
notarized or installed. `--ad-hoc` explicitly opts into the earlier signing mode
whose privacy identity changes across rebuilds. **Command+Q** quits; closing the window keeps the app
running. The Dock icon disappears after closing and returns with the window. Reopen it from the menu bar icon; minimized windows retain their Dock entry. **View** supplies
text-size controls, and **Edit** supplies native editing shortcuts.

The first certificate-signed build may show a Keychain prompt for `codesign`.
Approve it using your login/keychain password; **Always Allow** lets later builds
use the same key without repeating that prompt. If the development certificate
exists but is not valid for signing, check its trust chain. Apple Development
uses the current WWDR G3 intermediate from [Apple’s certificate site](https://www.apple.com/certificateauthority/).
This Mac needed that intermediate because its installed WWDR certificate had expired.

Choose **Keyboard > Request Input Access…** if needed. In macOS Privacy & Security,
allow TypingVE under **Accessibility**, and **Input Monitoring** if macOS requests
it. Return to the app and choose **Keyboard > Enable**. The menu reports actual
readiness and command mode; a permission request alone does not enable handling.
If Accessibility is enabled but the app still asks for access after a rebuild,
remove the old TypingVE entry with the minus button, then add the current
`target/macos-dev/TypingVE.app` with the plus button or Request Input Access.
When moving from an ad hoc build to certificate signing, the old permission entry
may still identify the previous binary. After granting the current build,
quit TypingVE completely, reopen the same bundle, then choose Enable again.
The posting-access check can remain unavailable in the old process even after
the Accessibility grant is corrected. Relaunching the same bundle resolved this
on the validated Mac. Routine certificate-signed rebuilds keep a certificate-based
identity; verify access across two different builds before relying on persistence.
On the validated Mac, switching from the certificate-signed debug build to an
optimized build preserved Accessibility access and passed the native input suite.
An intentional ad hoc rebuild changes its identity and may need another grant.
In another text editor, tap Left Option, then J. J should move the caret left
without entering a letter. Tap Left Option again for ordinary typing. Native
Command/Control shortcuts and unconfigured Option/Shift chords pass through;
Shift movement and Option word deletion use the explicit Mac bindings. Recognition is isolated
from TypingVE's own foreground window. Choose **Disable** to stop recognition.

System sleep, an inactive workspace session, and Secure Input pause
recognition. The Keyboard status lists the current reasons and your requested
enabled/disabled state. Once all reasons clear, an enabled target restarts in
typing mode with a fresh held-key baseline. Disable during a pause prevents
automatic enablement. Session-switch notifications do not establish lock/unlock
coverage; real lock and sleep behavior still need manual validation. Display sleep alone does not pause keyboard handling.

To check recovery manually, enable handling, put the Mac to sleep and wake it,
then check that Keyboard reports typing mode. Tap Left Option and J in Notes
again. Repeat after choosing Disable; it should stay disabled after wake.
Record lock/unlock separately, including the observed status after unlock.

If a capture or posting failure occurs, handling stays closed until an explicit
Enable/Disable retry. Quit performs cleanup and warns if a posted release remains
unresolved. A requested Quartz post is not proof of receiver delivery. Ad hoc
development rebuilds may require granting access to the new app again.

For independent receiver checks, compile the test tool (Swift is only used by
this validation tool):

```sh
mkdir -p target/macos-m2
swiftc -parse-as-library -module-cache-path target/macos-m2/swift-cache \
  -target arm64-apple-macosx26.4 tools/macos_input_receiver.swift \
  -o target/macos-m2/input-receiver
target/macos-m2/input-receiver
```

The receiver records native key metadata only inside its own test window, to the
terminal. With TypingVE enabled, use Left Option/J there and inspect the arrow
down/up events and absence of the original J. Close the receiver to finish.
Its optional `--self-test target/macos-dev/TypingVE.app/Contents/Frameworks/libinputsim.dylib`
mode verifies a tagged native arrow pair and caret movement; it exits 77 without
posting if its process lacks permission. That self-test validates InputSim delivery,
not the physical mode-key gesture. Hardware Caps Lock, other layouts, secure input,
permission revocation and Windows runtime checks require separate evidence.

With TypingVE already showing **Enabled — typing mode**, `target/macos-m2/input-receiver --capture-test`
tests the complete capture path with external Option/J event fixtures. It checks
that the original Option/J events are suppressed, a host-tagged arrow pair arrives,
and the caret moves. It restores typing mode afterward. The receiver explicitly
acquires foreground focus and stops without sending more fixtures if focus changes.
This automated test supplements physical-key testing in applications such as Notes.

For the complete navigation/editing receiver suite, compile the same Swift source
to `target/macos-m45/input-receiver` (create that directory first), then run
`cargo test --locked --offline -p typing-macos --test native_input`. Quit TypingVE
first so only the isolated test host captures input. This harness uses the freshly
built dylib at `target/inputsim-macos/aarch64-apple-darwin/debug/libinputsim.dylib`;
run the development builder first to produce it. It admits bindings only while
its child receiver owns foreground focus, restores clipboard contents after the
copy/paste cases, and exits after cleanup. This exercises the same capture/core/
output runtime as the app; bundle permission grants remain a separate check. Set
`TYPING_INPUTSIM_LIBRARY` to an absolute dylib path to verify the exact bundled
library instead of the default build output. The harness also verifies enabled
Secure Input pause/recovery before exercising the recreated capture tap. For the
profile-switch check, compile the receiver to `target/macos-m6/input-receiver`
and set `TYPING_MACOS_RECEIVER` to that absolute path. It checks a saved J-to-right
remapping, activates the saved default again, then runs the 30 editing cases.


`target/macos-dev/TypingVE.app/Contents/MacOS/TypingVE --data-directory` prints
the native per-user Application Support path ending in `TypingVE`, without
creating user data. A normal launch stores `configuration.ini`, `profiles/` and
`ui-preferences.txt` beneath that directory. A clean first launch seeds Mac
Navigation; later launches preserve existing files and the remembered active
selection. Missing/invalid selected profiles keep keyboard handling disabled
until you select, save and activate a valid profile. Normal window size and text
size persist; each launch requests keyboard Enable in typing mode. Reopening the window preserves a manual Disable.

If using the project-local toolchain provisioned under `target/macos-tooling`,
set `CARGO_HOME` to its `cargo` directory, `RUSTUP_HOME` to its `rustup` directory,
and put its `cargo/bin` on `PATH` for these commands. No shell startup file needs
to change. This generated toolchain and its download cache are local build tools.

### Windows source build

Use an x64 MSVC Rust host toolchain, Visual Studio or Build Tools with C++ tools for the selected architecture, and a Windows SDK. From the TypingVE repository root, prepare the adjacent InputSim checkout and locked dependencies, then build an x64 portable package:

```powershell
git clone https://github.com/aldetl/InputSim.git ../inputsim
git -C ../inputsim checkout 76158eb38423538e48d43919a71434ce2342bce1
cargo fetch --locked --target x86_64-pc-windows-msvc
cargo fetch --manifest-path ../inputsim/Cargo.toml --locked --target x86_64-pc-windows-msvc
.\tools\package_windows.ps1 -Architecture x64
```

The packaging script builds both projects with locked, offline dependencies and writes the package and integrity manifest under `target/dist/`. The application and DLL must have matching architectures.

For Windows x86 with Windows 7 compatibility, use `nightly-2026-04-15`, `rust-src`, and the `i686-win7-windows-msvc` target with a rebuilt standard library. Provision that toolchain and its locked dependencies before running `.\tools\package_windows.ps1 -Architecture x86`.

### Windows Setup packages

`tools/package_installer.ps1` builds a portable ZIP and matching per-user Setup EXE for `-Architecture x64` or `x86`. Run `tools/provision_installer_compiler.ps1` once to provision the pinned Inno Setup 6.7.4 compiler, or supply its path with `-CompilerPath`; expected compiler/source hashes are in `packaging/windows/compiler.json`. Packaging remains offline except production code-signing timestamps. Candidate directories are preserved rather than overwritten.

For the approved Windows 1.6.1 direct-release candidates, use `./tools/package_installer.ps1 -Architecture x64 -UnsignedRelease` (or `x86`). This mode verifies that Setup and the paired runtime binaries are Authenticode-unsigned and records the choice in both inventories. The app and installer use ordinary product/version branding; signing-state disclosure belongs in release/download documents.

`-Development` remains a separate local-test mode, and the two switches are mutually exclusive. Without either switch, the existing certificate-backed mode requires `-CertificateThumbprint` for a valid CurrentUser code-signing identity and Windows SDK SignTool. No signing credential is needed for the approved unsigned direct release. Packaging alone establishes neither installation qualification, owner acceptance nor permission to publish.

Setup adds a current-user Start menu entry and uninstall registration. Its Ready page offers Create a desktop shortcut, unchecked initially, with the choice remembered across upgrades and repairs. Choose the program folder on first installation (default `%LOCALAPPDATA%\Programs\TypingVE`); `TypingVE.exe` and its resources are directly inside it. Upgrades retain that location and migrate the earlier versioned layout. Active configuration/profiles/preferences/logs use `%LOCALAPPDATA%\xdetail\typing`. Upgrade requests normal Quit and keeps prior program snapshots in `.setup/recovery` before replacement; pending transactions block runtime admission until repaired. Uninstall retains user data. Portable behavior and files remain separate.

`./tools/validate_installer.ps1 -Report <setup.manifest.json>` checks Setup and ZIP integrity. Add `-Runtime -UpgradeReport <other-architecture-setup.manifest.json>` on an interactive test account with no existing TypingVE installation, startup entry, shortcut or running copy to exercise first use, architecture replacement, retained data, startup and removal in workspace fixtures. The test temporarily registers its owned per-user product and removes that registration normally; it does not modify existing installations. Owner use testing and clean-system qualification remain separate.

### Microsoft Store MSIX

The x64 MSIX uses the same executable with package-local storage, opt-in Windows startup tasks, and one primary instance per user/package family. Explicit launch opens its window; sign-in startup stays hidden. The portable ZIP retains its existing paths, options, hidden launch, and startup registration.

The Microsoft Store app name is **TypingVE**, with the release-owner-supplied package identity **Aldetl.TypingVE**. The identity example supplies this display name while leaving identity confirmation disabled; the publisher and other identity values must still match the intended Partner Center product.

Use the build prerequisites above and a Windows SDK containing MakeAppx. For a new configuration, copy `packaging/microsoft-store/identity.example.json` into `target/typing-store-identity.json`; preserve an existing configured file. Fill TypingVE's exact **Product identity** values from its reserved Partner Center product, supply the Windows version actually tested as `MaxVersionTested`, and set `ProductIdentityConfirmed` to `true`. NoteRecall's product identity cannot be reused. Without a confirmed product identity, only a separately identified development package can be produced.

```powershell
.\tools\package_store.ps1 -IdentityFile target/typing-store-identity.json -OutputRoot target/dist/store-typingve
.\tools\validate_store.ps1 -Report target/dist/store-typingve/TypingVE-1.5.1-store-x64.manifest.json
```

Replace the example version with the current Cargo version. Packaging builds offline, inspects matching static-runtime binaries, validates the manifest/assets, creates an unsigned MSIX, verifies extraction hashes, and records source/build inputs and outstanding checks. Existing candidates are preserved; use `-OutputRoot target/dist/<new-directory>` for another candidate. The script does not sign, install, or publish.

For local testing, supply an explicit development identity ending in `.Development`, an independent publisher/display name, the host Windows version, and `ProductIdentityConfirmed: false`. Use `-Development`; artifacts go to `target/dist/store-development` and are marked unsuitable for Store submission. `-StageOnly` creates only the development layout and its inventory. On an interactive English Windows desktop with Developer Mode already enabled and other TypingVE copies closed:

```powershell
.\tools\package_store.ps1 -IdentityFile target/typing-development-identity.json -Development
.\tools\validate_store.ps1 -Report target/dist/store-development/TypingVE-1.5.1-development-x64.manifest.json -DevelopmentRuntime
```

Runtime validation refuses an existing development identity or its data, registers only the isolated test layout, checks activation/startup/data/native UI, and unregisters it afterward. `-Inspect` holds the final window for visual review; close it to finish. Native checks require the test window in the foreground. The runtime evidence is written beside the candidate report. A development registration is not a signed installation, upgrade, clean-machine, accessibility, or certification result.

Before submission, complete the design's installed-candidate, clean Windows 10/11, accessibility, upgrade, and Windows App Certification Kit checks. Prepare both language listings, screenshots, privacy/support URLs, and the `runFullTrust` justification. The release owner uploads the exact inventoried unsigned MSIX in TypingVE's Partner Center product, reviews submission/publication settings, addresses certification, and verifies the actual Store installation. This implementation does not submit or publish the app.

### Validation

Run source/build checks and compile the native test tools with:

```powershell
.\tools\validate_windows.ps1 -BuildOnly -Architecture x64
```

Use `-Architecture x86` for the additional x86 checks. Use `-Portable` instead of `-BuildOnly` to run desktop checks against an extracted package. Desktop checks require an interactive Windows session and can operate application windows and inject test input.

Pull requests run the Windows x64 and x86 build and test checks, including formatting, unit tests, Clippy, native test-tool compilation, and portable package verification. The workflow checks the pinned InputSim source and saves packages and build evidence as run artifacts. Interactive desktop tests and actual target OS checks remain part of release validation.

Make changes on a work branch and open a pull request. After the required checks pass on an up-to-date branch, squash and merge the completed change into `main`.

## License

TypingVE is source-available under [Apache License 2.0 with Commons Clause 1.0](LICENSE). Personal and workplace use are permitted under those terms; the Commons Clause restriction on selling applies.

Unofficial distributions must include [NOTICE](NOTICE) or identify the original **Typing** project and link to its [official repository](https://github.com/aldetl/Typing) in About, as specified in LICENSE. This attribution also permits reuse of the project's icons; no separate permission request is needed.

InputSim is independently licensed under Apache 2.0 alone. Other dependencies retain their own terms; see [third-party notices](THIRD_PARTY_NOTICES.md).

## Links

[Website](https://xdetail.org/typing) · [Downloads](https://xdetail.org/typing/#download) · [User guide](docs/USER_GUIDE.md)
