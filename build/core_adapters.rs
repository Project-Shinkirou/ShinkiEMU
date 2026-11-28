//! Reviewed core producer identities shared by build-time consumers.

#[derive(Clone, Copy)]
pub struct LockedAdapter<'a> {
    pub repo: &'a str,
    pub commit: &'a str,
}

/// Reviewed producer identity. Cargo resolution does not control the host roster.
pub fn declared_adapter<'a>(producers: &'a toml::Value, id: &str) -> Option<LockedAdapter<'a>> {
    let producer = producers.get(id)?;
    let repo = producer.get("repo")?.as_str()?;
    let commit = producer.get("commit")?.as_str()?;
    assert!(
        repo.strip_prefix("https://github.com/Project-Shinkirou/")
            .is_some_and(|name| !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))),
        "invalid producer repository for {id}"
    );
    assert!(
        commit.len() == 40
            && commit
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "invalid producer commit for {id}"
    );
    Some(LockedAdapter { repo, commit })
}
