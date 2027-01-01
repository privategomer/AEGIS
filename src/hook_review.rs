//! Check one reviewed user PreToolUse hook against a fresh native hooks/list reply.
//! The caller owns the protected reference, stable files, permitted task selection
//! and trusted transport. This snapshot grants no trust and never runs the guard.

use crate::config::decode_json;
use anyhow::{ensure, Context, Result};
use serde_json::json;
use std::{collections::HashSet, ffi::CString, fs, io::Read, path::Path};

#[cfg(test)]
mod tests;

/// Values retained from owner review, independent of the files being checked.
pub struct ReviewedHook<'a> {
    pub source: &'a Path,
    pub definition: &'a [u8],
    pub executable: &'a Path,
    pub code: &'a [u8],
    pub matcher: &'a str,
    pub native_hash: &'a str,
}

impl ReviewedHook<'_> {
    /// Require exactly one clean observation for each requested canonical directory.
    /// Unknown native fields require review before accepting a new protocol shape.
    pub fn verify(&self, request_id: u64, cwds: &[&Path], response: &[u8]) -> Result<()> {
        let source = canonical(self.source)?;
        let command = canonical(self.executable)?;
        ensure!(
            command.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)),
            "Use a direct executable path with only ASCII letters, digits, slash, dot, underscore or hyphen"
        );
        ensure!(
            !self.matcher.trim().is_empty(),
            "Specify a reviewed matcher"
        );
        ensure!(
            self.native_hash
                .strip_prefix("sha256:")
                .is_some_and(|hash| hash.len() == 64
                    && hash
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())),
            "Expected currentHash in sha256: format with 64 lowercase hex digits"
        );
        ensure!(
            decode_json(self.definition)?
                == json!({"hooks":{"PreToolUse":[{
                    "matcher": self.matcher, "hooks":[{"type":"command","command":command}]
                }]}}),
            "Review the definition for one direct PreToolUse command with the specified matcher"
        );

        let mut pending = HashSet::new();
        ensure!(!cwds.is_empty(), "Specify at least one task directory");
        for cwd in cwds {
            ensure!(
                cwd.is_dir() && pending.insert(canonical(cwd)?),
                "Expected distinct task directories, received {cwd:?}"
            );
        }
        let mut reply = decode_json(response)?;
        let data = reply
            .pointer_mut("/result/data")
            .context("Missing hooks/list data")?
            .take();
        ensure!(
            reply == json!({"id":request_id,"result":{"data":null}}),
            "Expected only a successful hooks/list result for request {request_id}"
        );
        let hook = json!({
            "key":format!("{source}:pre_tool_use:0:0"), "eventName":"preToolUse",
            "handlerType":"command","command":command,"async":false,"matcher":self.matcher,
            "timeoutSec":600,"statusMessage":null,"additionalContextLimit":null,
            "sourcePath":source,"source":"user","pluginId":null,"environmentId":null,
            "displayOrder":0,"enabled":true,"isManaged":false,
            "currentHash":self.native_hash,"trustStatus":"trusted"
        });
        for row in data.as_array().context("Expected hooks/list data array")? {
            let cwd = row["cwd"]
                .as_str()
                .context("Missing hooks/list cwd string")?;
            ensure!(
                pending.remove(cwd),
                "Unexpected or repeated hooks/list cwd {cwd:?}"
            );
            ensure!(
                row == &json!({"cwd":cwd,"hooks":[hook],"warnings":[],"errors":[]}),
                "Check hooks/list for {cwd:?}: expected one enabled, trusted reviewed hook and no diagnostics"
            );
        }
        ensure!(
            pending.is_empty(),
            "Missing hooks/list results for {pending:?}"
        );

        compare_file(self.source, self.definition, false)
            .context("Check reviewed hook definition")?;
        // Native trust covers the command string even if its target bytes changed.
        compare_file(self.executable, self.code, true).context("Check reviewed hook executable")
    }
}

fn canonical(path: &Path) -> Result<&str> {
    ensure!(
        path.is_absolute() && path.canonicalize()?.as_os_str() == path.as_os_str(),
        "Use a canonical absolute path, received {path:?}"
    );
    path.to_str().context("Use UTF-8 paths for hooks/list")
}

fn compare_file(path: &Path, expected: &[u8], executable: bool) -> Result<()> {
    let metadata = path.symlink_metadata()?;
    ensure!(
        metadata.is_file() && !expected.is_empty() && metadata.len() == expected.len() as u64,
        "Expected a regular file of the reviewed nonzero length at {path:?}"
    );
    if executable {
        // An execute bit for another class can hide a denied launch for this user.
        // The canonical path and protected files must stay stable for the check.
        let name = CString::new(path.as_os_str().as_encoded_bytes())?;
        // The terminated name remains live until faccessat returns.
        if unsafe { libc::faccessat(libc::AT_FDCWD, name.as_ptr(), libc::X_OK, libc::AT_EACCESS) }
            != 0
        {
            return Err(std::io::Error::last_os_error())
                .with_context(|| format!("Cannot execute {path:?} as the current user"));
        }
    }
    let mut file = fs::File::open(path)?;
    let mut buffer = [0; 8192];
    for chunk in expected.chunks(buffer.len()) {
        let actual = &mut buffer[..chunk.len()];
        file.read_exact(actual)?;
        ensure!(
            actual == chunk,
            "Contents changed at {path:?}, review again"
        );
    }
    ensure!(
        file.read(&mut buffer)? == 0,
        "File grew at {path:?}, review again"
    );
    Ok(())
}
