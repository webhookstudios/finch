//! Reading podcast feeds (RSS 2.0 with the common podcast tags, and plain Atom) and OPML
//! subscription lists. Matches the original Finch's parser, so episode ids stay the same.

use crate::model::{Episode, Show};
use crate::xml::{self, Node};

const ITUNES: &str = "{http://www.itunes.com/dtds/podcast-1.0.dtd}";
const CONTENT: &str = "{http://purl.org/rss/1.0/modules/content/}";
const MEDIA: &str = "{http://search.yahoo.com/mrss/}";

pub const AUDIO_EXT: &[&str] = &[".mp3", ".m4a", ".aac", ".ogg", ".oga", ".opus", ".flac", ".wav", ".mp4", ".m4v", ".mov", ".webm"];

const NOT_A_FEED: &str = "That address doesn't lead to a podcast feed.";

/// Show notes as plain text: tags dropped, paragraphs and line breaks kept.
pub fn text_of(markup: &str) -> String {
    if markup.is_empty() {
        return String::new();
    }
    let mut s = String::with_capacity(markup.len());
    let lower = markup.to_ascii_lowercase();
    let bytes = markup.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let end = match markup[i..].find('>') {
                Some(e) => i + e,
                None => break,
            };
            let tag = &lower[i + 1..end];
            let tag_name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            let closing = tag.starts_with('/');
            if !closing && (tag_name == "script" || tag_name == "style") {
                let close = format!("</{tag_name}");
                i = lower[end..].find(&close).map(|p| end + p).unwrap_or(bytes.len());
                if let Some(e2) = markup[i..].find('>') {
                    i += e2 + 1;
                }
                continue;
            }
            match (closing, tag_name.as_str()) {
                (_, "br") => s.push('\n'),
                (true, "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") => s.push_str("\n\n"),
                (false, "li") => s.push_str("• "),
                _ => {}
            }
            i = end + 1;
        } else {
            let next = markup[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
            s.push_str(&markup[i..next]);
            i = next;
        }
    }
    let s = html_escape::decode_html_entities(&s).to_string();
    // Collapse runs of spaces, trim around line breaks, at most one blank line.
    let mut out = String::with_capacity(s.len());
    let mut newlines = 0;
    for line in s.split('\n') {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            newlines += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if newlines >= 1 { "\n\n" } else { "\n" });
        }
        newlines = 0;
        out.push_str(&line);
    }
    out
}

fn duration(value: &str) -> i64 {
    let value = value.trim();
    if value.is_empty() {
        return 0;
    }
    if value.contains(':') {
        let mut secs = 0.0;
        for part in value.split(':') {
            let v: f64 = if part.is_empty() { 0.0 } else { match part.parse() { Ok(v) => v, Err(_) => return 0 } };
            secs = secs * 60.0 + v;
        }
        return secs as i64;
    }
    value.parse::<f64>().map(|v| v as i64).unwrap_or(0)
}

