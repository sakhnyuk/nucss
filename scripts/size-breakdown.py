#!/usr/bin/env python3
"""Who the bytes of a linked iOS app belong to, from the linker's map (scripts/app-size.sh writes one per provider).

    scripts/size-breakdown.py <link map> [--top N] [--owner NAME] [--objects] [--json OUT]

Every live (not dead-stripped) symbol is counted in its section and given an owner:
  - Rust in the engine archive (libnucss_engine.a): by the crate of the symbol's path (legacy or v0
    mangling; the crate whose code is instantiated, so `core::ptr::drop_in_place::<css_match::X>` is `core`), and,
    when the symbol has no crate (literals, anonymous data), by the crate of its object file. Rust's own crates
    (std, core, alloc, compiler_builtins, the std's dependencies) are grouped as `rust std`.
  - Everything else by its object file or library: nucss's Swift / C++ (packages/nitro-ui, packages/nitro-ui/layout), NitroUI,
    Hermes, the app, the system's stubs.
The owners of a section sum to the bytes the map gives its symbols; the script prints that sum beside the section's
own size from the map's section table (the difference is alignment padding and strings the linker merged) and fails
if a segment's sum differs from its sections' by more than 2 %.
"""
import argparse
import json
import re
import sys
from collections import defaultdict

RUST_STD = {
    "std", "core", "alloc", "compiler_builtins", "panic_abort", "panic_unwind", "unwind", "hashbrown", "rustc_demangle",
    "addr2line", "gimli", "object", "miniz_oxide", "adler2", "adler", "memchr", "std_detect", "cfg_if", "libc",
    "rustc_std_workspace_core", "rustc_std_workspace_alloc", "proc_macro",
}
ENGINE_ARCHIVE = "libnucss_engine.a"


def legacy_crate(name):
    # __ZN<len><ident>... ; impls start with `_$LT$` inside the first ident.
    m = re.match(r"_?_ZN(\d+)", name)
    if not m:
        return None
    n = int(m.group(1))
    start = m.end()
    ident = name[start:start + n]
    if ident.startswith("_$LT$"):
        # `<T as Trait>`: take the first path inside, e.g. `_$LT$css_match..tree..X$u20$as$u20$...`
        inner = re.match(r"_\$LT\$([A-Za-z_][A-Za-z0-9_]*)", ident)
        return inner.group(1) if inner else None
    return ident


def v0_crate(name):
    # __R...: the first crate root `C` [s<base62>_] <decimal len> [_] <ident>.
    if not re.match(r"_?_R", name):
        return None
    m = re.search(r"C(?:s[0-9A-Za-z]*_)?(\d+)_?([A-Za-z_][A-Za-z0-9_]*)", name)
    if not m:
        return None
    n = int(m.group(1))
    return m.group(2)[:n]


def object_crate(path):
    # libnucss_engine.a[12](css_match-1a2b3c.css_match.4d5e-cgu.03.rcgu.o)
    # A dependency's object is `<crate>-<hash>.<crate>.<hash>-cgu…`, the root crate's `<crate>.<crate>.<hash>-cgu…`.
    m = re.search(r"\(([A-Za-z0-9_]+)[-.]", path)
    return m.group(1) if m else None


def owner_of_file(path):
    if ENGINE_ARCHIVE in path:
        return None  # decided per symbol
    name = path.rsplit("/", 1)[-1]
    low = path.lower()
    if "linker synthesized" in low:
        return "linker synthesized"
    # nucss's SwiftPM products: the provider (NitroLayoutCss: Provider.c) and the package's Swift / C++
    # (NitroCss, NitroCssCxx, NitroCssSwiftBridge, NitroCssAppleCxx: painter, motion bridge, Nitro's generated code).
    if re.match(r"NitroLayoutCss\.o$|NitroCss", name):
        return "nucss swift/c++"
    if re.match(r"NitroLayout(Yoga|Starlight)\.o$", name):
        return "layout provider (nitroui)"
    if name.startswith("Hermes"):
        return "hermes"
    if name.startswith(("NitroUI", "NitroModules", "NitroLayout", "NitroStorage", "SimdUTF", "CSimdUTF", "AdaURL", "MMKV")):
        return "nitroui (+ its deps)"
    if re.search(r"/Objects-normal/", path):
        return "app"
    if name.endswith((".tbd", ".dylib")) or "/usr/lib/" in low or ".sdk/" in low or "/swift/" in low:
        return "system / swift runtime"
    return "other: " + name


