use std::{
    fs,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::tempdir;

const SAMPLE: &[u8] = include_bytes!("../examples/booklet.json");

fn render(dir: &Path, input: &str, output: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gantt-chart-cli"));
    cmd.current_dir(dir).args(["render", input, output]);
    cmd
}

fn assert_protected(result: Output, source: &Path) {
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("同じファイル"));
    assert_eq!(fs::read(source).unwrap(), SAMPLE);
}

#[test]
fn protects_input_even_when_accessed_by_an_alias_or_redirected_stdin() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("plan.json");
    fs::write(&source, SAMPLE).unwrap();
    fs::hard_link(&source, dir.path().join("alias.png")).unwrap();
    for output in ["plan.json", "./plan.json", "alias.png"] {
        assert_protected(
            render(dir.path(), "plan.json", output).output().unwrap(),
            &source,
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("plan.json", dir.path().join("link.png")).unwrap();
        assert_protected(
            render(dir.path(), "plan.json", "link.png")
                .output()
                .unwrap(),
            &source,
        );
    }
    let redirected = render(dir.path(), "-", "plan.json")
        .stdin(Stdio::from(fs::File::open(&source).unwrap()))
        .output()
        .unwrap();
    assert_protected(redirected, &source);
}

#[test]
fn warns_for_missing_characters_in_each_displayed_label_and_saves_png() {
    let dir = tempdir().unwrap();
    let input = r#"{
        "title":"予定📅",
        "points":[{"id":"t1","name":"開始🚚","value":"朝🌄"},{"id":"t2","name":"完了"}],
        "tasks":[{"name":"校正📚📚","start":"t1","end":"t2","duration":"未定🧪"}]
    }"#;
    fs::write(dir.path().join("plan.json"), input).unwrap();
    let result = render(dir.path(), "plan.json", "chart.png")
        .output()
        .unwrap();
    let warnings = String::from_utf8(result.stderr).unwrap();
    assert!(result.status.success(), "{warnings}");
    let expected = [
        ("予定📅", '📅'),
        ("開始🚚", '🚚'),
        ("朝🌄", '🌄'),
        ("校正📚📚", '📚'),
        ("未定🧪", '🧪'),
    ];
    assert_eq!(warnings.lines().count(), expected.len());
    for (label, missing) in expected {
        assert!(
            warnings.lines().any(|line| line.contains(label)
                && line.contains(&format!("「{missing}」(U+{:04X})", missing as u32))),
            "{warnings}"
        );
    }
    tiny_skia::Pixmap::load_png(dir.path().join("chart.png")).unwrap();
}

#[test]
fn replaces_a_distinct_output_and_preserves_the_supported_sample() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("plan.json");
    fs::write(&source, SAMPLE).unwrap();
    let output = dir.path().join("chart.png");
    let first = render(dir.path(), "plan.json", "chart.png")
        .output()
        .unwrap();
    assert!(first.status.success());
    assert!(first.stderr.is_empty());
    let expected = fs::read(&output).unwrap();
    tiny_skia::Pixmap::decode_png(&expected).unwrap();

    fs::write(&output, vec![0; expected.len() + 100]).unwrap();
    let result = render(dir.path(), "plan.json", "chart.png")
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(fs::read(source).unwrap(), SAMPLE);
    assert_eq!(fs::read(output).unwrap(), expected);
}
