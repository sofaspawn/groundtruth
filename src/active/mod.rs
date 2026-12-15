mod record;
pub use record::*;
mod probe;
pub use probe::Probe;
#[cfg(target_os = "linux")]
mod python;
#[cfg(target_os = "linux")]
mod sandbox;
#[cfg(target_os = "linux")]
mod source;
use crate::model::*;
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{sync::atomic::AtomicBool, time::Duration};

#[cfg(not(target_os = "linux"))]
pub fn welcome(_: &AtomicBool) -> Result<Finding> {
    anyhow::bail!("Active execution requires Linux namespaces")
}

#[cfg(target_os = "linux")]
pub fn welcome(cancel: &AtomicBool) -> Result<Finding> {
    let stage = tempfile::tempdir()?;
    let app = stage.path().join("app");
    std::fs::copy(std::env::current_exe()?, &app)?;
    let digest = format!("{:x}", Sha256::digest(std::fs::read(app)?));
    let r = sandbox::run(
        stage.path(),
        &["-c", include_str!("welcome.py")],
        cancel,
        Duration::from_secs(10),
    )?;
    ensure!(
        r.status == Some(0),
        "Welcome probe incomplete: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    Ok(Finding{basis:Basis{method:"Active".into(),state:format!("binary SHA-256 {digest}"),source:"Groundtruth self-check · tmux".into(),kind:"behavioral test".into()},category:"Active".into(),title:"Groundtruth welcome flow · running binary".into(),claim:None,verdict:Verdict::Verified,
 explanation:"Observed all four checkpoints in disposable Git projects.".into(),evidence:vec![Evidence{path:Some("groundtruth verify --demo".into()),detail:String::from_utf8(r.stdout)?}],
 limitation:"One terminal size and two manual projects. No correspondence to source or a historical turn implied.".into()})
}
