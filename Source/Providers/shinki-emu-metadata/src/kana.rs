//! Kana JSON used by the Manager on both HTTP transports.
use crate::{
    LocalizedTitle, MetadataError, MetadataProviderId, MetadataRecord, MetadataRelease, RemoteCover,
};
use serde::Deserialize;
use serde_json::{Value, json};
const WORK_FIELDS: &str = concat!(
    "title,description,alttitle,aliases,titles.lang,titles.title,titles.latin,",
    "titles.official,titles.main,released,platforms,developers.name,developers.original,",
    "tags.name,image.url,image.thumbnail,image.dims,image.thumbnail_dims,image.sexual,image.violence",
);

pub fn work_query(filter: Value, limit: Option<u8>) -> Value {
    let mut body = json!({"filters": filter, "fields": WORK_FIELDS});
    if let Some(limit) = limit {
        body["results"] = json!(limit);
    }

    body
}
#[derive(Deserialize)]
struct VisualNovelDeveloper {
    name: Option<String>,
    original: Option<String>,
}
#[derive(Deserialize)]
struct VisualNovelTag {
    name: Option<String>,
}
#[derive(Deserialize)]
struct VisualNovelImage {
    url: Option<String>,
    thumbnail: Option<String>,
    dims: Option<[u32; 2]>,
    thumbnail_dims: Option<[u32; 2]>,
    sexual: Option<f32>,
    violence: Option<f32>,
}
fn vn_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id = String::deserialize(d)?;
    if crate::is_vndb_vn_id(&id) {
        Ok(id)
    } else {
        Err(serde::de::Error::custom("invalid VNDB work id"))
    }
}
#[derive(Deserialize)]
struct Rows<T> {
    results: Vec<T>,
}
pub fn parse_works(bytes: &[u8]) -> Result<Vec<MetadataRecord>, MetadataError> {
    let rows: Rows<KanaWork> =
        serde_json::from_slice(bytes).map_err(|_| MetadataError::SchemaMismatch("vndb-kana"))?;
    Ok(rows.results.into_iter().map(convert_record).collect())
}
const RELEASE_FIELDS: &str = concat!(
    "id,title,alttitle,released,platforms,languages.lang,languages.mtl,",
    "vns.id,vns.rtype,extlinks.id,extlinks.name,official,patch,producers.name,notes",
);

fn release_request(filters: Value) -> Value {
    json!({
        "filters": filters,
        "fields": RELEASE_FIELDS,
        "sort": "released",
        "reverse": true,
        "results": 100,
    })
}

pub fn release_query(vn_id: &str) -> Value {
    release_request(release_filter(vn_id))
}

pub fn steam_release_query(app_id: u32) -> Value {
    release_request(json!(["extlink", "=", ["steam", app_id]]))
}

#[derive(Deserialize)]
struct ReleaseLanguage {
    lang: String,
    mtl: Option<bool>,
}

