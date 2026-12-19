# TypingVE User Guide for Mac

TypingVE provides keyboard navigation and editing through configurable mappings.
These instructions describe the current Mac development app and its bundled
**Mac Navigation** profile. Custom profiles can use different keys.

## Get started

1. Open TypingVE. Keyboard handling enables automatically in **typing mode** when the selected profile and input access are ready.
2. Open **Settings** to inspect Accessibility and keyboard-posting access. The Keyboard and menu bar menus show keyboard handling status.
3. If needed, choose **Open Accessibility Settings…** beside the Accessibility status and allow TypingVE in System Settings > Privacy & Security > Accessibility. Grant Input Monitoring if macOS requests it.
4. After granting access or correcting the selected profile, choose **Keyboard > Enable** to retry. Wait for the observed enabled status.
5. In a text editor, tap and release **Left Option alone**, then press **J**. The caret should move left without entering J. Tap Left Option again, or press **G** in command mode, to return to ordinary typing.

Input access and an enabled status are separate observations. If access is already
allowed but posting remains unavailable, completely quit and reopen the same app,
then choose Enable again. A corrected permission can remain stale in an old process.

## Enable, disable and quit

The menu bar mole shows the observed disabled, typing or command-mode state.
Its menu contains **Show Window**, **Enable/Disable**, current keyboard status and
**Quit TypingVE**. The toggle label describes the next requested action; status
reports the result. The Keyboard menu also provides explicit Enable and Disable.

**Disable** stops keyboard handling and recovery, releases simulated keys and restores Caps state, then removes input registrations and stops the input workers and runtime timers. The window and menu bar remain available. Cleanup errors mean shutdown is incomplete; release any held key named in the error and retry. **Enable**, even while already enabled, tears down the previous runtime and starts fresh workers and registrations in the same app process, returning to typing mode after readiness checks. Mappings, settings, permissions and Start at login are preserved.

Minimizing retains the app and its draft. Closing leaves the app running and asks
how to handle unsaved changes. The Dock icon disappears after closing and returns when you reopen the window.
Use **Show Window** in the menu bar icon's menu to reopen it. **Command+Q** quits through the same
cleanup and unsaved-change handling as Quit TypingVE. A cleanup warning means a key release or native registration cleanup could not be completed; read the warning before acknowledging it.

TypingVE does not interpret command-mode keys while its own application is active.
Editing mappings, reading Help and using native menus therefore do not run mappings.

## Navigate and edit

The defaults use physical US keyboard positions, independently of the characters
printed by the current layout. Tap Left Option without another key to toggle mode.
An Option chord or overlapping held key cancels that mode gesture. The updated
bundled default also supports Caps Lock: tap it to toggle command mode, hold it
with movement keys for direct movement, or use Caps Lock+Space to toggle
capitalization. A Caps Lock mode gesture preserves the current capitalization
state. Left Option continues working. Existing saved profiles are unchanged; add
`CapsLock=mode` under `[modekeys]` and the desired `CapsLock+key` hotkeys through
Mapping Profile. Physical Caps Lock observation requires Input Monitoring access;
permission or device failures close handling and show an error. Disabled handling
or a profile without a Caps Lock mode key retains ordinary Caps Lock behavior.

| Command-mode keys | Action |
| --- | --- |
| I / J / K / L | Move up / left / down / right |
| A / S / D / F | Set movement count to 10 / 5 / 2 / 1 |
| H / P | Previous / next word |
| U / O | Start / end of line |
| N / M | Page up / down |
| Shift with a movement | Select through that movement |
| V | Toggle persistent selection |
| Q | Inverse of the previous completed movement |
| G | Exit command mode |
| E / R | Forward delete / backspace |
| C / X / B | Copy / cut / paste |
| Z / W | Editor undo / redo |
| 0 | Select all |
| Y / T | Insert current local date / time |

Hold **Caps Lock+Y** to insert the local date (`yyyy-MM-dd`), or **Caps Lock+T**
to insert the local time (`hh:mm AM/PM`, with local AM/PM labels). In command
mode, use Y or T alone. Existing saved profiles are preserved: add `Y=date` and
`T=time` as Command mode mappings and `CapsLock+Y=date` and `CapsLock+T=time`
as Hotkeys, then **Set as active**. The Date and Time actions are in the Action
selector. Release Command, Control, Option, Shift and Fn before invoking them.

Choose F to restore a movement count of one. Q reverses movement; Z invokes the
editor's undo command. Native Command shortcuts keep their normal meanings.
Option+Delete and Option+Forward Delete remove words in either mode. Unconfigured
native modifier chords pass through.