def rust_owner(crate):
    if crate is None:
        return None
    if crate in RUST_STD:
        return "rust std"
    return "rust " + crate


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("map")
    ap.add_argument("--top", type=int, default=0, help="print the N largest symbols (of --owner, or of all)")
    ap.add_argument("--owner", help="restrict --top to one owner")
    ap.add_argument("--objects", action="store_true", help="bytes per object file instead of per owner")
    ap.add_argument("--rust-by-object", action="store_true",
                    help="Rust by the crate of the object file the linker took it from (the crate whose codegen "
                         "made it, generic instances included), not by the symbol's path")
    ap.add_argument("--json", help="write the per-owner, per-section bytes as JSON")
    a = ap.parse_args()

    files = {}
    sections = []  # (start, end, seg, sect, size)
    symbols = []
    mode = None
    with open(a.map, errors="replace") as f:
        for line in f:
            if line.startswith("# Object files:"):
                mode = "files"; continue
            if line.startswith("# Sections:"):
                mode = "sections"; continue
            if line.startswith("# Symbols:"):
                mode = "symbols"; continue
            if line.startswith("# Dead Stripped Symbols:"):
                mode = "dead"; continue
            if line.startswith("#") or mode is None or mode == "dead":
                continue
            if mode == "files":
                m = re.match(r"\[\s*(\d+)\]\s+(.*)$", line.rstrip("\n"))
                if m:
                    files[int(m.group(1))] = m.group(2)
            elif mode == "sections":
                parts = line.split()
                if len(parts) >= 4:
                    start, size = int(parts[0], 16), int(parts[1], 16)
                    sections.append((start, start + size, parts[2], parts[3], size))
            elif mode == "symbols":
                m = re.match(r"(0x[0-9A-Fa-f]+)\s+(0x[0-9A-Fa-f]+)\s+\[\s*(\d+)\]\s+(.*)$", line.rstrip("\n"))
                if m:
                    symbols.append((int(m.group(1), 16), int(m.group(2), 16), int(m.group(3)), m.group(4)))
    if not symbols:
        sys.exit("no symbols read: not an ld64 link map?")
    sections.sort()
    starts = [s[0] for s in sections]

    import bisect

    def section_of(addr):
        i = bisect.bisect_right(starts, addr) - 1
        if i >= 0 and sections[i][0] <= addr < sections[i][1]:
            return f"{sections[i][2]},{sections[i][3]}"
        return "?"

    file_owner = {i: owner_of_file(p) for i, p in files.items()}
    by = defaultdict(lambda: defaultdict(int))
    per_symbol = []
    for addr, size, fi, name in symbols:
        sect = section_of(addr)
        if a.objects:
            owner = files.get(fi, "?")
        else:
            owner = file_owner.get(fi)
            if owner is None:  # engine archive
                by_obj = object_crate(files.get(fi, ""))
                crate = by_obj if a.rust_by_object else (legacy_crate(name) or v0_crate(name) or by_obj)
                owner = ("rust " + crate if a.rust_by_object and crate else rust_owner(crate)) or "rust (unattributed)"
        by[owner][sect] += size
        per_symbol.append((size, owner, sect, name))

    sect_sum = defaultdict(int)
    for o in by.values():
        for s, n in o.items():
            sect_sum[s] += n
    print(f"{'section':<28}{'symbols':>12}{'section':>12}")
    seg_got, seg_size = defaultdict(int), defaultdict(int)
    for start, end, seg, sect, size in sections:
        key = f"{seg},{sect}"
        got = sect_sum.get(key, 0)
        seg_got[seg] += got
        seg_size[seg] += size
        print(f"{key:<28}{got:>12}{size:>12}")
    bad = False
    for seg in seg_size:
        flag = ""
        if abs(seg_got[seg] - seg_size[seg]) > 0.02 * seg_size[seg]:
            flag = "  <-- differs"
            bad = True
        print(f"{seg:<28}{seg_got[seg]:>12}{seg_size[seg]:>12}{flag}")
    print()

    seg_names = ["__TEXT", "__DATA_CONST", "__DATA"]

    def seg_total(o, seg):
        return sum(n for s, n in o.items() if s.startswith(seg + ","))

    rows = sorted(by.items(), key=lambda kv: -sum(kv[1].values()))
    print(f"{'owner':<44}" + "".join(f"{s:>14}" for s in seg_names) + f"{'total':>14}")
    for owner, o in rows:
        tot = sum(o.values())
        if tot == 0:
            continue
        print(f"{owner[:43]:<44}" + "".join(f"{seg_total(o, s):>14}" for s in seg_names) + f"{tot:>14}")
    if a.top:
        print()
        pick = [x for x in per_symbol if a.owner is None or x[1] == a.owner]
        for size, owner, sect, name in sorted(pick, reverse=True)[: a.top]:
            print(f"{size:>10}  {owner[:24]:<24}  {sect:<22} {name[:160]}")
    if a.json:
        json.dump({o: dict(s) for o, s in by.items()}, open(a.json, "w"), indent=1, sort_keys=True)
    if bad:
        sys.exit("owners do not add up to the segments (see '<-- differs')")


if __name__ == "__main__":
    main()
