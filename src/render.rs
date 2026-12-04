use crate::chart::Chart;
use ab_glyph::{Font, FontRef, ScaleFont, point};
use std::collections::{BTreeSet, HashMap};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

const MARGIN: f32 = 26.0;
const ROW: f32 = 55.0;
const POINT_FONT: f32 = 24.0;
const VALUE_FONT: f32 = 20.0;
const TASK_FONT: f32 = 25.0;
const DURATION_FONT: f32 = 21.0;
const TITLE_FONT: f32 = 34.0;
type Ink = [u8; 3];
const TEXT: Ink = [28, 44, 55];
const MUTED: Ink = [78, 98, 110];
const GRID: Ink = [205, 217, 220];
const BAR: Ink = [20, 108, 113];
const WHITE: Ink = [255; 3];

fn width(font: &FontRef, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(size);
    text.chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum()
}

struct Row {
    name: String,
    tasks: Vec<usize>,
    first_track: usize,
    tracks: usize,
}

impl Row {
    fn group(chart: &Chart) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        let mut assignees = HashMap::new();
        for (i, task) in chart.tasks.iter().enumerate() {
            let row = match &task.assignee {
                Some(name) => *assignees.entry(name).or_insert(rows.len()),
                None => rows.len(),
            };
            if row == rows.len() {
                rows.push(Row {
                    name: task.assignee.as_ref().unwrap_or(&task.name).clone(),
                    tasks: Vec::new(),
                    first_track: 0,
                    tracks: 0,
                });
            }
            rows[row].tasks.push(i);
        }
        rows
    }
}

struct Layout {
    rows: Vec<Row>,
    task_tracks: Vec<usize>,
    captions: Vec<Option<String>>,
    row_heading: &'static str,
    x: Vec<f32>,
    header_offsets: Vec<f32>,
    axis_y: f32,
    width: f32,
    height: f32,
}

impl Layout {
    fn new(chart: &Chart, font: &FontRef) -> Self {
        let halves: Vec<_> = chart
            .points
            .iter()
            .map(|p| {
                width(font, POINT_FONT, &p.name).max(width(
                    font,
                    VALUE_FONT,
                    p.value.as_deref().unwrap_or(""),
                )) / 2.0
            })
            .collect();
        let mut rows = Row::group(chart);
        let captions: Vec<_> = chart
            .tasks
            .iter()
            .map(|task| match (&task.assignee, &task.duration) {
                (Some(_), Some(d)) => Some(format!("{}（{d}）", task.name)),
                (Some(_), None) => Some(task.name.clone()),
                (None, duration) => duration.clone(),
            })
            .collect();
        let row_heading = if chart.tasks.iter().all(|t| t.assignee.is_none()) {
            "工程"
        } else if chart.tasks.iter().any(|t| t.assignee.is_none()) {
            "担当／工程"
        } else {
            "担当"
        };
        let task_width = rows
            .iter()
            .map(|r| width(font, TASK_FONT, &r.name))
            .fold(width(font, VALUE_FONT, row_heading), f32::max);
        let origin = MARGIN + task_width + 30.0;
        let mut x = if let Some(offsets) = &chart.offsets {
            // Normalize after integer subtraction to preserve small relative times.
            let span = (*offsets.last().unwrap()).max(1) as f64;
            offsets
                .iter()
                .map(|&t| (960.0 * t as f64 / span) as f32)
                .collect()
        } else {
            order_positions(chart, font, &halves, &captions)
        };
        let padding = x
            .iter()
            .zip(&halves)
            .map(|(x, half)| half - x)
            .fold(0.0, f32::max);
        for center in &mut x {
            *center += origin + padding;
        }

        let header_height = if chart.points.iter().any(|p| p.value.is_some()) {
            65.0
        } else {
            39.0
        };
        let mut lane_ends = Vec::new();
        let mut header_offsets = Vec::new();
        let mut right = 0.0_f32;
        for (&center, &half) in x.iter().zip(&halves) {
            // Close timestamps keep their scale and use separate header lines.
            let lane = lane_ends
                .iter()
                .position(|end| center - half >= end + 8.0)
                .unwrap_or(lane_ends.len());
            if lane == lane_ends.len() {
                lane_ends.push(0.0);
            }
            lane_ends[lane] = center + half;
            header_offsets.push(lane as f32 * header_height);
            right = right.max(center + half);
        }
        let mut task_tracks = vec![0; chart.tasks.len()];
        let mut total_tracks = 0;
        for row in &mut rows {
            row.first_track = total_tracks;
            row.tasks.sort_by_key(|&i| chart.tasks[i].start);
            let mut track_ends = Vec::new();
            for &i in &row.tasks {
                let task = &chart.tasks[i];
                let (start, end) = (x[task.start], x[task.end]);
                let radius = if chart.is_instant(task) { 7.0 } else { 0.0 };
                let mut ink_end = end + radius;
                if let Some(label) = &captions[i] {
                    let w = width(font, DURATION_FONT, label);
                    if w + 12.0 > end - start {
                        ink_end = end + 14.0 + w;
                    }
                }
                right = right.max(ink_end);
                // Allocate space for both the mark and its label within the assignee's row.
                let track = track_ends
                    .iter()
                    .position(|&previous| previous <= start - radius)
                    .unwrap_or(track_ends.len());
                if track == track_ends.len() {
                    track_ends.push(ink_end);
                } else {
                    track_ends[track] = ink_end;
                }
                task_tracks[i] = total_tracks + track;
            }
            row.tracks = track_ends.len();
            total_tracks += row.tracks;
        }
        let title_width = width(font, TITLE_FONT, chart.title.as_deref().unwrap_or(""));
        let width = (right + MARGIN).max(title_width + 2.0 * MARGIN);
        let axis_y = MARGIN
            + if chart.title.is_some() { 54.0 } else { 0.0 }
            + lane_ends.len() as f32 * header_height;
        Self {
            rows,
            task_tracks,
            captions,
            row_heading,
            x,
            header_offsets,
            axis_y,
            width,
            height: axis_y + ROW * total_tracks as f32 + MARGIN,
        }
    }
}

