mod chart;
mod duration;
mod render;

use chart::Input;
use same_file::Handle;
use std::{
    env,
    fs::File,
    io::{self, BufReader, Write},
    path::Path,
    process::ExitCode,
};

fn write_png(output: &Path, input: &Handle, png: &[u8]) -> io::Result<()> {
    // Check the open destination before truncating, and write through that same handle.
    let mut file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(output)?;
    if !file.metadata()?.is_file() {
        return file.write_all(png);
    }
    let mut destination = Handle::from_file(file)?;
    if &destination == input {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "入力 JSON と出力先が同じファイルです。別の出力先を指定してください",
        ));
    }
    destination.as_file().set_len(0)?;
    destination.as_file_mut().write_all(png)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => print!("{}", include_str!("help.txt")),
        [cmd] if cmd == "help" || cmd == "--help" || cmd == "-h" => {
            print!("{}", include_str!("help.txt"));
        }
        [cmd, input, output] if cmd == "render" => {
            let source = if input == "-" {
                Handle::stdin()
            } else {
                File::open(input).and_then(Handle::from_file)
            }
            .map_err(|e| format!("入力 {input:?}: {e}"))?;
            let data: Input = serde_json::from_reader(BufReader::new(source.as_file()))
                .map_err(|e| format!("入力 JSON: {e}"))?;
            let chart = data.resolve()?;
            for (i, task) in chart.tasks.iter().enumerate() {
                let start = &chart.points[task.start];
                let end = &chart.points[task.end];
                if let (Some(a), Some(b), Some(label)) = (start.time, end.time, &task.duration)
                    && let Some(diff) = b.mismatch(a, label)
                {
                    eprintln!(
                        "警告: tasks[{i}]「{}」 {}（{}）→ {}（{}）: 両端の差 {diff}、入力された所要時間 {label}",
                        task.name,
                        start.id,
                        start.value.as_deref().unwrap_or(""),
                        end.id,
                        end.value.as_deref().unwrap_or("")
                    );
                }
            }
            let png = render::render(&chart)?
                .encode_png()
                .map_err(|e| e.to_string())?;
            write_png(Path::new(output), &source, &png)
                .map_err(|e| format!("出力 {output:?}: {e}"))?;
        }
        _ => return Err("使い方は gantt-chart-cli help で確認できます".into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("エラー: {e}");
            ExitCode::FAILURE
        }
    }
}
