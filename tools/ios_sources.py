#!/usr/bin/env python3
"""The update lists ("sources") of the iOS app: one per edition, in packaging/ios/sources, read by
SideStore, AltStore, FlareStore and LiveContainer from the branch main.

    tools/ios_sources.py make [--releases FILE]   write them from the repository's releases
    tools/ios_sources.py check                    they are what those apps take (no network)
    tools/ios_sources.py verify                   and what the releases have now (network)
    tools/ios_sources.py --self-test

`make` runs once a release is out: a version is listed with the .ipa GitHub has, its size and its
SHA-256, and those apps refuse a file that differs. The rules checked here are theirs: AltStore's
source format (https://faq.altstore.io, "Make a source"), with what each of the four needs or
trips over:

- They refuse an update whose Info.plist asks for a permission the list doesn't name, so the names
  are the Info.plist's (packaging/ios/GameInfo.plist), and `check` holds them to it.
- No build number: an app installed by a link has none stored, and would show an update forever.
- Dates are plain days, which all of them read.
- Addresses are of letters, digits and `. _ - /` alone, as in the game's own links
  (crates/horizon-client/src/store_links.rs).
"""
import argparse
import json
import plistlib
import re
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FOLDER = ROOT / "packaging/ios/sources"
PLIST = ROOT / "packaging/ios/GameInfo.plist"
RELEASES_RS = ROOT / "crates/horizon-client/src/ios_releases.rs"
REPOSITORY = "shopifygav222/horizon-pocket-edition-ios"
SITE = f"https://github.com/{REPOSITORY}"
ICON_FILE = "packaging/ios/Assets.xcassets/AppIcon.appiconset/AppIcon-1024@1x.png"
ICON = f"https://raw.githubusercontent.com/{REPOSITORY}/main/{ICON_FILE}"
TINT = "#8B76F0"
BUNDLE = "dev.horizon.pocketedition"
# The versions a list has, the newest first: the ones before it are there to go back to.
MOST = 5
MICROPHONE = "NSMicrophoneUsageDescription"
VOICE = (
    "Voice chat with the players of your shared world uses the microphone, only while you turn it "
    "on. A native mod built into this app may ask for it too."
)
ABOUT = (
    "Horizon Pocket Edition plays Minecraft: Java Edition worlds and servers on iPhone and iPad, "
    "with touch controls, mods, shaders and resource packs."
)
OWN_MODS = (
    "If you built your own mods into the app, update it in the game instead (Options > Mods): the "
    "version here does not have them.\n\nNot an official Minecraft product; not approved by or "
    "associated with Mojang or Microsoft."
)
# By the suffix of an edition's release tags (`Edition::tag_suffix` in ios_releases.rs).
EDITIONS = {
    "": (
        "Horizon PE",
        "Java Edition worlds and servers on your phone",
        "Play alone, on servers, or with friends by invite code.",
    ),
    "-shared-worlds": (
        "Horizon PE: Shared Worlds",
        "With shared worlds and voice chat",
        "This edition adds shared worlds, which any of your group can open, and voice chat in them.",
    ),
    "-shared-worlds-mods": (
        "Horizon PE: Shared Worlds + Mods",
        "With shared worlds, voice chat and 15 mods",
        "This edition adds shared worlds, voice chat in them, and 15 mods ready from the first start.",
    ),
}
PLAIN = re.compile(r"https://[A-Za-z0-9.-]+(/[A-Za-z0-9._-]+)+")


def file_of(suffix):
    return FOLDER / f"horizon-pe{suffix}.json"


def number(version):
    return tuple(int(n) for n in version.split("."))


def privacy_of(plist):
    return {k: v for k, v in plist.items() if k.endswith("UsageDescription")}


def notes(body):
    """What a release says is new in it, as plain lines: the bold start of each item, or all of
    a short one. The sections before the first about its version are left out."""
    lines = []
    listed = False
    for line in (body or "").replace("\r\n", "\n").split("\n"):
        if line.startswith("#"):
            listed = bool(re.match(r"#+ (New|Fixed|Changed|Controls)\b", line))
        elif listed and line.startswith("- "):
            text = re.sub(r"\s*\(\[[^\]]*\]\([^)]*\)(, \[[^\]]*\]\([^)]*\))*\)", "", line[2:])
            text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
            text = re.sub(r"[*`]", "", text).strip()
            lines.append(f"- {text}")
    said = "\n".join(lines)
    while len(said) > 1500:
        lines.pop()
        said = "\n".join(lines + ["- And more: see the release on GitHub."])
    return said or "See the release on GitHub."


