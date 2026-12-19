//! Macros for geometry, for testing.

use proc_macro::TokenStream;

/// Derives a shape.
#[proc_macro_derive(Shape, attributes(shape))]
pub fn shape(_item: TokenStream) -> TokenStream {
    TokenStream::new()
}

/// Checks a shape's size.
#[proc_macro_attribute]
pub fn sized(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}
