#!/usr/bin/env python3
"""Apply the small compatibility shims needed by Navi 0.2.0 on this Horizon PE SDK."""
from pathlib import Path
import sys

roots = [
    Path("native-mods-build/navis_voice_chat"),
    Path(".local/ios-cache/native/horizon-native-mods/navis_voice_chat"),
]
patches = {
    "src/heads.rs": [
        ("GuiEntity::existing(player)", "GuiEntity::Existing(player)"),
    ],
}
for root in roots:
    if not root.exists():
        continue
    for relative, changes in patches.items():
        path = root / relative
        if not path.exists():
            raise SystemExit(f"missing Navi source file: {path}")
        source = path.read_text(encoding="utf-8")
        for old, new in changes:
            count = source.count(old)
            if count == 1:
                source = source.replace(old, new)
            elif count == 0 and new in source:
                continue
            else:
                raise SystemExit(f"expected exactly one {old!r} in {path}, found {count}")
        path.write_text(source, encoding="utf-8")
print("Navi iOS compatibility patches: ok")
