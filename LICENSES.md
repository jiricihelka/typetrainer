# Licenses

typetrainer is a mixed-licensing repository; each component keeps its own
license and no license here claims content owned by another.

## Code

All source code in this repository (crates/, build scripts, tests) is
licensed under either of, at your option:

- Apache License, Version 2.0 ([LICENSE-APACHE] or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT] or <https://opensource.org/licenses/MIT>)

the standard Rust dual license. (LICENSE-APACHE / LICENSE-MIT files are
added at release time; until then this notice is the intent of record.)

## Embedded content (`resources/texts/`)

Texts bundled with the application are **not** covered by the software
licenses above. Every entry declares its own license in its JSON sidecar
(`license`, `author`, `source`), and that sidecar is the source of truth;
the TUI shows the same data as a provenance line. Licenses in use:

- `public-domain` — dedicated or PD works (Project Gutenberg texts,
  artist dedications).
- `cc0-1.0` — CC0 dedications, including everything authored by this
  project (code entries, recipes, encyclopedic entries).
- `cc-by-4.0` — Creative Commons Attribution 4.0; attribution travels
  in the sidecar (author + source URL).
- `cc-by-sa-4.0` — Creative Commons Attribution-ShareAlike 4.0. These
  entries keep their BY-SA license; the Share-Alike clause is why the
  software license above must never be applied to them, and why the
  capitalization/punctuation normalization pass (2026-12-16) leaves any
  adapted entry labeled BY-SA. Where we normalize we link the original
  via the sidecar `source`, so readers can compare against it.

Entries containing profanity carry the `explicit` tag in their sidecar so
users can filter them out.

[LICENSE-APACHE]: https://www.apache.org/licenses/LICENSE-2.0
[LICENSE-MIT]: https://opensource.org/licenses/MIT