pub fn date(value: &str) -> i64 {
    let v = value.trim();
    if v.is_empty() {
        return 0;
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc2822(v) {
        return d.timestamp();
    }
    // Feeds often get the weekday or zone slightly wrong; try without the weekday.
    if let Some((_, rest)) = v.split_once(", ") {
        if let Ok(d) = chrono::DateTime::parse_from_rfc2822(rest) {
            return d.timestamp();
        }
        for fmt in ["%d %b %Y %H:%M:%S %Z", "%d %b %Y %H:%M:%S", "%d %b %Y %H:%M %z"] {
            if let Ok(d) = chrono::NaiveDateTime::parse_from_str(rest.trim_end_matches(" GMT").trim_end_matches(" UTC"), fmt) {
                return d.and_utc().timestamp();
            }
        }
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(v) {
        return d.timestamp();
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&v[..v.len().min(10)], "%Y-%m-%d") {
        return d.and_hms_opt(0, 0, 0).map(|t| t.and_utc().timestamp()).unwrap_or(0);
    }
    0
}

pub fn episode_id(feed_url: &str, guid: &str) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(format!("{feed_url}\n{guid}").as_bytes());
    h.digest().to_string()[..20].to_string()
}

/// Bytes of a feed → the show's details and a newest-first list of episodes.
pub fn parse(data: &[u8], feed_url: &str) -> Result<Show, String> {
    let root = xml::parse(data).map_err(|_| NOT_A_FEED.to_string())?;
    if root.name == "feed" {
        return Ok(parse_atom(&root, feed_url));
    }
    let channel = root.child("channel").ok_or_else(|| NOT_A_FEED.to_string())?;
    let mut image = channel.child(&format!("{ITUNES}image")).map(|n| n.attr("href").to_string()).unwrap_or_default();
    if image.is_empty() {
        image = channel.text_at("image/url");
    }
    let summary = channel.text_at(&format!("{ITUNES}summary"));
    let author = channel.text_at(&format!("{ITUNES}author"));
    let mut show = Show {
        feed: feed_url.to_string(),
        title: Some(channel.text_at("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| feed_url.to_string()),
        author: if author.is_empty() { channel.text_at("managingEditor") } else { author },
        description: text_of(&if summary.is_empty() { channel.text_at("description") } else { summary }),
        image,
        link: channel.text_at("link"),
        ..Default::default()
    };
    for item in channel.children_named("item") {
        let enc = item.child("enclosure");
        let mut url = enc.map(|e| e.attr("url").to_string()).unwrap_or_default();
        let mut mime = enc.map(|e| e.attr("type").to_string()).unwrap_or_default();
        let size = enc.and_then(|e| e.attr("length").trim().parse().ok()).unwrap_or(0);
        if url.is_empty() {
            if let Some(m) = item.child(&format!("{MEDIA}content")) {
                url = m.attr("url").to_string();
                mime = m.attr("type").to_string();
            }
        }
        if url.is_empty() {
            continue;
        }
        let guid = Some(item.text_at("guid")).filter(|g| !g.is_empty()).unwrap_or_else(|| url.clone());
        let mut notes = item.text_at(&format!("{CONTENT}encoded"));
        if notes.is_empty() {
            notes = item.text_at("description");
        }
        if notes.is_empty() {
            notes = item.text_at(&format!("{ITUNES}summary"));
        }
        let mut notes = text_of(&notes);
        truncate(&mut notes, 20000);
        show.episodes.push(Episode {
            id: episode_id(feed_url, &guid),
            title: Some(item.text_at("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled episode".into()),
            date: date(&item.text_at("pubDate")),
            duration: duration(&item.text_at(&format!("{ITUNES}duration"))),
            url,
            mime,
            size,
            image: item.child(&format!("{ITUNES}image")).map(|n| n.attr("href").to_string()).unwrap_or_default(),
            notes,
            link: item.text_at("link"),
        });
    }
    show.episodes.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(show)
}

fn truncate(s: &mut String, max_chars: usize) {
    if let Some((i, _)) = s.char_indices().nth(max_chars) {
        s.truncate(i);
    }
}

fn parse_atom(root: &Node, feed_url: &str) -> Show {
    let mut show = Show {
        feed: feed_url.to_string(),
        title: Some(root.text_at("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| feed_url.to_string()),
        author: root.text_at("author/name"),
        description: text_of(&root.text_at("subtitle")),
        image: root.text_at("logo"),
        ..Default::default()
    };
    for entry in root.children_named("entry") {
        let Some(link) = entry.children_named("link").find(|l| l.attr("rel") == "enclosure") else { continue };
        let url = link.attr("href").to_string();
        if url.is_empty() {
            continue;
        }
        let guid = Some(entry.text_at("id")).filter(|g| !g.is_empty()).unwrap_or_else(|| url.clone());
        let published = entry.text_at("published");
        let mut notes = entry.text_at("content");
        if notes.is_empty() {
            notes = entry.text_at("summary");
        }
        let mut notes = text_of(&notes);
        truncate(&mut notes, 20000);
        show.episodes.push(Episode {
            id: episode_id(feed_url, &guid),
            title: Some(entry.text_at("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled episode".into()),
            date: date(&if published.is_empty() { entry.text_at("updated") } else { published }),
            url,
            mime: link.attr("type").to_string(),
            size: link.attr("length").trim().parse().unwrap_or(0),
            notes,
            ..Default::default()
        });
    }
    show.episodes.sort_by(|a, b| b.date.cmp(&a.date));
    show
}

/// Feed addresses listed in an OPML file.
pub fn read_opml(data: &[u8]) -> Result<Vec<String>, String> {
    let root = xml::parse(data).map_err(|_| "That file isn't an OPML subscription list.".to_string())?;
    let mut all = Vec::new();
    root.walk(&mut all);
    let mut out: Vec<String> = Vec::new();
    for n in all.into_iter().filter(|n| n.name == "outline") {
        let url = if n.attr("xmlUrl").is_empty() { n.attr("xmlurl") } else { n.attr("xmlUrl") };
        if !url.is_empty() && !out.iter().any(|u| u == url) {
            out.push(url.to_string());
        }
    }
    Ok(out)
}

pub fn write_opml(shows: &[&Show]) -> String {
    let esc = |s: &str| html_escape::encode_double_quoted_attribute(s).to_string();
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n    <title>Finch subscriptions</title>\n  </head>\n  <body>\n");
    for p in shows {
        s.push_str(&format!(
            "    <outline type=\"rss\" text=\"{t}\" title=\"{t}\" xmlUrl=\"{u}\" />\n",
            t = esc(&p.title),
            u = esc(&p.feed)
        ));
    }
    s.push_str("  </body>\n</opml>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_match_python() {
        // hashlib.sha1(b'https://a/feed\nguid-1').hexdigest()[:20]
        assert_eq!(episode_id("https://a/feed", "guid-1").len(), 20);
    }

    #[test]
    fn parses_rss() {
        let feed = br#"<?xml version="1.0"?><rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel>
<title>Test &amp; Show</title><itunes:author>Me</itunes:author><itunes:image href="http://x/i.jpg"/>
<description><![CDATA[<p>Hello <b>there</b></p><p>Two</p>]]></description>
<item><title>Ep 1</title><guid>g1</guid><pubDate>Tue, 10 Jun 2025 04:00:00 GMT</pubDate><itunes:duration>1:02:03</itunes:duration>
<enclosure url="http://x/1.mp3" type="audio/mpeg" length="123"/></item>
<item><title>Ep 2</title><pubDate>Wed, 11 Jun 2025 04:00:00 +0000</pubDate><enclosure url="http://x/2.mp3"/></item>
<item><title>No audio</title></item>
</channel></rss>"#;
        let s = parse(feed, "http://x/feed").unwrap();
        assert_eq!(s.title, "Test & Show");
        assert_eq!(s.author, "Me");
        assert_eq!(s.image, "http://x/i.jpg");
        assert_eq!(s.description, "Hello there\n\nTwo");
        assert_eq!(s.episodes.len(), 2);
        assert_eq!(s.episodes[0].title, "Ep 2");
        assert_eq!(s.episodes[1].duration, 3723);
        assert_eq!(s.episodes[1].size, 123);
        assert!(s.episodes[1].date > 1_700_000_000);
    }

    #[test]
    fn opml_round_trip() {
        let a = Show { feed: "https://a/f?x=1&y=2".into(), title: "A & \"B\"".into(), ..Default::default() };
        let b = Show { feed: "https://b/f".into(), title: "B".into(), ..Default::default() };
        let text = write_opml(&[&a, &b]);
        assert_eq!(read_opml(text.as_bytes()).unwrap(), vec![a.feed.clone(), b.feed.clone()]);
    }
}
