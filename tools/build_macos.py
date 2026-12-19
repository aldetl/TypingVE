#!/usr/bin/env python3
"""Build and verify the local TypingVE development bundle. Requires provisioned Rust."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "target"
BUNDLE_ID = "io.github.aldetl.TypingVE.dev"
ARCHITECTURE = "aarch64-apple-darwin"
INPUTSIM = ROOT.parent / "inputsim"


def run(command, **kwargs):
    print("+ " + " ".join(map(str, command)), flush=True)
    return subprocess.run(command, cwd=ROOT, check=True, **kwargs)


def source_hashes():
    paths = [ROOT / "Cargo.toml", ROOT / "Cargo.lock", Path(__file__).resolve(),
             ROOT / "resources/languages/en.ini", ROOT / "resources/languages/zh-CN.ini", ROOT / "docs/USER_GUIDE.md", ROOT / "docs/USER_GUIDE_MACOS.md", ROOT / "docs/assets/command-mode-movement.png",
             ROOT / "typing-windows/res/mole-main-source.png"]
    for package in ("typing-core", "typing-host", "typing-macos"):
        paths.append(ROOT / package / "Cargo.toml")
        paths.extend((ROOT / package / "src").rglob("*.rs"))
    paths.extend((ROOT / "typing-macos/resources").rglob("*.*"))
    paths.extend(ROOT / "typing-windows/res" / name for name in ("icon1.ico", "icon2.ico", "icon3.ico"))
    return {
        str(path.relative_to(ROOT)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in sorted(paths)
    }


def inputsim_hashes():
    paths = [INPUTSIM / "Cargo.toml", INPUTSIM / "Cargo.lock", INPUTSIM / "include/inputsim.h"]
    paths.extend((INPUTSIM / "src").rglob("*.rs"))
    return {str(path.relative_to(INPUTSIM)): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in sorted(paths)}


def development_identity(requested=None, ad_hoc=False):
    """Resolve a private-key-backed identity once; never downgrade implicitly."""
    if ad_hoc:
        return {"method": "adhoc", "identity": "-", "name": "Ad hoc"}
    result = run(["security", "find-identity", "-v", "-p", "codesigning"],
                 capture_output=True, text=True)
    identities = dict(re.findall(r'^\s*\d+\)\s+([A-Fa-f0-9]{40})\s+"([^"]+)"',
                                 result.stdout, re.MULTILINE))
    choices = [(fingerprint.upper(), name) for fingerprint, name in identities.items()
               if name.startswith("Apple Development:")]
    if requested is not None:
        choices = [(fingerprint, name) for fingerprint, name in choices
                   if fingerprint == requested.upper() or name == requested]
    if len(choices) != 1:
        reason = "No matching" if not choices else "Multiple matching"
        raise RuntimeError(
            f"{reason} valid Apple Development signing identities. "
            "In Xcode Settings > Apple Accounts > Manage Certificates, create or select "
            "Apple Development, then use --sign-identity with its full name or SHA-1 "
            "(or TYPING_MACOS_SIGN_IDENTITY). Use --ad-hoc only for an intentional "
            "build whose privacy identity changes on rebuild.")
    fingerprint, name = choices[0]
    return {"method": "apple-development", "identity": fingerprint, "name": name}


def signature_details(path, identifier, signing):
    """Check the effective signature, not only whether codesign returned success."""
    result = run(["codesign", "--display", "--verbose=4", "-r-", str(path)],
                 capture_output=True, text=True)
    details = result.stdout + "\n" + result.stderr
    fields = dict(re.findall(r"^([A-Za-z]+)=(.*)$", details, re.MULTILINE))
    requirement = re.search(r"^(?:# )?designated => (.+)$", details, re.MULTILINE)
    if fields.get("Identifier") != identifier or not requirement:
        raise RuntimeError(f"Unexpected signing identifier or missing requirement: {path}")
    team = fields.get("TeamIdentifier")
    if signing["method"] == "apple-development":
        if (fields.get("Signature") == "adhoc"
                or not re.fullmatch(r"[A-Z0-9]{10}", team or "")
                or not re.search(r"^Authority=Apple Development:", details, re.MULTILINE)
                or "anchor apple generic" not in requirement[1]
                or "cdhash " in requirement[1]):
            raise RuntimeError(f"Expected certificate-based Apple Development identity: {path}")
    elif fields.get("Signature") != "adhoc":
        raise RuntimeError(f"Expected explicit ad hoc signing: {path}")
    return {"team_identifier": team, "designated_requirement": requirement[1]}


def application_icon(staging, resources):
    """Export the approved stable logo, preserving its square canvas and alpha."""
    iconset = staging / "TypingVE.iconset"
    iconset.mkdir()
    source = ROOT / "typing-windows/res/mole-main-source.png"
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            suffix = "@2x" if scale == 2 else ""
            run(["sips", "-z", str(size * scale), str(size * scale), str(source),
                 "--out", str(iconset / f"icon_{size}x{size}{suffix}.png")],
                capture_output=True, text=True)
    destination = resources / "TypingVE.icns"
    run(["iconutil", "--convert", "icns", "--output", str(destination), str(iconset)])
    if destination.read_bytes()[:4] != b"icns":
        raise RuntimeError("Invalid application icon export")


def build(release, requested_identity=None, ad_hoc=False):
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        raise RuntimeError("this development bundle targets an Apple Silicon Mac")
    for tool in ("cargo", "rustc", "codesign", "lipo", "plutil", "nm", "install_name_tool", "security", "sips", "iconutil"):
        if not shutil.which(tool):
            raise RuntimeError(f"required tool is unavailable: {tool}")
    signing = development_identity(requested_identity, ad_hoc)
    environment = dict(os.environ, MACOSX_DEPLOYMENT_TARGET="26.4")
    metadata = run([
        "cargo", "metadata", "--no-deps", "--format-version", "1", "--locked", "--offline",
    ], capture_output=True, text=True)
    package = next(item for item in json.loads(metadata.stdout)["packages"]
                   if item["name"] == "typing-macos")
    inputs = source_hashes()
    dependency_inputs = inputsim_hashes()
    dependency_command = ["cargo", "build", "--manifest-path", str(INPUTSIM / "Cargo.toml"),
                          "--target", ARCHITECTURE, "--target-dir", str(TARGET / "inputsim-macos"),
                          "--locked", "--offline"]
    if release:
        dependency_command.append("--release")
    run(dependency_command, env=environment)
    command = ["cargo", "build", "-p", "typing-macos", "--target", ARCHITECTURE,
               "--target-dir", str(TARGET), "--locked", "--offline"]
    if release:
        command.append("--release")
    run(command, env=environment)
    if inputs != source_hashes() or dependency_inputs != inputsim_hashes():
        raise RuntimeError("source inputs changed during the build; build again from stable inputs")
    profile = "release" if release else "debug"
    output = TARGET / "macos-dev"
    output.mkdir(parents=True, exist_ok=True)
    destination = output / "TypingVE.app"
    if destination.is_symlink():
        raise RuntimeError(f"refusing to replace a symbolic link: {destination}")
    if destination.exists():
        with (destination / "Contents/Info.plist").open("rb") as stream:
            if plistlib.load(stream).get("CFBundleIdentifier") != BUNDLE_ID:
                raise RuntimeError("destination is not a TypingVE development bundle")

    with tempfile.TemporaryDirectory(prefix=".typing-macos-", dir=output) as staging:
        staging = Path(staging)
        bundle = staging / "TypingVE.app"
        contents = bundle / "Contents"
        (contents / "MacOS").mkdir(parents=True)
        (contents / "Resources").mkdir()
        application_icon(staging, contents / "Resources")
        (contents / "Resources/languages").mkdir()
        for language in ("en", "zh-CN"):
            shutil.copy2(ROOT / "resources/languages" / (language + ".ini"), contents / "Resources/languages" / (language + ".ini"))
        shutil.copy2(ROOT / "docs/USER_GUIDE_MACOS.md", contents / "Resources/USER_GUIDE.md")
        shutil.copy2(ROOT / "docs/USER_GUIDE_MACOS.md", contents / "Resources/languages/en.md")
        shutil.copy2(ROOT / "typing-macos/resources/languages/zh-CN.md", contents / "Resources/languages/zh-CN.md")
        (contents / "Frameworks").mkdir()
        executable = contents / "MacOS/TypingVE"
        shutil.copy2(TARGET / ARCHITECTURE / profile / "typing-macos", executable)
        library = contents / "Frameworks/libinputsim.dylib"
        shutil.copy2(TARGET / "inputsim-macos" / ARCHITECTURE / profile / "libinputsim.dylib", library)
        run(["lipo", str(library), "-verify_arch", "arm64"])
        exports = run(["nm", "-gU", str(library)], capture_output=True, text=True).stdout
        if not all(any(line.split()[-1:] == [name] for line in exports.splitlines())
                   for name in ["_post_macos_key_v1", "_post_macos_key_v2", "_post_macos_key_v3", "_post_macos_unicode_v1", "_get_macos_caps_lock_v1", "_set_macos_caps_lock_v1", "_get_macos_caps_lock_v2", "_set_macos_caps_lock_v2"]):
            raise RuntimeError("InputSim is missing its required Mac posting exports")
        run(["install_name_tool", "-id", "@rpath/libinputsim.dylib", str(library)])
        run(["codesign", "--force", "--sign", signing["identity"], "--timestamp=none",
             "--identifier", BUNDLE_ID + ".inputsim", str(library)])
        run(["codesign", "--verify", "--strict", str(library)])
        library_signature = signature_details(library, BUNDLE_ID + ".inputsim", signing)
        shutil.copy2(ROOT / "typing-macos/resources/prototype.typing.ini", contents / "Resources/prototype.typing.ini")
        with (contents / "Info.plist").open("wb") as stream:
            plistlib.dump({
                "CFBundleDevelopmentRegion": "en",
                "CFBundleExecutable": "TypingVE",
                "CFBundleIdentifier": BUNDLE_ID,
                "CFBundleName": "TypingVE",
                "CFBundleDisplayName": "TypingVE",
                "CFBundleIconFile": "TypingVE.icns",
                "CFBundlePackageType": "APPL",
                "CFBundleShortVersionString": package["version"],
                "CFBundleVersion": package["version"],
                "LSMinimumSystemVersion": "26.4",
                "NSHighResolutionCapable": True,
                "LSUIElement": True,
                "NSPrincipalClass": "NSApplication",
            }, stream, sort_keys=True)
        build_info = {
            "bundle_identifier": BUNDLE_ID,
            "version": package["version"],
            "target": ARCHITECTURE,
            "profile": profile,
            "deployment_target": "26.4",
            "signing": {**signing, "team_identifier": library_signature["team_identifier"]},
            "source_sha256": inputs,
            "inputsim_source_sha256": dependency_inputs,
            "rustc": run(["rustc", "--version"], capture_output=True, text=True).stdout.strip(),
            "cargo": run(["cargo", "--version"], capture_output=True, text=True).stdout.strip(),
        }
        (contents / "Resources/build-info.json").write_text(
            json.dumps(build_info, indent=2) + "\n", encoding="utf-8")
        run(["plutil", "-lint", str(contents / "Info.plist")])
        run(["lipo", str(executable), "-verify_arch", "arm64"])
        run(["codesign", "--force", "--sign", signing["identity"], "--timestamp=none",
             "--identifier", BUNDLE_ID, str(bundle)])
        run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(bundle)])
        app_signature = signature_details(bundle, BUNDLE_ID, signing)
        if app_signature["team_identifier"] != library_signature["team_identifier"]:
            raise RuntimeError("App and InputSim signing teams differ")
        previous = staging / "previous.app"
        if destination.exists():
            destination.rename(previous)
        try:
            bundle.rename(destination)
        except OSError:
            if previous.exists():
                previous.rename(destination)
            raise
    print(f"Development bundle: {destination}")
    print(f"Signing: {signing['name']}; not a notarized product release.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", action="store_true", help="use Cargo's release profile")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--sign-identity", help="Apple Development certificate full name or SHA-1")
    modes.add_argument("--ad-hoc", action="store_true", help="explicitly use ad hoc signing")
    args = parser.parse_args()
    try:
        requested = (args.sign_identity if args.sign_identity is not None
                     else os.environ.get("TYPING_MACOS_SIGN_IDENTITY"))
        build(args.release, requested, args.ad_hoc)
    except (OSError, RuntimeError, subprocess.CalledProcessError, StopIteration, ValueError) as error:
        parser.exit(1, f"Mac bundle build failed: {error}\n")


if __name__ == "__main__":
    main()
