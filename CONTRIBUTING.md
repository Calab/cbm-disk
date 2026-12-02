# Contributing

cbm-disk is maintained by one person in spare time, on a best-effort
basis. There are no promised response times.

## Bug reports

Please open a GitHub issue. The most useful reports include:

- what you did, and what you expected to happen;
- the cbm-disk version and Rust version;
- a small disk image that shows the problem (only if you're free to
  share it; don't attach copyrighted software).

## Feature requests

Please open an issue. The scope is deliberate: D64, D71 and D81 images
and CBM DOS, behaving like the real drives. Writing REL and GEOS files,
G64 images and D80/D82 are not currently planned. A request outside
that scope may be declined.

## Pull requests

Please don't open a pull request: they are limited to collaborators on
this repository. Open an issue instead, describing the problem or the
change you'd like, and include any code or a patch in the issue if it
helps. If a change is accepted, the maintainer will make it.

Any change made here must pass `cargo fmt --check`, `cargo clippy
--all-targets -- -D warnings` and `cargo test`, and keep the crate free
of dependencies. Code you share in an issue is taken to be licensed
under MIT OR Apache-2.0, as the rest of the crate is.
