//! JSON as .NET writes and reads it (feature `json`).
//!
//! One implementation for every binding: [`Writer`] produces the text Newtonsoft.Json writes (compact, UTF-8, the scale of a decimal kept,
//! doubles and dates the .NET way), and [`parse`] reads a document exactly, building the values of the host language through a [`Visitor`].
//! The Python and Node packages only walk their own objects and call these two; they decide nothing about the bytes.
//!
//! ```
//! use netdecimal_core::json::{WriteOptions, Writer};
//! use netdecimal_core::Decimal;
//!
//! let price: Decimal = "1.50".parse()?;
//! let mut w = Writer::new(WriteOptions::default(), 64);
//! w.begin_object();
//! w.key("Price");
//! w.decimal(&price);
//! w.end_object();
//! assert_eq!(w.bytes(), br#"{"Price":1.50}"#);
//! # Ok::<(), netdecimal_core::Error>(())
//! ```

mod fmt;
mod read;
mod write;

pub use fmt::Zone;
pub use read::{parse, parse_stj, Error, ParseError, ReadOptions, Visitor, STJ_MAX_DEPTH};
pub use write::{
    key_to_text, key_to_text_stj, DateTime, StjOptions, WriteError, WriteOptions, Writer,
};

/// How deep arrays and objects may nest, when reading and when writing (a deeper text is refused; on writing it can also be a circular reference).
pub const MAX_DEPTH: usize = 512;
