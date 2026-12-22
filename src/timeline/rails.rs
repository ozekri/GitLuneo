use super::list::HEIGHT;
use super::*;
use egui::epaint::CubicBezierShape;

// Geometry is in logical pixels. Keep lanes wide enough to follow by eye.
// A very wide graph scrolls horizontally instead of compressing rails together.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub width: f32,
    pub min_width: f32,
    step: f32,
}
impl Grid {
    pub fn new(lanes: usize, w: f32, compact: bool) -> Self {
        let intervals = lanes.saturating_sub(1) as f32;
        let step = ((w * 0.34 - 47.) / intervals.max(1.)).clamp(17., 28.);
        let width = 48. + intervals * step;
        // Leave room for labels, the subject and line counts even with many lanes.
        let min_text = lines::WIDTH + if compact { 270. } else { 210. };
        let min_width = if w - width < min_text {
            width + min_text + 60.
        } else {
            0.
        };
        Self {
            width,
            min_width,
            step,
        }
    }
    pub fn wide(&self) -> bool {
        self.min_width > 0.
    }
    fn x(&self, left: f32, col: usize) -> f32 {
        left + 23. + self.step * col as f32
    }
}

pub(super) struct Position {
    pub current: usize,
    pub prev: Option<usize>,
    pub next: Option<usize>,
    pub bounds: Rect,
}

// Tween positions relative to the graph, never scroll offsets. Commits and
// edges are keyed by identity, not row number. Forget off-screen entries.
#[derive(Clone, Copy, PartialEq)]
struct Sample {
    x: f32,
    color: C,
    emphasis: f32,
}
impl Sample {
    fn blend(self, to: Self, t: f32) -> Self {
        Self {
            x: lerp(self.x..=to.x, t),
            color: tint(to.color, self.color, t),
            emphasis: lerp(self.emphasis..=to.emphasis, t),
        }
    }
}

struct Transition {
    from: Sample,
    to: Sample,
    value: Sample,
    start: f64,
    seen: bool,
}
impl Transition {
    fn advance(&mut self, goal: Sample, now: f64, duration: f32, delay: f32) -> Sample {
        if goal != self.to {
            self.from = self.value;
            self.to = goal;
            self.start = now + (delay * duration) as f64;
        }
        let t = if duration <= 0. {
            1.
        } else {
            ((now - self.start) as f32 / duration).clamp(0., 1.)
        };
        self.value = if t >= 1. {
            goal
        } else {
            self.from.blend(goal, emath::easing::cubic_out(t))
        };
        self.seen = true;
        self.value
    }
}

#[derive(Default)]
pub(super) struct Motion {
    tracks: HashMap<Id, Transition>,
    time: f64,
    duration: f32,
    animating: bool,
}
impl Motion {
    fn begin(&mut self, ui: &Ui) {
        self.time = ui.input(|i| i.time);
        self.duration = ui.style().animation_time * 1.2;
        self.animating = false;
    }
    fn sample(&mut self, id: Id, goal: Sample, delay: f32) -> Sample {
        let t = self.tracks.entry(id).or_insert(Transition {
            from: goal,
            to: goal,
            value: goal,
            start: self.time,
            seen: false,
        });
        let value = t.advance(goal, self.time, self.duration, delay);
        self.animating |= value != goal;
        value
    }
    fn end(&mut self, ui: &Ui) {
        self.tracks.retain(|_, t| std::mem::take(&mut t.seen));
        if self.animating {
            ui.ctx().request_repaint();
        }
    }
}

struct Segment {
    a: Pos2,
    b: Pos2,
    ink: Sample,
}
impl Segment {
    fn bend(&self) -> bool {
        (self.a.x - self.b.x).abs() > 0.01
    }
    fn draw(&self, p: &Painter, stroke: Stroke) {
        if self.bend() {
            let d = vec2(0., (self.b.y - self.a.y) * 0.58);
            p.add(CubicBezierShape::from_points_stroke(
                [self.a, self.a + d, self.b - d, self.b],
                false,
                C::TRANSPARENT,
                stroke,
            ));
        } else {
            p.line_segment([self.a, self.b], stroke);
        }
    }
}