def versions_in(releases, suffix):
    """The edition's releases as versions, the newest first."""
    found = {}
    tag = re.compile(r"v(\d+(?:\.\d+)*)" + re.escape(suffix))
    for release in releases:
        named = tag.fullmatch(release["tag_name"])
        if not named or release["draft"] or release["prerelease"]:
            continue
        ipas = [a for a in release["assets"] if a["name"].endswith(".ipa")]
        if len(ipas) != 1:
            raise SystemExit(f"{release['tag_name']} has {len(ipas)} .ipa files")
        ipa = ipas[0]
        digest = ipa.get("digest") or ""
        if not digest.startswith("sha256:"):
            raise SystemExit(f"{release['tag_name']}: GitHub gives no SHA-256")
        found[named[1]] = {
            "version": named[1],
            "date": release["published_at"][:10],
            "localizedDescription": notes(release.get("body")),
            "downloadURL": ipa["browser_download_url"],
            "size": ipa["size"],
            "sha256": digest.removeprefix("sha256:").lower(),
            "minOSVersion": plistlib.loads(PLIST.read_bytes())["MinimumOSVersion"],
        }
    return [found[v] for v in sorted(found, key=number, reverse=True)[:MOST]]


def source(suffix, releases, plist):
    name, subtitle, adds = EDITIONS[suffix]
    versions = versions_in(releases, suffix)
    if not versions:
        raise SystemExit(f"no release of {name}")
    privacy = privacy_of(plist)
    if suffix:
        privacy[MICROPHONE] = VOICE
    newest = versions[0]
    return {
        "name": name,
        "identifier": f"{BUNDLE}.source{suffix}",
        "subtitle": subtitle,
        "description": f"New versions of {name}, as they come out.",
        "iconURL": ICON,
        "website": SITE,
        "tintColor": TINT,
        "featuredApps": [BUNDLE],
        "apps": [
            {
                "name": name,
                "bundleIdentifier": BUNDLE,
                "developerName": "Horizon PE",
                "subtitle": subtitle,
                "localizedDescription": f"{ABOUT}\n\n{adds}\n\n{OWN_MODS}",
                "iconURL": ICON,
                "tintColor": TINT,
                "category": "games",
                "screenshotURLs": [],
                # The newest once more, for apps that read the format's first form.
                "version": newest["version"],
                "versionDate": newest["date"],
                "versionDescription": newest["localizedDescription"],
                "downloadURL": newest["downloadURL"],
                "size": newest["size"],
                "versions": versions,
                "appPermissions": {"entitlements": [], "privacy": privacy},
            }
        ],
        "news": [],
    }


