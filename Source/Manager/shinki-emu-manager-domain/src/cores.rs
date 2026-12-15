//! Core source and release policy shared by native and browser transports.
use shinki_emu_manager_ui_slint::{
    CoreEngineViewModel, CoreImplementationViewModel, CoreViewModel, tr,
};
use shinki_emu_metadata::{
    CoreIdentity, OFFICIAL_CORE_REPOSITORY, RuntimeDescriptor, RuntimeRelease,
    canonical_core_source,
};
use shinki_emu_probe::engine_families;
use std::collections::BTreeSet;
use url::Url;
pub const MAX_SOURCES: usize = 8;
const MAX_URL_BYTES: usize = 2048;
pub fn third_party_url(raw: &str) -> Result<Url, String> {
    let invalid = || tr!("请输入有效的 HTTPS 目录根地址。").to_owned();
    if raw.len() > MAX_URL_BYTES {
        return Err(invalid());
    }
    // URL parsing can repair an empty authority or drop an empty userinfo.
    let authority = raw
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .filter(|authority| !authority.is_empty() && !authority.contains('@'));
    if authority.is_none() {
        return Err(invalid());
    }
    let url = canonical_core_source(raw).map_err(|_| invalid())?;
    if url.as_str() == OFFICIAL_CORE_REPOSITORY {
        return Err(tr!("该软件源已存在。").into());
    }
    // Check the normalized URL too: URL serialization can expand a path.
    if url.as_str().len() > MAX_URL_BYTES {
        return Err(invalid());
    }
    Ok(url)
}

pub fn admit_source<'a>(raw: &str, sources: impl Iterator<Item = &'a str>) -> Result<Url, String> {
    let url = third_party_url(raw)?;
    let mut count = 0;
    for existing in sources {
        if existing == url.as_str() {
            return Err(tr!("该软件源已存在。").into());
        }
        count += 1;
    }
    if count >= MAX_SOURCES {
        return Err(tr!("最多可添加 {n} 个第三方软件源。", n = MAX_SOURCES));
    }
    Ok(url)
}
pub fn newer_release(
    entry: &RuntimeRelease,
    version: &str,
    identity: Option<&CoreIdentity>,
) -> bool {
    super::release_order(
        (&entry.version, entry.identity.as_ref()),
        (version, identity),
    )
    .is_gt()
}
pub fn downloadable<'a>(
    entries: &'a [RuntimeRelease],
    target: &str,
    id: &str,
) -> Option<&'a RuntimeRelease> {
    entries
        .iter()
        .filter(|r| r.plugin_id == id && super::matches_target(r, target))
        .max_by(|a, b| super::order_releases(a, b))
}
pub fn apply_runtime(card: &mut CoreViewModel, runtime: &RuntimeDescriptor) {
    card.name.clone_from(&runtime.display_name);
    let families: BTreeSet<_> = runtime
        .implementations
        .iter()
        .map(|item| item.family_id.as_str())
        .collect();
    let mut names = Vec::new();
    for family in families {
        if let Some(label) = engine_families::label(family) {
            card.engine_ids.push(family.into());
            names.push(label);
            card.engines.push(CoreEngineViewModel {
                family_id: family.into(),
                name: label.into(),
                implementations: runtime
                    .implementations
                    .iter()
                    .filter(|item| item.family_id == family)
                    .map(|item| CoreImplementationViewModel {
                        id: item.plugin_id.clone(),
                        ..CoreImplementationViewModel::default()
                    })
                    .collect(),
            });
        } else {
            card.ignored_families.push(family.into());
        }
    }
    if let Some(family) = card.engine_ids.first() {
        card.engine_id.clone_from(family);
    }
    card.engine = names.join(" / ");
}

pub fn apply_upstream(card: &mut CoreViewModel, identity: Option<&CoreIdentity>) {
    if let Some(identity) = identity {
        let upstream = &identity.upstream;
        card.upstream_repo.clone_from(&upstream.repo);
        card.upstream_revision = format!("{} @ {}", upstream.ref_name, &upstream.commit[..8]);
        card.upstream_commit_url = format!("{}/commit/{}", upstream.repo, upstream.commit);
    }
}
