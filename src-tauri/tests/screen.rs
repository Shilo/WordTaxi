//! Reads messages in pictures of a chat drawn by GTK, the toolkit of Gajim. Needs the English and
//! Japanese text recognition of Windows. Run with `cargo test --test screen -- --ignored`.

use std::{fs::File, io::BufReader, time::Instant};
use wordtaxi::screen::{Picture, enlarge, read};

fn picture(name: &str) -> Picture {
    let path = format!("{}/../test/gtk/{name}.png", env!("CARGO_MANIFEST_DIR"));
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).unwrap()));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    let each = info.color_type.samples();
    Picture {
        width: info.width as usize,
        height: info.height as usize,
        pixels: bytes
            .chunks_exact(each)
            .map(|c| c[each.min(2) - 1])
            .collect(),
    }
}

#[test]
#[ignore = "needs English and Japanese text recognition"]
fn reads_the_message_under_the_pointer() {
    for name in ["light", "dark"] {
        let picture = enlarge(&picture(name), 2);
        let at = |x: f32, y: f32| {
            let start = Instant::now();
            let found = read(&picture, x * 2.0, y * 2.0).map(|(text, _)| text);
            println!(
                "{name} {x},{y}: {found:?} in {} ms",
                start.elapsed().as_millis()
            );
            found
        };
        let first = "jajaja no mames wey, esa pelea estuvo brutal";
        assert_eq!(at(120.0, 68.0).as_deref(), Some(first));
        // Wrapped lines are one message. English recognition doesn't know every Spanish letter, and
        // a large I looks like a small l.
        let long = at(200.0, 110.0).unwrap().replace('I', "l");
        assert!(long.contains("repetimos") && long.ends_with("con hambre toda la noche"));
        let japanese = at(120.0, 155.0).unwrap();
        assert!(
            japanese.contains("それは") && japanese.contains("明日"),
            "{japanese}"
        );
        assert!(!japanese.contains(":"), "no name or time: {japanese}");
        assert_eq!(
            at(80.0, 199.0).map(|t| t.to_lowercase()).as_deref(),
            Some("una linea\notra linea")
        );
        assert_eq!(at(500.0, 300.0), None);
    }
}
