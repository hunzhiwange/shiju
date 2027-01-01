use super::*;
use std::collections::HashMap;

const GAP: f32 = 24.;
const LIMIT: usize = 6;
pub(super) const PAD: f32 = 8.;

#[derive(Clone)]
pub(super) struct Part {
    pub label: String,
    pub bounds: Rectangle,
    pub action: Option<Target>,
    pub danger: bool,
}

impl Graph {
    pub(super) fn build(
        view: &CollaborationView,
        i: I18n,
        width: f32,
        expanded: bool,
        facts: impl Fn(Option<&Attempt>) -> Facts,
        measure: impl Fn(&str, f32) -> f32,
    ) -> Self {
        let mut graph = Graph {
            run_id: String::new(),
            parts: vec![],
            edges: vec![],
            size: Size::new(width, 0.),
        };
        let Some(snapshot) = view.snapshot() else { return graph };
        let run = &snapshot.run;
        graph.run_id = run.run_id.clone();
        let nodes = view.nodes();
        let mut layers: Vec<Vec<usize>> = vec![];
        let mut indices = HashMap::new();
        let mut parents: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
        let mut depths = vec![0usize; nodes.len()];
        let info: Vec<_> = nodes.iter().map(|n| facts(Some(n))).collect();
        // Projection order is dispatch order. Never substitute the latest attempt
        // or connect two neighbours just because intervening cards are hidden.
        for (idx, n) in nodes.iter().enumerate() {
            if nodes.len() > LIMIT
                && !expanded
                && idx + 1 != nodes.len()
                && !matches!(
                    n.status,
                    Status::Running
                        | Status::Failed
                        | Status::Blocked
                        | Status::Interrupted
                        | Status::Returned
                        | Status::Cancelled
                )
                && info[idx].report != Some(Report::AwaitingApproval)
            {
                continue;
            }
            for dep in &n.dependencies {
                if let Some(&from) = indices.get(&(dep.step_id.as_str(), dep.attempt, dep.version))
                {
                    parents[idx].push(from);
                }
            }
            let depth = parents[idx].iter().map(|&p| depths[p] + 1).max().unwrap_or(0);
            depths[idx] = depth;
            if layers.len() == depth {
                layers.push(vec![]);
            }
            layers[depth].push(idx);
            indices.insert((n.step_id.as_str(), n.attempt, n.version), idx);
        }

        let rail = (width * 0.07).min(18.);
        let available = width - rail;
        let columns = (((available + GAP) / (195. + GAP)).floor() as usize).clamp(1, 3);
        // Pack linear runs horizontally. Parallel branches own their layer.
        let mut rows: Vec<Vec<usize>> = vec![];
        let mut linear = false;
        for layer in layers {
            let single = layer.len() == 1;
            if single && linear && rows.last().is_some_and(|r| r.len() < columns) {
                rows.last_mut().unwrap().extend(layer);
            } else {
                rows.extend(layer.chunks(columns).map(|c| c.to_vec()));
            }
            linear = single;
        }
        let mut cards = vec![Rectangle::with_size(Size::ZERO); nodes.len()];
        let mut bottoms = vec![0.; nodes.len()];
        let mut y = 0.;
        let mut add =
            |label: String, action: Option<Target>, danger: bool, x: f32, y: f32, w: f32| {
                let height = measure(&label, (w - 2. * PAD).max(1.)).ceil() + 2. * PAD;
                let bounds = Rectangle { x, y, width: w, height };
                graph.parts.push(Part { label, bounds, action, danger });
                height
            };
        for row in rows {
            let w = (available + GAP) / row.len() as f32 - GAP;
            let mut row_height = 0f32;
            for (col, index) in row.iter().copied().enumerate() {
                let n = &nodes[index];
                let x = rail + col as f32 * (w + GAP);
                let id = NodeId { step: n.step_id.clone(), attempt: n.attempt };
                let target = view.detail(&id.step, id.attempt);
                let detail = (info[index].public_report || target.is_some())
                    .then(|| Target::Details(id.clone()));
                let mut label = node_label(i, n, &info[index]);
                if matches!(target, Some(session_ui_types::CollaborationDetail::ChildSession(_))) {
                    label.push_str(&format!("\n↗ {}", i.__("打开子会话")));
                } else if info[index].public_report && n.phase == Phase::Plan && !n.plan.is_empty()
                {
                    label.push_str(&format!("\n▸ {}", i.__("查看计划")));
                }
                let mut height = add(label, detail, failed(n.status), x, y, w);
                if !n.evidence_refs.is_empty()
                    && view.node_actions(&id.step, id.attempt).contains(&Action::ViewEvidence)
                {
                    height += 4.;
                    height += add(
                        format!("↗ {}", i.__("展开协作证据")),
                        Some(Target::Evidence(id)),
                        false,
                        x,
                        y + height,
                        w,
                    );
                }
                cards[index] = Rectangle { x, y, width: w, height };
                row_height = row_height.max(height);
            }
            // A common bottom anchor keeps the route below the tallest card.
            for index in row {
                bottoms[index] = y + row_height;
            }
            y += row_height + GAP;
        }
        for (idx, sources) in parents.iter().enumerate() {
            for &from in sources {
                graph.edges.push(route(cards[from], cards[idx], bottoms[from], rail / 2.));
            }
        }
        let mut summary = format!("{} · {}", i.__("协作"), badge(i, run.status));
        let delivery = session_ui_types::collaboration_delivery(snapshot);
        let reported = facts(None).report.filter(|report| match report {
            Report::ReadyToTry | Report::Accepted | Report::Verified => {
                delivery == Some("verified")
            }
            Report::AwaitingApproval => {
                nodes.iter().any(|n| n.awaiting_approval && n.status == Status::Running)
            }
            Report::Unverified => true,
        });
        if let Some(report) = reported {
            append_report(&mut summary, i, Some(report));
        } else if let Some(code) = delivery {
            summary.push_str(&format!(" · {}", chat::collaboration_status(i, code)));
        }
        append_error(&mut summary, i, run.error);
        if !run.summary.trim().is_empty() {
            summary.push_str(&format!("\n{}", session_ui_types::collaboration_line(&run.summary)));
        }
        let actions = view.actions();
        y += add(
            summary,
            actions.contains(&Action::ViewDetails).then_some(Target::Summary),
            failed(run.status),
            rail,
            y,
            available,
        );
        if nodes.len() > LIMIT {
            y += 6.;
            let title = if expanded { i.__("收起") } else { i.__("展开") };
            y += add(
                format!("{title} ({})", nodes.len()),
                Some(Target::Expand(!expanded)),
                false,
                rail,
                y,
                available,
            );
        }
        if actions.contains(&Action::Stop) {
            y += 6.;
            y += add(
                format!("■ {}", i.__("停止本次协作")),
                Some(Target::Stop),
                true,
                rail,
                y,
                available,
            );
        }
        graph.size.height = y;
        graph
    }

