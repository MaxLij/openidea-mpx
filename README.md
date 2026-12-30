# Mpx for OpenIDEA

OpenIDEA language support for [Mpx](https://github.com/didi/mpx) single-file components (`.mpx`).

## Features

- Registers the `mpx` language for `.mpx` files with comments, indentation and Vue editing mode
- Hand-written lexer: template tags/attributes, Mpx directives (`wx:if`, `:if`, `:for`, `bindtap`, `catchtap`, `@tap`, ...), interpolations
- Injects `<script>` / `<style>` / `<script type="application/json">` into OpenIDEA's built-in JS/TS, CSS-family and JSON language services
- Outline (blocks, functions, methods) and folding (blocks, braces, comments)
- Official Mpx file icon for `.mpx` files (light/dark) and plugin icon (sourced from `mpxjs.mpx-official`)

## Permissions

The plugin requests no capabilities. It only contributes language data, a file icon, and syntax/injection providers.

## Build

Requires Rust with the `wasm32-wasip2` target.

```sh
cargo test
cargo build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/openidea_plugin_maxlij_mpx.wasm dist/plugin.wasm
```

## License

MIT
