//! Engine families recognized by the host, independent of installed cores.

include!(concat!(env!("OUT_DIR"), "/engine-families.rs"));

/// Canonical display name for an exact engine family ID.
pub fn label(id: &str) -> Option<&'static str> {
    FAMILIES
        .iter()
        .find_map(|&(family, label)| (family == id).then_some(label))
}

/// All host-known families, independent of platform packages.
pub fn entries() -> &'static [(&'static str, &'static str)] {
    FAMILIES
}