    pub(super) fn hit(&self, p: Point) -> Option<&Target> {
        self.parts.iter().find(|part| part.bounds.contains(p))?.action.as_ref()
    }
}

fn route(a: Rectangle, b: Rectangle, bottom: f32, rail: f32) -> Vec<Point> {
    if a.y == b.y && b.x - a.x - a.width > GAP + 1. {
        let y = bottom + GAP / 2.;
        return vec![
            Point::new(a.center_x(), a.y + a.height),
            Point::new(a.center_x(), y),
            Point::new(b.center_x(), y),
            Point::new(b.center_x(), b.y + b.height),
        ];
    }
    if a.y == b.y {
        let y = a.y + 16.;
        return vec![Point::new(a.x + a.width, y), Point::new(b.x, y)];
    }
    let start = Point::new(a.center_x(), a.y + a.height);
    let end = Point::new(b.center_x(), b.y);
    let exit = bottom + GAP / 3.;
    let entry = b.y - GAP / 3.;
    let mut points = vec![start, Point::new(start.x, exit)];
    if b.y - bottom > GAP + 1. {
        points.extend([Point::new(rail, exit), Point::new(rail, entry)]);
    } else {
        points.push(Point::new(end.x, exit));
    }
    points.extend([Point::new(end.x, entry), end]);
    points
}
