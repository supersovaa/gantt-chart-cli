mod chart;
mod duration;
mod render;

use chart::Input;
use std::{env, fs::File, io, process::ExitCode};

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => print!("{}", include_str!("help.txt")),
        [cmd] if cmd == "help" || cmd == "--help" || cmd == "-h" => {
            print!("{}", include_str!("help.txt"));
        }
        [cmd, input, output] if cmd == "render" => {
            let reader: Box<dyn io::Read> = if input == "-" {
                Box::new(io::stdin().lock())
            } else {
                Box::new(File::open(input).map_err(|e| format!("入力 {input:?}: {e}"))?)
            };
            let data: Input =
                serde_json::from_reader(reader).map_err(|e| format!("入力 JSON: {e}"))?;
            let chart = data.resolve()?;
            for (i, task) in chart.tasks.iter().enumerate() {
                let start = &chart.points[task.start];
                let end = &chart.points[task.end];
                if let (Some(a), Some(b), Some(label)) = (&start.value, &end.value, &task.duration)
                    && let Some(diff) = duration::mismatch(a, b, label)
                {
                    eprintln!(
                        "警告: tasks[{i}]「{}」 {}（{}）→ {}（{}）: 両端の差 {diff}、入力された所要時間 {label}",
                        task.name, start.id, a, end.id, b
                    );
                }
            }
            render::render(&chart)?
                .save_png(output)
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
