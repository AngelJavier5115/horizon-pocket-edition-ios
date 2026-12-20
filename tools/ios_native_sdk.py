#!/usr/bin/env python3
"""Catalog mods compiled into the iOS app (docs/ios.md).

An iPhone runs no code its app did not ship with, so where Starling's Android app opens a library a mod
was built into (tools/android_native_sdk.py), a catalog mod here is one more crate of the app's own
program: its package joins the workspace, the program names its hooks, and the app carries its package
where the game reads it.

    python3 tools/ios_native_sdk.py add INDEX OUT id@version...   # rewrites this checkout: a CI runner's
    python3 tools/ios_native_sdk.py list INDEX                    # the catalog's native mods, id@version
    python3 tools/ios_native_sdk.py pick-index COPY OUT           # the registry's index, else this port's COPY
    python3 tools/ios_native_sdk.py index-check INDEX              # whether the app can read this index
    python3 tools/ios_native_sdk.py survey INDEX REPORT [I/N [LOGS]]  # compile part I of N of the native mods
    python3 tools/ios_native_sdk.py merge INDEX LIST SUMMARY REPORT... [--source TEXT] [--allow-shrink]
    python3 tools/ios_native_sdk.py content INDEX REPORT           # which content mods an iPhone runs
    python3 tools/ios_native_sdk.py content-merge REPORT LIST SUMMARY [--source TEXT] [--allow-shrink]
    python3 tools/ios_native_sdk.py check PACKAGE.hmod            # whether a build can take this one
    python3 tools/ios_native_sdk.py --self-test

`add` fetches each mod's package from the registry's INDEX (its SHA-256 checked, a version the registry
took back refused), unpacks it as the workspace package `native-mods-build/<id>/` (a plain Rust library,
`hmod_<id>`), writes `crates/horizon-ios-game/src/built_mods.rs` (the mods' entries, their build records
and their packages' folder, which `app.rs` hands the engine as the desktop's mod host does its own) and
adds the packages to that crate's dependencies. OUT gets `horizon-native-mods/<id>/`, each mod's whole
package: the build copies it beside the app's program, where the engine reads a built mod's manifest and
content (`horizon_mod_package::runtime::Runtime::load`). It also prints, as JSON, what it built in.

`pick-index` is the index step of the checks below: Horizon's registry when it answers (its index must be
one the app reads, or the run fails: a registry that answers is never quietly replaced), else this port's
copy of the index (packaging/ios/registry), only when the registry can't be reached. It says which it
took, as a step output and in the run's summary.

`survey` takes the part I of N of the catalog's native mods (a mod's part is a hash of its id, so each
mod always has the same part) and, for each, tries its newest version for this game and, when that does
not compile, up to OLDER_TRIES older ones that the registry did not take back. Each version is unpacked
as the workspace's only package and compiled alone (`cargo check -p hmod-<id>`), so a package that does
not resolve or does not compile fails only itself. REPORT gets, for each mod, what was tried and the
newest version that compiled. `merge` puts the parts' reports together, checks that they cover every
native mod exactly once, writes the list the game's catalog offers from (packaging/ios/catalog-buildable.json:
each mod and the version that compiled, which the catalog then installs) and a summary naming every mod
left out with its first error. The catalog-mods-check workflow runs them.

`content` opens the packages of the catalog's content mods the same way (newest first, up to OLDER_TRIES
older) and `content-merge` writes packaging/ios/catalog-content.json: each content mod an iPhone runs, in
the newest version whose package is content alone.

A build takes what Starling's own store takes: a mod that uses only the mod API. One with
`[native.*]` tables (mixins, bridges, modules: changes to the game's own source), a build script, or a
dependency that is not a registry crate is refused, with the reason.
"""

import datetime
import hashlib
import http.client
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.error
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parent.parent
MODS_DIR = "native-mods-build"
GAME = ROOT / "crates" / "horizon-ios-game"
BUILT = GAME / "src" / "built_mods.rs"
API = "horizon-mod-api"
# The API crate's library name (its `[lib] name`): what a mod that depends on it under its own name calls it.
API_LIB = "mod_api"
ID = re.compile(r"[a-z0-9][a-z0-9_]{0,63}")
# The registry's id rule (`valid_id`), which is wider than a crate name: an id may start with `_`.
ID_RULE = re.compile(r"[a-z0-9_]{1,64}")
VERSION = re.compile(r"[0-9A-Za-z][0-9A-Za-z.+_-]{0,31}")
SIDES = {"both": "Both", "client": "Client", "server": "Server"}
# The most a package may hold unpacked: a mod is source and a few pictures.
MOST_BYTES = 64 << 20
MARK = "# The catalog mods this build has (tools/ios_native_sdk.py):"


# The versions of a mod tried after its newest one, when that does not compile.
OLDER_TRIES = 3
# The longest one mod's compile may take.
BUILD_SECONDS = 30 * 60
# The index the app reads (crates/horizon-mod-package/src/index.rs `SCHEMA`, `MAX_FILE`) and the
# registry's own place for it (launcher/src/browser/horizon.rs `INDEX_URL`).
INDEX_SCHEMA = 1
MOST_FILE = 64 << 20
MOST_INDEX = 16 << 20
LIVE_INDEX = "https://horizon-rust.github.io/horizon-mods/index.json"
# Fewer than this many mods in a list, and it is not held to its last size.
GUARDED = 20


class Refused(Exception):
    """Why a build can't take a mod."""


class Unreachable(Exception):
    """A file that could not be downloaded: the network's fault or the host's, not the package's."""


def read_index(index: Path) -> dict:
    return json.loads(index.read_text(encoding="utf-8"))


def native_mods(data: dict) -> dict:
    """The index's native mods, by id."""
    return {p["id"]: p for p in data["projects"]
            if isinstance(p, dict) and p.get("kind") == "native-mod" and isinstance(p.get("id"), str)}


def revoked_of(data: dict) -> list:
    """The index's entries for files the registry took back."""
    return [r for r in data.get("revoked") or [] if isinstance(r, dict)]


def versions_of(project: dict) -> list:
    """A project's versions, newest first."""
    return [v for v in project.get("versions") or [] if isinstance(v, dict)]


def projects(index: Path) -> tuple[dict, list]:
    data = read_index(index)
    return native_mods(data), revoked_of(data)


def taken_back(revoked: list, mod_id: str, sha256: str) -> dict | None:
    """The registry's entry that took this file back, if one did. An entry names the file by its
    SHA-256, or every file of the project when it names none (`Index::revoked`): it never names a
    version, so the file's hash is what is asked."""
    for entry in revoked:
        if entry.get("id") != mod_id:
            continue
        named = entry.get("sha256")
        if named is None or str(named).lower() == str(sha256).lower():
            return entry
    return None


def find(index: Path, mod_id: str, version: str) -> dict:
    """The registry's file for `mod_id` at `version`: its url, size and sha256."""
    listed, revoked = projects(index)
    project = listed.get(mod_id)
    if project is None:
        raise Refused(f"{mod_id}: the catalog has no native mod by that name")
    for entry in versions_of(project):
        if entry.get("version") == version:
            file = entry["file"]
            back = taken_back(revoked, mod_id, file.get("sha256", ""))
            if back is not None:
                reason = str(back.get("reason") or "").strip()
                raise Refused(f"{mod_id} {version}: the catalog took that version back"
                              + (f": {reason}" if reason else ""))
            return file
    raise Refused(f"{mod_id}: the catalog has no version {version}")


def game_version() -> str | None:
    """The Minecraft version this source plays: each version in the registry is for one, and the app
    installs only those for its own. None when the source can't say (then no version is left out)."""
    try:
        text = (ROOT / "crates" / "horizon-core" / "src" / "version.rs").read_text(encoding="utf-8")
    except OSError:
        return None
    found = re.search(r'pub const VERSION_ID: &str = "([^"]+)";', text)
    return found.group(1) if found else None


def tryable(project: dict, revoked: list, game: str | None, older: int = OLDER_TRIES,
            known: str | None = None) -> list:
    """The versions of a project worth trying, newest first: those for `game` that the registry did
    not take back, the newest and at most `older` before it, and last the version `known` to have
    compiled before (the list the check wrote last time) when the registry still has it: a mod that
    built must not drop out of the catalog only because newer versions pile up above it."""
    found = []
    for entry in versions_of(project):
        file = entry.get("file")
        if not isinstance(file, dict) or (game is not None and entry.get("game") != game):
            continue
        if taken_back(revoked, project["id"], str(file.get("sha256", ""))) is not None:
            continue
        found.append(entry)
    chosen = found[: 1 + older]
    if known and all(entry.get("version") != known for entry in chosen):
        chosen += [entry for entry in found if entry.get("version") == known][:1]
    return chosen


def known_versions(root: Path = ROOT) -> dict:
    """The version of each mod the last check found to compile: the committed list, by mod id."""
    try:
        listed = json.loads((root / "packaging" / "ios" / "catalog-buildable.json").read_text(encoding="utf-8"))["mods"]
    except (OSError, ValueError, KeyError, TypeError):
        return {}
    return {m: v for m, v in listed.items() if isinstance(m, str) and isinstance(v, str)} if isinstance(listed, dict) else {}


def shard_of(mod_id: str, count: int) -> int:
    """Which of `count` parts a mod is in: by its id's hash, so it is always in the same one."""
    return int.from_bytes(hashlib.sha256(mod_id.encode("utf-8")).digest()[:8], "big") % count


