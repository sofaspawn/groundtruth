use super::*;
use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};
use std::{fs::File, io::Read, os::unix::fs::MetadataExt};
pub fn read(dir: &File, name: &str, state: &FileState) -> Result<Vec<u8>> {
    let file = File::from(openat2(
        dir,
        name,
        OFlags::RDONLY | OFlags::NONBLOCK,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
    )?);
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.nlink() == 1, "Unsupported file");
    let mut bytes = vec![];
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;

    ensure!(bytes.len() <= 1024 * 1024, "Source exceeds staging budget");
    let mut hash = Sha256::new();
    hash.update(b"file");
    hash.update([u8::from(meta.mode() & 0o111 != 0)]);
    hash.update(&bytes);
    ensure!(
        format!("{:x}", hash.finalize()) == state.digest,
        "Source changed during staging"
    );
    Ok(bytes)
}
