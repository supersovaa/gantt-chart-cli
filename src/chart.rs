use crate::duration::{Time, format_millis, millis_in_nanos};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Deserialize)]
#[serde(untagged)]
enum RawId {
    Named(String),
    Millis(serde_json::Number),
}

#[derive(Clone, Deserialize, PartialEq, Eq, Hash)]
#[serde(try_from = "RawId")]
enum Id {
    Named(String),
    Nanos(i128),
}

impl TryFrom<RawId> for Id {
    type Error = String;

    fn try_from(id: RawId) -> Result<Self, String> {
        match id {
            RawId::Named(id) => Ok(Self::Named(id)),
            RawId::Millis(n) => millis_in_nanos(&n.to_string())
                .map(Self::Nanos)
                .ok_or_else(|| format!("時刻 {n} ms はナノ秒単位の対応範囲外です")),
        }
    }
}

#[derive(Deserialize)]
struct InputPoint {
    id: Id,
    name: Option<String>,
    value: Option<String>,
}

pub struct Point {
    pub id: String,
    pub name: String,
    pub value: Option<String>,
    pub time: Option<Time>,
}

#[derive(Deserialize)]
struct InputTask {
    name: String,
    assignee: Option<String>,
    step: Option<String>,
    start: Option<Id>,
    end: Option<Id>,
    duration: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Axis {
    #[default]
    Order,
    Proportional,
}

#[derive(Deserialize)]
pub struct Input {
    title: Option<String>,
    #[serde(default)]
    axis: Axis,
    #[serde(default)]
    points: Vec<InputPoint>,
    tasks: Vec<InputTask>,
}

pub struct Task {
    pub assignee: Option<String>,
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub duration: Option<String>,
}

pub struct Chart {
    pub title: Option<String>,
    pub points: Vec<Point>,
    pub tasks: Vec<Task>,
    pub offsets: Option<Vec<i128>>,
    pub steps: Vec<Option<String>>,
}

impl Chart {
    pub fn is_instant(&self, task: &Task) -> bool {
        task.start == task.end
            || self
                .offsets
                .as_ref()
                .is_some_and(|times| times[task.start] == times[task.end])
    }
}

fn label(text: &str, field: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.chars().any(char::is_control) {
        return Err(format!(
            "{field} には空白以外を含む1行の文字列を指定してください"
        ));
    }
    Ok(())
}

// Merge optional annotations with the observed endpoints on a single sorted timeline.
fn numeric_points(points: Vec<InputPoint>, tasks: &[InputTask]) -> Result<Vec<InputPoint>, String> {
    let mut sorted = BTreeMap::new();
    for p in points {
        let Id::Nanos(time) = p.id else {
            return Err("数値の時刻と文字列の時点 ID は混在できません".into());
        };
        if sorted.insert(time, p).is_some() {
            return Err(format!(
                "points の時刻が重複しています: {}",
                format_millis(time)
            ));
        }
    }
    for id in tasks.iter().flat_map(|t| [&t.start, &t.end]).flatten() {
        let Id::Nanos(time) = id else {
            return Err("数値の時刻と文字列の時点 ID は混在できません".into());
        };
        sorted.entry(*time).or_insert_with(|| InputPoint {
            id: id.clone(),
            name: None,
            value: None,
        });
    }
    Ok(sorted.into_values().collect())
}

impl Input {
    pub fn resolve(self) -> Result<Chart, String> {
        if self.tasks.is_empty() {
            return Err("tasks は1件以上指定してください".into());
        }
        if let Some(title) = &self.title {
            label(title, "title")?;
        }
        for (i, t) in self.tasks.iter().enumerate() {
            label(&t.name, &format!("tasks[{i}].name"))?;
            for (value, field) in [
                (&t.duration, "duration"),
                (&t.assignee, "assignee"),
                (&t.step, "step"),
            ] {
                if let Some(value) = value {
                    label(value, &format!("tasks[{i}].{field}"))?;
                }
            }
        }
        if self
            .tasks
            .iter()
            .all(|t| t.start.is_none() && t.end.is_none())
        {
            return self.resolve_steps();
        }
        for (i, p) in self.points.iter().enumerate() {
            if let Some(name) = &p.name {
                label(name, &format!("points[{i}].name"))?;
            }
            if let Some(value) = &p.value {
                label(value, &format!("points[{i}].value"))?;
            }
        }
        let numeric = matches!(self.tasks[0].start, Some(Id::Nanos(_)));
        let input_points = if numeric {
            numeric_points(self.points, &self.tasks)?
        } else {
            self.points
        };
        let mut indices = HashMap::new();
        let mut points = Vec::with_capacity(input_points.len());
        for (i, p) in input_points.into_iter().enumerate() {
            let point = match &p.id {
                Id::Named(id) => {
                    label(id, &format!("points[{i}].id"))?;
                    Point {
                        id: id.clone(),
                        name: p.name.unwrap_or_else(|| id.clone()),
                        time: p.value.as_deref().and_then(Time::parse),
                        value: p.value,
                    }
                }
                Id::Nanos(time) if numeric => {
                    let id = format_millis(*time);
                    Point {
                        value: Some(p.value.unwrap_or_else(|| id.clone())),
                        id,
                        time: Some(Time::Elapsed(*time)),
                        name: p.name.unwrap_or_default(),
                    }
                }
                _ => return Err("数値の時刻と文字列の時点 ID は混在できません".into()),
            };
            if indices.insert(p.id, i).is_some() {
                return Err(format!("points[{i}].id が重複しています: {}", point.id));
            }
            points.push(point);
        }

        let mut tasks = Vec::with_capacity(self.tasks.len());
        for (i, t) in self.tasks.into_iter().enumerate() {
            let (Some(start), Some(end)) = (&t.start, &t.end) else {
                return Err(format!(
                    "tasks[{i}] に start と end の両方を指定してください。工程順だけで描く場合は全工程で省略します"
                ));
            };
            if t.step.is_some() {
                return Err(format!(
                    "tasks[{i}].step は start と end を省略した図で指定します"
                ));
            }
            let lookup = |id: &Id| {
                indices.get(id).copied().ok_or_else(|| match id {
                    Id::Named(id) => {
                        format!("tasks[{i}]「{}」に未定義の時点があります: {id}", t.name)
                    }
                    Id::Nanos(_) => "数値の時刻と文字列の時点 ID は混在できません".to_string(),
                })
            };
            let start = lookup(start)?;
            let end = lookup(end)?;
            if start > end {
                return Err(format!(
                    "tasks[{i}]「{}」の end が start より前です",
                    t.name
                ));
            }
            tasks.push(Task {
                assignee: t.assignee,
                name: t.name,
                start,
                end,
                duration: t.duration,
            });
        }
        let offsets = match self.axis {
            Axis::Order => None,
            Axis::Proportional => {
                let error = "比例表示には比較可能な時刻または日付を昇順に指定してください";
                let first = points[0].time.ok_or(error)?;
                let mut offsets = Vec::with_capacity(points.len());
                for p in &points {
                    let offset = p.time.and_then(|t| t.since(first)).ok_or(error)?;
                    if offsets.last().is_some_and(|&last| offset < last) {
                        return Err(error.into());
                    }
                    offsets.push(offset);
                }
                Some(offsets)
            }
        };
        Ok(Chart {
            title: self.title,
            points,
            tasks,
            offsets,
            steps: Vec::new(),
        })
    }

    fn resolve_steps(self) -> Result<Chart, String> {
        if !self.points.is_empty() || matches!(self.axis, Axis::Proportional) {
            return Err(
                "points または比例表示を使う場合は工程に start と end を指定してください".into(),
            );
        }
        let mut steps = Vec::new();
        let mut indices = HashMap::new();
        let mut tasks = Vec::new();
        for t in self.tasks {
            let index = match &t.step {
                Some(step) => *indices.entry(step.clone()).or_insert(steps.len()),
                None => steps.len(),
            };
            if index == steps.len() {
                steps.push(t.step);
            }
            tasks.push(Task {
                name: t.name,
                assignee: t.assignee,
                start: index,
                end: index + 1,
                duration: t.duration,
            });
        }
        let points = (0..=steps.len())
            .map(|_| Point {
                name: String::new(),
                id: String::new(),
                value: None,
                time: None,
            })
            .collect();
        Ok(Chart {
            title: self.title,
            points,
            tasks,
            steps,
            offsets: None,
        })
    }
}
