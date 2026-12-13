# ImageXar

Local image conversion and resizing, written in Rust. Part of the Xar tools by RendoXar.

**Development 0.1.0** — Windows x64 first. Not yet a tested release.

## Build from source

Install stable Rust (MSVC toolchain on Windows) and Visual Studio C++ Build Tools, then run:

```powershell
cargo test
cargo run --release
```

Source code is licensed under GPL-3.0. WebP encoding uses libwebp through a Rust binding; the application itself contains no JavaScript, Electron or Node.js.
