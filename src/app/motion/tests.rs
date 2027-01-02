use super::*;
use egui::{Pos2, RawInput, vec2};
use std::cell::Cell;

fn input(time: f64) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(240., 200.))),
        time: Some(time),
        ..Default::default()
    }
}

#[test]
fn sliding_panel_reserves_partial_width_and_blocks_input_until_settled() {
    let ctx = Context::default();
    let draw = |time, mut open| {
        let mut width = 0.;
        let mut enabled = false;
        crate::app::test_frame(&ctx, input(time), |ui| {
            let before = ui.available_width();
            egui::Panel::right("test-panel").exact_size(120.).resizable(false)
                .show_collapsible(ui, &mut open, |ui| {
                    sliding_panel(ui, 120.);
                    enabled = ui.is_enabled();
                });
            width = before - ui.available_width();
        });
        (width, enabled)
    };
    let (full, enabled) = draw(0., true);
    assert!(enabled && full >= 119.);
    draw(0.1, false);
    let (partial, enabled) = draw(0.14, false);
    assert!(partial > 0. && partial < full && !enabled, "{partial} / {full}");
    assert_eq!(draw(0.5, false), (0., false));
    crate::app::disable_animations(&ctx);
    assert_eq!(draw(0.51, true), (full, true));
}

#[test]
fn rotating_controls_project_the_whole_face_and_settle_with_reduce_motion() {
    let ctx = Context::default();
    let render = |time, visible: bool, duration| {
        crate::app::test_frame(&ctx, input(time), |ui| {
            ui.style_mut().animation_time = duration;
            flip_settings(ui, Id::new("face"), visible.then_some(&mut ()), |ui, _| {
                let (rect, _) = ui.allocate_exact_size(vec2(200., 30.), Sense::hover());
                ui.painter().rect_filled(rect, 0, egui::Color32::WHITE);
            });
        })
    };
    render(0., false, DURATION);
    render(0.01, true, DURATION);
    let mid = render(0.09, true, DURATION);
    let mesh = mid.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Mesh(m) => Some(m), _ => None,
    }).unwrap();
    let bounds = mesh.calc_bounds();
    assert!(bounds.height() > 1. && bounds.height() < 30.);
    assert!(mesh.vertices.iter().filter(|v| v.pos.y > bounds.center().y)
        .all(|v| v.pos.x > bounds.left() && v.pos.x < bounds.right()));
    let settled = render(0.1, true, 0.);
    assert!(settled.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.height() == 30.)));
}

fn frame(ctx: &Context, time: f64, visible: bool) -> egui::FullOutput {
    crate::app::test_frame(ctx, input(time), |ui| {
        collapse(ui, Id::new("optional"), visible, |ui| {
            ui.label("Optional controls");
        });
    })
}

#[test]
fn toggle_eases_and_reduced_motion_snaps() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let render = |time: f64, target: bool| {
        let mut amount = 0.0;
        crate::app::test_frame(&ctx, input(time), |ui| amount = toggle(ui, Id::new("switch"), target));
        amount
    };
    assert_eq!(render(0.0, false), 0.0);
    assert_eq!(render(0.0, true), 0.0);
    let midpoint = render(0.08, true);
    assert!((midpoint - 0.5).abs() < 0.001, "midpoint was {midpoint}");
    assert_eq!(render(0.2, true), 1.0);
    set_reduced_motion(&ctx, true);
    assert_eq!(render(0.3, false), 0.0);
    set_reduced_motion(&ctx, false);
    assert_eq!(render(0.4, false), 0.0);
}

#[test]
fn slider_values_retarget_without_jumping() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let id = Id::new("slider");
    let render = |time: f64, target: f32, direct: bool| {
        let mut value = 0.0;
        crate::app::test_frame(&ctx, input(time), |ui| {
            if direct {
                set_value(ui, id, target);
                value = target;
            } else {
                value = super::value(ui, id, target);
            }
        });
        value
    };
    assert_eq!(render(0.0, 0.2, false), 0.2);
    assert_eq!(render(0.01, 0.8, false), 0.2);
    let moving = render(0.02, 0.8, false);
    assert!(moving > 0.2 && moving < 0.8, "value was {moving}");
    assert_eq!(render(0.03, 0.8, true), 0.8);
    assert_eq!(render(0.04, 0.8, false), 0.8);

    let before_reversal = render(0.05, 0.1, false);
    let reversal_start = render(0.06, 0.9, false);
    assert_eq!(reversal_start, before_reversal);
    let reversed = render(0.07, 0.9, false);
    assert!(reversed >= before_reversal.min(0.9) && reversed <= before_reversal.max(0.9));
    assert!((0.0..=1.0).contains(&reversed));
    set_reduced_motion(&ctx, true);
    assert_eq!(render(0.08, 0.4, false), 0.4);
    set_reduced_motion(&ctx, false);
    assert_eq!(render(0.09, 0.4, false), 0.4);
}