#[derive(Deserialize)]
struct ReleaseWork {
    #[serde(deserialize_with = "vn_id")]
    id: String,
    rtype: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseLink {
    name: String,
    id: Value,
}

#[derive(Deserialize)]
struct Release {
    id: String,
    title: Option<String>,
    alttitle: Option<String>,
    released: Option<String>,
    platforms: Option<Vec<String>>,
    languages: Option<Vec<ReleaseLanguage>>,
    official: Option<bool>,
    patch: Option<bool>,
    vns: Option<Vec<ReleaseWork>>,
    extlinks: Option<Vec<ReleaseLink>>,
    producers: Option<Vec<VisualNovelDeveloper>>,
    notes: Option<String>,
}

#[derive(Deserialize)]
struct ReleasePage {
    more: Option<bool>,
    results: Vec<Release>,
}

impl Release {
    fn convert(self, requested_vn: Option<&str>) -> MetadataRelease {
        let works = self.vns.unwrap_or_default();
        let work = match requested_vn {
            Some(vn) => works.iter().find(|w| w.id == vn),
            None if works.len() == 1 => works.first(),
            None => None,
        };
        let release_type = work.and_then(|w| w.rtype.clone());
        let mut steam_app_ids = Vec::new();
        for link in self.extlinks.unwrap_or_default() {
            if link.name != "steam" {
                continue;
            }
            let id = match link.id {
                Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
                Value::String(s) => s.parse::<u32>().ok(),
                _ => None,
            };
            if let Some(id) = id
                && id != 0
                && !steam_app_ids.contains(&id)
            {
                steam_app_ids.push(id);
            }
        }
        let mut languages = Vec::new();
        let mut mtl_languages = Vec::new();
        for language in self.languages.unwrap_or_default() {
            if language.mtl == Some(true) {
                mtl_languages.push(language.lang.clone());
            }
            languages.push(language.lang);
        }
        MetadataRelease {
            release_id: self.id,
            title: self.title.or(self.alttitle),
            released: self.released,
            platforms: self.platforms.unwrap_or_default(),
            languages,
            mtl_languages,
            official: self.official,
            patch: self.patch,
            release_type,
            vn_ids: works.into_iter().map(|w| w.id).collect(),
            steam_app_ids,
            producers: self
                .producers
                .unwrap_or_default()
                .into_iter()
                .filter_map(|p| p.name.or(p.original))
                .collect(),
            notes: self
                .notes
                .map(|n| plain_description(&n))
                .filter(|n| !n.is_empty()),
        }
    }
}

fn release_page(bytes: &[u8]) -> Result<ReleasePage, MetadataError> {
    serde_json::from_slice(bytes).map_err(|_| MetadataError::SchemaMismatch("vndb-kana"))
}

pub fn parse_releases(bytes: &[u8]) -> Result<Vec<MetadataRelease>, MetadataError> {
    releases_for(bytes, None)
}

pub fn parse_releases_for(
    bytes: &[u8],
    vn_id: &str,
) -> Result<Vec<MetadataRelease>, MetadataError> {
    releases_for(bytes, Some(vn_id))
}

fn releases_for(
    bytes: &[u8],
    requested_vn: Option<&str>,
) -> Result<Vec<MetadataRelease>, MetadataError> {
    Ok(release_page(bytes)?
        .results
        .into_iter()
        .filter(|r| crate::fields::is_vndb_release_id(&r.id))
        .map(|r| r.convert(requested_vn))
        .filter(|r| {
            requested_vn.is_none_or(|id| r.vn_ids.is_empty() || r.vn_ids.iter().any(|v| v == id))
        })
        .collect())
}

/// Steam automatic matching may only use complete, unambiguous provider responses.
/// Never silently drop malformed hits: that could turn several hits into one.
pub fn parse_steam_releases(
    bytes: &[u8],
    app_id: u32,
) -> Result<Vec<MetadataRelease>, MetadataError> {
    let page = release_page(bytes)?;
    if app_id == 0 || page.more != Some(false) {
        return Err(MetadataError::SchemaMismatch("vndb-steam-page"));
    }
    page.results
        .into_iter()
        .map(|r| {
            let release = r.convert(None);
            if !crate::fields::is_vndb_release_id(&release.release_id)
                || release.vn_ids.is_empty()
                || !release.steam_app_ids.contains(&app_id)
            {
                return Err(MetadataError::SchemaMismatch("vndb-steam-release"));
            }
            Ok(release)
        })
        .collect()
}

// vn's VisualNovelTitle normalizes zh-Hans and zh-Hant to the same enum.
// Decode the queried work fields directly to retain the provider's exact tags.
#[derive(Deserialize)]
pub(crate) struct KanaWork {
    #[serde(deserialize_with = "vn_id")]
    id: String,
    title: Option<String>,
    description: Option<String>,
    alttitle: Option<String>,
    aliases: Option<Vec<String>>,
    titles: Option<Vec<KanaTitle>>,
    released: Option<String>,
    platforms: Option<Vec<String>>,
    developers: Option<Vec<VisualNovelDeveloper>>,
    tags: Option<Vec<VisualNovelTag>>,
    image: Option<VisualNovelImage>,
}

#[derive(Deserialize)]
struct KanaTitle {
    lang: Option<String>,
    title: Option<String>,
    latin: Option<String>,
    main: Option<bool>,
    official: Option<bool>,
}

pub(crate) fn convert_record(value: KanaWork) -> MetadataRecord {
    let mut alternate_titles = value.aliases.unwrap_or_default();
    if let Some(title) = value.alttitle {
        alternate_titles.push(title);
    }
    let mut localized_titles = Vec::new();
    if let Some(titles) = value.titles {
        for title in titles {
            if let Some(text) = title.title {
                if let Some(language) = title.lang.filter(|lang| !lang.is_empty())
                    && !text.trim().is_empty()
                {
                    localized_titles.push(LocalizedTitle {
                        language,
                        title: text.clone(),
                        official: title.official.unwrap_or(false),
                        main: title.main.unwrap_or(false),
                    });
                }
                alternate_titles.push(text);
            }
            if let Some(latin) = title.latin {
                alternate_titles.push(latin);
            }
        }
    }
    alternate_titles.sort();
    alternate_titles.dedup();
    let developers = value
        .developers
        .unwrap_or_default()
        .into_iter()
        .filter_map(|developer| developer.name.or(developer.original))
        .collect();
    let mut tags = value
        .tags
        .unwrap_or_default()
        .into_iter()
        .filter_map(|tag| tag.name)
        .collect::<Vec<_>>();
    tags.sort();
    tags.dedup();
    let cover = value.image.map(|image| RemoteCover {
        url: image.thumbnail.or(image.url).unwrap_or_default(),
        width: image.thumbnail_dims.or(image.dims).map(|dims| dims[0]),
        height: image.thumbnail_dims.or(image.dims).map(|dims| dims[1]),
        sexual: image.sexual,
        violence: image.violence,
    });
    let sensitive = cover.as_ref().is_some_and(|cover| {
        cover.sexual.unwrap_or(2.0) > 0.0 || cover.violence.unwrap_or(2.0) > 0.0
    });
    MetadataRecord {
        provider: MetadataProviderId::Vndb,
        remote_id: value.id.to_string(),
        title: value.title.unwrap_or_default(),
        localized_titles,
        description: value.description.map(|text| plain_description(&text)),
        alternate_titles,
        tags,
        developers,
        release_date: value.released,
        platforms: value.platforms.unwrap_or_default(),
        engine: None,
        cover: cover.filter(|cover| !cover.url.is_empty()),
        sensitive,
    }
}

/// Kana `/release` filter selecting every release of one visual novel. The
/// filter is named `vn`; `vns` is only a response field and is rejected.
pub fn release_filter(vn_id: &str) -> serde_json::Value {
    serde_json::json!(["vn", "=", ["id", "=", vn_id]])
}

const DESCRIPTION_TAGS: [&str; 7] = ["b", "i", "u", "s", "quote", "raw", "code"];

enum DescriptionTag {
    Keep,
    SpoilerOpen,
    SpoilerClose,
}

/// Parse one recognised VNDB formatting tag at the start of `text`, returning
/// its kind and byte length. Unknown bracket text is not a tag.
fn description_tag(text: &str) -> Option<(DescriptionTag, usize)> {
    let end = text.find(']')?;
    let inner = &text[1..end];
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(name) => (true, name),
        None => (false, inner),
    };
    let (name, argument) = match inner.split_once('=') {
        Some((name, argument)) => (name, Some(argument)),
        None => (inner, None),
    };
    let named = |tag: &str| name.eq_ignore_ascii_case(tag);
    let kind = if named("url") && (!closing || argument.is_none()) {
        DescriptionTag::Keep
    } else if argument.is_some() {
        return None;
    } else if named("spoiler") {
        if closing {
            DescriptionTag::SpoilerClose
        } else {
            DescriptionTag::SpoilerOpen
        }
    } else if DESCRIPTION_TAGS.iter().any(|tag| named(tag)) {
        DescriptionTag::Keep
    } else {
        return None;
    };
    Some((kind, end + 1))
}