def parse_part(text: str) -> tuple[int, int]:
    """`I/N`: part I (from 0) of N."""
    match = re.fullmatch(r"(\d{1,3})/(\d{1,3})", text)
    if not match or not 0 <= int(match[1]) < int(match[2]):
        sys.exit(f"ios_native_sdk: {text!r} is not I/N with I below N")
    return int(match[1]), int(match[2])


def fetch(file: dict) -> bytes:
    url = file["url"]
    # The registry's own storage, or (this port's copy of the index, while the registry is away) a
    # release of the author's repository. Either way the file must be the one the index lists.
    if not re.fullmatch(r"https://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+/releases/download/[^?#]+", url):
        raise Refused(f"{url}: not a release file on GitHub")
    if int(file.get("size", 0)) > MOST_BYTES:
        raise Refused(f"{file.get('name')}: larger than a mod's package may be")
    with urllib.request.urlopen(url, timeout=120) as response:
        data = response.read(MOST_BYTES + 1)
    if len(data) > MOST_BYTES or hashlib.sha256(data).hexdigest() != file["sha256"]:
        raise Refused(f"{file.get('name')}: not the file the catalog lists (its SHA-256 differs)")
    return data


def download(file: dict, *, fetcher=None, wait=time.sleep, tries: int = 3) -> bytes:
    """`fetch`, again after a network fault: a mod is not left out of a list for a dropped connection.
    A file that stays out of reach is `Unreachable`, which is not the package's fault."""
    fetcher = fetcher or fetch
    last = "no answer"
    for attempt in range(tries):
        try:
            return fetcher(file)
        except Refused:
            raise
        except urllib.error.HTTPError as error:
            last = f"the host answered {error.code}"
            if error.code < 500 and error.code != 429:
                break
        except (urllib.error.URLError, http.client.HTTPException, OSError) as error:
            last = str(error)
        if attempt + 1 < tries:
            wait(5 * (attempt + 1))
    raise Unreachable(f"{file.get('name')}: could not be downloaded ({last})")


def members(data: bytes) -> dict[str, bytes]:
    """The package's files by their path inside it, refusing any that would leave it."""
    files = {}
    total = 0
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for info in z.infolist():
            name = info.filename
            if info.is_dir():
                continue
            parts = Path(name).parts
            if not name or name.startswith(("/", "\\")) or ".." in parts or ":" in name or "\\" in name:
                raise Refused(f"a file of the package is named {name!r}")
            total += info.file_size
            if total > MOST_BYTES:
                raise Refused("the package is larger unpacked than a mod's may be")
            files[name] = z.read(info)
    return files


def hooks_path(files: dict[str, bytes], mod_id: str) -> str:
    """Where `#[horizon_mod]` puts the mod's `hooks()`: the module of the file that has the attribute."""
    for name in sorted(files):
        if not (name.startswith("src/") and name.endswith(".rs")):
            continue
        text = files[name].decode("utf-8", errors="replace")
        if re.search(r"#\[\s*(\w+\s*::\s*)?horizon_mod\s*\]", text):
            module = [part for part in Path(name[4:]).with_suffix("").parts if part not in ("lib", "mod")]
            return "::".join(["crate", *module, "hooks"])
    raise Refused(f"{mod_id}: no #[horizon_mod] in its source")


def plan(files: dict[str, bytes]) -> dict:
    """What a build needs to know of a package, or why it can't take it."""
    if "horizon-mod.toml" not in files:
        raise Refused("the package has no horizon-mod.toml")
    manifest = tomllib.loads(files["horizon-mod.toml"].decode("utf-8"))
    mod_id, version = manifest.get("id"), manifest.get("version")
    if not isinstance(mod_id, str) or not ID.fullmatch(mod_id):
        raise Refused(f"its id {mod_id!r} is not a crate's name")
    if not isinstance(version, str) or not VERSION.fullmatch(version):
        raise Refused(f"{mod_id}: its version {version!r} is not one a build can name")
    native = manifest.get("native")
    if not isinstance(native, dict):
        raise Refused(f"{mod_id}: not a native mod")
    tables = sorted(key for key, value in native.items() if isinstance(value, (list, dict)))
    if tables:
        raise Refused(f"{mod_id}: it changes the game's own source ([native.{', native.'.join(tables)}]), "
                      "which a build from the catalog does not do")
    if "build.rs" in files:
        raise Refused(f"{mod_id}: it has a build script, which a build from the catalog does not run")
    if "Cargo.toml" not in files or "src/lib.rs" not in files:
        raise Refused(f"{mod_id}: the package has no Cargo.toml or src/lib.rs")
    cargo = tomllib.loads(files["Cargo.toml"].decode("utf-8"))
    for section in ("build-dependencies", "target", "patch", "replace", "workspace"):
        if section in cargo:
            raise Refused(f"{mod_id}: its Cargo.toml has [{section}], which a build from the catalog does not take")
    if cargo.get("package", {}).get("build"):
        raise Refused(f"{mod_id}: it has a build script, which a build from the catalog does not run")
    if cargo.get("lib", {}).get("proc-macro"):
        raise Refused(f"{mod_id}: a procedural macro is no mod")
    api_name = None
    dependencies = []
    local_members = []
    for name, spec in cargo.get("dependencies", {}).items():
        package = spec.get("package", name) if isinstance(spec, dict) else name
        if package == API:
            api_name = name
            dependencies.append((name, None))
        elif isinstance(spec, str):
            dependencies.append((name, {"version": spec}))
        elif isinstance(spec, dict) and "path" in spec:
            raw_path = spec.get("path")
            if (not isinstance(raw_path, str) or not raw_path or "\\" in raw_path
                    or ":" in raw_path or raw_path.startswith("/")):
                raise Refused(f"{mod_id}: its local dependency {name} has an unsafe path")
            local_path = PurePosixPath(raw_path)
            if any(part in ("", ".", "..") for part in local_path.parts):
                raise Refused(f"{mod_id}: its local dependency {name} has an unsafe path")
            normalized = local_path.as_posix()
            nested_manifest = f"{normalized}/Cargo.toml"
            nested_source = f"{normalized}/src/lib.rs"
            if nested_manifest not in files or nested_source not in files:
                raise Refused(f"{mod_id}: its local dependency {name} is not complete inside the mod package")
            try:
                nested = tomllib.loads(files[nested_manifest].decode("utf-8"))
            except (UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
                raise Refused(f"{mod_id}: its local dependency {name} has an unreadable Cargo.toml ({error})")
            nested_package = nested.get("package")
            if not isinstance(nested_package, dict) or not isinstance(nested_package.get("name"), str):
                raise Refused(f"{mod_id}: its local dependency {name} has no package name")
            if "build.rs" in files or f"{normalized}/build.rs" in files or nested_package.get("build"):
                raise Refused(f"{mod_id}: its local dependency {name} has a build script")
            if any(section in nested for section in ("build-dependencies", "target", "patch", "replace", "workspace")):
                raise Refused(f"{mod_id}: its local dependency {name} uses unsupported Cargo sections")
            nested_lib = nested.get("lib", {})
            if isinstance(nested_lib, dict) and nested_lib.get("proc-macro"):
                raise Refused(f"{mod_id}: its local dependency {name} is a procedural macro")
            for nested_name, nested_spec in nested.get("dependencies", {}).items():
                if isinstance(nested_spec, dict) and any(
                    key in nested_spec for key in ("path", "git", "registry", "registry-index")
                ):
                    raise Refused(
                        f"{mod_id}: local dependency {name} has an external/local dependency {nested_name}"
                    )
            local_members.append(normalized)
            dependencies.append((name, spec))
        elif any(key in spec for key in ("path", "git", "registry", "registry-index")):
            raise Refused(f"{mod_id}: its dependency {name} is not a registry crate")
        else:
            dependencies.append((name, spec))
    if api_name is None:
        raise Refused(f"{mod_id}: it does not depend on {API}")
    side = SIDES.get(manifest.get("side", "both"))
    if side is None:
        raise Refused(f"{mod_id}: its side {manifest.get('side')!r} is none a mod has")
    return {
        "id": mod_id,
        "version": version,
        "side": side,
        "hooks": hooks_path(files, mod_id),
        "api": API_LIB if api_name == API else api_name.replace("-", "_"),
        "dependencies": dependencies,
        "local_members": local_members,
        "edition": str(cargo.get("package", {}).get("edition", "2024")),
        "features": cargo.get("features", {}),
    }


def value(v) -> str:
    """A TOML value (strings, booleans, numbers, lists of them, inline tables)."""
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return str(v)
    if isinstance(v, str):
        return json.dumps(v)
    if isinstance(v, list):
        return "[" + ", ".join(value(x) for x in v) + "]"
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{k} = {value(x)}" for k, x in v.items()) + " }"
    raise Refused(f"a manifest value of a kind a build does not write: {v!r}")


def package_manifest(p: dict) -> str:
    """The mod's Cargo manifest as a package of this workspace: its own registry dependencies, and this
    checkout's API crate in place of the SDK's it was written against."""
    api = (ROOT / "crates" / API).as_posix()
    lines = ["[package]", f'name = "hmod-{p["id"]}"', f'version = "0.0.0"', f'edition = "{p["edition"]}"',
             "publish = false", "", "[lib]", f'name = "hmod_{p["id"]}"', 'path = "src/lib.rs"', "",
             "[dependencies]"]
    for name, spec in p["dependencies"]:
        if spec is None:
            package = "" if name == API else f'package = "{API}", '
            lines.append(f'{name} = {{ {package}path = "{api}" }}')
        else:
            lines.append(f"{name} = {value(spec)}")
    if p["features"]:
        lines += ["", "[features]"] + [f"{name} = {value(list(on))}" for name, on in p["features"].items()]
    return "\n".join(lines) + "\n"


