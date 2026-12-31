# Field Notes web launcher

`src/main.rs` only names the generated `App` and starts it with
`sundae_web_driver::run_app`. Building the wasm module and serving the static
files are application concerns.

From `examples/field-notes/web`:

```sh
cargo build --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript \
  --out-dir dist/web --out-name field-notes-web \
  target/wasm32-unknown-unknown/debug/field-notes-web.wasm
cp site/index.html site/bootstrap.js dist/web/
python3 -m http.server 8080 --directory dist/web
```

Then open <http://localhost:8080/>. The web server must serve `index.html` for
extensionless client routes if you want direct deep links to work.
