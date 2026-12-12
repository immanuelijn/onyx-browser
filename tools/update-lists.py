#!/usr/bin/env python3
"""Refreshes Onyx's bundled filter lists in ui/lists/.

- easylist.txt, easyprivacy.txt   from easylist.to
- ubo.txt                         uBlock Origin's default lists, with !#include and !#if resolved
- cookies.txt                     uBlock Origin's cookie-notice list (hides cookie banners)
- resources.json                  Brave's scriptlet resources (the JS behind ##+js(...) rules)

Run from the repo root: python3 tools/update-lists.py   (needs git and network access)
"""
import re
import subprocess
import tempfile
import urllib.request
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "ui" / "lists"
UBO_LISTS = ["filters.txt", "privacy.txt", "quick-fixes.txt", "unbreak.txt", "badware.txt"]
# Onyx is a desktop Chromium browser without uBO's HTML filtering or IP-address capabilities.
TRUE_TOKENS = {"env_chromium"}


def condition_holds(expr: str) -> bool:
    expr = expr.strip()
    negate = expr.startswith("!")
    token = expr.lstrip("!")
    value = token in TRUE_TOKENS
    return not value if negate else value


def resolve(path: Path, seen=None) -> list[str]:
    """Inlines !#include files and keeps only the lines whose !#if conditions hold."""
    seen = seen or set()
    if path in seen or not path.exists():
        return []
    seen.add(path)
    out, stack = [], []  # stack of booleans: is this !#if branch active?
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("!#if "):
            stack.append(condition_holds(line[5:]))
        elif line.startswith("!#else"):
            if stack:
                stack[-1] = not stack[-1]
        elif line.startswith("!#endif"):
            if stack:
                stack.pop()
        elif all(stack):
            if line.startswith("!#include "):
                out += resolve(path.parent / line[len("!#include "):].strip(), seen)
            else:
                out.append(line)
    return out


def fetch(url: str) -> str:
    request = urllib.request.Request(url, headers={"User-Agent": "Onyx-list-updater"})  # urllib's default UA gets 403
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read().decode("utf-8")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name in ["easylist.txt", "easyprivacy.txt"]:
        (OUT / name).write_text(fetch(f"https://easylist.to/easylist/{name}"), encoding="utf-8")
        print("updated", name)

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        subprocess.run(["git", "clone", "-q", "--depth", "1", "https://github.com/uBlockOrigin/uAssets", tmp / "uAssets"], check=True)
        subprocess.run(["git", "clone", "-q", "--depth", "1", "https://github.com/brave/adblock-resources", tmp / "resources"], check=True)
        lines = []
        for name in UBO_LISTS:
            lines += resolve(tmp / "uAssets" / "filters" / name)
        (OUT / "ubo.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print("updated ubo.txt:", sum(1 for l in lines if l and not l.startswith("!")), "rules")
        cookies = resolve(tmp / "uAssets" / "filters" / "annoyances-cookies.txt")
        (OUT / "cookies.txt").write_text("\n".join(cookies) + "\n", encoding="utf-8")
        print("updated cookies.txt:", sum(1 for l in cookies if l and not l.startswith("!")), "rules")
        (OUT / "resources.json").write_bytes((tmp / "resources" / "dist" / "resources.json").read_bytes())
        print("updated resources.json")


if __name__ == "__main__":
    assert condition_holds("env_chromium") and condition_holds("!env_mobile") and not condition_holds("env_firefox")
    main()