ENTRY = '''
/// Horizon PE: this mod's entry for the app's program, which it is compiled into
/// (tools/ios_native_sdk.py; crates/horizon-ios-game/src/built_mods.rs).
#[doc(hidden)]
pub mod horizon_pe_entry {{
    pub fn entry() -> {api}::ModEntry {{
        {api}::ModEntry::new("{id}", {hooks}())
    }}
}}
'''


def built_mods(plans: list[dict]) -> str:
    """crates/horizon-ios-game/src/built_mods.rs for these mods."""
    records = "".join(
        f'    mod_platform::__private::native::BuiltMod {{\n        id: "{p["id"]}",\n'
        f'        version: "{p["version"]}",\n        side: mod_platform::Side::{p["side"]},\n    }},\n'
        for p in plans)
    entries = "".join(f'        hmod_{p["id"]}::horizon_pe_entry::entry(),\n' for p in plans)
    names = ", ".join(f'{p["id"]} {p["version"]}' for p in plans)
    return f'''//! The code mods this app was built with: {names}. Written by tools/ios_native_sdk.py for this
//! build; the file in the repository is the one of an app without mods.

/// The mods compiled into this program, as the engine checks their packages against them.
static BUILT: &[mod_platform::__private::native::BuiltMod] = &[
{records}];

/// The mods' entries and typed listeners in the order they were built in, and their packages (beside
/// the program, in `horizon-native-mods/`), for `horizon_mod_host::load_code`. A package that does not
/// read leaves every mod out, with the reason in the log: the engine refuses an entry without its
/// checked manifest.
pub fn built() -> (
    Vec<mod_platform::ModEntry>,
    Vec<horizon_mod_host::SlotListener>,
    horizon_mod_package::runtime::Runtime,
) {{
    let packages = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|program| {{
            horizon_mod_package::runtime::Runtime::load(&program, BUILT)
                .map_err(|error| error.to_string())
        }});
    match packages {{
        Ok(packages) => {{
            // In stderr.log, before the game's own log opens (the Simulator's check reads it).
            eprintln!("Horizon: mods built into this app: {names}");
            (
                vec![
{entries}                ],
                Vec::new(),
                packages,
            )
        }}
        Err(error) => {{
            eprintln!("Horizon: the mods this app was built with are left out: {{error}}");
            Default::default()
        }}
    }}
}}
'''


def unpack(folder: Path, mod_id: str, files: dict[str, bytes], p: dict) -> None:
    """The mod as the workspace package `folder/<id>/`, with its entry for the program."""
    work = folder / mod_id
    for name, data in files.items():
        target = work / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    (work / "Cargo.toml").write_text(package_manifest(p), encoding="utf-8")
    with open(work / "src" / "lib.rs", "a", encoding="utf-8") as lib:
        lib.write(ENTRY.format(api=p["api"], id=mod_id, hooks=p["hooks"]))


def workspace_member(root: Path = ROOT, extra_members: list[str] | None = None) -> None:
    """The mods' folder and any safe nested local crates join the workspace."""
    manifest = root / "Cargo.toml"
    text = manifest.read_text(encoding="utf-8")
    required = [f'"{MODS_DIR}/*"']
    required.extend(f'"{member}"' for member in (extra_members or []))
    missing = [line for line in dict.fromkeys(required) if line not in text]
    if not missing:
        return
    head = "members = [\n"
    if text.count(head) != 1:
        sys.exit("ios_native_sdk: Cargo.toml has no single `members = [` to add the mods' folder to")
    additions = "".join(f"    {line},\n" for line in missing)
    manifest.write_text(text.replace(head, f"{head}{additions}", 1), encoding="utf-8")


def first_errors(output: str) -> list[str]:
    """The first errors of a compile's output (`--message-format short`): the compiler's own lines, not
    the summary cargo ends with."""
    errors = [line.strip() for line in output.splitlines() if ": error" in line or line.startswith("error")]
    own = [line for line in errors if not line.startswith(("error: could not compile", "error: aborting"))]
    return (own or errors)[:3] or ["it did not compile"]


def compile_package(package: str, log: Path | None) -> tuple[bool, list[str]]:
    """Whether the workspace package compiles against this checkout's mod API, and its first errors."""
    try:
        run = subprocess.run(["cargo", "check", "-p", package, "--message-format", "short"], cwd=ROOT,
                             capture_output=True, text=True, timeout=BUILD_SECONDS)
    except subprocess.TimeoutExpired:
        return False, [f"it took longer than {BUILD_SECONDS // 60} minutes to compile"]
    if log is not None:
        log.parent.mkdir(parents=True, exist_ok=True)
        log.write_text(run.stdout + run.stderr, encoding="utf-8")
    if run.returncode == 0:
        return True, []
    return False, first_errors(run.stderr)


def problem(tried: dict) -> str:
    """Why one try did not give a package: its first compile error, or why a build refuses it."""
    if "failed" in tried:
        return (tried["failed"] or ["it did not compile"])[0]
    return str(tried.get("refused", ""))


def try_version(root: Path, mod_id: str, entry: dict, get, build, logs: Path | None) -> dict:
    """One version of a mod, unpacked as the workspace's only package and compiled: `{"version"}` and
    one of `"built": true`, `"failed": [first errors]`, `"refused": why`."""
    version = str(entry.get("version", ""))
    row = {"version": version}
    folder = root / MODS_DIR
    # Never two packages at once, nor one left by the last try: a package that does not resolve (a
    # dependency nobody can fetch) fails the whole workspace's, not only its own compile.
    if folder.exists():
        shutil.rmtree(folder)
    try:
        if not ID.fullmatch(mod_id) or not VERSION.fullmatch(version):
            raise Refused(f"{mod_id}@{version} is not a name a build takes")
        files = members(get(entry["file"]))
        p = plan(files)
        if (p["id"], p["version"]) != (mod_id, version):
            raise Refused(f"the package says it is {p['id']} {p['version']}")
        unpack(folder, mod_id, files, p)
    except Unreachable as why:
        row["refused"] = str(why)
        row["download_failed"] = True
        return row
    except Refused as why:
        row["refused"] = str(why)
        return row
    except Exception as error:  # A package that does not read is a mod no build takes.
        row["refused"] = f"its package does not read: {error}"
        return row
    extra = [f"{MODS_DIR}/{mod_id}/{member}" for member in p.get("local_members", [])]
    workspace_member(root, extra)
    built, errors = build(f"hmod-{mod_id}", logs / f"{mod_id}@{version}.log" if logs else None)
    if built:
        row["built"] = True
    else:
        row["failed"] = errors
    return row


def survey(index: Path, report: Path, part: tuple[int, int] = (0, 1), logs: Path | None = None, *,
           get=download, build=compile_package, root: Path = ROOT, game: str | None = None,
           say=lambda text: print(text, file=sys.stderr)) -> dict:
    """Part `part` of the index's native mods: each one's newest version for the game, then up to
    OLDER_TRIES older ones if that does not compile, each compiled alone. REPORT gets, by mod,
    `{"version": newest listed, "tries": [one per version tried], "built": the newest version that
    compiled}`, or `"skipped"` (why) when no version of it was left to try."""
    data = read_index(index)
    listed, revoked = native_mods(data), revoked_of(data)
    game = game_version() if game is None else game
    number, count = part
    known = known_versions(root)
    rows = {}
    for mod_id in sorted(listed):
        project = listed[mod_id]
        versions = versions_of(project)
        if not versions or shard_of(mod_id, count) != number:
            continue
        row = {"version": str(versions[0].get("version", "")), "tries": []}
        chosen = tryable(project, revoked, game, known=known.get(mod_id))
        if not chosen:
            row["skipped"] = (f"no version of it for Minecraft {game} is left that the registry has not taken back"
                              if game else "every version of it was taken back by the registry")
        for entry in chosen:
            tried = try_version(root, mod_id, entry, get, build, logs)
            row["tries"].append(tried)
            if tried.get("built"):
                row["built"] = tried["version"]
                break
        rows[mod_id] = row
        if "built" in row:
            newest = "" if row["built"] == row["version"] else f" (the newest, {row['version']}, did not)"
            say(f"{mod_id}: built {row['built']}{newest}")
        else:
            say(f"{mod_id} {row['version']}: left out: {left_out(row)}")
    folder = root / MODS_DIR
    if folder.exists():
        shutil.rmtree(folder)
    report.write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    built = sum("built" in row for row in rows.values())
    say(f"{built} of {len(rows)} native mods of part {number + 1}/{count} build")
    return rows


def left_out(row: dict) -> str:
    """Why a mod's newest version is not the one on the list (or the mod is not on it): the first problem
    of the first version tried."""
    tries = row.get("tries") or []
    if not tries:
        return str(row.get("skipped", "nothing was tried"))
    first = tries[0]
    if first.get("built") or first.get("offered"):
        # The newest the registry lists was not tried: it is taken back, or is for another Minecraft.
        return f"the newest, {row['version']}, was taken back by the registry or is for another Minecraft"
    said = problem(first)
    return said if first["version"] == row["version"] else f"{first['version']}: {said}"


def cell(text, limit: int = 200) -> str:
    """Text for a cell of a Markdown table."""
    return " ".join(str(text).split())[:limit].replace("|", "\\|").replace("`", "'")


def names_list(names: list[str], limit: int = 60) -> str:
    shown = ", ".join(f"`{name}`" for name in names[:limit])
    return shown + (f", and {len(names) - limit} more" if len(names) > limit else "") if names else "none"


