//! Minimal parser-only subset of repugnant-pickle 0.0.1, Apache-2.0.
//! See LICENSE. The unmodified crate remains the native 64-bit dependency.
//! Upstream source at https://crates.io/crates/repugnant-pickle/0.0.1
#![allow(dead_code, mismatched_lifetime_syntaxes)]
pub mod ops;
pub mod parsers;

#[cfg(test)]
mod tests {
    #[test]
    fn oversized_lengths_do_not_wrap() {
        for tag in [0x8e, 0x8d, 0x96] {
            let mut input = vec![tag];
            input.extend_from_slice(&(1_u64 << 32).to_le_bytes());
            assert!(super::parsers::parse_op::<()>(&input).is_err());
        }
    }
}
