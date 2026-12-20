//! UniFFI's bindings generator, built from this package so it matches the
//! UniFFI the library uses: `cargo run -p beresta-swift --bin uniffi-bindgen`.

fn main() {
    uniffi::uniffi_bindgen_main();
}