def changes(old: dict, new: dict) -> list[str]:
    """What a new list does to the old: Markdown lines."""
    added = sorted(set(new) - set(old))
    gone = sorted(set(old) - set(new))
    moved = sorted(m for m in set(old) & set(new) if old[m] != new[m])
    return ["### Against the list before", "",
            f"- added ({len(added)}): {names_list([f'{m} {new[m]}' for m in added])}",
            f"- left out now ({len(gone)}): {names_list([f'{m} {old[m]}' for m in gone])}",
            f"- another version ({len(moved)}): {names_list([f'{m} {old[m]} to {new[m]}' for m in moved])}"]


def shrinks(old: dict, new: dict) -> bool:
    """A list that lost more than half of what a long one had is a check gone wrong, not a registry
    that changed: it is not written unless asked for."""
    return len(old) >= GUARDED and len(new) * 2 < len(old)


def write_list(path: Path, before: dict, mods: dict, today: str | None) -> None:
    kept = {key: before[key] for key in ("engine",) if key in before}
    kept.update({"checked": today or datetime.date.today().isoformat(), "mods": mods})
    path.write_text(json.dumps(kept, indent=1) + "\n", encoding="utf-8")


def merge(index: Path, list_path: Path, summary: Path, reports: list[Path], *, source: str = "",
          allow_shrink: bool = False, today: str | None = None) -> dict:
    """The parts' reports as the list the catalog offers from (`{"engine", "checked", "mods": {id: the
    newest version that compiled}}`) and a summary naming every mod left out, with its first error.
    Every native mod of the index must be in exactly one report: a part that is missing fails the
    merge, not the list."""
    data = read_index(index)
    expected = {mod_id for mod_id, project in native_mods(data).items() if versions_of(project)}
    rows, repeated = {}, []
    for report in reports:
        for mod_id, row in json.loads(report.read_text(encoding="utf-8")).items():
            if mod_id in rows:
                repeated.append(mod_id)
            rows[mod_id] = row
    missing, unknown = sorted(expected - rows.keys()), sorted(rows.keys() - expected)
    if missing or unknown or repeated:
        said = [f"{what}: {', '.join(names[:12])}{' ...' if len(names) > 12 else ''}"
                for what, names in (("not in any report", missing), ("not in the index", unknown),
                                    ("in two reports", sorted(set(repeated)))) if names]
        sys.exit("ios_native_sdk: the reports do not cover the catalog's native mods exactly once ("
                 + "; ".join(said) + "): a part of the survey is missing")
    before = json.loads(list_path.read_text(encoding="utf-8"))
    old = before.get("mods") or {}
    built = {mod_id: row["built"] for mod_id, row in sorted(rows.items()) if row.get("built")}
    older = {m: r for m, r in sorted(rows.items()) if r.get("built") and r["built"] != r["version"]}
    out = {m: r for m, r in sorted(rows.items()) if not r.get("built")}
    down = sorted(m for m, r in rows.items() if any(t.get("download_failed") for t in r.get("tries", [])))
    lines = [f"## Catalog mods this engine builds: {len(built)} of {len(rows)}", ""]
    if source:
        lines += [f"Index: {source}", ""]
    lines += [f"{len(built) - len(older)} build in the newest version the registry lists, {len(older)} only in an "
              f"older one, {len(out)} not at all. The catalog installs each mod in the version listed here.", ""]
    if older:
        lines += ["### Built in an older version", "", "| Mod | Newest | Built | Why the newest is out |", "|---|---|---|---|"]
        lines += [f"| {m} | {r['version']} | {r['built']} | `{cell(left_out(r))}` |" for m, r in older.items()]
        lines.append("")
    lines += [f"### Left out ({len(out)})", "", "| Mod | Newest | Tried | First error |", "|---|---|---|---|"]
    for mod_id, row in out.items():
        tried = ", ".join(t["version"] for t in row.get("tries", [])) or "none"
        lines.append(f"| {mod_id} | {row['version']} | {cell(tried, 80)} | `{cell(left_out(row))}` |")
    if down:
        lines += ["", f"{len(down)} of the mods had a version that could not be downloaded, so not every version of "
                      f"them was checked: {', '.join(down[:30])}."]
    lines += [""] + changes(old, built)
    guard = shrinks(old, built) and not allow_shrink
    if guard:
        lines += ["", f"**Not written:** the list has {len(built)} mods, the one before {len(old)}. Run the "
                      "workflow again with allow_shrink if the registry really lost them."]
    summary.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if guard:
        sys.exit(f"ios_native_sdk: {len(built)} mods build, against {len(old)} in the list before: "
                 "not written (a check gone wrong?); allow_shrink writes it anyway")
    write_list(list_path, before, built, today)
    print(f"{len(built)} of {len(rows)} native mods build, {len(older)} in an older version, {len(out)} not at all")
    return built


# What a package's code is named by: a content mod with any of it does not run on an iPhone, whose
# apps run only the code they were installed with (WebAssembly needs a compiler at run time or an
# interpreter the game does not carry there).
CODE = (".wasm", ".so", ".dylib", ".dll", ".jar")


def read_content_index(index: Path) -> tuple[list, list]:
    data = read_index(index)
    listed = sorted((p for p in data["projects"] if isinstance(p, dict) and p.get("kind") == "mod"
                     and isinstance(p.get("id"), str)), key=lambda p: p["id"])
    return listed, revoked_of(data)


def content(index: Path, report: Path, *, get=download, game: str | None = None,
            say=lambda text: print(text, file=sys.stderr)) -> dict:
    """Which of the catalog's content mods (kind "mod") an iPhone runs: the ones whose package is
    content alone. The index does not say which carry code, so each package is opened: the newest
    version, and when it carries code up to OLDER_TRIES older ones. REPORT gets, by mod, `{"version":
    newest listed, "tries": [...], "offered": the newest version that is content alone}`."""
    listed, revoked = read_content_index(index)
    game = game_version() if game is None else game
    rows = {}
    for project in listed:
        versions = versions_of(project)
        if not versions:
            continue
        row = {"version": str(versions[0].get("version", "")), "tries": []}
        chosen = tryable(project, revoked, game)
        if not chosen:
            row["skipped"] = "no version of it is left that the registry has not taken back"
        for entry in chosen:
            tried = {"version": str(entry.get("version", ""))}
            try:
                files = members(get(entry["file"]))
                code = sorted(name for name in files if name.lower().endswith(CODE))
                if code:
                    tried["refused"] = "it carries code an iPhone can't run: " + ", ".join(code[:3])
                else:
                    tried["offered"] = True
            except Unreachable as why:
                tried["refused"] = str(why)
                tried["download_failed"] = True
            except Refused as why:
                tried["refused"] = str(why)
            except Exception as error:  # A package that does not read is a mod nobody can install.
                tried["refused"] = f"its package does not read: {error}"
            row["tries"].append(tried)
            if tried.get("offered"):
                row["offered"] = tried["version"]
                break
        rows[project["id"]] = row
        say(f"{project['id']} {row['version']}: " + (f"content alone in {row['offered']}" if "offered" in row
                                                     else f"left out: {left_out(row)}"))
    report.write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    runs = sum("offered" in row for row in rows.values())
    say(f"{runs} of {len(rows)} content mods are content alone")
    return rows


def content_merge(report: Path, list_path: Path, summary: Path, *, source: str = "",
                  allow_shrink: bool = False, today: str | None = None) -> dict:
    """`content`'s report as packaging/ios/catalog-content.json (`{"checked", "mods": {id: the newest
    version that is content alone}}`) and a summary naming every content mod left out."""
    rows = json.loads(report.read_text(encoding="utf-8"))
    before = json.loads(list_path.read_text(encoding="utf-8")) if list_path.exists() else {}
    old = before.get("mods") or {}
    runs = {m: r["offered"] for m, r in sorted(rows.items()) if r.get("offered")}
    out = {m: r for m, r in sorted(rows.items()) if not r.get("offered")}
    older = {m: r for m, r in sorted(rows.items()) if r.get("offered") and r["offered"] != r["version"]}
    lines = [f"## Content mods an iPhone runs: {len(runs)} of {len(rows)}", ""]
    if source:
        lines += [f"Index: {source}", ""]
    if older:
        lines += ["### Content alone only in an older version", "", "| Mod | Newest | Offered | Why the newest is out |",
                  "|---|---|---|---|"]
        lines += [f"| {m} | {r['version']} | {r['offered']} | {cell(left_out(r))} |" for m, r in older.items()]
        lines.append("")
    lines += [f"### Left out ({len(out)})", "", "| Mod | Newest | Why |", "|---|---|---|"]
    lines += [f"| {m} | {r['version']} | {cell(left_out(r))} |" for m, r in out.items()]
    lines += ["", "### Offered", "", ", ".join(f"{m} {v}" for m, v in runs.items()) or "none", ""] + changes(old, runs)
    guard = shrinks(old, runs) and not allow_shrink
    if guard:
        lines += ["", f"**Not written:** the list has {len(runs)} mods, the one before {len(old)}."]
    summary.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if guard:
        sys.exit(f"ios_native_sdk: {len(runs)} content mods, against {len(old)} in the list before: not written "
                 "(a check gone wrong?); allow_shrink writes it anyway")
    write_list(list_path, {}, runs, today)
    print(f"{len(runs)} offered, {len(out)} left out")
    for mod_id, row in out.items():
        print(f"left out: {mod_id} {row['version']}: {left_out(row)}")
    return runs


