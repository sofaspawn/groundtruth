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
    let basis = Basis {
        method: "Active".into(),
        state: format!("binary SHA-256 {digest}"),
        source: "Groundtruth self-check · tmux".into(),
        kind: "behavioral test".into(),
    };
    let evidence = vec![Evidence {
        path: Some("groundtruth verify --demo".into()),
        detail: String::from_utf8(r.stdout)?,
    }];
    Ok(Finding{
        basis,category:"Active".into(),title:"Groundtruth welcome flow · running binary".into(),
        claim:None,verdict:Verdict::Verified,evidence,
        explanation:"Observed all four checkpoints in disposable Git projects.".into(),
        limitation:"One terminal size and two manual projects. No correspondence to source or a historical turn implied.".into()
    })
}

pub fn binary(expected: &str) -> Result<Finding> {
    ensure!(
        expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()),
        "Expected SHA-256 hex"
    );
    let path = std::env::current_exe()?;
    let actual = format!("{:x}", Sha256::digest(std::fs::read(&path)?));
    let verdict = if expected.eq_ignore_ascii_case(&actual) {
        Verdict::Verified
    } else {
        Verdict::Contradicted
    };
    let basis = Basis {
        method: "Active".into(),
        kind: "direct observation".into(),
        source: "Executable on disk".into(),
        state: actual.clone(),
    };
    Ok(Finding {
        basis,
        category: "Active".into(),
        title: "Executable matches expected build digest".into(),
        claim: None,
        verdict,
        explanation: "Compared binary SHA-256 with the supplied digest.".into(),
        evidence: vec![Evidence {
            path: Some(path.display().to_string()),
            detail: format!("Expected {expected} · actual {actual}"),
        }],
        limitation: "Byte identity only. Establish the reference build independently.".into(),
    })
}
