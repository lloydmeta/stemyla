//! The encode worker: a dedicated Web Worker on the page side.  It encodes
//! a stem or a mix as MP3, FLAC or M4A, for a save and for an extension of
//! the page.  Its messages are in `stem_protocol::encode`, shared with the
//! page.
//!
//! It is a module of its own so that its fast `fma` reaches the encodes
//! only, and never the separation (decision 0039).
//!
//! Only the browser glue, in `web`, is for wasm32; natively the crate is
//! empty.

#[cfg(target_arch = "wasm32")]
mod web;

/// Installs the message handlers (wasm32); nothing natively.
pub fn start() {
    #[cfg(target_arch = "wasm32")]
    web::start();
}

#[cfg(test)]
mod tests {
    /// MEM-1: proves the native path of this crate's `clippy.toml` (see the
    /// `#[expect]`).  `mem1_lint_is_on_for_js_arrays` proves the others.
    #[test]
    fn mem1_lint_is_on() {
        #[expect(
            clippy::disallowed_methods,
            reason = "MEM-1 canary: clippy fails here if this path is off"
        )]
        let copy = [1.0_f32].to_vec();
        assert_eq!(copy, [1.0]);
    }
}
