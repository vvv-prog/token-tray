"""Check literal UI translation calls, package declarations and complete rows."""
from pathlib import Path
import plistlib
import re

root = Path(__file__).resolve().parent
keys = set()
for path in (root / "src").rglob("*.rs"):
    source = path.read_text(encoding="utf-8")
    keys.update(re.findall(r'\.t\(\s*"([^"]+)"', source))
    keys.update(re.findall(r'pair\(\s*"[^"]*",\s*"([^"]+)"', source))
    if path.name == "lang.rs":
        keys.update(re.findall(r'"[^"]+"\s*=>\s*"([^"]+)"', source))
        fragments = source.split("fn formatted(")[1].split("#[cfg(test)]")[0]
        for part in re.findall(r'\("[^"]+", "([^"]+)"\)', fragments):
            keys.add(part.strip().removesuffix(" (").removeprefix("· "))
covered = set()
for line in (root / "i18n/messages.txt").read_text(encoding="utf-8").splitlines():
    if not line or line.startswith("#"):
        continue
    names, *cells = line.split("|")
    assert len(cells) == 8 and all(s.strip() for s in cells), names
    for key in names.split("¦"):
        assert key and key not in covered, key
        covered.add(key)
assert not keys - covered, sorted(keys - covered)
info = plistlib.loads((root / "Info.plist").read_bytes())
assert info["CFBundleLocalizations"] == "en zh-Hans zh-Hant ja ko de fr es pt-BR ru".split()
print(f"{len(keys)} literal keys checked, {len(covered)} catalog keys, 10 languages")
