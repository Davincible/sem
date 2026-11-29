use std::{fs, path::Path, process::Command};

use serde_json::json;

fn write(root: &Path, file: &str, source: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn component_and_script_imports_reach_svelte_tests() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(root, "package.json", "{}");
    write(
        root,
        "tsconfig.json",
        r#"{"extends":"./.svelte-kit/tsconfig.json"}"#,
    );
    write(
        root,
        ".svelte-kit/tsconfig.json",
        r#"{"compilerOptions":{"paths":{"$lib/*":["../src/lib/*"]}}}"#,
    );
    write(
        root,
        "src/lib/Pane.svelte",
        r#"
<script context="module" lang="ts">
    import { before } from '$lib/before';
    export const start: number = before;
</script>
<script>
    import Child from './Child.svelte';
    import '$lib/motion.css';
</script>
<!-- <script>import './unused';</script> -->
<Child />
"#,
    );
    write(
        root,
        "src/lib/Child.svelte",
        r#"
<script module lang="ts">
    import { count } from '$lib/counter.svelte';
    export const value: number = count;
</script>
<p>{value}</p>
"#,
    );
    write(root, "src/lib/before.ts", "export const before = 1;");
    write(
        root,
        "src/lib/counter.svelte.ts",
        "import { enabled } from './flags.svelte.js'; export const count = $derived(enabled ? 1 : 0);",
    );
    write(
        root,
        "src/lib/flags.svelte.js",
        "export const enabled = $state(true);",
    );
    write(root, "src/lib/motion.css", ":root { --duration: 0s; }");
    write(root, "src/independent.test.ts", "export {};");
    write(root, "src/lib/unused.ts", "export const unused = 1;");
    write(
        root,
        "src/pane.test.ts",
        "import Pane from '$lib/Pane.svelte';",
    );
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);

    for (file, expected) in [
        ("src/lib/Pane.svelte", json!(["src/pane.test.ts"])),
        ("src/lib/Child.svelte", json!(["src/pane.test.ts"])),
        ("src/lib/before.ts", json!(["src/pane.test.ts"])),
        ("src/lib/counter.svelte.ts", json!(["src/pane.test.ts"])),
        ("src/lib/flags.svelte.js", json!(["src/pane.test.ts"])),
        ("src/lib/motion.css", json!(["src/pane.test.ts"])),
        ("src/lib/unused.ts", json!([])),
        ("package.json", json!(["src/independent.test.ts", "src/pane.test.ts"])),
    ] {
        let mut source = fs::read_to_string(root.join(file)).unwrap();
        source.push('\n');
        write(root, file, &source);
        git(root, &["commit", "-qam", file]);
        let output = Command::new(env!("CARGO_BIN_EXE_sem"))
            .current_dir(root)
            .env("HOME", root)
            .env("SEM_NO_NETWORK", "1")
            .env("SEM_NO_TELEMETRY", "1")
            .env("SEM_NO_UPDATE_CHECK", "1")
            .args(["impact", "--diff", "HEAD^..HEAD", "--tests", "--json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{file}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        if file != "package.json" {
            assert_eq!(report["unmatchedChangedPaths"], json!([]), "{file}");
        }
        assert_eq!(report["affectedTests"], expected, "{file}");
    }
}