def wrong_with(listed, suffix, plist):
    """What the four apps would refuse, or read otherwise than it is meant."""
    bad = []

    def need(ok, what):
        if not ok:
            bad.append(what)

    name = EDITIONS[suffix][0]
    need(listed.get("name") == name, "the list's name")
    need(listed.get("identifier") == f"{BUNDLE}.source{suffix}", "the list's identifier")
    need("version" not in listed, "a list with a `version` is of SideStore's second format")
    apps = listed.get("apps") or []
    need(len(apps) == 1, "one app")
    for app in apps:
        for key in ("name", "bundleIdentifier", "developerName", "localizedDescription", "iconURL"):
            need(isinstance(app.get(key), str) and app[key], f"the app's {key}")
        need(app.get("bundleIdentifier") == BUNDLE, "the app's bundle identifier")
        need("marketplaceID" not in app, "a marketplace ID is AltStore PAL's")
        need(listed.get("iconURL") == app.get("iconURL") == ICON, "the icon's address")
        need(PLAIN.fullmatch(listed.get("website") or ""), "the website's address")
        need(app.get("screenshotURLs") == [], "no pictures are listed")
        allowed = app.get("appPermissions", {})
        need(allowed.get("entitlements") == [], "the app is unsigned: no entitlements")
        named = allowed.get("privacy", {})
        asked = privacy_of(plist)
        need(set(named) == set(asked), f"the permissions: {sorted(set(named) ^ set(asked))}")
        need(all(isinstance(v, str) and v for v in named.values()), "a permission's reason")
        versions = app.get("versions") or []
        need(1 <= len(versions) <= MOST, "how many versions")
        order = [number(v["version"]) for v in versions]
        need(order == sorted(set(order), reverse=True), "the newest version first, each once")
        for v in versions:
            at = v["version"]
            need(re.fullmatch(r"\d+(\.\d+)+", at), f"{at}: the version")
            need(re.fullmatch(r"\d{4}-\d\d-\d\d", v.get("date", "")), f"{at}: the date")
            need(isinstance(v.get("size"), int) and v["size"] > 1_000_000, f"{at}: the size")
            need(re.fullmatch(r"[0-9a-f]{64}", v.get("sha256", "")), f"{at}: the SHA-256")
            need(v.get("minOSVersion") == plist["MinimumOSVersion"], f"{at}: the oldest iOS")
            need(v.get("localizedDescription"), f"{at}: what is new")
            need("buildVersion" not in v and "buildNumber" not in v, f"{at}: a build number")
            url = v.get("downloadURL", "")
            need(PLAIN.fullmatch(url), f"{at}: the address {url}")
            start = f"{SITE}/releases/download/v{at}{suffix}/"
            need(url.startswith(start) and url.endswith(".ipa"), f"{at}: another release's file")
        if versions:
            newest = versions[0]
            first = {
                "version": newest["version"],
                "versionDate": newest["date"],
                "versionDescription": newest["localizedDescription"],
                "downloadURL": newest["downloadURL"],
                "size": newest["size"],
            }
            for key, value in first.items():
                need(app.get(key) == value, f"the app's {key} is the newest version's")
    return bad


def read(url, method="GET"):
    request = urllib.request.Request(url, method=method, headers={"User-Agent": "HorizonPE"})
    return urllib.request.urlopen(request, timeout=30)


def live():
    with read(f"https://api.github.com/repos/{REPOSITORY}/releases?per_page=100") as answer:
        return json.load(answer)


def written(suffix):
    return json.loads(file_of(suffix).read_text(encoding="utf-8"))


def check():
    plist = plistlib.loads(PLIST.read_bytes())
    bad = []
    # The editions of the game's own source have a list each.
    for suffix in re.findall(r'=> "(-[a-z-]*|)",', RELEASES_RS.read_text(encoding="utf-8")):
        if suffix not in EDITIONS:
            bad.append(f"no list for the edition {suffix}")
    for suffix in EDITIONS:
        path = file_of(suffix)
        bad += [f"{path.name}: {what}" for what in wrong_with(written(suffix), suffix, plist)]
    if not (ROOT / ICON_FILE).is_file():
        bad.append(f"no icon at {ICON_FILE}")
    return bad


def verify():
    releases = live()
    plist = plistlib.loads(PLIST.read_bytes())
    bad = check()
    with read(ICON, "HEAD") as answer:
        if answer.headers.get("Content-Type") != "image/png":
            bad.append("the icon is not on main")
    for suffix in EDITIONS:
        name = file_of(suffix).name
        have, want = written(suffix), source(suffix, releases, plist)
        if have["apps"][0]["versions"] != want["apps"][0]["versions"]:
            bad.append(f"{name}: the releases are others now: run `make`")
        for v in have["apps"][0]["versions"]:
            with read(v["downloadURL"], "HEAD") as answer:
                length = int(answer.headers.get("Content-Length") or 0)
            if length != v["size"]:
                bad.append(f"{name}: {v['version']} is {length} bytes, not {v['size']}")
        print(f"{name}: {have['apps'][0]['version']} is the newest")
    return bad


