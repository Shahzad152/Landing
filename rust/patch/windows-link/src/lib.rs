//! Stands in for Microsoft's `windows-link`, which needs an assembler that Rust's GNU tools don't come with. This one
//! uses Microsoft's ready-made import library (`windows_x86_64_gnu`), so plain `cargo build` works.
#![no_std]
extern crate windows_x86_64_gnu as _;

#[macro_export]
macro_rules! link {
    ($library:literal $abi:literal $($name:literal)? fn $($function:tt)*) => (
        #[link(name = "windows.0.53.0")]
        extern $abi {
            $(#[link_name = $name])?
            pub fn $($function)*;
        }
    )
}
