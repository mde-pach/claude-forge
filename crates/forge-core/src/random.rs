//! Values nobody can work out beforehand.

use std::fs::File;
use std::io::{self, Read as _};

/// `digits` random hex digits, from the system.
pub fn hex(digits: usize) -> io::Result<String> {
    let mut bytes = vec![0; digits.div_ceil(2)];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let mut text: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    text.truncate(digits);
    Ok(text)
}
