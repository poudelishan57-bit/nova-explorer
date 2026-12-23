# Third-party notices

NOVA Explorer is released under the MIT License (see `LICENSE`). It
links against a large set of open-source crates; each retains its own
license. This file summarizes the license review performed for the
1.0.0 release.

## Method

`cargo metadata --offline` over the resolved dependency graph
(**664 packages**) with every declared license expression collected
and checked for copyleft or unknown licenses.

## Result

The dependency graph is uniformly permissive. Dominant expressions:

| Count | License expression |
| ---: | --- |
| 303 | `MIT OR Apache-2.0` |
| 138 | `MIT` |
| 62 | `Apache-2.0 OR MIT` |
| 26 | `Apache-2.0` |
| 25 | `MIT/Apache-2.0` |
| 22 | `Unicode-3.0` |
| 16 | `Zlib OR Apache-2.0 OR MIT` |
| 14 | `Unlicense OR MIT` |
| 12 | BSD-2/3-Clause (variants) |
| others | ISC, CC0-1.0, 0BSD, NCSA, BSL-1.0 (all permissive) |

### Items reviewed individually

| Crate | License | Disposition |
| --- | --- | --- |
| `cbindgen`, `dwrote`, `option-ext` | MPL-2.0 | File-level copyleft; used as-is (build helper / Windows DirectWrite bindings). MPL obligations apply to those files only; no GPL contamination of this MIT work. |
| `self_cell` | `Apache-2.0 OR GPL-2.0-only` | Apache-2.0 option selected. |
| `r-efi` | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | MIT/Apache option selected. |
| `ryu` | `Apache-2.0 OR BSL-1.0` | Permissive either way. |
| `constant_time_eq`, `dunce`, `imgref`, `tiny-keccak` | CC0-1.0 family | Public domain equivalents; fine. |
| any `UNKNOWN` / GPL-only / LGPL-only | — | **None found.** |

## Frameworks

- **GPUI** (Zed Industries) — Apache-2.0. UI framework.
- **wgpu / naga / wgpu-hal** — Apache-2.0/MIT dual.
- **font-kit, cosmic-text, wayland/x11 bindings** — permissive as above.

## Obtaining dependency licenses

```
cargo metadata --format-version 1 | python3 -c "import json,sys; [print(p['name'], p['version'], p.get('license')) for p in json.load(sys.stdin)['packages']]"
```

Each package's full license text ships in its crate source
(`~/.cargo/registry/src/...`) and, for the Windows release, can be
regenerated from `Cargo.lock` with standard tooling.
