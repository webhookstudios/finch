// Compares this parser against the original app's stored library: same episode ids and titles.
fn main() {
    let lib = finch_core::Library::load(&finch_core::Paths::get().data);
    for show in &lib.podcasts {
        let data = finch_core::net::fetch(&show.feed).unwrap();
        let fresh = finch_core::feeds::parse(&data, &show.feed).unwrap();
        let old: std::collections::HashSet<_> = show.episodes.iter().map(|e| e.id.clone()).collect();
        let same = fresh.episodes.iter().filter(|e| old.contains(&e.id)).count();
        let by: std::collections::HashMap<_, _> = show.episodes.iter().map(|e| (e.id.clone(), e)).collect();
        let mut d = 0;
        for a in &fresh.episodes { if let Some(b) = by.get(&a.id) { if a.date == b.date && a.duration == b.duration && a.title == b.title && a.notes == b.notes { d += 1 } else if d < 3 { println!("  diff {:?}/{:?} {}/{} {}/{} notes_eq={}", a.title, b.title, a.date, b.date, a.duration, b.duration, a.notes == b.notes); if a.notes != b.notes { let i = a.notes.chars().zip(b.notes.chars()).position(|(x,y)| x!=y).unwrap_or(0); println!("   R {:?}\n   P {:?}", a.notes.chars().skip(i.saturating_sub(20)).take(60).collect::<String>(), b.notes.chars().skip(i.saturating_sub(20)).take(60).collect::<String>()); } } } }
        println!("{}: fresh {} stored {} same-ids {} same-fields(top-aligned) {}", show.title, fresh.episodes.len(), show.episodes.len(), same, d);
    }
    println!("top chart: {:?}", finch_core::directory::top_podcasts("us").map(|v| v.len()));
    println!("search: {:?}", finch_core::directory::search_podcasts("history", "US").map(|v| v.into_iter().take(2).map(|s| s.title).collect::<Vec<_>>()));
    println!("stations: {:?}", finch_core::directory::stations(&finch_core::directory::StationQuery { tag: "jazz".into(), ..Default::default() }).map(|v| v.len()));
}
