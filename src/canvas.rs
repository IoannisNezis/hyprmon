use crate::monitor::Monitor;
use iced::mouse;
pub use iced::widget::canvas::Cache;
use iced::widget::canvas::{self, Geometry, Path, Stroke};
use iced::widget::Action;
use iced::Event;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

const SNAP_THRESHOLD: i32 = 20;
const CANVAS_PADDING: f32 = 50.0;

const MONITOR_COLORS: &[(f32, f32, f32)] = &[
    (0.25, 0.47, 0.85), // blue
    (0.25, 0.72, 0.38), // green
    (0.85, 0.35, 0.25), // red
    (0.78, 0.55, 0.22), // orange
    (0.58, 0.30, 0.75), // purple
    (0.22, 0.72, 0.72), // teal
];

#[derive(Debug, Clone)]
pub enum CanvasMessage {
    Select(usize),
    Deselect,
    MoveMonitor { index: usize, x: i32, y: i32 },
}

pub struct MonitorCanvas<'a> {
    pub monitors: &'a [Monitor],
    pub selected: Option<usize>,
    pub cache: &'a Cache,
}

#[derive(Default)]
pub enum Interaction {
    #[default]
    None,
    Dragging {
        index: usize,
        start_cursor: Point,
        start_pos: (i32, i32),
    },
}

struct CanvasTransform {
    scale: f32,
    offset_x: f32,
    offset_y: f32,
}

impl CanvasTransform {
    fn compute(monitors: &[Monitor], bounds_size: Size) -> Self {
        if monitors.is_empty() {
            return Self {
                scale: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
            };
        }

        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;

        for mon in monitors {
            let (ew, eh) = mon.effective_size();
            min_x = min_x.min(mon.x);
            min_y = min_y.min(mon.y);
            max_x = max_x.max(mon.x + ew as i32);
            max_y = max_y.max(mon.y + eh as i32);
        }

        let world_w = (max_x - min_x) as f32;
        let world_h = (max_y - min_y) as f32;

        if world_w <= 0.0 || world_h <= 0.0 {
            return Self {
                scale: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
            };
        }

        let available_w = bounds_size.width - CANVAS_PADDING * 2.0;
        let available_h = bounds_size.height - CANVAS_PADDING * 2.0;

        if available_w <= 0.0 || available_h <= 0.0 {
            return Self {
                scale: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
            };
        }

        let scale = (available_w / world_w).min(available_h / world_h);
        let offset_x =
            CANVAS_PADDING + (available_w - world_w * scale) / 2.0 - min_x as f32 * scale;
        let offset_y =
            CANVAS_PADDING + (available_h - world_h * scale) / 2.0 - min_y as f32 * scale;

        Self {
            scale,
            offset_x,
            offset_y,
        }
    }

    fn world_to_canvas(&self, wx: f32, wy: f32) -> Point {
        Point::new(
            wx * self.scale + self.offset_x,
            wy * self.scale + self.offset_y,
        )
    }

    fn canvas_to_world(&self, cx: f32, cy: f32) -> (f32, f32) {
        (
            (cx - self.offset_x) / self.scale,
            (cy - self.offset_y) / self.scale,
        )
    }
}

/// Snap a monitor's proposed position to edges of other monitors.
fn snap_position(
    moving_index: usize,
    proposed_x: i32,
    proposed_y: i32,
    moving_w: i32,
    moving_h: i32,
    monitors: &[Monitor],
) -> (i32, i32) {
    let mut best_x = proposed_x;
    let mut best_y = proposed_y;
    let mut min_dx = SNAP_THRESHOLD + 1;
    let mut min_dy = SNAP_THRESHOLD + 1;

    let moving_edges_x = [proposed_x, proposed_x + moving_w];
    let moving_edges_y = [proposed_y, proposed_y + moving_h];

    for (i, mon) in monitors.iter().enumerate() {
        if i == moving_index || !mon.enabled {
            continue;
        }
        let (ew, eh) = mon.effective_size();
        let other_edges_x = [mon.x, mon.x + ew as i32];
        let other_edges_y = [mon.y, mon.y + eh as i32];

        for &me_x in &moving_edges_x {
            for &oe_x in &other_edges_x {
                let dx = (me_x - oe_x).abs();
                if dx < min_dx {
                    min_dx = dx;
                    best_x = proposed_x + (oe_x - me_x);
                }
            }
        }
        for &me_y in &moving_edges_y {
            for &oe_y in &other_edges_y {
                let dy = (me_y - oe_y).abs();
                if dy < min_dy {
                    min_dy = dy;
                    best_y = proposed_y + (oe_y - me_y);
                }
            }
        }
    }

    (best_x, best_y)
}

fn hit_test(monitors: &[Monitor], wx: f32, wy: f32) -> Option<usize> {
    // Iterate in reverse so topmost (last) monitor is hit first
    for (i, mon) in monitors.iter().enumerate().rev() {
        let (ew, eh) = mon.effective_size();
        if wx >= mon.x as f32
            && wx <= (mon.x + ew as i32) as f32
            && wy >= mon.y as f32
            && wy <= (mon.y + eh as i32) as f32
        {
            return Some(i);
        }
    }
    None
}

impl<'a> canvas::Program<CanvasMessage> for MonitorCanvas<'a> {
    type State = Interaction;

