//!
//! WASM provider for nadgrids
//!
//! Use JS Dataview for passing nadgrids definition
//!
use crate::nadgrids::{catalog, files};
use js_sys::{DataView, Uint8Array};
use std::io::Cursor;
use wasm_bindgen::prelude::*;

/// Read a binary NTv2 from Dataview.
///
/// Note: only NTv2 file format are supported.
#[wasm_bindgen]
pub fn add_nadgrid(key: &str, view: &DataView) -> Result<(), JsError> {
    // NOTE: Is there a way to get a reference to the underlying buffer
    // without copying the data ?
    let bytes = Uint8Array::new_with_byte_offset_and_length(
        &view.buffer(),
        view.byte_offset() as u32,
        view.byte_length() as u32,
    )
    .to_vec();

    catalog::with_catalog(|cat| files::read(cat, key, &mut Cursor::new(bytes)))?;
    Ok(())
}
