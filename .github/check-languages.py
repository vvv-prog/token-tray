"""Check literal UI translation calls, Windows installer declarations and complete rows."""
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
keys = set()
for path in (root / "src").rglob("*.rs"):
    source = path.read_text(encoding="utf-8")
    keys.update(re.findall(r'\.t\(\s*"([^"]+)"', source))
    keys.update(re.findall(r'(?:pair\(|tr\(\s*(?:lang|v),)\s*"[^"]*",\s*"([^"]+)"', source))
    if path.name == "tray.rs":
        keys.update(re.findall(r'\(cli::\w+, "[^"]+", "([^"]+)"', source))
covered = set()
for line in (root / "src/i18n/messages.txt").read_text(encoding="utf-8").splitlines():
    if not line or line.startswith("#"):
        continue
    names, *cells = line.split("|")
    assert len(cells) == 8 and all(s.strip() for s in cells), names
    for key in names.split("¦"):
        assert key and key not in covered, key
        covered.add(key)
assert not keys - covered, sorted(keys - covered)
setup = (root / "packaging/windows.iss").read_text(encoding="utf-8-sig")
tags = "en zhCN zhTW ja ko de fr es ptBR ru".split()
assert re.findall(r"^Name: (\w+); MessagesFile:", setup, re.M) == tags
for tag in tags:
    for msg in ("DesktopShortcut", "StartLogin", "OpenApp", "ExitFirst", "Reserved"):
        assert len(re.findall(rf"^{tag}\.{msg}=.+", setup, re.M)) == 1
print(f"{len(covered)} localized keys, 10 app and installer languages")
