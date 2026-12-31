"""Calcula a próxima versão pelos commits desde a última e prepara Cargo.toml, Cargo.lock, CHANGELOG.md e notes.md.

Quebra de compatibilidade (`feat!:` ou BREAKING CHANGE): 1.4.2 -> 2.0.0 (antes da 1.0.0: 0.4.2 -> 0.5.0)
Novidade (`feat:`):                                      1.4.2 -> 1.5.0
Correção ou desempenho (`fix:`, `perf:`):                1.4.2 -> 1.4.3
Só outros tipos (docs, test, chore...): não há o que lançar.
"""
import os
import re
import subprocess
import sys

COMMIT = re.compile(r"^(?P<kind>\w+)(?:\((?P<scope>[^)]*)\))?(?P<bang>!)?: (?P<text>.+)$")
TITLES = {"feat": "New", "fix": "Fixed", "perf": "Faster"}
TAG = re.compile(r"^v(\d+)\.(\d+)\.(\d+)$")


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


def parse(message):
    """(tipo, escopo, texto, quebra) ou None se não segue o padrão."""
    m = COMMIT.match(message.split("\n", 1)[0])
    if not m:
        return None
    breaks = bool(m["bang"]) or re.search(r"^BREAKING[ -]CHANGE: ", message, re.M) is not None
    return m["kind"], m["scope"], m["text"], breaks


def bump(version, commits):
    major, minor, patch = version
    if any(c[3] for c in commits):
        return (major + 1, 0, 0) if major else (0, minor + 1, 0)
    kinds = {c[0] for c in commits}
    if "feat" in kinds:
        return major, minor + 1, 0
    return (major, minor, patch + 1) if kinds & {"fix", "perf"} else None


def notes(commits):
    line = lambda c: f"- {'**' + c[1] + ':** ' if c[1] else ''}{c[2]}"
    parts = [("Breaking changes", [c for c in commits if c[3]])]
    parts += [(title, [c for c in commits if c[0] == kind and not c[3]]) for kind, title in TITLES.items()]
    return "\n\n".join(f"### {title}\n\n" + "\n".join(map(line, found)) for title, found in parts if found) + "\n"


def section(changelog, tag):
    m = re.search(rf"^## {re.escape(tag)}\n(.*?)(?=^## |\Z)", changelog, re.M | re.S)
    return m[1].strip() + "\n" if m and m[1].strip() else None


def replace_once(path, pattern, new):
    with open(path, encoding="utf-8", newline="") as f:
        text = f.read()
    text, n = re.subn(pattern, lambda m: m[1] + new + m[2], text, count=1, flags=re.M)
    if n != 1:
        sys.exit(f"{path}: version not found")
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write(text)


def main():
    with open("CHANGELOG.md", encoding="utf-8") as f:
        changelog = f.read()
    tags = [t for t in git("tag", "--merged", "HEAD", "--sort=-v:refname").split() if TAG.match(t)]
    if not tags:
        # a primeira: o número do Cargo.toml, com o texto escrito à mão no CHANGELOG.md
        with open("Cargo.toml", encoding="utf-8") as f:
            tag = "v" + re.search(r'^version = "([^"]+)"$', f.read(), re.M)[1]
        text = section(changelog, tag) or sys.exit(f"CHANGELOG.md says nothing about {tag}")
    else:
        log = git("log", "--reverse", "--format=%B%x00", f"{tags[0]}..HEAD").split("\0")
        commits = [c for c in (parse(m.strip()) for m in log) if c]
        new = bump(tuple(map(int, TAG.match(tags[0]).groups())), commits)
        if not new:
            print(f"nothing to release: no feat, fix or perf since {tags[0]}")
            return
        number = ".".join(map(str, new))
        tag, text = f"v{number}", notes(commits)
        replace_once("Cargo.toml", r'^(version = ")[^"]+(")$', number)
        replace_once("Cargo.lock", r'^(name = "ced"\nversion = ")[^"]+(")$', number)
        with open("CHANGELOG.md", "w", encoding="utf-8", newline="") as f:
            f.write(changelog.replace("# Changelog\n", f"# Changelog\n\n## {tag}\n\n{text}", 1))
    with open("notes.md", "w", encoding="utf-8", newline="") as f:
        f.write(text)
    if out := os.environ.get("GITHUB_OUTPUT"):
        with open(out, "a", encoding="utf-8") as f:
            f.write(f"tag={tag}\n")
    print(tag)


if __name__ == "__main__":
    main()