Semantic movement uses Mac conventions: word movement uses Option+Arrow and line
edges use Command+Arrow. A configured literal `Control+C` remains Control+C;
it is not rewritten into Command+C. Literal Home/End keys keep their configured meaning.

## Edit and manage profiles

**Mapping Profile** distinguishes the active profile from the document being edited.
Selecting a profile opens it for editing and does not activate it.

- **Save** writes the draft; it does not replace the running snapshot.
- **Set as active** saves and safely applies that saved revision after native cleanup and readiness checks.
- **Save As…**, **Rename…**, **New…**, **Copy…**, **Delete** and **Import…** manage profile files. Delete cannot remove the active profile.
- **Add**, **Edit** and **Delete** beneath Key mapping act on mappings rather than profile files.
- Type, Trigger and Action headers sort only the displayed rows; edits still target the selected source entry.

The mapping sheet offers Mode key, Command mode and Hotkey types. Choose a native
Move/Select action to retain movement intent, or Send keys / shortcut for a literal
chord such as `Command+C`. Movement count takes a positive number. **Record trigger**
and **Record output** record a local shortcut after release, without enabling global
input. Escape and Return can be recorded. A focus or keyboard-state change cancels
recording and preserves the field.

Only currently supported actions are offered for new mappings. Imported unsupported
entries remain visible with diagnostics. Enabled unsupported entries block activation;
disable them or replace their actions. Disabled entries and explicit Windows chord
meanings remain preserved. Disabling an entry can upgrade a version 1 document to
version 2; this is still an unsaved draft until saved.

Switching documents, closing or quitting with unsaved changes offers **Save**,
**Don't Save** and **Cancel**. File writes detect external changes and preserve backups.
If a conflict appears, choose an explicit recovery action rather than overwriting
another revision unintentionally. A missing or invalid remembered profile keeps
keyboard handling closed until you select, save and activate a valid profile.

## Language, text size and reading

**Settings > Enable/disable shortcut** assigns an application-wide toggle. Choose **Record…**, press and release a combination using Command, Control or Option (optionally Shift), or press Escape to cancel. **Clear** removes the shortcut. Changes save immediately; conflicts and save failures keep the previous value. Disable unregisters this shortcut. Use the Keyboard or menu bar UI to enable again; Enable registers the saved shortcut afresh. Changes made while disabled save the choice without registering it. It requires no additional permission; normal input permissions still apply. Modifier sides are treated alike. Caps Lock, Fn, bare/Shift-only keys and Option word-deletion combinations are not supported here.

**Settings > Language** offers System default, English and 简体中文. A successful
selection updates app-controlled text while retaining drafts, selection, event history
and keyboard state. Failed selection preserves the prior saved choice and language.
System default resolves the Mac's ordered language preferences with English fallback.
System-owned dialog text follows macOS.

Use **View** to increase, decrease or reset text size. Help provides **About** and
**Open User Guide…**. The Guide is native, read-only, resizable and scrollable, with
selection and copy. Close, Escape or its title-bar close returns to Help. A modal
Guide/About view retains the language and text size it opened with; reopen it after
changing those settings. If a translated guide is missing, the complete Mac English
guide appears. About shows the build version and fixed official project links.
Close Guide/About before quitting; macOS disables Quit while these dialogs are modal.

## Start at login

**Settings > Start at login** registers this signed app with macOS. It changes
only after an explicit choice. A checkmark means macOS reports startup enabled;
a mixed checkmark means approval is required in System Settings. Uncheck it to
cancel registration. **Open Login Items Settings…** opens the native consent page.
Changes and failures are shown separately from language and input-access results.
If macOS reports Service not found, select Start at login to try registration.
Changes made in System Settings do not reverse the enable/disable choice you make here.

A login launch keeps the main window hidden and leaves the menu bar controls
available without a Dock icon. Show Window reveals it and restores the Dock icon; an ordinary explicit launch shows
it normally. Both launch paths request keyboard Enable automatically. Invalid profiles or unavailable input access keep handling off with an error; choose Enable after correcting the problem.
Changing login registration does not alter mappings or an already running keyboard
session. Startup errors do not trigger automatic registration retries.

Keep this app at its registered location. Removing the development build folder
can break login startup; disable startup before removing this copy. Registration
and a signed build do not prove an actual login launch. Verify that separately by
intentionally logging out and back in when convenient.

## Command-mode pointer indicator

In **Settings**, select **Auto-exit command mode after** to leave command mode
after inactivity. Edit the seconds value, then press Enter or leave the field;
the adjacent up/down stepper changes it by one second. Turning auto-exit off
disables both numeric controls. This saves immediately and is independent of
the pointer indicator. A validation or save error keeps the previous policy.

