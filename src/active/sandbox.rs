//! Linux only. No fallback to host execution when namespaces are unavailable.
use anyhow::{Result, bail, ensure};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
pub struct Output {
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

fn drain(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![];
    pipe.by_ref().take(65537).read_to_end(&mut buf)?;
    std::io::copy(&mut pipe, &mut std::io::sink())?;
    Ok(buf)
}

pub fn run(stage: &Path, args: &[&str], cancel: &AtomicBool, timeout: Duration) -> Result<Output> {
    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    use std::os::unix::fs::MetadataExt;
    let meta = stage.metadata()?;
    let account = tempfile::NamedTempFile::new()?;
    std::fs::write(
        account.path(),
        format!(
            "probe:x:{}:{}:Probe:/tmp/home:/bin/sh\n",
            meta.uid(),
            meta.gid()
        ),
    )?;
    let mut child = Command::new("/usr/bin/prlimit")
        .env_clear()
        .current_dir("/")
        .args([
            "--cpu=5",
            "--as=536870912",
            "--nofile=128",
            "--fsize=4194304",
            "--core=0",
            "--",
            "/usr/bin/bwrap",
            "--unshare-all",
            "--unshare-user",
            "--disable-userns",
            "--die-with-parent",
            "--new-session",
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/usr/bin",
            "/usr/bin",
            "--ro-bind",
            "/usr/lib",
            "/usr/lib",
            "--ro-bind",
            "/usr/share",
            "/usr/share",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib",
            "/lib64",
            "--symlink",
            "usr/bin",
            "/bin",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--size",
            "67108864",
            "--tmpfs",
            "/tmp",
            "--ro-bind",
        ])
        .arg(account.path())
        .args(["/etc/passwd", "--ro-bind"])
        .arg(stage)
        .args([
            "/work",
            "--remount-ro",
            "/",
            "--remount-ro",
            "/dev",
            "--chdir",
            "/work",
            "--setenv",
            "PATH",
            "/usr/bin",
            "--setenv",
            "HOME",
            "/tmp/home",
            "--setenv",
            "LANG",
            "C.UTF-8",
            "--setenv",
            "XDG_STATE_HOME",
            "/tmp/state",
            "--",
            "/usr/bin/prlimit",
            "--nproc=48",
            "--",
            "/usr/bin/python3",
            "-I",
            "-B",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let stdout = thread::spawn(move || drain(out));
    let stderr = thread::spawn(move || drain(err));
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let stdout = stdout.join().unwrap()?;
            let stderr = stderr.join().unwrap()?;
            ensure!(
                stdout.len() <= 65536 && stderr.len() <= 65536,
                "Output exceeds 64 KiB"
            );
            return Ok(Output {
                status: status.code(),
                stdout,
                stderr,
            });
        }
        let stopped = cancel.load(Ordering::Relaxed);
        if stopped || start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!(if stopped { "Cancelled" } else { "Timed out" })
        }
        thread::sleep(Duration::from_millis(20))
    }
}

#[test]
#[ignore = "requires Linux user namespaces and bubblewrap"]
fn boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let run = |s: &str, ms| {
        run(
            dir.path(),
            &["-c", s],
            &AtomicBool::new(false),
            Duration::from_millis(ms),
        )
    };
    let r = run(
        r#"
import os, socket, subprocess
subprocess.run(['true'], check=True)
assert not os.path.exists('/home')
assert not os.access('/work',os.W_OK)
assert not os.access('/',os.W_OK)
assert not os.path.exists('/run')
assert not os.getenv('USER')
assert all(name == 'lo' for _, name in socket.if_nameindex())
print('isolated')
"#,
        2000,
    )
    .unwrap();
    assert_eq!(
        r.status,
        Some(0),
        "{:?}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert_eq!(r.stdout, b"isolated\n");
    assert!(run("while True: pass", 100).is_err());
    let cancel = AtomicBool::new(false);
    thread::scope(|s| {
        s.spawn(|| {
            thread::sleep(Duration::from_millis(100));
            cancel.store(true, Ordering::Relaxed)
        });
        let result = super::sandbox::run(
            dir.path(),
            &["-c", "while True: pass"],
            &cancel,
            Duration::from_secs(2),
        );
        assert_eq!(result.err().unwrap().to_string(), "Cancelled");
    });
    assert!(run("print('x'*70000)", 2000).is_err());
}
