//! The records Finch keeps. Field names match the original app's library.json, and anything
//! this version doesn't know about is carried along untouched.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    pub feed: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub image: String,
    pub link: String,
    pub episodes: Vec<Episode>,
    pub added: i64,
    pub refreshed: i64,
    /// Only on search results: the chart or store category.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub genre: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Episode {
    pub id: String,
    pub title: String,
    pub date: i64,
    pub duration: i64,
    pub url: String,
    pub mime: String,
    pub size: u64,
    pub image: String,
    pub notes: String,
    pub link: String,
}

impl Episode {
    pub fn is_video(&self) -> bool {
        if self.mime.starts_with("video") {
            return true;
        }
        let path = self.url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
        self.mime.is_empty() && [".mp4", ".m4v", ".mov", ".webm"].iter().any(|e| path.ends_with(e))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EpState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub played: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub seen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Station {
    pub uuid: String,
    pub name: String,
    pub url: String,
    pub favicon: String,
    pub tags: Vec<String>,
    pub country: String,
    pub countrycode: String,
    pub codec: String,
    #[serde(deserialize_with = "lenient_u32")]
    pub bitrate: u32,
    pub homepage: String,
    pub language: String,
}

impl Station {
    pub fn key(&self) -> String {
        if !self.uuid.is_empty() {
            return self.uuid.clone();
        }
        let mut h = sha1_smol::Sha1::new();
        h.update(self.url.as_bytes());
        h.digest().to_string()[..16].to_string()
    }
}

fn lenient_u32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(match v {
        Value::Number(n) => n.as_u64().unwrap_or(0) as u32,
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    })
}
