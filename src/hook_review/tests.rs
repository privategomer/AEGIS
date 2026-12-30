use super::*;
use serde_json::Value;
use std::{
    os::unix::fs::{symlink, DirBuilderExt, PermissionsExt},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn fixture(check: impl FnOnce(ReviewedHook, [&Path; 2], Value)) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = PathBuf::from(std::env::var_os("TMPDIR").expect("private test TMPDIR"));
    let root = tmp.join(format!(
        "aegis-hook-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let _cleanup = Directory(root.clone());
    let source = root.join("hooks.json");
    let executable = root.join("guard");
    let definition = format!(
        r#"{{"hooks":{{"PreToolUse":[{{"matcher":"Bash","hooks":[{{"type":"command","command":"{}"}}]}}]}}}}"#,
        executable.display()
    );
    let review = ReviewedHook {
        source: &source,
        executable: &executable,
        definition: definition.as_bytes(),
        code: &[7; 8193],
        matcher: "Bash",
        native_hash: "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    };
    fs::write(&source, review.definition).unwrap();
    fs::write(&executable, review.code).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let tasks = ["one", "two"].map(|name| root.join(name));
    let data = tasks.each_ref().map(|cwd| {
        fs::create_dir(cwd).unwrap();
        json!({"cwd":cwd,"hooks":[{
            "eventName":"preToolUse","key":format!("{}:pre_tool_use:0:0",source.display()),
            "source":"user","sourcePath":source,"pluginId":null,"environmentId":null,
            "isManaged":false,"displayOrder":0,"enabled":true,"handlerType":"command",
            "command":executable,"matcher":"Bash","async":false,"timeoutSec":600,
            "additionalContextLimit":null,"statusMessage":null,
            "trustStatus":"trusted","currentHash":review.native_hash
        }],"warnings":[],"errors":[]})
    });
    let cwds = tasks.each_ref().map(PathBuf::as_path);
    let reply = json!({"id":2,"result":{"data":data}});
    review
        .verify(2, &cwds, reply.to_string().as_bytes())
        .unwrap();
    check(review, cwds, reply);
}

#[test]
fn one_review_covers_separate_requests_and_reordered_results() {
    fixture(|review, [one, two], reply| {
        review
            .verify(2, &[two, one], reply.to_string().as_bytes())
            .unwrap();
        for (id, cwd) in [one, two].into_iter().enumerate() {
            let single = json!({"id":id,"result":{"data":[reply["result"]["data"][id]]}});
            review
                .verify(id as u64, &[cwd], single.to_string().as_bytes())
                .unwrap();
        }
    });
}

#[test]
fn unchanged_native_trust_cannot_mask_changed_bytes_or_file_type() {
    fixture(|review, cwds, reply| {
        let verify = || review.verify(2, &cwds, reply.to_string().as_bytes());
        let mut replacement = review.code.to_vec();
        *replacement.last_mut().unwrap() ^= 1;
        fs::write(review.executable, replacement).unwrap();
        assert!(verify().is_err());
        fs::write(review.executable, review.code).unwrap();
        verify().unwrap();
        let changed = std::str::from_utf8(review.definition)
            .unwrap()
            .replace("Bash", "Edit");
        fs::write(review.source, changed).unwrap();
        assert!(verify().is_err());
        fs::write(review.source, review.definition).unwrap();
        verify().unwrap();
        // Only the owner permissions apply to an unprivileged owner.
        if unsafe { libc::geteuid() } != 0 {
            fs::set_permissions(review.executable, fs::Permissions::from_mode(0o601)).unwrap();
            assert!(verify().is_err());
        }
        fs::set_permissions(review.executable, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(verify().is_err());
        fs::set_permissions(review.executable, fs::Permissions::from_mode(0o700)).unwrap();
        let target = review.executable.with_extension("copy");
        fs::rename(review.executable, &target).unwrap();
        assert!(verify().is_err());
        symlink(target, review.executable).unwrap();
        assert!(verify().is_err());
    });
}

#[test]
fn rejects_untrusted_ambiguous_or_changed_observations_on_either_task() {
    fixture(|review, cwds, reply| {
        let rejects = |value: &Value| {
            assert!(review
                .verify(2, &cwds, value.to_string().as_bytes())
                .is_err())
        };
        for i in 0..2 {
            for (field, value) in [
                ("trustStatus", json!("modified")),
                ("trustStatus", json!("untrusted")),
                ("enabled", json!(false)),
                ("async", json!(true)),
                ("matcher", json!("Edit")),
                (
                    "currentHash",
                    json!(review.native_hash.replace("0123", "abcd")),
                ),
                ("eventName", json!("postToolUse")),
                ("handlerType", json!("prompt")),
                ("sourcePath", json!("/other/hooks.json")),
                ("source", json!("project")),
                ("command", json!("/other/guard")),
                ("timeoutSec", json!(0)),
                ("key", json!("other")),
                ("isManaged", json!(true)),
                ("unknown", json!(true)),
            ] {
                let mut changed = reply.clone();
                changed["result"]["data"][i]["hooks"][0][field] = value;
                rejects(&changed);
            }
            let mut changed = reply.clone();
            changed["result"]["data"][i]["hooks"][0]
                .as_object_mut()
                .unwrap()
                .remove("trustStatus");
            rejects(&changed);
            let hook = &reply["result"]["data"][i]["hooks"][0];
            for (field, value) in [
                ("warnings", json!(["warning"])),
                ("errors", json!(["error"])),
                ("hooks", json!([])),
                ("hooks", json!([hook, hook])),
                ("cwd", json!(cwds[1 - i])),
                ("cwd", json!("/other")),
            ] {
                let mut changed = reply.clone();
                changed["result"]["data"][i][field] = value;
                rejects(&changed);
            }
        }
        let duplicate = reply.to_string().replace(r#""id":2"#, r#""id":1,"id":2"#);
        assert!(review.verify(2, &cwds, duplicate.as_bytes()).is_err());
        let bytes = reply.to_string();
        assert!(review.verify(3, &cwds, bytes.as_bytes()).is_err());
        assert!(review.verify(2, &cwds[..1], bytes.as_bytes()).is_err());
        let mut missing = reply.clone();
        missing["result"]["data"].as_array_mut().unwrap().pop();
        rejects(&missing);
        assert!(review
            .verify(2, &[cwds[0], cwds[0]], missing.to_string().as_bytes())
            .is_err());
        missing["result"]["data"] = json!([]);
        assert!(review
            .verify(2, &[], missing.to_string().as_bytes())
            .is_err());
    });
}

#[test]
fn matching_files_and_metadata_must_still_describe_one_direct_reviewed_command() {
    fixture(|review, cwds, reply| {
        let original = std::str::from_utf8(review.definition).unwrap();
        for (name, matcher, hash, definition_matcher, valid) in [
            ("guard", "Edit", review.native_hash, "Edit", true),
            ("guard", "Edit", review.native_hash, "Bash", false),
            ("guard", "", review.native_hash, "", false),
            ("guard", "Bash", "sha256:1234", "Bash", false),
            ("guard --arg", "Bash", review.native_hash, "Bash", false),
            ("guard;other", "Bash", review.native_hash, "Bash", false),
        ] {
            let executable = review.executable.with_file_name(name);
            if executable != review.executable {
                fs::copy(review.executable, &executable).unwrap();
            }
            let definition = original
                .replace("Bash", definition_matcher)
                .replace("/guard\"", &format!("/{name}\""));
            fs::write(review.source, &definition).unwrap();
            let mut result = reply.clone();
            for row in result["result"]["data"].as_array_mut().unwrap() {
                let hook = &mut row["hooks"][0];
                hook["command"] = json!(executable);
                hook["matcher"] = json!(matcher);
                hook["currentHash"] = json!(hash);
            }
            let candidate = ReviewedHook {
                executable: &executable,
                definition: definition.as_bytes(),
                matcher,
                native_hash: hash,
                ..review
            };
            assert_eq!(
                candidate
                    .verify(2, &cwds, result.to_string().as_bytes())
                    .is_ok(),
                valid,
                "{name} {matcher} {hash} {definition_matcher}"
            );
        }
    });
}
