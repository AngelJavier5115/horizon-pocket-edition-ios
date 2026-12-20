#!/usr/bin/env python3
"""Android-only statements taken out of the game files the mods hook, in a build's copy.

    native_stage_cfg.py SOURCE MODS

Run by native_stage.sh on its copy of the source (never the checkout), after native_mod_adapt.py
has pointed the mods' targets at where things are. horizon-mixins refuses to hook a function whose
body has a conditional attribute it cannot resolve (E_UNSUPPORTED_CFG): since Starling's wardrobe
(2026-11-18) the Options screen's `draw_options` has one,

    #[cfg(target_os = "android")]
    self.draw_wardrobe_preview(batch);

and Better Dynamic Lights hooks it. What native_stage.sh leaves is built for iOS (ios.yml) or
checked for the desktop (native-mods-check.yml), never for Android, so such a statement is not
compiled there either way: with its attribute it goes from the copy, and the function is plain
again. Only whole one-line statements inside a body, only in files a mod of MODS targets; anything
else stays, and horizon-mixins names it if a mod needs it.
"""

import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "android"))
import native_mod_adapt as adapt  # noqa: E402

ANDROID = '#[cfg(target_os = "android")]'
IOS_TRUE = '#[cfg(any(target_os = "android", target_os = "ios"))]'
TARGET = re.compile(r'^\s*target\s*=\s*"([^"]*)"', re.M)


def statement(line: str) -> bool:
    """Whether `line` is one whole statement inside a function body."""
    text = line.strip()
    if not line.startswith(" " * 8) or not text.endswith(";") or text.startswith(("#", "//")):
        return False
    return all(text.count(a) == text.count(b) for a, b in ("()", "[]", "{}"))


def let_statement(lines: list[str], at: int) -> int:
    """How many lines the `let` statement that starts at `lines[at]` takes when it spans several
    (`let cape = if ... {` to `};`), its brackets closed and its last line ending it; 0 when it
    is no such statement."""
    first = lines[at]
    if not first.startswith(" " * 8) or not first.strip().startswith("let ") or statement(first):
        return 0
    text = ""
    for end in range(at, min(at + 40, len(lines))):
        line = lines[end].strip()
        if line.startswith("//"):
            continue
        text += line
        balanced = all(text.count(a) == text.count(b) for a, b in ("()", "[]", "{}"))
        if balanced and line.endswith(";"):
            return end - at + 1
        if balanced and end > at:
            return 0
    return 0


def without_android(text: str) -> tuple[str, int]:
    lines = text.split("\n")
    out, gone, i = [], 0, 0
    while i < len(lines):
        # This build targets iOS: keep phone-specific code, but remove the cfg wrapper
        # so horizon-mixins can parse the target function body.
        if lines[i].strip() == IOS_TRUE and i + 1 < len(lines) and statement(lines[i + 1]):
            gone += 1
            out.append(lines[i + 1])
            i += 2
            continue
        if lines[i].strip() == ANDROID and i + 1 < len(lines) and statement(lines[i + 1]):
            gone += 1
            i += 2
            continue
        # A `let` over several lines (update_remote_skins' wardrobe cape, which ViaHorizon hooks).
        if lines[i].strip() == ANDROID and i + 1 < len(lines) and (span := let_statement(lines, i + 1)):
            gone += 1
            i += 1 + span
            continue
        out.append(lines[i])
        i += 1
    return "\n".join(out), gone


def without_draw_extras_closure(text: str) -> str:
    """Inline the one local closure in draw_extras; horizon-mixins cannot parse its body."""
    closure = "        let visible = |corner| !(self.debug && corner == Corner::TopLeft);\\n"
    call = "            && visible(map_corner)\\n"
    if closure not in text and call not in text:
        return text
    if text.count(closure) != 1 or text.count(call) != 1:
        raise SystemExit("native_stage_cfg: draw_extras visibility closure changed; refusing an unsafe rewrite")
    return text.replace(closure, "", 1).replace(
        call, "            && !(self.debug && map_corner == Corner::TopLeft)\\n", 1
    )


def targeted_files(source: pathlib.Path, mods: pathlib.Path) -> list[str]:
    tree = adapt.module_tree(source)
    files = set()
    for manifest in sorted(mods.glob("*/horizon-mixin.toml")):
        for target in TARGET.findall(manifest.read_text(encoding="utf-8")):
            split = adapt.split_target(target)
            if split and split[0] in tree and tree[split[0]].file:
                files.add(tree[split[0]].file)
    return sorted(files)


def self_test() -> None:
    text = "\n".join([
        "impl Game<'_> {",
        "    fn draw(&mut self) {",
        "        self.a();",
        '        #[cfg(any(target_os = "android", target_os = "ios"))]',
        "        self.mobile_options_open();",
        '        #[cfg(target_os = "android")]',
        "        self.wardrobe(batch);",
        '        #[cfg(target_os = "android")]',
        "        if self.b() {",
        "            self.c();",
        "        }",
        '        #[cfg(not(target_os = "android"))]',
        "        self.d();",
        '        #[cfg(target_os = "android")]',
        '        let cape = if self.e("cape") {',
        "            self.f(cape)",
        "        } else {",
        "            None",
        "        };",
        "        self.g(cape);",
        "    }",
        '    #[cfg(target_os = "android")]',
        "    fn only(&self);",
        "}",
    ])
    new, gone = without_android(text)
    assert gone == 3, gone
    assert "self.mobile_options_open();" in new and "wardrobe" not in new and "self.a();\n        #[cfg" in new
    assert "self.f(cape)" not in new and "        self.d();\n        self.g(cape);" in new
    # A block, another condition and an item keep their attribute.
    assert new.count(ANDROID) == 2 and "self.d();" in new and "fn only" in new
    assert without_android(new) == (new, 0)
    closure_fixture = (
        "fn draw_extras(&mut self) {\\n"
        "        let visible = |corner| !(self.debug && corner == Corner::TopLeft);\\n"
        "        if visible(map_corner) {\\n"
        "            self.draw();\\n"
        "        }\\n"
        "}\\n"
    )
    flattened = without_draw_extras_closure(closure_fixture)
    assert "|corner|" not in flattened and "&& !(self.debug && map_corner == Corner::TopLeft)" in flattened
    print("native_stage_cfg: ok")


def main() -> None:
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, mods = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    for rel in targeted_files(source, mods):
        path = source / rel
        original = path.read_text(encoding="utf-8")
        new, gone = without_android(original)
        if rel.endswith("/game/interface/extras.rs"):
            new = without_draw_extras_closure(new)
        if new != original:
            path.write_text(new, encoding="utf-8")
        if gone:
            print(f"native_stage_cfg: {rel}: {gone} Android-only statement(s) left out of this build's copy")
        if rel.endswith("/game/interface/extras.rs") and new != original:
            print("native_stage_cfg: inlined draw_extras visibility condition for mixin parsing")


if __name__ == "__main__":
    main()