fn strip_description_tags(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    let mut spoiler_depth = 0usize;
    while let Some(start) = rest.find('[') {
        if spoiler_depth == 0 {
            output.push_str(&rest[..start]);
        }
        rest = &rest[start..];
        let Some((kind, length)) = description_tag(rest) else {
            if spoiler_depth == 0 {
                output.push('[');
            }
            rest = &rest[1..];
            continue;
        };
        rest = &rest[length..];
        match kind {
            DescriptionTag::Keep => {}
            DescriptionTag::SpoilerOpen => spoiler_depth += 1,
            DescriptionTag::SpoilerClose => {
                if spoiler_depth == 1 && (output.is_empty() || output.ends_with('\n')) {
                    rest = rest.strip_prefix('\n').unwrap_or(rest);
                }
                spoiler_depth = spoiler_depth.saturating_sub(1);
            }
        }
    }
    if spoiler_depth == 0 {
        output.push_str(rest);
    }
    output
}

/// Convert VNDB description formatting to plain text: formatting tags and
/// `[url=…]` wrappers keep their content, spoilers (including an unclosed
/// one) are removed, line breaks are kept and blank-line runs collapse to one.
pub fn plain_description(text: &str) -> String {
    let mut current = text.replace("\r\n", "\n");
    loop {
        let stripped = strip_description_tags(&current);
        let mut lines = Vec::new();
        for line in stripped.lines().map(str::trim_end) {
            if !(line.is_empty() && lines.last().is_some_and(|last: &&str| last.is_empty())) {
                lines.push(line);
            }
        }
        let next = lines.join("\n").trim().to_owned();
        if next == current {
            return next;
        }
        current = next;
    }
}

