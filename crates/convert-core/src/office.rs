//! LibreOffice, used when it is installed.
//!
//! It lays out Office files more faithfully than the built-in reader and is
//! the only way to open the older formats. It runs without a window, with a
//! profile of its own, so the user's settings and open documents are not
//! touched, with macros off and with every network request sent to a closed
//! port.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use convert_types::ErrorCode;
use tempfile::TempDir;

use crate::convert::CancelToken;
use crate::error::{Error, Result};

/// Long enough for a book, short enough not to hang on a broken file.
const TIME_LIMIT: Duration = Duration::from_secs(180);

/// Points at LibreOffice when it is not in a usual place.
const VARIABLE: &str = "LUMORA_CONVERT_SOFFICE";

pub struct Office {
    program: PathBuf,
    /// LibreOffice allows one process per profile, so conversions take turns.
    profile: Mutex<Option<TempDir>>,
}

impl Office {
    pub fn find() -> Option<Self> {
        let chosen = env::var_os(VARIABLE).map(PathBuf::from);
        let program = chosen
            .into_iter()
            .chain(usual_places())
            .find(|path| path.is_file())?;
        Some(Self {
            program,
            profile: Mutex::new(None),
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Remove the profile. The next conversion makes a new one.
    pub fn clean_up(&self) {
        *self.profile.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Convert `source` and return the content of the result. `filter` is a
    /// LibreOffice output filter that starts with the extension.
    pub fn convert(&self, source: &Path, filter: &str, cancel: &CancelToken) -> Result<Vec<u8>> {
        let mut profile = self.profile.lock().unwrap_or_else(PoisonError::into_inner);
        // The wait for the lock can be long.
        cancel.check()?;
        if profile.is_none() {
            *profile = Some(new_profile()?);
        }
        let Some(profile_folder) = profile.as_ref() else {
            return Err(ErrorCode::Internal.into());
        };

        let work = temp_dir()?;
        let extension = source.extension().unwrap_or_default().to_string_lossy();
        // A copy with a plain name: no odd characters on the command line, and
        // no lock file next to the original.
        let copy = work.path().join(format!("source.{extension}"));
        fs::copy(source, &copy).map_err(|e| Error::new(ErrorCode::ReadFailed, e))?;

        let mut command = Command::new(&self.program);
        command
            .arg(format!(
                "-env:UserInstallation={}",
                file_url(profile_folder.path())
            ))
            .args([
                "--headless",
                "--norestore",
                "--nolockcheck",
                "--nodefault",
                "--nologo",
                "--convert-to",
                filter,
                "--outdir",
            ])
            .arg(work.path().join("result"))
            .arg(&copy)
            .current_dir(work.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for name in ["http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY"] {
            command.env(name, "http://127.0.0.1:9");
        }
        platform::prepare(&mut command);
        let child = command
            .spawn()
            .map_err(|e| Error::new(ErrorCode::OfficeFailed, e))?;
        let finished = wait(child, cancel);
        if finished.is_err() {
            // A process that was stopped can leave a damaged profile.
            *profile = None;
        }
        finished?;

        let extension = filter.split(':').next().unwrap_or(filter);
        let result = work
            .path()
            .join("result")
            .join(format!("source.{extension}"));
        match fs::read(&result) {
            Ok(data) if !data.is_empty() => Ok(data),
            // LibreOffice reports success even when it could not open a file.
            _ => Err(ErrorCode::OfficeFailed.into()),
        }
    }
}

fn wait(mut child: Child, cancel: &CancelToken) -> Result<()> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(error) => return Err(Error::new(ErrorCode::OfficeFailed, error)),
        }
        let stopped = if cancel.is_cancelled() {
            Some(ErrorCode::Cancelled.into())
        } else if started.elapsed() > TIME_LIMIT {
            Some(Error::new(ErrorCode::OfficeFailed, "timed out"))
        } else {
            None
        };
        if let Some(error) = stopped {
            platform::stop(&mut child);
            let _ = child.wait();
            return Err(error);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// A private folder, readable only by the user, removed when dropped.
pub fn temp_dir() -> Result<TempDir> {
    tempfile::Builder::new()
        .prefix("lumora-convert-")
        .tempdir()
        .map_err(Error::write)
}

fn new_profile() -> Result<TempDir> {
    let folder = temp_dir()?;
    let user = folder.path().join("user");
    fs::create_dir_all(&user).map_err(Error::write)?;
    fs::write(user.join("registrymodifications.xcu"), SETTINGS).map_err(Error::write)?;
    Ok(folder)
}

/// Macros off, linked files not followed, no update check, and a proxy that
/// nothing listens on. `DisableActiveContent` is left out on purpose: it also
/// removes charts from the result, without a word.
const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings"><prop oor:name="ooInetProxyType" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings"><prop oor:name="ooInetHTTPProxyName" oor:op="fuse"><value>127.0.0.1</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings"><prop oor:name="ooInetHTTPProxyPort" oor:op="fuse"><value>9</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings"><prop oor:name="ooInetHTTPSProxyName" oor:op="fuse"><value>127.0.0.1</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings"><prop oor:name="ooInetHTTPSProxyPort" oor:op="fuse"><value>9</value></prop></item>
<item oor:path="/org.openoffice.Inet/Settings"><prop oor:name="ooInetNoProxy" oor:op="fuse"><value></value></prop></item>
<item oor:path="/org.openoffice.Office.Jobs/Jobs/org.openoffice.Office.Jobs:Job['UpdateCheck']/Arguments"><prop oor:name="AutoCheckEnabled" oor:op="fuse" oor:type="xs:boolean"><value>false</value></prop></item>
</oor:items>
"#;

fn usual_places() -> Vec<PathBuf> {
    let mut places = Vec::new();
    if cfg!(target_os = "macos") {
        let program = "LibreOffice.app/Contents/MacOS/soffice";
        places.push(Path::new("/Applications").join(program));
        if let Some(home) = env::var_os("HOME") {
            places.push(Path::new(&home).join("Applications").join(program));
        }
    } else if cfg!(windows) {
        for variable in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(folder) = env::var_os(variable) {
                places.push(Path::new(&folder).join("LibreOffice/program/soffice.exe"));
            }
        }
    }
    if !cfg!(windows) {
        let path = env::var_os("PATH").unwrap_or_default();
        for folder in env::split_paths(&path) {
            places.push(folder.join("soffice"));
            places.push(folder.join("libreoffice"));
        }
        // Apps started from the desktop can have a shorter PATH.
        places.push("/usr/bin/soffice".into());
        places.push("/usr/local/bin/soffice".into());
    }
    places
}

/// A `file:` address, with everything but plain characters encoded.
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte) {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// LibreOffice starts further processes, so stopping it means stopping the
/// whole group.
#[cfg(unix)]
mod platform {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    pub fn prepare(command: &mut Command) {
        command.process_group(0);
    }

    pub fn stop(child: &mut Child) {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stderr(Stdio::null())
            .status();
        let _ = child.kill();
    }
}

#[cfg(windows)]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    /// Keeps a console window from flashing up.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn prepare(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    pub fn stop(child: &mut Child) {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_paths_as_addresses() {
        assert_eq!(
            file_url(Path::new("/tmp/a b/é")),
            "file:///tmp/a%20b/%C3%A9"
        );
        assert_eq!(
            file_url(Path::new(r"C:\Users\Anh Tú")),
            "file:///C:/Users/Anh%20T%C3%BA"
        );
    }
}