// Each label imposes a minimum distance only in the observation-order view.
fn order_positions(
    chart: &Chart,
    font: &FontRef,
    halves: &[f32],
    captions: &[Option<String>],
) -> Vec<f32> {
    let mut ending_at = vec![Vec::new(); halves.len()];
    for (task, caption) in chart.tasks.iter().zip(captions) {
        if task.start != task.end
            && let Some(label) = caption
        {
            ending_at[task.end].push((task.start, width(font, DURATION_FONT, label) + 28.0));
        }
    }
    for (i, step) in chart.steps.iter().enumerate() {
        if let Some(step) = step {
            ending_at[i + 1].push((i, width(font, POINT_FONT, step) + 28.0));
        }
    }
    let mut x = vec![0.0];
    for i in 1..halves.len() {
        let mut next = x[i - 1] + (halves[i - 1] + halves[i] + 20.0).max(56.0);
        for &(start, minimum) in &ending_at[i] {
            next = next.max(x[start] + minimum);
        }
        x.push(next.ceil());
    }
    x
}

fn rect(image: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, rgb: Ink) {
    // Pixel-align rectangles, particularly the one-pixel grid lines.
    let left = x.round();
    let top = y.round();
    if let Some(rect) = Rect::from_xywh(
        left,
        top,
        ((x + w).round() - left).max(1.0),
        (y + h).round() - top,
    ) {
        let mut paint = Paint {
            anti_alias: false,
            ..Paint::default()
        };
        paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
        image.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

struct Canvas<'a> {
    image: Pixmap,
    font: FontRef<'a>,
}

impl Canvas<'_> {
    fn text(&mut self, text: &str, size: f32, left: f32, center_y: f32, rgb: Ink) {
        let scaled = self.font.as_scaled(size);
        let mut x = left;
        let baseline = center_y + (scaled.ascent() + scaled.descent()) / 2.0;
        let stride = self.image.width() as i32;
        let height = self.image.height() as i32;
        let pixels = self.image.data_mut();
        let mut missing = BTreeSet::new();
        for c in text.chars() {
            let id = self.font.glyph_id(c);
            if id.0 == 0 && missing.insert(c) {
                eprintln!(
                    "警告: ラベル「{text}」の文字「{c}」(U+{:04X}) は同梱フォントにありません",
                    c as u32
                );
            }
            let glyph = id.with_scale_and_position(size, point(x, baseline));
            if let Some(outline) = self.font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|dx, dy, coverage| {
                    let x = bounds.min.x as i32 + dx as i32;
                    let y = bounds.min.y as i32 + dy as i32;
                    if (0..stride).contains(&x) && (0..height).contains(&y) {
                        let offset = (y * stride + x) as usize * 4;
                        for (channel, ink) in pixels[offset..offset + 3].iter_mut().zip(rgb) {
                            *channel = (f32::from(*channel) * (1.0 - coverage)
                                + f32::from(ink) * coverage)
                                .round() as u8;
                        }
                    }
                });
            }
            x += scaled.h_advance(id);
        }
    }

    fn centered(&mut self, text: &str, size: f32, x: f32, y: f32, ink: Ink) {
        self.text(text, size, x - width(&self.font, size, text) / 2.0, y, ink);
    }
}

