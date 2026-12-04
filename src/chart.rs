use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
pub struct Point {
    pub id: String,
    pub name: String,
    pub value: Option<String>,
}

#[derive(Deserialize)]
struct InputTask {
    name: String,
    start: String,
    end: String,
    duration: Option<String>,
}

#[derive(Deserialize)]
pub struct Input {
    title: Option<String>,
    points: Vec<Point>,
    tasks: Vec<InputTask>,
}

pub struct Task {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub duration: Option<String>,
}

pub struct Chart {
    pub title: Option<String>,
    pub points: Vec<Point>,
    pub tasks: Vec<Task>,
}

fn label(text: &str, field: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.chars().any(char::is_control) {
        return Err(format!(
            "{field} には空白以外を含む1行の文字列を指定してください"
        ));
    }
    Ok(())
}

impl Input {
    pub fn resolve(self) -> Result<Chart, String> {
        if self.points.len() < 2 || self.tasks.is_empty() {
            return Err("points は2件以上、tasks は1件以上指定してください".into());
        }
        if let Some(title) = &self.title {
            label(title, "title")?;
        }
        let mut indices = HashMap::new();
        for (i, point) in self.points.iter().enumerate() {
            label(&point.id, &format!("points[{i}].id"))?;
            label(&point.name, &format!("points[{i}].name"))?;
            if let Some(value) = &point.value {
                label(value, &format!("points[{i}].value"))?;
            }
            if indices.insert(point.id.as_str(), i).is_some() {
                return Err(format!("points[{i}].id が重複しています: {}", point.id));
            }
        }
        let mut tasks = Vec::with_capacity(self.tasks.len());
        for (i, task) in self.tasks.into_iter().enumerate() {
            label(&task.name, &format!("tasks[{i}].name"))?;
            if let Some(duration) = &task.duration {
                label(duration, &format!("tasks[{i}].duration"))?;
            }
            let lookup = |id: &str| {
                indices.get(id).copied().ok_or_else(|| {
                    format!("tasks[{i}]「{}」に未定義の時点があります: {id}", task.name)
                })
            };
            let start = lookup(&task.start)?;
            let end = lookup(&task.end)?;
            if start >= end {
                return Err(format!(
                    "tasks[{i}]「{}」の end は start より後の時点を指定してください",
                    task.name
                ));
            }
            tasks.push(Task {
                name: task.name,
                start,
                end,
                duration: task.duration,
            });
        }
        Ok(Chart {
            title: self.title,
            points: self.points,
            tasks,
        })
    }
}
