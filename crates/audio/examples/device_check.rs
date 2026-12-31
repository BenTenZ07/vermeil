//! Lists output devices and plays files on the default one, printing the
//! negotiated signal path: `cargo run --example device_check -- a.flac b.flac`
use std::time::{Duration, Instant};
use vermeil_audio::{output::system_backend, OutputConfig, Player};

fn main() {
    let b = system_backend();
    for d in b.devices().unwrap() {
        println!("{}{} [{}]", if d.is_default { "* " } else { "  " }, d.name, d.bus);
        match b.caps(Some(&d.id)) {
            Ok(c) => {
                println!("    mixer {} Hz / {} bit / {} ch, exclusive allowed: {}", c.mixer_rate, c.mixer_bits, c.mixer_channels, c.exclusive_allowed);
                for f in c.formats {
                    println!("    {} Hz: {:?} bit", f.rate, f.bits);
                }
            }
            Err(e) => println!("    {e}"),
        }
    }
    let files: Vec<std::path::PathBuf> = std::env::args().skip(1).map(Into::into).collect();
    for exclusive in [true, false] {
        for (i, f) in files.iter().enumerate() {
            let fs = files.clone();
            let p = Player::new(
                system_backend(),
                OutputConfig { exclusive, ..Default::default() },
                Box::new(move |id| fs.get(id as usize).cloned()),
                Box::new(|e| if let vermeil_audio::Event::Error { message, .. } = e { println!("ERROR {message}") }),
            );
            let t = Instant::now();
            p.play_with(|q| q.set_context("x".into(), vec![i as i64], Some(0)));
            while !p.state().playing && t.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let started = t.elapsed();
            let (t0, p0) = (Instant::now(), p.state().position);
            std::thread::sleep(Duration::from_millis(1500));
            p.pause();
            std::thread::sleep(Duration::from_millis(100));
            let paused = p.state().position;
            p.resume();
            std::thread::sleep(Duration::from_millis(300));
            p.seek(2.0);
            std::thread::sleep(Duration::from_millis(500));
            let s = p.state();
            println!("\n{} exclusive={exclusive}: started in {started:?}, clock {:.2}s vs position {:.2}s, after seek {:.2}s, underruns {}", f.file_name().unwrap().to_string_lossy(), t0.elapsed().as_secs_f64() - 0.9, paused - p0, s.position, s.underruns);
            if let Some(path) = s.path {
                println!("  {:?} {:?}\n  {:?}", path.verdict, path.reasons, path.output);
            }
        }
    }
    // One engine crossing formats, seeking to just before each join.
    let fs = files.clone();
    let p = Player::new(
        system_backend(),
        OutputConfig::default(),
        Box::new(move |id| fs.get(id as usize).cloned()),
        Box::new(|e| match e {
            vermeil_audio::Event::Error { message, .. } => println!("ERROR {message}"),
            vermeil_audio::Event::State(s) => println!(
                "  track {:?} at {:.2} {:?}",
                s.track_id,
                s.position,
                s.path.map(|p| (p.verdict, p.output.sample_rate, p.output.valid_bits, p.output.exclusive))
            ),
            _ => {}
        }),
    );
    println!("\nformat changes in one queue:");
    p.play_with(|q| q.set_context("x".into(), (0..files.len() as i64).collect(), Some(0)));
    for _ in &files {
        std::thread::sleep(Duration::from_millis(700));
        let d = p.state().duration;
        p.seek(d - 0.5);
        std::thread::sleep(Duration::from_millis(900));
    }
}
