//! Core crate executable stub.
//!
//! Devices, OS loading and command-line execution are outside this core
//! subproject; this binary only exists so `cargo build` produces a package
//! binary as well as the library.

fn main() {
    println!("besm6-hardcore: core library only (no device/OS loader in this crate)");
}
