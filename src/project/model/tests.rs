use super::*;

#[test]
fn colour_round_trip() {
    let c = Color([1, 0xab, 0xff, 0x80]);
    assert_eq!(Color::parse(&c.hex()), Some(c));
    assert_eq!(Color::parse("#ffffff"), Some(Color::WHITE));
}

#[test]
fn new_projects_start_with_the_lavender_gradient() {
    assert_eq!(
        Background::default(),
        Background::Gradient {
            angle: 90.0,
            stops: vec![(Color::rgb(182, 152, 246), 0.0), (Color::rgb(149, 197, 234), 1.0)],
        }
    );
}

#[test]
fn legacy_wallpaper_json_is_not_migrated() {
    let p: Project = serde_json::from_str(
        r#"{"name":"Legacy","style":{"background":{"type":"wallpaper","id":"aurora"}}}"#,
    )
    .unwrap();
    assert_eq!(p.style.background, Background::Wallpaper { id: "aurora".into() });
}

#[test]
fn project_round_trips_through_json() {
    let mut p = Project::default();
    p.style.background = Background::Gradient { angle: 135.0, stops: vec![(Color::BLACK, 0.0), (Color::WHITE, 1.0)] };
    p.timeline.zooms.push(Zoom { mode: ZoomMode::Manual { target: v2(0.2, 0.3) }, ..Default::default() });
    p.style.audio.voice_pitch = -1.25;
    p.style.audio.voice_warmth = 0.65;
    p.style.camera.width = 1.4;
    p.style.camera.height = 0.8;
    p.export.keyframe_interval_secs = 4;
    p.export.audio_bitrate = 96_000;
    let s = serde_json::to_string(&p).unwrap();
    let q: Project = serde_json::from_str(&s).unwrap();
    assert_eq!(p, q);
}

#[test]
fn projects_saved_with_gif_export_settings_load_as_video() {
    let json = r#"{"export":{"format":"gif","gif_loop":true,"height":480,"fps":15,"quality":"studio"}}"#;
    let p: Project = serde_json::from_str(json).unwrap();
    assert_eq!((p.export.height, p.export.fps), (480, 15));
    assert_eq!(p.export.quality, Quality::Studio);
    let saved = serde_json::to_string(&p).unwrap();
    assert!(!saved.contains("gif"), "{saved}");
}

#[test]
fn inspector_camera_dimensions_survive_the_timeline_upgrade() {
    let p: Project = serde_json::from_str(r#"{"style":{"camera":{"custom_scale":{"x":1.4,"y":0.91}}}}"#).unwrap();
    assert_eq!((p.style.camera.width, p.style.camera.height), (1.4, 0.91));
}

#[test]
fn legacy_pill_dimensions_keep_shape_and_uniform_clamp() {
    let p: Project = serde_json::from_str(
        r#"{"style":{"camera":{"shape":"pill","size":0.8,"aspect":"horizontal","custom_scale":{"x":2.0,"y":0.5}}}}"#,
    )
    .unwrap();
    let camera = p.style.camera;
    assert_eq!(camera.shape, CameraShape::Pill);
    assert!(camera.legacy_dimensions);
    assert_eq!((camera.width, camera.height), (2.0, 0.5));
    let out = v2(1920.0, 1080.0);
    let video = v2(1280.0, 720.0);
    let rect = crate::engine::camera::bubble_at(&camera, &[], out, video, 0.0, false);
    let margin = out.y * crate::engine::camera::SAFE_MARGIN;
    let frame = Rect::new(margin, margin, out.x - 2.0 * margin, out.y - 2.0 * margin);
    let fit = frame.size().shrink_to_aspect(16.0 / 9.0).mul(v2(2.0, 0.5)) * 0.8;
    let fit = fit * (frame.w / fit.x).min(frame.h / fit.y).min(1.0);
    assert_eq!((rect.w, rect.h), (fit.x, fit.y));
    assert_eq!(camera.radius(rect.w, rect.h), rect.w.min(rect.h) / 2.0);
    let saved = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Project>(&saved).unwrap(), p);
}

#[test]
fn legacy_shadow_flag_survives_project_and_preset_loads() {
    let json = r#"{"style":{"shadow":{"intensity":1.0,"angle":360.0,"distance":40.0,"blur":100.0},"camera":{"shadow":true}}}"#;
    let p: Project = serde_json::from_str(json).unwrap();
    assert!(p.style.legacy_shadows);
    assert_eq!(p.style.shadow.intensity, 1.0);
    assert_eq!(p.style.shadow.blur, 100.0);
    assert_eq!(p.style.camera.shadow_settings, CameraStyle::default().shadow_settings);
    assert_ne!(Style::default().camera.shadow_settings, Style::default().shadow);
    let saved = serde_json::to_string(&p).unwrap();
    let loaded: Project = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, p);
    assert!(loaded.style.legacy_shadows);
    let missing_style: Project = serde_json::from_str("{}").unwrap();
    assert!(missing_style.style.legacy_shadows);
    assert!(!Project::default().style.legacy_shadows);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.json");
    std::fs::write(&path, json).unwrap();
    assert!(crate::project::read_style_json(&path).unwrap().legacy_shadows);

    let independent: Project = serde_json::from_str(
        r#"{"style":{"shadow":{"intensity":1.0},"camera":{"shadow_settings":{"intensity":0.2,"angle":10.0,"distance":3.0,"blur":4.0}}}}"#,
    )
    .unwrap();
    assert!(!independent.style.legacy_shadows);
    assert_eq!(independent.style.camera.shadow_settings, Shadow { intensity: 0.2, angle: 10.0, distance: 3.0, blur: 4.0 });
}

