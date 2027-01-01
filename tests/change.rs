//! What a run reports about a file that was there before the run: the pixels that the save changed.

mod common;

use common::scratch;
use pixel_engine::script::{RunOptions, run};
use pixel_engine::show::saved_sprites;

/// Runs a script in a folder and gives the line of each saved sprite, and if it has a change picture.
fn lines(folder: &std::path::Path, script: &str) -> Vec<(String, bool)> {
    let result = run(
        script,
        &RunOptions {
            base_dir: Some(folder.to_path_buf()),
            ..RunOptions::default()
        },
    );
    assert_eq!(result.error, None, "{script}");
    let prefix = format!("{}/", folder.display());
    saved_sprites(&result.saved, true)
        .into_iter()
        .map(|shown| (shown.caption.replace(&prefix, ""), shown.change.is_some()))
        .collect()
}

const MAKE: &str = "const s = command.NewFile({width: 8, height: 8});
const red = app.pixelColor.rgba(255, 0, 0, 255);
for (let i = 0; i < 8; i++) app.activeImage.putPixel(i, i, red);
";

#[test]
fn a_save_reports_the_change_from_the_file_before_the_run() {
    let f = scratch("change");
    // A new file has no change to report.
    assert_eq!(
        lines(&f, &format!("{MAKE}s.saveAs('a.png');")),
        [(
            "Saved a.png: 8x8 pixels, 1 layer, 1 frame. The picture shows it at scale 32.".to_string(),
            false
        )]
    );
    // The same picture again.
    assert_eq!(
        lines(&f, &format!("{MAKE}s.saveAs('a.png');"))[0],
        (
            "Saved a.png: 8x8 pixels, 1 layer, 1 frame. No pixel differs from the file before the run. The picture shows it at scale 32."
                .to_string(),
            false
        )
    );
    // Two saves of one file in one run: the change is from the file before the run, not from the first save.
    let twice = "const s = app.open('a.png');
const blue = app.pixelColor.rgba(0, 0, 255, 255);
app.activeImage.putPixel(6, 1, blue); s.save();
app.activeImage.putPixel(7, 2, blue); app.activeImage.putPixel(0, 0, app.pixelColor.rgba(0, 0, 0, 0)); s.save();";
    assert_eq!(
        lines(&f, twice),
        [("Saved a.png: 8x8 pixels, 1 layer, 1 frame. 3 pixels of 64 differ from the file before the run, from (0, 0) to (7, 2). The picture shows it at scale 32.".to_string(), true)]
    );
    // A change of the hidden colour of a fully transparent pixel is no change of the picture.
    let hidden = "const s = app.open('a.png'); app.activeImage.putPixel(0, 7, app.pixelColor.rgba(9, 9, 9, 0)); s.save();";
    assert!(lines(&f, hidden)[0].0.contains("No pixel differs from the file before the run."));
    // A copy to a new path is a new file. A copy to a path that has a file is compared with that file.
    let copies = "const s = app.open('a.png'); app.activeImage.putPixel(4, 0, app.pixelColor.rgba(0, 255, 0, 255));
s.saveAs('b.png', true); s.saveAs('a.png', true);";
    assert_eq!(
        lines(&f, copies),
        [("Saved b.png and a.png: 8x8 pixels, 1 layer, 1 frame. 1 pixel of 64 differs from the file before the run, from (4, 0) to (4, 0). The picture shows it at scale 32.".to_string(), true)]
    );
    // Another size: the sizes are named, and there is no picture of a change.
    let larger = "const s = app.open('a.png'); s.width = 10; s.save();";
    assert_eq!(
        lines(&f, larger),
        [(
            "Saved a.png: 10x8 pixels, 1 layer, 1 frame. Before the run the file was 8x8 pixels. The picture shows it at scale 32."
                .to_string(),
            false
        )]
    );
    // A layered file is compared as a flat picture.
    let layered = format!("{MAKE}command.NewLayer({{name: 'top'}}); s.saveAs('c.ase');");
    lines(&f, &layered);
    let on_top = "const s = app.open('c.ase'); s.layer(1).cel(0).image.putPixel(0, 0, app.pixelColor.rgba(0, 0, 255, 255)); s.save();";
    assert_eq!(
        lines(&f, on_top),
        [("Saved c.ase: 8x8 pixels, 2 layers, 1 frame. 1 pixel of 64 differs from the file before the run, from (0, 0) to (0, 0). The picture shows it at scale 32.".to_string(), true)]
    );
    // A file with more than one frame has no report of a change.
    let frames = format!("{MAKE}command.NewFrame(); s.saveAs('d.ase');");
    lines(&f, &frames);
    let again = lines(&f, "const s = app.open('d.ase'); app.activeImage.putPixel(1, 0, 255); s.save();");
    assert!(!again[0].0.contains("the file before the run") && !again[0].1, "{again:?}");
    // A file that is not a sprite file was there: no report, and the save works.
    std::fs::write(f.join("e.png"), "not a picture").unwrap();
    assert_eq!(
        lines(&f, &format!("{MAKE}s.saveAs('e.png');"))[0].0,
        "Saved e.png: 8x8 pixels, 1 layer, 1 frame. The picture shows it at scale 32."
    );
}
