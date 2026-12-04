//! Finding shows and stations.
//!
//! Podcasts: Apple's public podcast search and charts (no account or key needed).
//! Radio: the open Radio Browser directory (radio-browser.info), run by volunteers.
//! Every call blocks; run them on a worker thread.

use std::time::Duration;

use serde_json::Value;

use crate::model::{Show, Station};
use crate::net::{fetch_json, fetch_with, query};

const RADIO: &str = "https://all.api.radio-browser.info/json";

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn show_of(r: &Value) -> Show {
    let mut title = s(r, "collectionName");
    if title.is_empty() {
        title = s(r, "trackName");
    }
    let mut image = s(r, "artworkUrl600");
    if image.is_empty() {
        image = s(r, "artworkUrl100");
    }
    Show { title, author: s(r, "artistName"), feed: s(r, "feedUrl"), image, genre: s(r, "primaryGenreName"), ..Default::default() }
}

pub fn search_podcasts(term: &str, country: &str) -> Result<Vec<Show>, String> {
    let q = query(&[("media", "podcast"), ("entity", "podcast"), ("term", term), ("limit", "40"), ("country", country)]);
    let data = fetch_json(&format!("https://itunes.apple.com/search?{q}"), None)?;
    Ok(data["results"].as_array().into_iter().flatten().map(show_of).filter(|s| !s.feed.is_empty()).collect())
}

/// Show ids on the current chart. Two chart feeds exist and either can be slow at times, so
/// try one with a short wait, then the other.
fn chart_ids(country: &str, limit: u32) -> Result<Vec<String>, String> {
    let cc = country.to_ascii_lowercase();
    let short = Some(Duration::from_secs(10));
    let first = fetch_json(&format!("https://itunes.apple.com/{cc}/rss/toppodcasts/limit={limit}/json"), short);
    if let Ok(data) = &first {
        let ids: Vec<String> = data["feed"]["entry"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["id"]["attributes"]["im:id"].as_str().map(String::from))
            .collect();
        if !ids.is_empty() {
            return Ok(ids);
        }
    }
    match fetch_json(&format!("https://rss.applemarketingtools.com/api/v2/{cc}/podcasts/top/{limit}/podcasts.json"), short) {
        Ok(data) => Ok(data["feed"]["results"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str().map(String::from)).collect()),
        Err(e) => Err(first.err().unwrap_or(e)),
    }
}

/// The current chart for a country, with feed addresses filled in.
pub fn top_podcasts(country: &str) -> Result<Vec<Show>, String> {
    let ids = chart_ids(country, 40)?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let q = query(&[("id", &ids.join(",")), ("country", country)]);
    let found = fetch_json(&format!("https://itunes.apple.com/lookup?{q}"), None)?;
    let by_id: std::collections::HashMap<String, Show> = found["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| (r["collectionId"].as_u64().map(|n| n.to_string()).unwrap_or_default(), show_of(r)))
        .collect();
    Ok(ids.iter().filter_map(|i| by_id.get(i)).filter(|s| !s.feed.is_empty()).cloned().collect())
}

fn station_of(r: &Value) -> Station {
    let mut url = s(r, "url_resolved");
    if url.is_empty() {
        url = s(r, "url");
    }
    let name = s(r, "name").trim().to_string();
    Station {
        uuid: s(r, "stationuuid"),
        name: if name.is_empty() { "Unnamed station".into() } else { name },
        url,
        favicon: s(r, "favicon"),
        tags: s(r, "tags").split(',').filter(|t| !t.is_empty()).take(6).map(String::from).collect(),
        country: s(r, "country"),
        countrycode: s(r, "countrycode"),
        codec: s(r, "codec"),
        bitrate: r["bitrate"].as_u64().unwrap_or(0) as u32,
        homepage: s(r, "homepage"),
        language: s(r, "language"),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StationQuery {
    pub name: String,
    pub tag: String,
    pub countrycode: String,
}

pub fn stations(q: &StationQuery) -> Result<Vec<Station>, String> {
    let mut params = vec![("hidebroken", "true"), ("order", "clickcount"), ("reverse", "true"), ("limit", "80")];
    if !q.name.is_empty() {
        params.push(("name", &q.name));
    }
    if !q.tag.is_empty() {
        params.push(("tag", &q.tag));
        params.push(("tagExact", "false"));
    }
    if !q.countrycode.is_empty() {
        params.push(("countrycode", &q.countrycode));
    }
    let data = fetch_json(&format!("{RADIO}/stations/search?{}", query(&params)), None)?;
    let mut seen = std::collections::HashSet::new();
    Ok(data
        .as_array()
        .into_iter()
        .flatten()
        .map(station_of)
        // Finch can't play playlist-style (HLS) streams yet.
        .filter(|st| !st.url.is_empty() && !st.url.to_ascii_lowercase().contains(".m3u8"))
        .filter(|st| seen.insert((st.name.to_lowercase(), st.url.clone())))
        .collect())
}

pub fn countries() -> Result<Vec<(String, String)>, String> {
    let data = fetch_json(&format!("{RADIO}/countries?{}", query(&[("order", "name"), ("hidebroken", "true")])), None)?;
    let mut out: Vec<(String, String)> = data
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["stationcount"].as_u64().unwrap_or(0) >= 5)
        .map(|c| (s(c, "iso_3166_1"), s(c, "name")))
        .filter(|(code, _)| !code.is_empty())
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out.dedup();
    Ok(out)
}

/// Radio Browser asks players to report a play so its popularity lists stay useful.
pub fn count_click(uuid: &str) {
    if !uuid.is_empty() {
        let _ = fetch_with(&format!("{RADIO}/url/{}", crate::net::encode(uuid)), Some(Duration::from_secs(8)));
    }
}

/// Genre chips for the radio page. Radio Browser's own tag list mixes languages, so it's fixed.
pub const GENRES: &[&str] = &[
    "pop", "rock", "jazz", "classical", "news", "talk", "country", "dance", "electronic", "hip hop", "oldies", "80s",
    "90s", "chillout", "ambient", "blues", "soul", "reggae", "latin", "christmas", "folk", "metal", "lounge", "sports",
];