def plain_name(name) -> bool:
    return isinstance(name, str) and 0 < len(name) <= 128 and not name.startswith(".") \
        and re.fullmatch(r"[A-Za-z0-9._+-]+", name) is not None


def hex64(text) -> bool:
    return isinstance(text, str) and re.fullmatch(r"[0-9a-f]{64}", text) is not None


def https(url) -> bool:
    return isinstance(url, str) and url.startswith("https://") and len(url) > 8 and not any(c.isspace() for c in url)


def number(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


# What a kind's files end with (`Kind::extension`); a kind that is not here has no rule.
EXTENSIONS = {"mod": ".hmod", "native-mod": ".hmod", "modpack": ".hpack", "resourcepack": ".zip",
              "shader": ".hshader", "shaderpack": ".zip", "datapack": ".zip"}


def index_problems(data) -> list[str]:
    """What keeps the app from reading a registry index: the rules of `Index::parse`
    (crates/horizon-mod-package/src/index.rs) that need no Rust to check. A key's or a signature's
    base64 is not decoded here."""
    if not isinstance(data, dict):
        return ["it is not a JSON object"]
    found = []
    schema = data.get("schema")
    if not number(schema) or schema < 0:
        found.append("it has no schema number")
    elif schema > INDEX_SCHEMA:
        found.append(f"it is schema {schema}, and the app reads {INDEX_SCHEMA}")
    projects = data.get("projects")
    if not isinstance(projects, list) or not projects:
        found.append("it lists no projects")
        projects = []
    revoked = data.get("revoked", [])
    if not isinstance(revoked, list):
        found.append("`revoked` is not a list")
        revoked = []
    for entry in revoked:
        if not isinstance(entry, dict) or not isinstance(entry.get("id"), str) or not isinstance(entry.get("reason"), str):
            found.append(f"a revoked entry has no id and reason: {str(entry)[:80]}")
        elif entry.get("sha256") is not None and not hex64(entry["sha256"]):
            found.append(f"revoked {entry['id']}: its SHA-256 is not lowercase hex")
    by_id = {p["id"]: p for p in projects if isinstance(p, dict) and isinstance(p.get("id"), str)}
    seen = set()
    for p in projects:
        if not isinstance(p, dict):
            found.append("a project is not an object")
            continue
        pid = p.get("id")
        if not isinstance(pid, str) or not ID_RULE.fullmatch(pid):
            found.append(f"project id {pid!r} is not [a-z0-9_]{{1,64}}")
            continue

        def bad(why: str, pid=pid) -> None:
            found.append(f"{pid}: {why}")

        if pid in seen:
            bad("listed twice")
        seen.add(pid)
        for key in ("kind", "name", "summary", "license", "source"):
            if not isinstance(p.get(key), str):
                bad(f"`{key}` is missing")
        if not str(p.get("name", "")).strip() or not str(p.get("license", "")).strip():
            bad("needs a name and a licence")
        if isinstance(p.get("source"), str) and not https(p["source"]):
            bad(f"{p['source']!r} is not an https:// address")
        if p.get("icon") is not None and not https(p["icon"]):
            bad("its icon is not an https:// address")
        shots = p.get("screenshots") or []
        if not isinstance(shots, list) or len(shots) > 8 or not all(https(u) for u in shots):
            bad("its screenshots are not at most 8 https:// addresses")
        versions = p.get("versions")
        if not isinstance(versions, list) or not versions:
            bad("has no version")
            continue
        names = set()
        for v in versions:
            if not isinstance(v, dict) or not isinstance(v.get("version"), str) \
                    or not isinstance(v.get("api"), str) or not isinstance(v.get("game"), str):
                bad(f"a version without version, api and game: {str(v)[:80]}")
                continue
            at = f"{pid} {v['version']}"
            if not v["version"].strip() or v["version"] in names:
                found.append(f"{at}: empty or repeated version")
            names.add(v["version"])
            f = v.get("file")
            if not isinstance(f, dict):
                found.append(f"{at}: no file")
                continue
            ext = EXTENSIONS.get(p.get("kind"))
            named = plain_name(f.get("name"))
            ends = ext is None or (named and (f["name"].endswith(ext)
                                              or (p.get("kind") == "native-mod" and f["name"].endswith(".hnmod"))))
            if not named or not ends:
                found.append(f"{at}: {f.get('name')!r} is not a plain file name for a {p.get('kind')}")
            if not https(f.get("url")):
                found.append(f"{at}: {f.get('url')!r} is not an https:// address")
            if not hex64(f.get("sha256")):
                found.append(f"{at}: its SHA-256 is not lowercase hex")
            if not number(f.get("size")) or not 0 < f["size"] <= MOST_FILE:
                found.append(f"{at}: its size {f.get('size')!r} is not 1 byte to 64 MiB")
            if (p.get("key") is not None) != (f.get("signature") is not None):
                found.append(f"{at}: the project's key and the file's signature come together")
            for need in v.get("requires") or []:
                other = by_id.get(need.get("id")) if isinstance(need, dict) else None
                match = next((w for w in versions_of(other) if w.get("version") == need.get("version")), None) \
                    if other else None
                if match is None or not isinstance(match.get("file"), dict) \
                        or match["file"].get("sha256") != need.get("sha256"):
                    found.append(f"{at}: needs {need}, which is not in the index as it names it")
    return found


def index_check(path: Path) -> str:
    """One line about the index at `path`, or `Refused` with why the app can't read it."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise Refused(f"the index is not JSON ({error})")
    found = index_problems(data)
    if found:
        more = f" (and {len(found) - 1} more)" if len(found) > 1 else ""
        raise Refused(f"the index is not one the app reads: {found[0]}{more}")
    projects = data["projects"]
    native = sum(1 for p in projects if p.get("kind") == "native-mod")
    return (f"schema {data['schema']}, generated {data.get('generated') or 'unknown'}, {len(projects)} projects, "
            f"{native} native mods, {len(data.get('revoked') or [])} taken back")


def http_get(url: str, *, tries: int = 3, wait=time.sleep) -> tuple[int, bytes]:
    """The status and body `url` answers. A fault of the network or the host's (5xx, 429) is tried again
    after a pause; any other answer is final. Status 0: nothing answered."""
    status = 0
    for attempt in range(tries):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "horizon-pe-catalog-check"})
            with urllib.request.urlopen(request, timeout=60) as response:
                return response.status, response.read(MOST_INDEX + 1)
        except urllib.error.HTTPError as error:
            status = error.code
            if status < 500 and status != 429:
                return status, b""
        except (urllib.error.URLError, http.client.HTTPException, OSError):
            status = 0
        if attempt + 1 < tries:
            wait(5 * (attempt + 1))
    return status, b""


def pick_index(copy: Path, out: Path, *, get=http_get, live: str = LIVE_INDEX) -> tuple[str, str | None]:
    """Writes the index the checks read to `out`: the registry's when it answers, else `copy` (this
    port's copy: one version of each mod, as it was when the registry went away). Returns what it took
    and, when that is the copy, why. The registry answering with an index the app can't read fails the
    run: it is not a reason to check an old copy instead."""
    status, body = get(live)
    if status == 200:
        out.write_bytes(body)
        try:
            return f"the live registry ({index_check(out)})", None
        except Refused as why:
            sys.exit(f"ios_native_sdk: the registry answered ({live}), but {why}")
    shutil.copyfile(copy, out)
    try:
        about = index_check(out)
    except Refused as why:
        sys.exit(f"ios_native_sdk: the registry could not be reached, and this port's copy of its index is not "
                 f"readable either: {why}")
    answered = f"it answered {status}" if status else "it did not answer"
    return (f"this port's copy of the index ({about})",
            f"The registry could not be used ({answered}): the checks read this port's copy of its index, "
            "which lists one version of each mod, so no older version is tried")


def add(index: Path, out: Path, wanted: list[str]) -> None:
    asked = []
    for item in wanted:
        mod_id, _, version = item.partition("@")
        if not ID.fullmatch(mod_id) or not VERSION.fullmatch(version):
            sys.exit(f"ios_native_sdk: {item!r} is not id@version")
        if mod_id in (a[0] for a in asked):
            sys.exit(f"ios_native_sdk: {mod_id} is named twice")
        asked.append((mod_id, version))
    if not asked:
        sys.exit("ios_native_sdk: no mod named")
    folder = ROOT / MODS_DIR
    if folder.exists():
        shutil.rmtree(folder)
    if out.exists():
        shutil.rmtree(out)
    plans = []
    for mod_id, version in sorted(asked):
        try:
            files = members(fetch(find(index, mod_id, version)))
            p = plan(files)
            if (p["id"], p["version"]) != (mod_id, version):
                raise Refused(f"{mod_id} {version}: the package says it is {p['id']} {p['version']}")
        except Refused as why:
            sys.exit(f"ios_native_sdk: {why}")
        # The package as it came, for the app: the engine reads a built mod's manifest and content.
        for name, data in files.items():
            target = out / "horizon-native-mods" / mod_id / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        unpack(folder, mod_id, files, p)
        plans.append(p)

    extra = [
        f"{MODS_DIR}/{p['id']}/{member}"
        for p in plans
        for member in p.get("local_members", [])
    ]
    workspace_member(extra_members=extra)
    manifest = GAME / "Cargo.toml"
    text = manifest.read_text(encoding="utf-8")
    head = "[target.'cfg(target_os = \"ios\")'.dependencies]\n"
    if text.count(head) != 1 or MARK in text:
        sys.exit("ios_native_sdk: crates/horizon-ios-game/Cargo.toml is not the repository's own")
    lines = "".join(f'hmod-{p["id"]} = {{ path = "../../{MODS_DIR}/{p["id"]}" }}\n' for p in plans)
    manifest.write_text(text.replace(head, f"{head}{MARK}\n{lines}", 1), encoding="utf-8")
    BUILT.write_text(built_mods(plans), encoding="utf-8")
    json.dump({"mods": [{"id": p["id"], "version": p["version"]} for p in plans]}, sys.stdout)
    print()


def listing(index: Path) -> None:
    listed, _ = projects(index)
    for mod_id in sorted(listed):
        versions = listed[mod_id].get("versions") or []
        if versions:
            print(f"{mod_id}@{versions[0]['version']}")


def check(package: Path) -> None:
    try:
        p = plan(members(package.read_bytes()))
    except Refused as why:
        sys.exit(f"ios_native_sdk: {why}")
    print(f"{p['id']} {p['version']}: a build can take it ({p['hooks']})")


def self_test() -> None:
    def package(manifest: str, cargo: str, lib: str = "#[horizon_mod]\npub struct M;\n", more=()) -> dict:
        files = {"horizon-mod.toml": manifest.encode(), "Cargo.toml": cargo.encode(), "src/lib.rs": lib.encode()}
        files.update(more)
        return files

    manifest = 'id = "zoom"\nversion = "1.2.0"\nside = "client"\n[native]\ngame = "26.3"\nhorizon = "a"\n'
    cargo = ('[package]\nname = "zoom"\nversion = "1.2.0"\nedition = "2024"\n[dependencies]\n'
             'horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }\nserde = "1"\n')
    p = plan(package(manifest, cargo))
    assert (p["id"], p["version"], p["side"], p["hooks"], p["api"]) == (
        "zoom", "1.2.0", "Client", "crate::hooks", "mod_api"), p

    # A self-contained Rust crate inside a native mod is a safe local dependency (Earshot's core).
    core_cargo = ('[package]\\nname = "earshot-core"\\nversion = "2.1.6"\\nedition = "2024"\\n'
                  '[dependencies]\\nserde_json = "1"\\n')
    local_files = package(
        manifest,
        cargo + 'earshot-core = { path = "src/core" }\\n',
        more={"src/core/Cargo.toml": core_cargo.encode(),
              "src/core/src/lib.rs": b"pub fn ready() {}\\n"},
    )
    local_plan = plan(local_files)
    assert local_plan["local_members"] == ["src/core"], local_plan
    assert 'earshot-core = { path = "src/core" }' in package_manifest(local_plan)
    try:
        plan(package(manifest, cargo + 'outside = { path = "../outside" }\\n'))
    except Refused as why:
        assert "unsafe path" in str(why), why
    else:
        raise AssertionError("a local dependency escaped the mod package")

    with tempfile.TemporaryDirectory() as folder:
        workspace = Path(folder)
        (workspace / "Cargo.toml").write_text('[workspace]\\nmembers = [\\n    "crates/a",\\n]\\n', encoding="utf-8")
        workspace_member(workspace, ["native-mods-build/earshot/src/core"])
        members_text = (workspace / "Cargo.toml").read_text(encoding="utf-8")
        assert '"native-mods-build/*"' in members_text and '"native-mods-build/earshot/src/core"' in members_text

    made = package_manifest(p)
    assert 'name = "hmod-zoom"' in made and 'name = "hmod_zoom"' in made, made
    assert 'serde = { version = "1" }' in made, made
    assert "crates/horizon-mod-api" in made and ".horizon" not in made, made
    # The API crate under another name, and the attribute in a module of its own.
    renamed = cargo.replace("horizon-mod-api = {", 'mod_api = { package = "horizon-mod-api",')
    p = plan(package(manifest, renamed, lib="mod hud;\n", more={"src/hud/mod.rs": b"#[mod_api::horizon_mod]\nstruct H;\n"}))
    assert (p["api"], p["hooks"]) == ("mod_api", "crate::hud::hooks"), p
    assert 'mod_api = { package = "horizon-mod-api", path = ' in package_manifest(p)
    text = built_mods([p])
    assert 'id: "zoom"' in text and "hmod_zoom::horizon_pe_entry::entry()" in text and "Side::Client" in text
    refused = [
        package(manifest + "[[native.mixin]]\ntarget = \"x\"\n", cargo),
        package(manifest, cargo, more={"build.rs": b"fn main() {}"}),
        package(manifest, cargo + 'evil = { git = "https://example.com/x" }\n'),
        package(manifest, cargo + 'near = { path = "../x" }\n'),
        package(manifest, cargo.replace("[dependencies]", '[build-dependencies]\ncc = "1"\n[dependencies]')),
        package(manifest, cargo, lib="pub struct M;\n"),
        package(manifest.replace('"zoom"', '"Zoom"'), cargo),
        package(manifest.replace("[native]", "[other]"), cargo),
        package(manifest, cargo.replace('horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }\n', "")),
        package(manifest.replace('"client"', '"moon"'), cargo),
    ]
    for files in refused:
        try:
            plan(files)
        except Refused:
            continue
        raise AssertionError(f"taken: {files}")
    # A package's file names stay inside it.
    for name in ("../x", "/x", "a/../../x", "c:/x"):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as z:
            z.writestr(name, "x")
        try:
            members(data.getvalue())
        except Refused:
            continue
        raise AssertionError(f"unpacked {name}")
    self_test_catalog()
    print("ios_native_sdk: ok")


def zipped(files: dict[str, bytes]) -> bytes:
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as z:
        for name, body in files.items():
            z.writestr(name, body)
    return data.getvalue()


def self_test_catalog() -> None:
    """The survey, the merge and the index step, on a made-up registry: no network, no cargo."""
    game = "26.3"

    def digest(mod_id: str, version: str) -> str:
        return hashlib.sha256(f"{mod_id}@{version}".encode()).hexdigest()

    def entry(mod_id: str, version: str, game=game) -> dict:
        return {"version": version, "game": game, "api": "native-1/a/b", "file": {
            "name": f"{mod_id}-{version}.hmod", "size": 100, "sha256": digest(mod_id, version),
            "url": f"https://github.com/x/{mod_id}/releases/download/v{version}/{mod_id}-{version}.hmod"}}

    def project(mod_id: str, versions: list, kind="native-mod") -> dict:
        return {"id": mod_id, "kind": kind, "name": mod_id.title(), "summary": "S", "license": "MIT",
                "source": f"https://github.com/x/{mod_id}", "versions": versions}

    def package(mod_id: str, version: str, native=True) -> bytes:
        table = f'[native]\ngame = "{game}"\nhorizon = "a"\n' if native else ""
        manifest = f'id = "{mod_id}"\nversion = "{version}"\nside = "client"\n{table}'
        cargo = ('[package]\nname = "x"\nversion = "1.0.0"\nedition = "2024"\n[dependencies]\n'
                 'horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }\n')
        return zipped({"horizon-mod.toml": manifest.encode(), "Cargo.toml": cargo.encode(),
                       "src/lib.rs": b"#[horizon_mod]\npub struct M;\n"})

    # What each made-up mod is: alpha's newest does not compile, its next does; gamma's newest was taken
    # back by its hash and delta's every version by its id; epsilon never compiles (five versions, four
    # tried); zeta is no native mod; eta cannot be downloaded; theta's package is another version; kappa
    # is for another game.
    versions = {
        "alpha": ["3.0", "2.0", "1.0"], "beta": ["1.0"], "gamma": ["2.0", "1.0"], "delta": ["1.0"],
        "epsilon": ["5.0", "4.0", "3.0", "2.0", "1.0"], "zeta": ["1.0"], "eta": ["1.0"], "theta": ["1.0"],
    }
    projects = [project(m, [entry(m, v) for v in vs]) for m, vs in versions.items()]
    projects += [project("kappa", [entry("kappa", "1.0", game="1.0")]),
                 project("lights", [entry("lights", "2.0"), entry("lights", "1.0")], kind="mod"),
                 project("crow", [entry("crow", "1.0")], kind="mod"),
                 project("wasp", [entry("wasp", "1.0")], kind="mod")]
    revoked = [{"id": "gamma", "sha256": digest("gamma", "2.0"), "reason": "unsafe", "date": "2026-12-01"},
               {"id": "delta", "reason": "its author left", "date": "2026-12-01"}]
    packages = {f"{m}-{v}.hmod": package(m, v) for m, vs in versions.items() for v in vs}
    packages["zeta-1.0.hmod"] = package("zeta", "1.0", native=False)
    packages["theta-1.0.hmod"] = package("theta", "9.9")
    packages["lights-2.0.hmod"] = zipped({"horizon-mod.toml": b"x", "mod.wasm": b"\0"})
    packages["lights-1.0.hmod"] = zipped({"horizon-mod.toml": b"x", "data/a.json": b"{}"})
    packages["crow-1.0.hmod"] = zipped({"horizon-mod.toml": b"x", "mod.wasm": b"\0"})
    packages["wasp-1.0.hmod"] = zipped({"horizon-mod.toml": b"x"})
    del packages["eta-1.0.hmod"]

    def get(file: dict) -> bytes:
        if file["name"] not in packages:
            raise Unreachable(f"{file['name']}: could not be downloaded (made up)")
        return packages[file["name"]]

    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        root = work / "checkout"
        root.mkdir()
        (root / "Cargo.toml").write_text('[workspace]\nmembers = [\n    "crates/a",\n]\n', encoding="utf-8")
        index = work / "index.json"
        index.write_text(json.dumps({"schema": 1, "generated": "2026-12-19T00:00:00Z", "projects": projects,
                                     "revoked": revoked}), encoding="utf-8")
        assert index_check(index) == ("schema 1, generated 2026-12-19T00:00:00Z, 12 projects, 9 native mods, "
                                      "2 taken back"), index_check(index)
        fails = {("alpha", "3.0"): ["src/lib.rs:1:1: error[E0432]: unresolved import `x`", "second"]}
        fails.update({("epsilon", v): [f"src/lib.rs:2:1: error: epsilon {v} is broken"] for v in versions["epsilon"]})
        compiled = []

        def build(package_name: str, log) -> tuple[bool, list[str]]:
            # Only the package being compiled is in the workspace: never two, never one left over.
            folders = sorted(path.name for path in (root / MODS_DIR).iterdir())
            assert folders == [package_name.removeprefix("hmod-")], folders
            mod_id = folders[0]
            manifest = tomllib.loads((root / MODS_DIR / mod_id / "horizon-mod.toml").read_text(encoding="utf-8"))
            compiled.append((mod_id, manifest["version"]))
            errors = fails.get((mod_id, manifest["version"]))
            return errors is None, errors or []

        def run(part: tuple[int, int], name: str) -> dict:
            return survey(index, work / name, part, None, get=get, build=build, root=root, game=game,
                          say=lambda text: None)

        rows = run((0, 1), "all.json")
        assert not (root / MODS_DIR).exists(), "the survey leaves no package behind"
        assert "crates/a" in (root / "Cargo.toml").read_text(encoding="utf-8") \
            and f'"{MODS_DIR}/*"' in (root / "Cargo.toml").read_text(encoding="utf-8")
        assert sorted(rows) == sorted([*versions, "kappa"]), sorted(rows)
        assert rows["alpha"]["built"] == "2.0" and [t["version"] for t in rows["alpha"]["tries"]] == ["3.0", "2.0"]
        assert rows["alpha"]["tries"][0]["failed"][0].startswith("src/lib.rs:1:1: error[E0432]")
        assert ("alpha", "1.0") not in compiled, "an older version is tried only when the newer ones do not compile"
        assert rows["beta"]["built"] == "1.0" and rows["beta"]["version"] == "1.0"
        # A version the registry took back is not tried (by its hash, or with all of the project's).
        assert rows["gamma"]["built"] == "1.0" and [t["version"] for t in rows["gamma"]["tries"]] == ["1.0"]
        assert rows["gamma"]["version"] == "2.0" and ("gamma", "2.0") not in compiled
        assert "built" not in rows["delta"] and rows["delta"]["tries"] == [] and "taken back" in rows["delta"]["skipped"]
        # The newest and three older: the fifth version is never tried.
        assert [t["version"] for t in rows["epsilon"]["tries"]] == ["5.0", "4.0", "3.0", "2.0"], rows["epsilon"]
        assert "built" not in rows["epsilon"] and ("epsilon", "1.0") not in compiled
        assert "not a native mod" in rows["zeta"]["tries"][0]["refused"], rows["zeta"]
        assert rows["eta"]["tries"][0]["download_failed"] and "could not be downloaded" in rows["eta"]["tries"][0]["refused"]
        assert "says it is theta 9.9" in rows["theta"]["tries"][0]["refused"]
        assert rows["kappa"]["tries"] == [] and "Minecraft 26.3" in rows["kappa"]["skipped"]
        assert left_out(rows["epsilon"]) == "src/lib.rs:2:1: error: epsilon 5.0 is broken"
        assert json.loads((work / "all.json").read_text(encoding="utf-8")) == rows
        # A project without a version has nothing to try, and is not in the report.
        bare = work / "bare.json"
        bare.write_text(json.dumps({"schema": 1, "projects": [project("nothing", [])]}), encoding="utf-8")
        assert survey(bare, work / "bare-report.json", (0, 1), None, get=get, build=build, root=root, game=game,
                      say=lambda text: None) == {}

        # The parts: each mod is in one, whatever their number, and together they are the whole survey.
        for count in (1, 2, 4, 6):
            parts = [{m for m in versions if shard_of(m, count) == i} for i in range(count)]
            assert sorted(m for part in parts for m in part) == sorted(versions), (count, parts)
        assert shard_of("alpha", 4) == shard_of("alpha", 4) and 0 <= shard_of("zzz", 7) < 7
        assert parse_part("2/6") == (2, 6)
        for bad in ("6/6", "1", "a/b", "-1/3", "1/0"):
            try:
                parse_part(bad)
            except SystemExit:
                continue
            raise AssertionError(f"took {bad}")
        compiled.clear()
        reports = []
        for i in range(3):
            run((i, 3), f"part-{i}.json")
            reports.append(work / f"part-{i}.json")
        together = {}
        for report in reports:
            together.update(json.loads(report.read_text(encoding="utf-8")))
        assert together == rows
        assert all(json.loads(r.read_text(encoding="utf-8")) for r in reports), "every part has a mod to check"

        # The merge: the list, its summary, and a part that is missing or repeated.
        listed = work / "catalog-buildable.json"
        before = {"engine": "starling-0.9.0", "checked": "2026-11-24",
                  "mods": {"alpha": "3.0", "beta": "1.0", "gone_mod": "1.0", "epsilon": "5.0"}}
        listed.write_text(json.dumps(before), encoding="utf-8")
        summary = work / "summary.md"
        for given, said in ((reports[:2], "not in any report"), (reports + reports[:1], "in two reports")):
            try:
                merge(index, listed, summary, given, today="2026-12-19")
            except SystemExit as why:
                assert said in str(why), why
            else:
                raise AssertionError(f"merged ({said})")
            assert json.loads(listed.read_text(encoding="utf-8")) == before, "a failed merge writes no list"
        built = merge(index, listed, summary, reports, source="the live registry (test)", today="2026-12-19")
        assert built == {"alpha": "2.0", "beta": "1.0", "gamma": "1.0"}, built
        assert json.loads(listed.read_text(encoding="utf-8")) == {
            "engine": "starling-0.9.0", "checked": "2026-12-19", "mods": built}
        text = summary.read_text(encoding="utf-8")
        assert "Index: the live registry (test)" in text and "3 of 9" in text and "Left out (6)" in text, text
        # Every mod left out is named, with the first error of its newest version.
        for needle in ("| epsilon | 5.0 | 5.0, 4.0, 3.0, 2.0 | `src/lib.rs:2:1: error: epsilon 5.0 is broken` |",
                       "| alpha | 3.0 | 2.0 | `src/lib.rs:1:1: error[E0432]: unresolved import 'x'` |",
                       "| delta |", "| zeta |", "| eta |", "| theta |", "| kappa |",
                       "| gamma | 2.0 | 1.0 | `the newest, 2.0, was taken back by the registry or is for another Minecraft` |",
                       "gone_mod 1.0", "`gamma 1.0`", "alpha 3.0 to 2.0"):
            assert needle in text, (needle, text)
        assert "not every version of them was checked: eta" in text
        # A list that lost more than half of a long one is not written unless it is asked for.
        long_before = {"engine": "e", "checked": "x", "mods": {f"m{i}": "1" for i in range(30)}}
        listed.write_text(json.dumps(long_before), encoding="utf-8")
        try:
            merge(index, listed, summary, reports, today="2026-12-19")
        except SystemExit as why:
            assert "not written" in str(why), why
        else:
            raise AssertionError("a list that lost most of its mods was written")
        assert json.loads(listed.read_text(encoding="utf-8")) == long_before
        assert "Not written" in summary.read_text(encoding="utf-8")
        merge(index, listed, summary, reports, allow_shrink=True, today="2026-12-19")
        assert json.loads(listed.read_text(encoding="utf-8"))["mods"] == built

        # Content mods: the newest version that is content alone.
        content_report = work / "content.json"
        crows = content(index, content_report, get=get, game=game, say=lambda text: None)
        assert crows["lights"]["offered"] == "1.0" and crows["lights"]["version"] == "2.0", crows["lights"]
        assert "mod.wasm" in crows["lights"]["tries"][0]["refused"]
        assert "offered" not in crows["crow"] and "mod.wasm" in left_out(crows["crow"])
        assert crows["wasp"]["offered"] == "1.0"
        content_list = work / "catalog-content.json"
        runs = content_merge(content_report, content_list, work / "content.md", source="a copy", today="2026-12-19")
        assert runs == {"lights": "1.0", "wasp": "1.0"}, runs
        assert json.loads(content_list.read_text(encoding="utf-8")) == {"checked": "2026-12-19", "mods": runs}
        text = (work / "content.md").read_text(encoding="utf-8")
        assert "2 of 3" in text and "| crow |" in text and "Index: a copy" in text, text
        assert "| lights | 2.0 | 1.0 |" in text, text

        # `add` refuses a version the registry took back, as it does one it does not list.
        assert find(index, "gamma", "1.0")["name"] == "gamma-1.0.hmod"
        for mod_id, version, why in (("gamma", "2.0", "took that version back: unsafe"),
                                     ("delta", "1.0", "took that version back: its author left"),
                                     ("gamma", "9", "no version 9"), ("nope", "1", "no native mod")):
            try:
                find(index, mod_id, version)
            except Refused as refusal:
                assert why in str(refusal), (str(refusal), why)
            else:
                raise AssertionError(f"found {mod_id} {version}")

    # What the registry took back: by hash, or the whole project when no hash is named.
    assert taken_back(revoked, "gamma", digest("gamma", "2.0"))["reason"] == "unsafe"
    assert taken_back(revoked, "gamma", digest("gamma", "1.0")) is None
    assert taken_back(revoked, "gamma", digest("gamma", "2.0").upper()) is not None
    assert taken_back(revoked, "delta", digest("delta", "7")) is not None and taken_back(revoked, "beta", "x") is None
    five = project("g", [entry("g", v) for v in "54321"])
    assert [e["version"] for e in tryable(five, [], game)] == list("5432")
    assert [e["version"] for e in tryable(five, [], game, older=0)] == ["5"]
    # The version the last check found to compile is tried last, when it is beyond the window.
    assert [e["version"] for e in tryable(five, [], game, known="1")] == list("54321")
    assert [e["version"] for e in tryable(five, [], game, known="3")] == list("5432")
    assert [e["version"] for e in tryable(five, [], game, known="9")] == list("5432")
    assert [e["version"] for e in tryable(five, [], game, older=0, known="2")] == ["5", "2"]
    elsewhere = project("g", [entry("g", "1", game="1.0")])
    assert [e["version"] for e in tryable(elsewhere, [], None)] == ["1"]
    assert tryable(elsewhere, [], game) == []

    # Compile output: the compiler's own errors first, not cargo's closing line.
    output = ("   Compiling x v0.0.0\nsrc/lib.rs:3:9: error[E0425]: cannot find value `a`\n"
              "src/lib.rs:4:1: warning: unused\nsrc/lib.rs:5:1: error: second\nerror: could not compile `x`\n")
    assert first_errors(output) == ["src/lib.rs:3:9: error[E0425]: cannot find value `a`", "src/lib.rs:5:1: error: second"]
    assert first_errors("error: could not compile `x` (lib)\n") == ["error: could not compile `x` (lib)"]
    assert first_errors("error: failed to select a version for `y`\n")[0].startswith("error: failed to select")
    assert first_errors("") == ["it did not compile"]

    # A download is tried again after a network fault; a refusal is not a fault.
    calls = []

    def flaky(file: dict) -> bytes:
        calls.append(1)
        if len(calls) < 3:
            raise urllib.error.URLError("reset")
        return b"data"

    assert download({"name": "a"}, fetcher=flaky, wait=lambda seconds: None) == b"data" and len(calls) == 3
    for error, tries in ((urllib.error.URLError("down"), 3), (urllib.error.HTTPError("u", 503, "x", {}, None), 3),
                         (urllib.error.HTTPError("u", 404, "x", {}, None), 1), (Refused("no"), 1)):
        calls.clear()

        def failing(file: dict, error=error) -> bytes:
            calls.append(1)
            raise error

        try:
            download({"name": "a"}, fetcher=failing, wait=lambda seconds: None)
        except Unreachable as why:
            assert not isinstance(error, Refused) and "could not be downloaded" in str(why)
        except Refused:
            assert isinstance(error, Refused)
        else:
            raise AssertionError("downloaded")
        assert len(calls) == tries, (error, calls)

    # The index step: the registry's index when it answers, and then only one the app reads; this port's
    # copy when the registry can't be reached.
    good = json.dumps({"schema": 1, "generated": "g", "projects": [project("alpha", [entry("alpha", "1.0")])],
                       "revoked": []})
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        copy, out = work / "copy.json", work / "out.json"
        copy.write_text(good.replace('"g"', '"copy"'), encoding="utf-8")
        source, warning = pick_index(copy, out, get=lambda url: (200, good.encode()))
        assert source.startswith("the live registry (schema 1, generated g, 1 projects") and warning is None
        assert out.read_text(encoding="utf-8") == good
        for answer in ((0, b""), (503, b""), (404, b"<html>")):
            source, warning = pick_index(copy, out, get=lambda url, answer=answer: answer)
            assert source.startswith("this port's copy of the index (schema 1, generated copy") and warning, source
            assert out.read_text(encoding="utf-8") == copy.read_text(encoding="utf-8")
        assert "did not answer" in pick_index(copy, out, get=lambda url: (0, b""))[1]
        assert "answered 503" in pick_index(copy, out, get=lambda url: (503, b""))[1]
        # An answer that is no index the app reads fails the run: the copy is not checked instead.
        for body in (b"<html>nope</html>", b"{}", b'{"schema": 2, "projects": [1]}', b'{"schema": 1, "projects": []}',
                     good.replace('"https://github.com/x/alpha"', '"http://x"').encode()):
            try:
                pick_index(copy, out, get=lambda url, body=body: (200, body))
            except SystemExit as why:
                assert "the registry answered" in str(why), why
            else:
                raise AssertionError(f"took {body!r}")
        copy.write_text("nonsense", encoding="utf-8")
        try:
            pick_index(copy, out, get=lambda url: (0, b""))
        except SystemExit as why:
            assert "not readable" in str(why), why
        else:
            raise AssertionError("an unreadable copy was taken")

    # What the app's own parser refuses.
    def broken(change) -> list[str]:
        data = json.loads(good)
        change(data)
        return index_problems(data)

    def file_of(d: dict) -> dict:
        return d["projects"][0]["versions"][0]["file"]

    assert broken(lambda d: None) == []
    assert any("schema 2" in e for e in broken(lambda d: d.update(schema=2)))
    assert any("twice" in e for e in broken(lambda d: d["projects"].append(d["projects"][0])))
    assert any("not [a-z0-9_]" in e for e in broken(lambda d: d["projects"][0].update(id="Alpha")))
    assert any("https" in e for e in broken(lambda d: file_of(d).update(url="http://x/y")))
    assert any("lowercase hex" in e for e in broken(lambda d: file_of(d).update(sha256="AB")))
    assert any("plain file name" in e for e in broken(lambda d: file_of(d).update(name="../a.hmod")))
    assert any("plain file name" in e for e in broken(lambda d: file_of(d).update(name="a.zip")))
    assert broken(lambda d: file_of(d).update(name="a.hnmod")) == []
    assert any("size" in e for e in broken(lambda d: file_of(d).update(size=65 << 20)))
    assert any("key" in e for e in broken(lambda d: d["projects"][0].update(key="k")))
    assert any("no version" in e for e in broken(lambda d: d["projects"][0].update(versions=[])))
    assert any("repeated" in e for e in broken(lambda d: d["projects"][0]["versions"].append(entry("alpha", "1.0"))))
    assert any("`summary`" in e for e in broken(lambda d: d["projects"][0].pop("summary")))
    assert any("reason" in e for e in broken(lambda d: d["revoked"].append({"id": "alpha"})))
    assert any("not lowercase hex" in e for e in broken(
        lambda d: d["revoked"].append({"id": "a", "reason": "r", "sha256": "x"})))
    assert broken(lambda d: d["revoked"].append({"id": "a", "reason": "r"})) == []
    assert any("not in the index" in e for e in broken(
        lambda d: d["projects"][0]["versions"][0].update(requires=[{"id": "x", "version": "1", "sha256": "0" * 64}])))
    assert index_problems([]) == ["it is not a JSON object"]


def options(args: list[str]) -> tuple[list[str], str, bool]:
    """`--source TEXT` and `--allow-shrink` out of a command's arguments: the rest, the text, whether."""
    rest, source, allow = [], "", False
    given = iter(args)
    for arg in given:
        if arg == "--allow-shrink":
            allow = True
        elif arg == "--source":
            source = next(given, None)
            if source is None:
                sys.exit(__doc__)
        else:
            rest.append(arg)
    return rest, source, allow


def pick_command(copy: Path, out: Path) -> None:
    """`pick-index`: which index the checks read, said in the log, as a step output and in the summary."""
    source, warning = pick_index(copy, out)
    print(f"Index used: {source}")
    if warning:
        print(f"::warning::{warning}")
    for variable, text in (("GITHUB_OUTPUT", f"source={source}\n"),
                           ("GITHUB_STEP_SUMMARY", f"### Index used\n\n{source}\n" + (f"\n{warning}\n" if warning else ""))):
        target = os.environ.get(variable)
        if target:
            with open(target, "a", encoding="utf-8") as file:
                file.write(text)


def main() -> None:
    args = sys.argv[1:]
    if args == ["--self-test"]:
        self_test()
    elif len(args) >= 4 and args[0] == "add":
        add(Path(args[1]), Path(args[2]).resolve(), args[3:])
    elif args[:1] == ["survey"] and 3 <= len(args) <= 5:
        part = parse_part(args[3]) if len(args) > 3 else (0, 1)
        survey(Path(args[1]), Path(args[2]).resolve(), part, Path(args[4]).resolve() if len(args) > 4 else None)
    elif args[:1] == ["merge"]:
        rest, source, allow = options(args[1:])
        if len(rest) < 4:
            sys.exit(__doc__)
        merge(Path(rest[0]), Path(rest[1]), Path(rest[2]), [Path(r) for r in rest[3:]],
              source=source, allow_shrink=allow)
    elif args[:1] == ["content-merge"]:
        rest, source, allow = options(args[1:])
        if len(rest) != 3:
            sys.exit(__doc__)
        content_merge(Path(rest[0]), Path(rest[1]), Path(rest[2]), source=source, allow_shrink=allow)
    elif len(args) == 3 and args[0] == "content":
        content(Path(args[1]), Path(args[2]).resolve())
    elif len(args) == 3 and args[0] == "pick-index":
        pick_command(Path(args[1]), Path(args[2]).resolve())
    elif len(args) == 2 and args[0] == "index-check":
        try:
            print(index_check(Path(args[1])))
        except Refused as why:
            sys.exit(f"ios_native_sdk: {why}")
    elif len(args) == 2 and args[0] == "list":
        listing(Path(args[1]))
    elif len(args) == 2 and args[0] == "check":
        check(Path(args[1]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