#[test]
fn independent_shadow_conversion_preserves_appearance_at_any_scale() {
    let mut p: Project = serde_json::from_str(
        r#"{"style":{"shadow":{"intensity":1.0,"angle":360.0,"distance":40.0,"blur":100.0},"camera":{"shadow":true}}}"#,
    )
    .unwrap();
    p.style.make_camera_shadow_independent();
    assert!(!p.style.legacy_shadows);
    let camera = p.style.camera.shadow_settings;
    assert!((camera.intensity - 0.85 / 0.6).abs() < 1e-9);
    assert_eq!(camera.angle, 360.0);
    assert_eq!(camera.distance, 24.0);
    assert_eq!(camera.blur, 100.0);
    assert!((p.style.shadow.intensity - 0.85 / 0.6).abs() < 1e-9);
    for scale in [0.5, 1.0, 2.0] {
        assert!((camera.distance * scale - 40.0 * scale * 0.6).abs() < 1e-9);
        assert!((camera.blur * scale - 100.0 * scale).abs() < 1e-9);
        assert!((camera.intensity * 0.6 - 0.85).abs() < 1e-9);
        assert!((p.style.shadow.intensity * 0.6 - 0.85).abs() < 1e-9);
    }

    let mut fallback: Project = serde_json::from_str(
        r#"{"style":{"shadow":{"intensity":0.0},"camera":{"shadow":true}}}"#,
    )
    .unwrap();
    fallback.style.make_camera_shadow_independent();
    let shadow = fallback.style.camera.shadow_settings;
    assert_eq!(shadow.intensity, 0.75);
    assert_eq!(shadow.angle, 90.0);
    assert_eq!(shadow.distance, 5.184);
    assert_eq!(shadow.blur, 32.4);
    for output_height in [540.0, 1300.0, 2160.0] {
        let scale = output_height / 1080.0;
        assert!((shadow.distance * scale - output_height * 0.008 * 0.6).abs() < 1e-9);
        assert!((shadow.blur * scale - output_height * 0.03).abs() < 1e-9);
        assert!((shadow.intensity * 0.6 - 0.45).abs() < 1e-9);
    }
}

#[test]
fn missing_fields_take_defaults() {
    let p: Project = serde_json::from_str(r#"{"name":"x","style":{"padding":3}}"#).unwrap();
    assert_eq!(p.style.padding, 3.0);
    assert_eq!(p.style.corner_radius, 12.0);
    assert_eq!(p.export.fps, ExportSettings::default().fps);
    assert_eq!(p.export.height, ExportSettings::NATIVE);
    assert_eq!(p.style.audio.voice_pitch, 0.0);
    assert_eq!(p.style.audio.voice_warmth, 0.0);
    assert_eq!(p.style.camera.width, 1.0);
    assert_eq!(p.style.camera.height, 1.0);
    assert_eq!(p.export.keyframe_interval_secs, 2);
    assert_eq!(p.export.audio_bitrate, 192_000);
}

#[test]
fn rounded_camera_shape_is_rightmost() {
    assert_eq!(CameraShape::ALL.last(), Some(&CameraShape::Rounded));
}

#[test]
fn bitrate_formula() {
    let e = ExportSettings { height: 1080, fps: 60, ..Default::default() };
    assert_eq!(e.bitrate(1920, 1080, 10.0), (1920.0 * 1080.0 * 60.0 * 0.05) as u64);
    // Fit to 10 MB over 20 s: ~3.84 Mbit/s total minus audio.
    let t = ExportSettings { target_mb: Some(10), ..e };
    assert_eq!(t.bitrate(1920, 1080, 20.0), (10.0 * 8e6 * 0.96 / 20.0 - ExportSettings::AUDIO_BPS) as u64);
    assert!((t.estimate_mb(1920, 1080, 20.0) - 9.6).abs() < 0.01);

    let custom = ExportSettings { audio_bitrate: 96_000, ..t };
    let prores = ExportSettings { codec: Codec::Prores, ..custom };
    assert_eq!(prores.audio_bps(), ExportSettings::AUDIO_BPS);
    assert_eq!(custom.bitrate(1920, 1080, 20.0), (10.0 * 8e6 * 0.96 / 20.0 - 96_000.0) as u64);
    let high = ExportSettings { audio_bitrate: 384_000, ..e };
    let low = ExportSettings { audio_bitrate: 32_000, ..e };
    assert_eq!(high.encoder_audio_bitrate(), 320_000);
    assert_eq!(low.encoder_audio_bitrate(), 64_000);
    let difference = high.estimate_mb(1920, 1080, 10.0) - low.estimate_mb(1920, 1080, 10.0);
    assert!((difference - 0.32).abs() < 1e-9);
}

#[test]
fn big_exports_switch_to_hevc() {
    let e = ExportSettings::default();
    assert_eq!(e.codec_for(3840, 2160), Codec::H264);
    assert_eq!(e.codec_for(4654, 3200), Codec::Hevc);
    assert_eq!(e.codec_for(2160, 3840), Codec::H264);
    assert_eq!(ExportSettings { codec: Codec::Hevc, ..e }.codec_for(1280, 720), Codec::Hevc);
}

#[test]
fn weatherman_is_opt_in_and_round_trips_with_the_bubble() {
    let mut camera: CameraStyle = serde_json::from_str(r#"{"shape":"circle","border":3.5}"#).unwrap();
    assert!(!camera.weatherman);
    camera.weatherman = true;
    let json = serde_json::to_string(&camera).unwrap();
    let restored: CameraStyle = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, camera);
    assert_eq!(restored.shape, CameraShape::Circle);
    assert_eq!(restored.border, 3.5);
}
