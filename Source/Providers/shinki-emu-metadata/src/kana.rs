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
pub fn parse_releases(bytes: &[u8]) -> Result<Vec<MetadataRelease>, MetadataError> {
    #[derive(Deserialize)]
    struct Release {
        id: String,
        title: Option<String>,
        alttitle: Option<String>,
        released: Option<String>,
        platforms: Option<Vec<String>>,
    }
    let rows: Rows<Release> =
        serde_json::from_slice(bytes).map_err(|_| MetadataError::SchemaMismatch("vndb-kana"))?;
    Ok(rows
        .results
        .into_iter()
        .filter(|r| crate::fields::is_vndb_release_id(&r.id))
        .map(|r| MetadataRelease {
            release_id: r.id,
            title: r.title.or(r.alttitle),
            released: r.released,
            platforms: r.platforms.unwrap_or_default(),
        })
        .collect())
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