#[test]
fn collapse_preserves_ids_and_skips_hidden_content() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let runs = Cell::new(0);
    let render = |time: f64, visible: bool, reduced: bool| {
        set_reduced_motion(&ctx, reduced);
        let mut following = Id::NULL;
        crate::app::test_frame(&ctx, input(time), |ui| {
            collapse(ui, Id::new("optional"), visible, |ui| {
                runs.set(runs.get() + 1);
                ui.label("Optional controls");
            });
            following = ui.auto_id_with("after");
            ui.label("After");
        });
        following
    };
    let ids = [
        render(0.0, true, false),
        render(0.01, true, false),
        render(0.02, false, false),
        render(0.03, false, true),
        render(0.04, true, true),
    ];
    assert!(ids.windows(2).all(|pair| pair[0] == pair[1]), "following IDs changed: {ids:?}");
    assert_eq!(runs.get(), 3, "hidden content ran");
}

#[test]
fn collapse_salts_content_by_id() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let render = |id: Id| {
        let mut content_id = Id::NULL;
        crate::app::test_frame(&ctx, input(0.0), |ui| {
            collapse(ui, id, true, |ui| {
                content_id = ui.id();
                ui.label("Content");
            });
        });
        content_id
    };
    assert_ne!(render(Id::new("zoom-a")), render(Id::new("zoom-b")));
}

#[test]
fn columns_count_and_carry_forward() {
    assert_eq!(format_units(999, false), "9.99");
    assert_eq!(format_units(1000, false), "10");
    assert_eq!(format_units(50, false), "0.5");
    assert_eq!(format_units(5, false), "0.05");
    assert_eq!(format_units(0, true), "0");
    for column in 0..4 {
        assert_eq!(column_target(1000, column), column_target(999, column) + 1);
    }
}

#[test]
fn one_spring_column_bounces_and_settles() {
    let (stiffness, decay) = spring();
    let mut col = Column { pos: 0., vel: 0., target: 1, pending: None };
    let mut peak: f64 = 0.;
    let mut frames = 0;
    loop {
        frames += 1;
        let busy = step_column(&mut col, 1., stiffness, decay);
        peak = peak.max(col.pos);
        if !busy { break; }
        assert!(frames < 120, "column did not settle");
    }
    assert!(peak > 1.05, "expected a visible bounce, peaked at {peak}");
    assert!(frames < 60, "single step took {frames} frames");
    assert_eq!(col.pos, 1.);
    assert_eq!(col.vel, 0.);
}

#[test]
fn switching_tabs_fades_only_on_change_and_respects_reduce_motion() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    set_reduced_motion(&ctx, false);
    let render = |time, tab| {
        let mut opacity = 0.;
        crate::app::test_frame(&ctx, input(time), |ui| {
            tab_content(ui, Id::new(tab));
            opacity = ui.opacity();
        });
        opacity
    };
    assert_eq!(render(0., "cursor"), 1.);
    let start = render(0.01, "audio");
    let mid = render(0.08, "audio");
    assert!(0. < start && start < mid && mid < 1.);
    assert_eq!(render(0.25, "audio"), 1.);
    set_reduced_motion(&ctx, true);
    assert_eq!(render(0.26, "cursor"), 1.);
}

#[test]
fn carries_reach_each_column_in_turn() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    set_reduced_motion(&ctx, false);
    let id = Id::new("carry");
    let render = |time, value| {
        crate::app::test_frame(&ctx, input(time), |ui| {
            rolling_number(ui, id, ui.max_rect(), egui::Align2::CENTER_CENTER,
                value, "%", &egui::FontId::proportional(13.));
        });
        ctx.data(|d| d.get_temp::<Counter>(id.with(("counter", "%")))).unwrap()
    };
    render(0., 9.);
    let start = render(0.01, 10.);
    assert_eq!(start.columns[2].target, 10);
    assert!(start.columns[2].pos > 9. && start.columns[2].pos < 10.);
    assert_eq!(start.columns[3].target, 0);
    assert!(start.columns[3].pending.is_some());
    let waiting = render(0.04, 10.);
    assert_eq!(waiting.columns[3].target, 0);
    assert_eq!(waiting.columns[3].pos, 0.);
    let arrived = render(0.08, 10.);
    assert_eq!(arrived.columns[3].target, 1);
    assert!(arrived.columns[3].pos > 0.);
}

