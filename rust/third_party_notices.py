"""Genera rust/THIRD-PARTY-NOTICES.md con las licencias de los crates que entran
en MonSelect.exe (dependencias normales de monselect-app para Windows x64).

Uso, desde rust/:  python third_party_notices.py
Lee `cargo metadata` sin red y los archivos de licencia de cada crate en el
registro local de cargo. Volver a correrlo después de cambiar Cargo.lock.
"""

import json
import pathlib
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent
TARGET = "x86_64-pc-windows-msvc"
APP = "monselect-app"
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "unlicense", "copyright")


def cargo():
    found = shutil.which("cargo")
    if found:
        return found
    fallback = pathlib.Path.home() / ".cargo" / "bin" / "cargo.exe"
    if fallback.is_file():
        return str(fallback)
    sys.exit("No encuentro cargo: instalalo con rustup o agregalo al PATH")


def metadata():
    out = subprocess.run(
        [cargo(), "metadata", "--format-version", "1", "--offline", "--locked",
         "--filter-platform", TARGET],
        cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout
    return json.loads(out)


def shipped_packages(meta):
    """Paquetes alcanzables desde monselect-app por dependencias normales."""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    packages = {p["id"]: p for p in meta["packages"]}
    start = next(p["id"] for p in meta["packages"] if p["name"] == APP)
    seen, stack = set(), [start]
    while stack:
        current = stack.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    workspace = set(meta["workspace_members"])
    return sorted((packages[i] for i in seen if i not in workspace),
                  key=lambda p: (p["name"].lower(), p["version"]))


def is_license_name(name):
    lower = name.lower()
    stem = lower.rsplit(".", 1)[0]
    return (lower.startswith(LICENSE_PREFIXES) or "license" in lower or "licence" in lower
            or stem in ("ofl", "ufl"))


def license_files(package):
    directory = pathlib.Path(package["manifest_path"]).parent
    files = []
    if package.get("license_file"):
        files.append(directory / package["license_file"])
    candidates = sorted(directory.iterdir())
    # Fuentes y recursos embebidos traen su licencia en una subcarpeta (p. ej. fonts/OFL.txt).
    for sub in ("fonts", "font", "assets", "data"):
        if (directory / sub).is_dir():
            candidates += sorted((directory / sub).iterdir())
    for entry in candidates:
        if entry.is_file() and is_license_name(entry.name) and entry not in files:
            files.append(entry)
    return files


# Textos canónicos por identificador SPDX, tomados de otros crates del mismo árbol,
# para los crates que se publican sin archivo de licencia.
CANONICAL_MARKERS = {
    "Apache-2.0": ("Apache License", "Version 2.0, January 2004"),
    "MIT": ("Permission is hereby granted, free of charge",),
    "BSL-1.0": ("Boost Software License - Version 1.0",),
}


def canonical_texts(texts):
    found = {}
    for key in texts:
        for spdx, markers in CANONICAL_MARKERS.items():
            if spdx == "MIT" and "Boost Software License" in key:
                continue
            if spdx not in found and all(m in key for m in markers):
                if spdx == "MIT":
                    key = key[key.index("Permission is hereby granted"):]
                elif spdx == "Apache-2.0":
                    key = key[key.index("Apache License"):]
                found[spdx] = key
    return found


def spdx_ids(expression):
    cleaned = expression.replace("(", " ").replace(")", " ").replace("/", " OR ")
    return [w for w in cleaned.split() if w not in ("OR", "AND", "WITH")]


def main():
    meta = metadata()
    packages = shipped_packages(meta)
    texts = {}  # texto normalizado -> número de anexo
    lines = [
        "# Avisos de terceros — versión Rust",
        "",
        "`MonSelect.exe` (versión Rust) incluye estos crates dentro del binario. Sus licencias",
        "piden que los avisos acompañen a la distribución. Generado con",
        "`python rust/third_party_notices.py` a partir de `rust/Cargo.lock` y del registro local",
        "de cargo; no editar a mano.",
        "",
        f"{len(packages)} crates.",
        "",
        "| Crate | Versión | Licencia | Textos |",
        "|---|---|---|---|",
    ]
    missing = []
    pending = []
    for package in packages:
        refs = []
        for path in license_files(package):
            text = path.read_text(encoding="utf-8", errors="replace").strip()
            key = "\n".join(line.rstrip() for line in text.splitlines())
            if key not in texts:
                texts[key] = (len(texts) + 1, f"{package['name']} {package['version']} — {path.name}")
            refs.append(f"[{texts[key][0]}](#texto-{texts[key][0]})")
        if not refs:
            pending.append(package)
            continue
        license = (package.get("license") or "ver archivo").replace("|", "\\|")
        lines.append(f"| {package['name']} | {package['version']} | {license} | {', '.join(refs)} |")
    canonical = canonical_texts(texts)
    for package in pending:
        refs = []
        authors = ", ".join(a.split(" <")[0] for a in package.get("authors") or []) or package["name"]
        copyright_key = f"Copyright (c) {authors}\n\n(El crate {package['name']} {package['version']} se publica sin archivo de licencia; rige su campo license: {package.get('license')}. Textos completos en los anexos enlazados.)"
        texts[copyright_key] = (len(texts) + 1, f"{package['name']} {package['version']} — Cargo.toml (authors)")
        refs.append(f"[{texts[copyright_key][0]}](#texto-{texts[copyright_key][0]})")
        for spdx in spdx_ids(package.get("license") or ""):
            text = canonical.get(spdx)
            if text is None:
                missing.append(f"{package['name']} ({spdx})")
                continue
            if text not in texts:
                texts[text] = (len(texts) + 1, f"texto canónico de {spdx}")
            refs.append(f"[{texts[text][0]}](#texto-{texts[text][0]})")
        license = (package.get("license") or "ver archivo").replace("|", "\\|")
        lines.append(f"| {package['name']} | {package['version']} | {license} | {', '.join(refs)} |")
    header, rows = lines[:11], sorted(lines[11:], key=str.lower)
    lines = header + rows + ["", "---", ""]
    for key, (number, origin) in sorted(texts.items(), key=lambda kv: kv[1][0]):
        lines += [f'<a id="texto-{number}"></a>', "", f"## Texto {number}", "",
                  f"Primera aparición: {origin}", "", "```text", key, "```", ""]
    output = ROOT / "THIRD-PARTY-NOTICES.md"
    output.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"{len(packages)} crates, {len(texts)} textos distintos -> {output}")
    if missing:
        print("FALTA texto de licencia para: " + ", ".join(missing))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