In **Settings**, select **Show command-mode indicator near pointer** to show a
translucent peach circle near the mouse pointer during command mode. It defaults
off when no explicit feedback switch is configured. The circle does not take focus
or intercept mouse clicks. It hides during ordinary typing, while TypingVE or its
status menu is in use, and whenever keyboard handling is unavailable.

The checkbox saves immediately without saving drafts, activating a profile or
restarting keyboard handling. If the configuration changed externally, the save
fails visibly and the previous choice remains in effect. Close and reopen the app
to load external configuration changes.

The switch is `[common] mode_cursor_tip` in `configuration.ini`; the legacy
`mode_mouse_tip` alias is honored when the preferred key is absent. Advanced
appearance settings in the same section are `tip_radius` (1–128 Mac points,
default 15), `tip_opacity` (0–100 percent, default 50), and `tip_color_r/g/b`
(0–255 each, default 255/224/192). Edit these while TypingVE is quit. Invalid
appearance settings hide the indicator and show an error in Settings.
Caps Lock feedback is not implemented on Mac.

## Inspect keyboard events

**Event diagnostics > Show keyboard events** starts unchecked and is not remembered.
After enabling handling to establish capture, opt in to inspect event kind, physical
key code, Shift/Option/Control/Command flags and input source. Collection occurs only
while this tab is visible, TypingVE is in front and its status menu is not tracking.

The latest 1000 records stay in memory; the app does not decode text or write event
logs. **Clear** removes the history without changing display choice or keyboard state.
Unchecking display stops collection and retains existing rows until Clear or exit.
Display controls do not request permissions or enable keyboard handling. Disable removes capture and stops collection; existing rows remain until Clear or exit.

## Permissions and recovery

System sleep, an inactive workspace session and Secure Input pause recognition.
Display sleep alone keeps keyboard handling active.
The Keyboard status names the observed pause reasons and requested enablement. Once
all reasons clear, an enabled target restarts in typing mode with a fresh held-key
baseline. Disable during a pause prevents automatic enablement.

A capture or posting failure stays closed until an explicit retry. Release any
physically held key named in a cleanup error, then choose Enable or Disable to retry
cleanup. Do not infer successful delivery merely from permission or posting preflight.

For a stale Accessibility entry after changing signing identity, remove the old app
entry in System Settings, add the current app, completely quit and relaunch it, then
Enable. Routine rebuilds signed with the same verified Apple Development identity
retained permission on the validated Mac; ad hoc signing changes can require a new grant.
No automatic permission prompts or privacy-database edits are performed.

## Check for updates

Choose **Check for Updates…** in Help or the TypingVE application menu. Public
direct-download builds retrieve `https://xdetail.org/downloads/typing/releases.json`
only when requested. The app selects the latest release compatible with its Mac
process architecture and macOS product version, including applicable beta versions.
A successful check distinguishes an available update, the latest compatible version,
a build ahead of published releases, or no applicable release. Failed checks offer
**Check Again**. **Open Release Page** uses your default browser; download and
installation remain manual. Closing the result view cancels the request and safely
discards late results. Checks do not save profiles or change your requested enablement.

The request has a 10-second deadline and a 64 KiB response limit. It sends no keyboard
events, profiles, diagnostics, device identifiers or user paths; version comparison
is local. The server can observe ordinary network metadata such as your IP address.
There are no background checks or saved update preferences. External release pages
follow the website's own privacy practices.

Current development bundles report update checking unavailable until their public
release identity and eligibility are established. That message does not claim that
the development build is up to date. A missing or invalid public feed is a failed
check, not evidence of an up-to-date installation.

## Storage and current scope

Per-user data lives in `~/Library/Application Support/TypingVE`: `configuration.ini`,
`profiles/`, `ui-preferences.txt` and the separate `language.txt` preference. Profile
selection, window size and text size are remembered; each launch requests keyboard Enable in typing mode. Manual Disable lasts until another Enable request or the next launch; reopening the window does not enable handling.
The app does not rewrite mappings merely because the presentation language changes.
macOS owns login registration; it is not stored as a second application preference.

The current validated development target is Apple Silicon on macOS 26.4.1, with a
26.4 deployment floor. This is a development bundle, not a notarized public release.
Other OS/CPU combinations, physical keyboard/layout/IME cases, real sleep/lock,
permission revocation, VoiceOver and native Windows behavior need their own evidence.
Caps Lock feedback and additional unsupported commands remain later work.
