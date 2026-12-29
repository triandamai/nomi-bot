use gpui::{
    canvas, div, fill, point, prelude::*, px, rgb, size, Bounds, Corners, Div, PathBuilder,
    Pixels, Point,
};

use crate::ds::shapes::{
    cached_polar_points, crew_look, AgentShapeName, AgentTone, DOT_EYE_RADIUS, EYE_Y,
    FACE_COLOR_HEX, LEFT_EYE_X, LIVE_EYE_H, LIVE_EYE_W, RIGHT_EYE_X, SHAPE_VIEW,
};
use crate::ds::tokens::CrewId;

pub fn nv_agent_shape(
    shape: AgentShapeName,
    tone: AgentTone,
    size_px: f32,
    face: bool,
) -> Div {
    let raw_points = cached_polar_points(shape);
    let paint_bg = tone.gradient_background();
    let use_pill_eyes = size_px >= 20.0;
    let step = if size_px <= 24.0 {
        3
    } else if size_px <= 40.0 {
        2
    } else {
        1
    };

    div()
        .w(px(size_px))
        .h(px(size_px))
        .flex_shrink_0()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window, _| {
                    if !bounds.intersects(&window.content_mask().bounds) {
                        return;
                    }
                    let scale = bounds.size.width / px(SHAPE_VIEW);
                    let pts: Vec<Point<Pixels>> = raw_points
                        .iter()
                        .step_by(step)
                        .map(|(x, y)| {
                            point(bounds.origin.x + px(*x * scale), bounds.origin.y + px(*y * scale))
                        })
                        .collect();

                    let mut builder = PathBuilder::fill();
                    builder.add_polygon(&pts, true);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, paint_bg);
                    }

                    if face {
                        let eye_color = rgb(FACE_COLOR_HEX);
                        let (ew, eh, er) = if use_pill_eyes {
                            (LIVE_EYE_W, LIVE_EYE_H, LIVE_EYE_W * 0.5)
                        } else {
                            (DOT_EYE_RADIUS * 2.0, DOT_EYE_RADIUS * 2.0, DOT_EYE_RADIUS)
                        };
                        let radius = Corners::all(px(er * scale));
                        for ex in [LEFT_EYE_X, RIGHT_EYE_X] {
                            let eye_bounds = Bounds {
                                origin: point(
                                    bounds.origin.x + px((ex - ew * 0.5) * scale),
                                    bounds.origin.y + px((EYE_Y - eh * 0.5) * scale),
                                ),
                                size: size(px(ew * scale), px(eh * scale)),
                            };
                            window.paint_quad(fill(eye_bounds, eye_color).corner_radii(radius));
                        }
                    }
                },
            )
            .w(px(size_px))
            .h(px(size_px)),
        )
}

pub fn nv_mascot(crew: CrewId, size_px: f32) -> Div {
    let look = crew_look(crew);
    nv_agent_shape(look.shape, look.tone, size_px, true)
}

pub fn nv_mascot_cluster(members: &[CrewId]) -> Div {
    let mut row1 = div().flex().items_center().gap(px(2.0));
    let mut row2 = div().flex().items_center().gap(px(2.0));

    let fallbacks = [CrewId::Nomi, CrewId::Koda, CrewId::Dana, CrewId::Sora];
    for (i, fallback) in fallbacks.iter().enumerate() {
        let crew = members.get(i).copied().unwrap_or(*fallback);
        let m = nv_mascot(crew, 15.0);
        if i < 2 {
            row1 = row1.child(m);
        } else {
            row2 = row2.child(m);
        }
    }

    div()
        .w(px(34.0))
        .h(px(34.0))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .child(row1)
        .child(row2)
}