def self_test():
    plist = plistlib.loads(PLIST.read_bytes())

    def release(tag, ipa, **other):
        return {
            "tag_name": tag,
            "draft": False,
            "prerelease": False,
            "published_at": "2026-12-23T23:10:22Z",
            "body": "**Bold start.**\n\n## New in it\n\n- **A thing** works ([issue 47](https://x.test/47)).\n"
            "- See [the page](https://x.test/a).\n\n## Which one\n\n- Not this.\n",
            "assets": [
                {
                    "name": ipa,
                    "browser_download_url": f"{SITE}/releases/download/{tag}/{ipa}",
                    "size": 55_936_918,
                    "digest": "sha256:" + "AB" * 32,
                }
            ],
            **other,
        }

    releases = [
        release("v1.9.0", "HorizonPE-1.9.0.ipa"),
        release("v1.10.0", "HorizonPE-1.10.0.ipa"),
        release("v2.0.0", "HorizonPE-2.0.0.ipa", draft=True),
        release("v2.1.0", "HorizonPE-2.1.0.ipa", prerelease=True),
        release("native-builds", "x.ipa"),
        release("v1.10.0-shared-worlds", "HorizonPE-1.10.0-SharedWorlds.ipa"),
        release("v1.11.0-shared-worlds-mods", "HorizonPE-1.11.0-SharedWorlds-Mods.ipa"),
    ]
    made = {suffix: source(suffix, releases, plist) for suffix in EDITIONS}
    versions = [[v["version"] for v in m["apps"][0]["versions"]] for m in made.values()]
    assert versions == [["1.10.0", "1.9.0"], ["1.10.0"], ["1.11.0"]], versions
    newest = made[""]["apps"][0]["versions"][0]
    assert newest["localizedDescription"] == "- A thing works.\n- See the page.", newest
    assert newest["sha256"] == "ab" * 32 and newest["date"] == "2026-12-23"
    for suffix, listed in made.items():
        assert wrong_with(listed, suffix, plist) == [], wrong_with(listed, suffix, plist)

    def spoiled(change):
        listed = json.loads(json.dumps(made[""]))
        change(listed, listed["apps"][0], listed["apps"][0]["versions"])
        return wrong_with(listed, "", plist)

    # Each thing one of the apps trips over is caught.
    for change in (
        lambda s, a, v: s.update(version=2),
        lambda s, a, v: a["appPermissions"]["privacy"].pop(MICROPHONE),
        lambda s, a, v: a["appPermissions"]["privacy"].update(NSCameraUsageDescription="x"),
        lambda s, a, v: a.update(bundleIdentifier="dev.horizon.game"),
        lambda s, a, v: a.update(version="1.9.0"),
        lambda s, a, v: v.reverse(),
        lambda s, a, v: v.append(dict(v[1])),
        lambda s, a, v: v[0].update(buildVersion="421"),
        lambda s, a, v: v[0].update(sha256="AB" * 32),
        lambda s, a, v: v[0].update(size=0),
        lambda s, a, v: v[0].update(date="23 December"),
        lambda s, a, v: v[1].update(downloadURL=v[0]["downloadURL"]),
        lambda s, a, v: v[0].update(downloadURL=v[0]["downloadURL"] + "?x=1"),
    ):
        assert spoiled(change), "a spoiled list passed"
    long = "## New\n" + "\n".join(f"- {i} " + "word " * 40 for i in range(30))
    assert len(notes(long)) <= 1600 and notes(long).endswith("GitHub.")
    assert notes(None) == "See the release on GitHub."
    print("ios_sources: self-test passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("what", nargs="?", choices=["make", "check", "verify"])
    parser.add_argument("--releases", type=Path, help="the releases as GitHub's API lists them")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        if not args.what:
            return
    if args.what == "make":
        listed = args.releases and json.loads(args.releases.read_text(encoding="utf-8"))
        releases = listed or live()
        plist = plistlib.loads(PLIST.read_bytes())
        for suffix in EDITIONS:
            made = source(suffix, releases, plist)
            text = json.dumps(made, indent=2, ensure_ascii=True) + "\n"
            file_of(suffix).write_text(text, encoding="utf-8", newline="\n")
            print(f"{file_of(suffix).name}: {made['apps'][0]['version']}")
        bad = check()
    elif args.what == "verify":
        bad = verify()
    else:
        bad = check()
    for what in bad:
        print(f"::error::{what}")
    if bad:
        sys.exit(1)
    print("The update lists are as they should be.")


if __name__ == "__main__":
    main()
