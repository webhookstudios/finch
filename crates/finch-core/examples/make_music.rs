//! Writes a few short tagged WAV songs (with a cover) for testing the music library:
//! make_music <out_dir> <cover.png>
use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};

fn wav(path: &std::path::Path, freq: f32, secs: f32) {
    let rate = 22050u32;
    let n = (rate as f32 * secs) as usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let v = ((i as f32 / rate as f32 * freq * std::f32::consts::TAU).sin() * 6000.0) as i16;
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut f = Vec::new();
    f.extend_from_slice(b"RIFF");
    f.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    f.extend_from_slice(b"WAVEfmt ");
    f.extend_from_slice(&16u32.to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&rate.to_le_bytes());
    f.extend_from_slice(&(rate * 2).to_le_bytes());
    f.extend_from_slice(&2u16.to_le_bytes());
    f.extend_from_slice(&16u16.to_le_bytes());
    f.extend_from_slice(b"data");
    f.extend_from_slice(&(data.len() as u32).to_le_bytes());
    f.extend_from_slice(&data);
    std::fs::write(path, f).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = std::path::Path::new(&a[1]);
    let cover = std::fs::read(&a[2]).unwrap();
    let albums = [("Quiet Harbor", "The Low Tides", 2021, 4), ("Field Notes", "Marta Ilves", 2024, 3), ("Night Bus", "The Low Tides", 2023, 3)];
    for (ai, (album, artist, year, n)) in albums.iter().enumerate() {
        let n: usize = *n;
        let dir = out.join(artist).join(album);
        std::fs::create_dir_all(&dir).unwrap();
        for t in 1..=n {
            let p = dir.join(format!("{t:02} Song {t}.wav"));
            wav(&p, 220.0 + 40.0 * (ai * 4 + t) as f32, 20.0 + t as f32 * 7.0);
            let mut file = lofty::read_from_path(&p).unwrap();
            let mut tag = Tag::new(TagType::Id3v2);
            tag.set_title(format!("{} {}", ["Morning", "Lantern", "Paper", "Drift"][t as usize % 4], ["Light", "Song", "Road", "Waltz"][(t as usize + ai) % 4]));
            tag.set_artist(artist.to_string());
            tag.set_album(album.to_string());
            tag.set_track(t as u32);
            tag.insert_text(ItemKey::Year, year.to_string());
            if ai != 1 {
                tag.push_picture(Picture::unchecked(cover.clone()).pic_type(PictureType::CoverFront).mime_type(MimeType::Png).build());
            }
            file.insert_tag(tag);
            file.save_to_path(&p, WriteOptions::default()).unwrap();
        }
    }
    println!("done");
}