#[cfg(test)]
mod release_tests {
    use super::*;

    fn page() -> Value {
        json!({
            "more": false,
            "results": [{
                "id": "r10",
                "title": null,
                "alttitle": "Bundle",
                "platforms": ["win"],
                "languages": [
                    {"lang":"zh-Hans","mtl":true},
                    {"lang":"zh-Hant","mtl":false},
                    {"lang":"ja"}
                ],
                "producers": [{"name":"Example Studio"}],
                "notes": "[b]Edition 2[/b] [spoiler]hidden[/spoiler]",
                "official": true,
                "patch": true,
                "vns":[{"id":"v18","rtype":"partial"},{"id":"v17","rtype":"complete"}],
                "extlinks":[
                    {"name":"steam","id":"123"},
                    {"name":"steam","id":123},
                    {"name":"steam","id":124},
                    {"name":"steamdb","id":125},
                    {"name":"other","id":null}
                ]
            }]
        })
    }

    #[test]
    fn steam_and_vn_queries_share_the_same_release_fields() {
        let by_app = steam_release_query(123);
        let by_vn = release_query("v17");
        assert_eq!(by_app["filters"], json!(["extlink", "=", ["steam", 123]]));
        assert_eq!(by_vn["filters"], release_filter("v17"));
        assert_eq!(by_vn["fields"], by_app["fields"]);
        assert_eq!(by_vn["results"], 100);
        let fields = by_vn["fields"]
            .as_str()
            .unwrap()
            .split(',')
            .collect::<Vec<_>>();
        for field in [
            "languages.lang",
            "languages.mtl",
            "vns.rtype",
            "vns.id",
            "patch",
            "official",
            "extlinks.id",
            "extlinks.name",
            "producers.name",
            "notes",
        ] {
            assert!(fields.contains(&field), "missing {field}");
        }
    }

    #[test]
    fn release_details_are_specific_to_the_requested_work() {
        let bytes = serde_json::to_vec(&page()).unwrap();
        let item = parse_releases_for(&bytes, "v17").unwrap().remove(0);
        assert_eq!(item.title.as_deref(), Some("Bundle"));
        assert_eq!(item.release_type.as_deref(), Some("complete"));
        assert_eq!(item.official, Some(true));
        assert_eq!(item.patch, Some(true));
        assert_eq!(item.languages, ["zh-Hans", "zh-Hant", "ja"]);
        assert_eq!(item.mtl_languages, ["zh-Hans"]);
        assert_eq!(item.steam_app_ids, [123, 124]);
        assert_eq!(item.notes.as_deref(), Some("Edition 2"));
        assert_eq!(item.producers, ["Example Studio"]);
        assert_eq!(item.vn_ids, ["v18", "v17"]);
        assert_eq!(
            parse_releases_for(&bytes, "v18").unwrap()[0]
                .release_type
                .as_deref(),
            Some("partial")
        );
        assert!(parse_releases_for(&bytes, "v19").unwrap().is_empty());
        assert_eq!(
            parse_steam_releases(&bytes, 123).unwrap()[0].release_type,
            None
        );
    }

    #[test]
    fn older_records_keep_unknown_details() {
        let release: MetadataRelease = serde_json::from_value(json!({
            "release_id":"r10","platforms":[]
        }))
        .unwrap();
        let parsed = parse_releases(br#"{"results":[{"id":"r10"}]}"#).unwrap();
        assert_eq!(parsed, [release]);
        assert_eq!(parsed[0].official, None);
        assert_eq!(parsed[0].patch, None);
        assert!(parsed[0].languages.is_empty());
        assert!(parsed[0].steam_app_ids.is_empty());
    }

    #[test]
    fn steam_lookup_rejects_partial_pages_and_malformed_candidates() {
        let mut response = page();
        assert!(parse_steam_releases(&serde_json::to_vec(&response).unwrap(), 125).is_err());
        for more in [json!(true), Value::Null] {
            response["more"] = more;
            assert!(parse_steam_releases(&serde_json::to_vec(&response).unwrap(), 123).is_err());
        }
        for bad in [
            json!({"id":"r11"}),
            json!({"id":"v9","vns":[{"id":"v17"}],"extlinks":[{"name":"steam","id":"123"}]}),
            json!({"id":"r11","vns":[{"id":"v17"}],"extlinks":[{"name":"steam","id":"1234"}]}),
        ] {
            let mut response = page();
            response["results"].as_array_mut().unwrap().push(bad);
            assert!(parse_steam_releases(&serde_json::to_vec(&response).unwrap(), 123).is_err());
        }
    }
}
