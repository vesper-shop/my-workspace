use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
#[cfg(unix)]
use std::{process::Stdio, time::Duration};
use tokio::process::Command;
use tokio::sync::OnceCell;

static SEARCH_PATH: OnceCell<OsString> = OnceCell::const_new();

pub fn command(binary: impl AsRef<OsStr>) -> Command {
    #[expect(clippy::disallowed_methods, reason = "the one place that spawns")]
    let mut command = Command::new(binary);
    // The packaged Windows app owns no console, so a console program would open its own window.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command.kill_on_drop(true);
    command
}

pub async fn locate(
    name: &str,
    preferred: impl IntoIterator<Item = PathBuf>,
) -> Result<Option<PathBuf>, String> {
    let found = preferred
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| find(&std::env::var_os("PATH")?, name));
    match found {
        Some(path) => Ok(Some(path)),
        None => Ok(find(search_path().await?, name)),
    }
}

// Finder launches inherit only the system directories, not the PATH a terminal has.
pub async fn search_path() -> Result<&'static OsStr, String> {
    SEARCH_PATH
        .get_or_try_init(read_search_path)
        .await
        .map(OsString::as_os_str)
}

#[cfg(unix)]
async fn read_search_path() -> Result<OsString, String> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let output = tokio::time::timeout(
        Duration::from_secs(5),
        command(shell)
            .args(["-lc", "printf '\\n%s\\n' \"$PATH\""])
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| "The login shell timed out.")?
    .map_err(|error| format!("Could not open the login shell: {error}"))?;
    let output = String::from_utf8(output.stdout)
        .map_err(|_| "The login shell returned an invalid PATH.")?;
    output
        .lines()
        .last()
        .filter(|path| !path.is_empty())
        .map(OsString::from)
        .ok_or_else(|| "The login shell did not provide PATH.".to_owned())
}

#[cfg(not(unix))]
async fn read_search_path() -> Result<OsString, String> {
    std::env::var_os("PATH").ok_or_else(|| "PATH is not set.".to_owned())
}

fn find(paths: &OsStr, name: &str) -> Option<PathBuf> {
    // npm installs `.cmd` launchers on Windows.
    let names = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_owned()]
    };
    std::env::split_paths(paths)
        .flat_map(|directory| names.iter().map(move |name| directory.join(name)))
        .find(|path| path.is_file())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lookup_order() {
        let directory = tempfile::tempdir().unwrap();
        let preferred = directory.path().join("sh");
        let shell = locate("sh", [preferred.clone()]).await.unwrap().unwrap();
        assert_ne!(shell, preferred);
        std::fs::write(&preferred, "").unwrap();
        assert_eq!(
            locate("sh", [preferred.clone()]).await.unwrap(),
            Some(preferred)
        );
        assert_eq!(locate("vesper-missing", None).await.unwrap(), None);
    }

    #[tokio::test]
    async fn dropped_child_exit() {
        let child = command("/bin/sleep").arg("30").spawn().unwrap();
        let id = child.id().unwrap().to_string();
        drop(child);
        for _ in 0..50 {
            let state = command("/bin/ps")
                .args(["-o", "stat=", "-p", &id])
                .output()
                .await
                .unwrap();
            let state = String::from_utf8(state.stdout).unwrap();
            if state.trim().is_empty() || state.starts_with('Z') {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the child outlived its handle");
    }
}
