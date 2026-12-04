use std::time::Duration;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let url = &args[1];
    let live = args.get(2).map(|s| s == "live").unwrap_or(false);
    let mut p = finch_audio::Player::new();
    p.set_volume(0.0);
    p.load(url, if live { 0.0 } else { 120.0 }, live);
    let n: usize = std::env::var("TRY_N").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    for i in 0..n {
        std::thread::sleep(Duration::from_millis(500));
        if i == 6 && !live { p.set_speed(1.5); }
        if i == 10 && !live { p.seek(600.0); }
        let s = p.status();
        println!("{:?} pos={:.1} dur={:.0} buf={} np={:?} seek={}", s.state, s.position, s.duration, s.buffering, s.now_playing, s.seekable);
    }
}
