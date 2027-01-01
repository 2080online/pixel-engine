//! The PNG reader. A read gives a picture or an error. A picture that the reader gives writes and reads
//! again with the same pixels.
//!
//! Each chunk has a CRC, and a mutated chunk fails it. So the target reads each input twice: as it is, and
//! with the CRC of each chunk made right, so that the mutations reach the code after the CRC check.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pixel_engine::png_io::{read_png, read_png_alpha, write_png, write_png_rgb};

fn fix_crcs(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let mut pos = 8;
    while pos + 12 <= out.len() {
        let length = u32::from_be_bytes([out[pos], out[pos + 1], out[pos + 2], out[pos + 3]]) as usize;
        let Some(end) = (pos + 8).checked_add(length).filter(|&end| end + 4 <= out.len()) else {
            break;
        };
        let mut crc = flate2::Crc::new();
        crc.update(&out[pos + 4..end]);
        out[end..end + 4].copy_from_slice(&crc.sum().to_be_bytes());
        pos = end + 4;
    }
    out
}

fn read(data: &[u8]) {
    let Ok((image, _)) = read_png_alpha(data) else { return };
    let bytes = write_png(&image).expect("a picture that the reader gave must write");
    let again = read_png(&bytes).expect("a file that the writer made must read");
    assert_eq!(again, image);
    let _ = write_png_rgb(&image);
}

fuzz_target!(|data: &[u8]| {
    read(data);
    let fixed = fix_crcs(data);
    if fixed != data {
        read(&fixed);
    }
});
