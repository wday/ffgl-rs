#![allow(clashing_extern_declarations)]
#![allow(non_upper_case_globals)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![allow(unused)]
#![allow(
    clippy::all,
    clippy::undocumented_unsafe_blocks,
    clippy::missing_transmute_annotations,
    clippy::missing_safety_doc
)]
include!(concat!(env!("OUT_DIR"), "/ffgl2.rs"));