#[test]
fn rolling_digits_blur_and_fade_without_softening_the_unit() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    set_reduced_motion(&ctx, false);
    let render = |time, value| {
        let out = crate::app::test_frame(&ctx, input(time), |ui| {
            rolling_number(ui, Id::new("opacity"), ui.max_rect(), egui::Align2::CENTER_CENTER,
                value, "%", &egui::FontId::proportional(13.));
        });
        let mut samples = std::collections::HashMap::<String, Vec<(Pos2, u8)>>::new();
        for shape in out.shapes {
            if let egui::Shape::Text(t) = shape.shape {
                let color = t.override_text_color.unwrap_or(t.fallback_color);
                samples.entry(t.galley.text().to_owned()).or_default().push((t.pos, color.a()));
            }
        }
        samples
    };
    render(0., 34.);
    let mut now = 1. / 60.;
    let start = render(now, 35.);
    for _ in 0..4 {
        now += 1. / 60.;
    }
    let mid = render(now, 35.);
    for fixed in ["%", "3"] {
        assert_eq!(mid[fixed].len(), 1);
        let (pos, alpha) = mid[fixed][0];
        assert_eq!(pos.y, start[fixed][0].0.y);
        assert_eq!(alpha, start[fixed][0].1);
    }
    for digit in ["4", "5"] {
        let samples = &mid[digit];
        assert!(samples.iter().any(|(p, _)| p.y != samples[0].0.y), "missing blur on {digit}");
        let alpha: u32 = samples.iter().map(|(_, a)| u32::from(*a)).sum();
        assert!(alpha > 0 && alpha < u32::from(start["4"][0].1), "missing fade on {digit}");
    }
    let mut settled = false;
    for _ in 0..180 {
        now += 1. / 60.;
        if render(now, 35.).is_empty() {
            settled = true;
            break;
        }
    }
    assert!(settled, "digits did not settle");
}

#[test]
fn digits_roll_in_both_directions_and_respect_reduced_motion() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    set_reduced_motion(&ctx, false);
    let render = |time, value| {
        let output = crate::app::test_frame(&ctx, input(time), |ui| {
            rolling_number(ui, Id::new("size"), ui.max_rect(), egui::Align2::CENTER_CENTER,
                value, "%", &egui::FontId::proportional(13.));
        });
        let mut samples = std::collections::HashMap::<String, Vec<f32>>::new();
        for shape in output.shapes {
            if let egui::Shape::Text(t) = shape.shape {
                samples.entry(t.galley.text().to_owned()).or_default().push(t.pos.y);
            }
        }
        samples
    };
    assert!(render(0., 34.).is_empty());
    let mut now = 1. / 60.;
    render(now, 35.);
    for _ in 0..4 {
        now += 1. / 60.;
    }
    let up = render(now, 35.);
    let base = up["3"][0];
    assert!(up["4"].iter().any(|&y| y < base));
    assert!(up["5"].iter().any(|&y| y > base));
    let mut settled = false;
    for _ in 0..180 {
        now += 1. / 60.;
        if render(now, 35.).is_empty() {
            settled = true;
            break;
        }
    }
    assert!(settled, "upward roll did not settle");
    now += 1. / 60.;
    render(now, 34.);
    for _ in 0..4 {
        now += 1. / 60.;
    }
    let down = render(now, 34.);
    let base = down["3"][0];
    assert!(down["5"].iter().any(|&y| y > base));
    assert!(down["4"].iter().any(|&y| y < base));
    set_reduced_motion(&ctx, true);
    now += 1. / 60.;
    assert!(render(now, 99.).is_empty());
    set_reduced_motion(&ctx, false);
    now += 1. / 60.;
    assert!(render(now, 99.).is_empty());
}

