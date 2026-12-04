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
    let image = tiny_skia::Pixmap::decode_png(&expected).unwrap();
    assert_eq!(&image.data()[..4], &[0, 0, 0, 255]);

    fs::write(&output, vec![0; expected.len() + 100]).unwrap();
    let result = render(dir.path(), "plan.json", "chart.png")
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(fs::read(source).unwrap(), SAMPLE);
    assert_eq!(fs::read(output).unwrap(), expected);
}

fn render_json(input: &str) -> (Output, Option<tiny_skia::Pixmap>) {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("plan.json"), input).unwrap();
    let result = render(dir.path(), "plan.json", "chart.png")
        .output()
        .unwrap();
    let image = tiny_skia::Pixmap::load_png(dir.path().join("chart.png")).ok();
    (result, image)
}

#[test]
fn minimal_cpu_chart_and_single_instant_render_in_debug() {
    for input in [
        r#"{"points":[{"id":"a","name":"開始"},{"id":"b","name":"終了"}],"tasks":[{"name":"CPU","start":"a","end":"b"}]}"#,
        r#"{"tasks":[{"name":"CPU","start":0,"end":0.325}]}"#,
        r#"{"axis":"proportional","tasks":[{"name":"CPU","start":0,"end":0}]}"#,
    ] {
        let (result, image) = render_json(input);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(image.is_some());
    }
}

#[test]
fn proportional_png_preserves_duration_ratio_and_marks_an_instant() {
    let input = r#"{
        "axis":"proportional","points":[{"id":0.325,"name":"確認"}],
        "tasks":[{"name":"短","start":0,"end":0.325,"duration":"325 µs"},
                 {"name":"長","start":0,"end":10.174,"duration":"10.174 ms"},
                 {"name":"観測","start":0.325,"end":0.325}]
    }"#;
    let (result, image) = render_json(input);
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    let image = image.unwrap();
    let bottom = image.height() - 26;
    let colored = |y| {
        (0..image.width())
            .filter(|&x| {
                let p = image.pixel(x, y).unwrap();
                [p.red(), p.green(), p.blue()] == [20, 108, 113]
            })
            .collect::<Vec<_>>()
    };
    // Sample inside the bars above the duration text.
    let short = colored(bottom - 2 * 55 - 40);
    let long = colored(bottom - 55 - 40);
    assert_eq!(short.first(), long.first());
    assert!((short.len() as f64 - long.len() as f64 * 0.325 / 10.174).abs() <= 1.0);
    let dot = colored(bottom - 28);
    assert!((10..=14).contains(&dot.len()));
    assert!((dot[dot.len() / 2] as i32 - *short.last().unwrap() as i32).abs() <= 1);
    assert!(colored(bottom - 40).is_empty());
}

#[test]
fn duration_is_display_text_in_both_axis_modes() {
    for input in [
        r#"{"tasks":[{"name":"CPU","start":0,"end":1,"duration":"100 ms"}]}"#,
        r#"{"axis":"proportional","points":[{"id":"a","value":"100 µs"},{"id":"b","value":"0.425 ms"}],
            "tasks":[{"name":"CPU","start":"a","end":"b","duration":"324 µs"}]}"#,
        r#"{"axis":"proportional","points":[{"id":"a","value":"2024-02-28"},{"id":"b","value":"2024-03-01"}],
            "tasks":[{"name":"CPU","start":"a","end":"b","duration":"3日"}]}"#,
        r#"{"tasks":[{"name":"準備","assignee":"CPU","duration":"未定"}]}"#,
    ] {
        let (result, image) = render_json(input);
        assert!(result.status.success() && image.is_some(), "{input}");
        assert!(
            result.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn rejects_ambiguous_or_backwards_timelines_without_writing_a_png() {
    for input in [
        r#"{"tasks":[{"name":"CPU","start":1,"end":0}]}"#,
        r#"{"points":[{"id":1},{"id":1.00}],"tasks":[{"name":"CPU","start":0,"end":1}]}"#,
        r#"{"tasks":[{"name":"CPU","start":1,"end":"later"}]}"#,
        r#"{"points":[{"id":"a"}],"tasks":[{"name":"CPU","start":"a","end":"b"}]}"#,
        r#"{"axis":"proportional","points":[{"id":"a","value":"未定"}],"tasks":[{"name":"CPU","start":"a","end":"a"}]}"#,
        r#"{"axis":"proportional","points":[{"id":"a","value":"2 ms"},{"id":"b","value":"1 ms"}],"tasks":[{"name":"CPU","start":"a","end":"b"}]}"#,
    ] {
        let (result, image) = render_json(input);
        assert_eq!(result.status.code(), Some(1), "{input}");
        assert!(image.is_none());
    }
}

#[test]
fn renders_assignees_without_times_and_rejects_incomplete_intervals() {
    let (result, image) = render_json(include_str!("../examples/assignees.json"));
    assert!(result.status.success() && image.is_some());
    assert!(result.stderr.is_empty());
    for input in [
        r#"{"tasks":[{"assignee":"CPU","name":"読み出し","start":0}]}"#,
        r#"{"tasks":[{"assignee":"CPU","name":"読み出し","end":1}]}"#,
        r#"{"axis":"proportional","tasks":[{"assignee":"GPU","name":"計算"}]}"#,
    ] {
        let (result, image) = render_json(input);
        assert_eq!(result.status.code(), Some(1));
        assert!(image.is_none());
    }
}
