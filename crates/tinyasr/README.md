# tinyasr, as SkyShot uses it

A copy of [tinyasr](https://github.com/dkaraush/tinyasr) by Telegram, Apache License 2.0 (see `LICENSE`), at commit
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`. It's copied because its repository also holds over a gigabyte of models.

What SkyShot changed:

- `src/direct.rs` is new. It takes sentences that were cut out already, so no second voice detector is needed.
- `src/lib.rs` offers that module, and no longer the ones for C, for builds without `std` and for guessing the language.
- `src/context.rs` takes up to 160 names instead of 64.
- Those three (`ffi.rs`, `no_std_runtime.rs`, `lid/`) were left out.