impl Motion {
    pub(super) fn paint(
        &mut self,
        ui: &Ui,
        (clip, grid): (Rect, Grid),
        h: &History,
        positions: &[Position],
        focus: Option<usize>,
        trace: &Trace,
    ) {
        let Some(first) = positions.first() else {
            return;
        };
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        self.begin(ui);
        let delay = |y: f32| ((y - clip.top()) / clip.height()).clamp(0., 1.) * 0.46;
        // A shared endpoint is sampled once, so every path stays attached
        // to its commit throughout a lane change.
        let mut nodes = HashMap::with_capacity(positions.len());
        for pos in positions {
            let i = pos.current;
            let row = &h.rows[i];
            let connected =
                focus.is_some_and(|k| row.parents.contains(&k) || row.children.contains(&k));
            let strength = if focus == Some(i) {
                1.
            } else if connected {
                0.5
            } else if trace.on_spine(i) {
                0.38
            } else {
                0.
            };
            let col = palette(trace.marker(i, row));
            let color = if trace.contains(i) || strength > 0. {
                col
            } else {
                tint(col, BG, 0.24)
            };
            let goal = Sample {
                x: grid.x(0., row.column),
                color,
                emphasis: strength,
            };
            let wait = if trace.on_spine(i) {
                delay(pos.bounds.center().y)
            } else {
                0.
            };
            nodes.insert(i, self.sample(Id::new(&row.id), goal, wait));
        }
        let node_x = |i: usize| {
            nodes
                .get(&i)
                .map_or_else(|| grid.x(0., h.rows[i].column), |v| v.x)
        };
        let mut segments = Vec::with_capacity(h.rails.len());
        let mut draw = |i: usize, j: usize, bounds: Rect, end_y: f32| {
            let y = bounds.center().y;
            segments.clear();
            for (rail, edge) in h.edges_after(i) {
                let child = &h.rows[edge.child];
                let parent = &h.rows[edge.parent];
                let traced = trace.color.filter(|_| {
                    trace.on_spine(edge.child)
                        && trace.on_spine(edge.parent)
                        && child.parents.first() == Some(&edge.parent)
                });
                let strong =
                    traced.is_some() || focus.is_some_and(|k| k == edge.child || k == edge.parent);
                let col = palette(traced.unwrap_or(edge.color));
                let color = if strong {
                    tint(TEXT, col, 0.14)
                } else if !trace.contains(edge.child) {
                    tint(col, BG, 0.17)
                } else if focus.is_some() || trace.start.is_some() {
                    tint(col, BG, 0.58)
                } else {
                    tint(col, BG, 0.94)
                };
                let goal = Sample {
                    x: grid.x(0., rail),
                    color,
                    emphasis: if strong { 1. } else { 0. },
                };
                let ink = self.sample(
                    Id::new((&child.id, &parent.id)),
                    goal,
                    if traced.is_some() { delay(y) } else { 0. },
                );
                let a = if edge.child == i { node_x(i) } else { ink.x };
                let b = if edge.parent == j { node_x(j) } else { ink.x };
                segments.push(Segment {
                    a: pos2(bounds.left() + a, y),
                    b: pos2(bounds.left() + b, end_y),
                    ink,
                });
            }
            segments.sort_unstable_by_key(|s: &Segment| (s.ink.emphasis > 0.5, s.bend()));
            for segment in &segments {
                let width = 2.15 + 1.05 * segment.ink.emphasis;
                if segment.bend() || segment.ink.emphasis > 0. {
                    segment.draw(&painter, Stroke::new(width + 3.5, BG));
                }
                segment.draw(&painter, Stroke::new(width, segment.ink.color));
            }
        };
        if let Some(i) = first.prev {
            draw(
                i,
                first.current,
                first.bounds.translate(vec2(0., -HEIGHT)),
                first.bounds.center().y,
            );
        }
        for (k, pos) in positions.iter().enumerate() {
            if let Some(j) = pos.next {
                let end = positions
                    .get(k + 1)
                    .map_or(pos.bounds.center().y + HEIGHT, |next| {
                        next.bounds.center().y
                    });
                draw(pos.current, j, pos.bounds, end);
            }
        }
        for pos in positions {
            let i = pos.current;
            let row = &h.rows[i];
            let ink = nodes[&i];
            let node = pos2(pos.bounds.left() + ink.x, pos.bounds.center().y);
            let merge = h.commits[&row.id].parents.len() > 1;
            let tip = !row.labels.is_empty();
            if tip {
                // A faint leader aligns the label without drawing an extra parent path.
                let end = pos.bounds.left() + grid.width - 6.;
                if end > node.x + 10. {
                    painter.line_segment(
                        [node + vec2(10., 0.), pos2(end, node.y)],
                        (1., tint(ink.color, BG, 0.22 + ink.emphasis * 0.24)),
                    );
                }
            }
            if row.truncated {
                let offset = if row.parents.is_empty() { 0. } else { 10. };
                let p = node + vec2(offset, 10.);
                painter.line_segment([p, p + vec2(0., 6.)], (1.5, DIM));
            }
            let radius = if merge {
                6.6
            } else if tip || row.children.len() > 1 {
                5.4
            } else {
                3.8
            };
            let radius = (radius + ink.emphasis * 0.95) * (pos.bounds.height() / HEIGHT).min(1.);
            if radius < 2.2 {
                continue;
            }
            if ink.emphasis > 0. {
                painter.circle_filled(
                    node,
                    radius + 2. + 4. * ink.emphasis,
                    tint(ink.color, BG, 0.23 * ink.emphasis),
                );
            }
            painter.circle_filled(node, radius + 1.55, BG);
            painter.circle_filled(node, radius, ink.color);
            if merge || tip {
                painter.circle_filled(node, radius - 2.15, BG);
                if merge {
                    painter.circle_filled(node, 2., ink.color);
                }
            }
        }
        self.end(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn motion_retargets_without_jumping_and_honors_reduced_motion() {
        let a = Sample {
            x: 22.,
            color: DIM,
            emphasis: 0.,
        };
        let b = Sample {
            x: 50.,
            color: BLUE,
            emphasis: 1.,
        };
        let mut track = Transition {
            from: a,
            to: a,
            value: a,
            start: 0.,
            seen: false,
        };
        assert!(track.advance(b, 1., 0.2, 0.25) == a);
        assert!(track.advance(b, 1.03, 0.2, 0.25) == a);
        let mid = track.advance(b, 1.12, 0.2, 0.);
        assert!(mid.x > a.x && mid.x < b.x);
        assert!(track.advance(a, 1.12, 0.2, 0.) == mid);
        assert!(track.advance(a, 1.4, 0.2, 0.) == a);
        assert!(track.advance(b, 1.4, 0., 0.5) == b);
    }
}