pub fn render(chart: &Chart) -> Result<Pixmap, String> {
    let font = FontRef::try_from_slice(include_bytes!("../assets/BIZUDGothic-Regular.ttf"))
        .map_err(|e| e.to_string())?;
    let layout = Layout::new(chart, &font);
    let (w, h) = (layout.width.ceil() as u32, layout.height.ceil() as u32);
    if u64::from(w) * u64::from(h) > 32_000_000 {
        return Err(format!(
            "画像が大きすぎます ({w} × {h} px)。工程を分割するか、ラベルを短くしてください"
        ));
    }
    let mut canvas = Canvas {
        image: Pixmap::new(w, h).ok_or("画像を確保できません")?,
        font,
    };
    canvas.image.fill(Color::WHITE);
    let axis = layout.axis_y;
    let right = layout.width - MARGIN;
    if let Some(title) = &chart.title {
        canvas.text(title, TITLE_FONT, MARGIN, MARGIN + 15.0, TEXT);
    }
    let header_y = MARGIN + if chart.title.is_some() { 54.0 } else { 0.0 } + 11.0;
    canvas.text(layout.row_heading, VALUE_FONT, MARGIN, header_y, MUTED);
    for (i, step) in chart.steps.iter().enumerate() {
        if let Some(step) = step {
            canvas.centered(
                step,
                POINT_FONT,
                (layout.x[i] + layout.x[i + 1]) / 2.0,
                header_y,
                TEXT,
            );
        }
    }

    for (i, row) in layout.rows.iter().enumerate() {
        let top = axis + row.first_track as f32 * ROW;
        let height = ROW * row.tracks as f32;
        if i % 2 == 0 {
            rect(
                &mut canvas.image,
                MARGIN - 8.0,
                top,
                right - MARGIN + 16.0,
                height,
                [245, 248, 248],
            );
        }
        canvas.text(&row.name, TASK_FONT, MARGIN, top + height / 2.0, TEXT);
    }
    rect(
        &mut canvas.image,
        MARGIN - 8.0,
        axis,
        right - MARGIN + 16.0,
        1.0,
        GRID,
    );
    for ((p, &x), offset) in chart
        .points
        .iter()
        .zip(&layout.x)
        .zip(&layout.header_offsets)
    {
        let header_y = header_y + offset;
        canvas.centered(&p.name, POINT_FONT, x, header_y, TEXT);
        if let Some(value) = &p.value {
            canvas.centered(value, VALUE_FONT, x, header_y + 25.0, MUTED);
        }
        rect(
            &mut canvas.image,
            x,
            axis,
            1.0,
            layout.height - axis - MARGIN,
            GRID,
        );
        rect(&mut canvas.image, x - 1.0, axis - 4.0, 3.0, 7.0, MUTED);
    }
    for (i, task) in chart.tasks.iter().enumerate() {
        let y = axis + (layout.task_tracks[i] as f32 + 0.5) * ROW;
        let (left, right) = (layout.x[task.start], layout.x[task.end]);
        if chart.is_instant(task) {
            let mark = PathBuilder::from_circle(left, y, 7.0).ok_or("観測点を描画できません")?;
            let mut paint = Paint::default();
            paint.set_color_rgba8(BAR[0], BAR[1], BAR[2], 255);
            canvas.image.fill_path(
                &mark,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        } else {
            rect(&mut canvas.image, left, y - 16.0, right - left, 32.0, BAR);
            if task.assignee.is_some() && right - left > 4.0 {
                rect(&mut canvas.image, left, y - 16.0, 1.0, 32.0, GRID);
            }
        }
        if let Some(label) = &layout.captions[i] {
            if width(&canvas.font, DURATION_FONT, label) + 12.0 <= right - left {
                canvas.centered(label, DURATION_FONT, (left + right) / 2.0, y, WHITE);
            } else {
                canvas.text(label, DURATION_FONT, right + 14.0, y, TEXT);
            }
        }
    }
    Ok(canvas.image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Input;

    #[test]
    fn untimed_work_shares_assignee_rows_and_explicit_steps() {
        let input: Input = serde_json::from_str(
            r#"{"tasks":[
            {"assignee":"CPU","name":"準備"},
            {"assignee":"GPU","name":"計算","step":"並列"},
            {"assignee":"CPU","name":"次の入力","step":"並列"},
            {"assignee":"CPU","name":"取得"}
        ]}"#,
        )
        .unwrap();
        let chart = input.resolve().unwrap();
        assert_eq!(chart.steps, [None, Some("並列".into()), None]);
        assert!(
            chart
                .points
                .iter()
                .all(|p| p.time.is_none() && p.value.is_none())
        );
        assert_eq!(
            chart
                .tasks
                .iter()
                .map(|t| (t.start, t.end))
                .collect::<Vec<_>>(),
            [(0, 1), (1, 2), (1, 2), (2, 3)]
        );
        let font =
            FontRef::try_from_slice(include_bytes!("../assets/BIZUDGothic-Regular.ttf")).unwrap();
        let layout = Layout::new(&chart, &font);
        assert_eq!(layout.rows.len(), 2);
        assert_eq!(layout.rows[0].name, "CPU");
        assert_eq!(layout.rows[1].name, "GPU");
        assert_eq!(layout.task_tracks, [0, 1, 0, 0]);
        assert_eq!(layout.captions[2].as_deref(), Some("次の入力"));
        render(&chart).unwrap();
    }

    #[test]
    fn overlapping_marks_and_external_labels_stay_with_their_assignee() {
        let input: Input = serde_json::from_str(
            r#"{"axis":"proportional","tasks":[
            {"assignee":"CPU","name":"読み戻し","start":0,"end":0.01,"duration":"10 µs"},
            {"assignee":"GPU","name":"計算","start":0,"end":10},
            {"assignee":"CPU","name":"完了確認","start":0.01,"end":0.01},
            {"assignee":"CPU","name":"次の処理","start":9,"end":10}
        ]}"#,
        )
        .unwrap();
        let chart = input.resolve().unwrap();
        let font =
            FontRef::try_from_slice(include_bytes!("../assets/BIZUDGothic-Regular.ttf")).unwrap();
        let layout = Layout::new(&chart, &font);
        assert_eq!(layout.task_tracks, [0, 2, 1, 0]);
        assert_eq!(layout.rows[0].tracks, 2);
        assert_eq!(layout.captions[0].as_deref(), Some("読み戻し（10 µs）"));
        assert!(chart.is_instant(&chart.tasks[2]));
        render(&chart).unwrap();
    }

    #[test]
    fn expands_only_the_gaps_needed_for_labels() {
        let input: Input = serde_json::from_str(
            r#"{
            "points": [
                {"id":"a","name":"甲"}, {"id":"b","name":"乙"},
                {"id":"c","name":"丙"}, {"id":"d","name":"最後の検査項目の確認が完了"}
            ],
            "tasks":[{"name":"検査","start":"b","end":"c","duration":"確認が終了するまで継続"}]
        }"#,
        )
        .unwrap();
        let chart = input.resolve().unwrap();
        let font =
            FontRef::try_from_slice(include_bytes!("../assets/BIZUDGothic-Regular.ttf")).unwrap();
        let layout = Layout::new(&chart, &font);
        let x = layout.x;
        let duration = width(
            &font,
            DURATION_FONT,
            chart.tasks[0].duration.as_ref().unwrap(),
        );
        let end_half = width(&font, POINT_FONT, &chart.points[3].name) / 2.0;
        assert!(x[1] - x[0] < duration);
        assert!(x[2] - x[1] >= duration + 28.0);
        assert!(x[3] - end_half > x[2] + width(&font, POINT_FONT, "丙") / 2.0);
        assert!(layout.width >= x[3] + end_half + MARGIN);
    }

    #[test]
    fn draws_parallel_bars_with_identical_ends_without_values_or_durations() {
        let input: Input = serde_json::from_str(r#"{
            "points":[{"id":"t1","name":"点火"},{"id":"t2","name":"停止"}],
            "tasks":[{"name":"計測","start":"t1","end":"t2"},{"name":"記録","start":"t1","end":"t2"}]
        }"#).unwrap();
        let chart = input.resolve().unwrap();
        let image = render(&chart).unwrap();
        // Read the colored run from the middle scanline of each task row.
        let colored_run = |y| {
            (0..image.width())
                .filter(|&x| {
                    let pixel = image.pixel(x, y).unwrap();
                    [pixel.red(), pixel.green(), pixel.blue()] == BAR
                })
                .collect::<Vec<_>>()
        };
        let bottom = image.height() - MARGIN as u32;
        let second = colored_run(bottom - ROW as u32 / 2);
        let first = colored_run(bottom - ROW as u32 - ROW as u32 / 2);
        assert!(first.len() >= 50);
        assert_eq!(first, second);
    }
}
