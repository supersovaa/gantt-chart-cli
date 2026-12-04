use crate::chart::Chart;
use ab_glyph::{Font, FontRef, ScaleFont, point};
use std::collections::BTreeSet;
use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};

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

struct Layout {
    x: Vec<f32>,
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
        let task_width = chart
            .tasks
            .iter()
            .map(|t| width(font, TASK_FONT, &t.name))
            .fold(0.0, f32::max);

        // Each label imposes a minimum distance between two points. Resolve
        // constraints in input order so all rows can reuse the same coordinates.
        let mut ending_at = vec![Vec::new(); halves.len()];
        for task in &chart.tasks {
            if let Some(label) = &task.duration {
                ending_at[task.end].push((task.start, width(font, DURATION_FONT, label) + 28.0));
            }
        }
        let mut x = vec![MARGIN + task_width + 30.0 + halves[0]];
        for i in 1..halves.len() {
            let mut next = x[i - 1] + (halves[i - 1] + halves[i] + 20.0).max(56.0);
            for &(start, minimum) in &ending_at[i] {
                next = next.max(x[start] + minimum);
            }
            x.push(next.ceil());
        }
        let last = x.len() - 1;
        let title_width = width(font, TITLE_FONT, chart.title.as_deref().unwrap_or(""));
        let width = (x[last] + halves[last] + MARGIN).max(title_width + 2.0 * MARGIN);
        let axis_y = MARGIN
            + if chart.title.is_some() { 54.0 } else { 0.0 }
            + if chart.points.iter().any(|p| p.value.is_some()) {
                65.0
            } else {
                39.0
            };
        Self {
            x,
            axis_y,
            width,
            height: axis_y + ROW * chart.tasks.len() as f32 + MARGIN,
        }
    }
}

fn rect(image: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, rgb: Ink) {
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        let mut paint = Paint::default();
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
    canvas.text("工程", VALUE_FONT, MARGIN, header_y, MUTED);

    for i in 0..chart.tasks.len() {
        let top = axis + i as f32 * ROW;
        if i % 2 == 0 {
            rect(
                &mut canvas.image,
                MARGIN - 8.0,
                top,
                right - MARGIN + 16.0,
                ROW,
                [245, 248, 248],
            );
        }
    }
    rect(
        &mut canvas.image,
        MARGIN - 8.0,
        axis,
        right - MARGIN + 16.0,
        1.0,
        GRID,
    );
    for (p, &x) in chart.points.iter().zip(&layout.x) {
        canvas.centered(&p.name, POINT_FONT, x, header_y, TEXT);
        if let Some(value) = &p.value {
            canvas.centered(value, VALUE_FONT, x, header_y + 25.0, MUTED);
        }
        rect(
            &mut canvas.image,
            x,
            axis,
            1.0,
            ROW * chart.tasks.len() as f32,
            GRID,
        );
        rect(&mut canvas.image, x - 1.0, axis - 4.0, 3.0, 7.0, MUTED);
    }
    for (i, task) in chart.tasks.iter().enumerate() {
        let y = axis + (i as f32 + 0.5) * ROW;
        let (left, right) = (layout.x[task.start], layout.x[task.end]);
        canvas.text(&task.name, TASK_FONT, MARGIN, y, TEXT);
        rect(&mut canvas.image, left, y - 16.0, right - left, 32.0, BAR);
        if let Some(label) = &task.duration {
            canvas.centered(label, DURATION_FONT, (left + right) / 2.0, y, WHITE);
        }
    }
    Ok(canvas.image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Input;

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