    fn update(
        &self,
        state: &mut Interaction,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<CanvasMessage>> {
        let cursor_pos = cursor.position_in(bounds)?;
        let transform = CanvasTransform::compute(self.monitors, bounds.size());

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (wx, wy) = transform.canvas_to_world(cursor_pos.x, cursor_pos.y);

                if let Some(i) = hit_test(self.monitors, wx, wy) {
                    let mon = &self.monitors[i];
                    *state = Interaction::Dragging {
                        index: i,
                        start_cursor: cursor_pos,
                        start_pos: (mon.x, mon.y),
                    };
                    Some(Action::publish(CanvasMessage::Select(i)).and_capture())
                } else {
                    *state = Interaction::None;
                    Some(Action::publish(CanvasMessage::Deselect).and_capture())
                }
            }

            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Interaction::Dragging {
                    index,
                    start_cursor,
                    start_pos,
                } = *state
                {
                    let dx = (cursor_pos.x - start_cursor.x) / transform.scale;
                    let dy = (cursor_pos.y - start_cursor.y) / transform.scale;

                    let proposed_x = start_pos.0 + dx as i32;
                    let proposed_y = start_pos.1 + dy as i32;

                    let (ew, eh) = self.monitors[index].effective_size();
                    let (snapped_x, snapped_y) = snap_position(
                        index,
                        proposed_x,
                        proposed_y,
                        ew as i32,
                        eh as i32,
                        self.monitors,
                    );

                    Some(
                        Action::publish(CanvasMessage::MoveMonitor {
                            index,
                            x: snapped_x,
                            y: snapped_y,
                        })
                        .and_capture(),
                    )
                } else {
                    None
                }
            }

            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if matches!(state, Interaction::Dragging { .. }) {
                    *state = Interaction::None;
                    Some(Action::capture())
                } else {
                    None
                }
            }

            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Interaction,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let content = self.cache.draw(renderer, bounds.size(), |frame| {
            // Background
            frame.fill_rectangle(
                Point::ORIGIN,
                bounds.size(),
                Color::from_rgb(0.08, 0.08, 0.12),
            );

            if self.monitors.is_empty() {
                frame.fill_text(canvas::Text {
                    content: "No monitors detected".to_string(),
                    position: Point::new(bounds.width / 2.0, bounds.height / 2.0),
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.5),
                    size: 16.0.into(),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center.into(),
                    ..canvas::Text::default()
                });
                return;
            }

            let transform = CanvasTransform::compute(self.monitors, bounds.size());

            for (i, mon) in self.monitors.iter().enumerate() {
                let (ew, eh) = mon.effective_size();
                let top_left = transform.world_to_canvas(mon.x as f32, mon.y as f32);
                let size = Size::new(ew as f32 * transform.scale, eh as f32 * transform.scale);

                let (cr, cg, cb) = MONITOR_COLORS[i % MONITOR_COLORS.len()];

                // Fill color: full for enabled, faded for disabled
                let alpha = if mon.enabled { 0.35 } else { 0.12 };
                let fill_color = Color::from_rgba(cr, cg, cb, alpha);

                // Border color: yellow for selected, monitor color for enabled, grey for disabled
                let border_color = if self.selected == Some(i) {
                    Color::from_rgb(0.95, 0.85, 0.15)
                } else if mon.enabled {
                    Color::from_rgba(cr, cg, cb, 0.8)
                } else {
                    Color::from_rgba(0.5, 0.5, 0.5, 0.3)
                };

                let rect = Path::rectangle(top_left, size);
                frame.fill(&rect, fill_color);

                let stroke_width = if self.selected == Some(i) { 3.0 } else { 1.5 };
                frame.stroke(
                    &rect,
                    Stroke::default()
                        .with_color(border_color)
                        .with_width(stroke_width),
                );

                // Labels
                let cx = top_left.x + size.width / 2.0;
                let cy = top_left.y + size.height / 2.0;

                let label_alpha = if mon.enabled { 1.0 } else { 0.4 };

                frame.fill_text(canvas::Text {
                    content: mon.name.clone(),
                    position: Point::new(cx, cy - 10.0),
                    color: Color::from_rgba(1.0, 1.0, 1.0, label_alpha),
                    size: 14.0.into(),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center.into(),
                    ..canvas::Text::default()
                });

                frame.fill_text(canvas::Text {
                    content: format!("{}x{}", mon.width, mon.height),
                    position: Point::new(cx, cy + 10.0),
                    color: Color::from_rgba(1.0, 1.0, 1.0, label_alpha * 0.6),
                    size: 11.0.into(),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center.into(),
                    ..canvas::Text::default()
                });
            }
        });

        vec![content]
    }

    fn mouse_interaction(
        &self,
        state: &Interaction,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match state {
            Interaction::Dragging { .. } => mouse::Interaction::Grabbing,
            Interaction::None => {
                if let Some(pos) = cursor.position_in(bounds) {
                    let transform = CanvasTransform::compute(self.monitors, bounds.size());
                    let (wx, wy) = transform.canvas_to_world(pos.x, pos.y);
                    if hit_test(self.monitors, wx, wy).is_some() {
                        return mouse::Interaction::Grab;
                    }
                }
                mouse::Interaction::default()
            }
        }
    }
}