#[test]
fn scrolled_camera_shadow_keeps_the_bottom_row_visible() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let mut camera = crate::project::model::CameraStyle { shadow: true, ..Default::default() };
    for frame in 0..3 {
        let output = crate::app::test_frame(&ctx, input(frame as f64), |ui| {
            egui::ScrollArea::vertical().vertical_scroll_offset(260.0).show(ui, |ui| {
                collapse(ui, Id::new("camera"), true, |ui| {
                    ui.add_space(180.0);
                    crate::app::panel::camera_shadow(ui, &mut camera);
                });
            });
        });
        if frame == 2 {
            let (row, clip) = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "Blur" =>
                    Some((Rect::from_min_size(t.pos, t.galley.size()), shape.clip_rect)),
                _ => None,
            }).expect("camera shadow Blur label");
            assert!(clip.contains_rect(row), "shadow row {row:?} clipped by {clip:?}");
        }
    }
}

#[test]
fn nested_controls_keep_the_same_spacing_as_a_single_row() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    crate::app::test_frame(&ctx, input(0.0), |ui| {
        let start = ui.cursor().top();
        ui.label("Level");
        let next = ui.cursor().top();
        collapse(ui, Id::new("audio"), true, |ui| {
            collapse(ui, Id::new("ducking"), true, |ui| {
                ui.label("Level");
            });
        });
        assert_eq!(ui.cursor().top() - next, next - start);
    });
}

#[test]
fn collapse_animates_trailing_spacing_with_height() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let id = Id::new("optional");
    let render = |time: f64, visible: bool| {
        let mut base = 0.0;
        let mut after = 0.0;
        let mut amount = 0.0;
        crate::app::test_frame(&ctx, input(time), |ui| {
            ui.label("Before");
            base = ui.cursor().top();
            collapse(ui, id, visible, |ui| {
                ui.label("Optional controls");
            });
            after = ui.cursor().top();
            amount = toggle(ui, id, visible);
        });
        (amount, after - base)
    };
    let mut samples = vec![render(0.0, true)];
    let full_height = samples[0].1;
    samples.extend([
        render(0.01, true),
        render(0.02, false),
        render(0.10, false),
        render(0.20, false),
    ]);
    for (amount, height) in samples {
        assert!((height - amount * full_height).abs() < 0.75,
            "height {height} did not track amount {amount} against {full_height}");
    }
}

#[test]
fn opening_clip_does_not_overlap_following_controls_when_content_shrinks() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let id = Id::new("optional");
    let render = |time: f64, visible: bool, tall: bool| {
        crate::app::test_frame(&ctx, input(time), |ui| {
            collapse(ui, id, visible, |ui| {
                ui.label("Content");
                if tall {
                    ui.add_space(80.0);
                }
            });
            ui.label("After");
        })
    };
    render(0.0, true, true);
    render(0.01, false, true);
    render(0.20, false, true);
    render(0.21, true, false);
    let output = render(0.22, true, false);
    let content = output.shapes.iter().find(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Content")).expect("content");
    let after = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "After" => Some(text.pos.y),
        _ => None,
    }).expect("following control");
    assert!(content.clip_rect.bottom() <= after + 0.75,
        "clip {:?} overlaps following control at {after}", content.clip_rect);
}

#[test]
fn concealing_surrenders_contained_focus() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let render = |time: f64, visible: bool| {
        crate::app::test_frame(&ctx, input(time), |ui| {
            collapse(ui, Id::new("optional"), visible, |ui| {
                let button = ui.button("Inside");
                if time == 0.0 {
                    button.request_focus();
                }
            });
        });
    };
    render(0.0, true);
    render(0.01, true);
    assert!(ctx.memory(|memory| memory.focused()).is_some());
    render(0.02, false);
    assert_eq!(ctx.memory(|memory| memory.focused()), None);
}

#[test]
fn first_visible_render_and_reduced_motion_are_immediate() {
    let ctx = Context::default();
    crate::app::theme::apply(&ctx);
    let first = frame(&ctx, 0.0, true);
    assert!(first.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Optional controls")));

    let reduced = Context::default();
    crate::app::theme::apply(&reduced);
    set_reduced_motion(&reduced, true);
    assert_eq!(reduced.style_of(egui::Theme::Light).animation_time, 0.0);
    assert_eq!(reduced.style_of(egui::Theme::Dark).animation_time, 0.0);
    assert!(frame(&reduced, 0.0, false).shapes.is_empty());
    assert!(frame(&reduced, 0.1, true).shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Optional controls")));
}
