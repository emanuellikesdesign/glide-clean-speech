//! Floating native AppKit teleprompter panel:
//! - Invisible to screen recordings (`NSWindowSharingType::None` + SCK exclusion)
//! - Translucent rounded background with adjustable opacity and blur
//! - Placeable in the Notch, any screen corner, or floating anywhere
//! - Script markup shown as badges, with a word-level tracking indicator
//! - Smooth scrolling with fades at its edges; the line being read stays clear of them
//! - Hands-free voice-activity gating (scrolls when you speak, pauses when you stop)
//! - Integrated recording controls (timer, cancel, restart, pause/resume, stop, hide)

use std::collections::HashMap;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::*;
use objc2_quartz_core::{
    CALayer, CAGradientLayer, CAShapeLayer, CATransaction, kCALineCapRound,
};

use super::Cmd;
use super::appkit_font::{self, Weight};
use super::appkit_icons;
use super::home::script::{PACE_BADGE, PAUSE_BADGE};
use super::icons::Icon;
use crate::engine::prompter::{
    Mark, MarkKind, Placement, ScreenRect, Script, Tracker, TrackerSnapshot, default_size,
    format_duration, panel_rect, target_scroll_y,
};
use crate::util::ns;

const HEADER_H: CGFloat = 48.0;
const CONTROLS_H: CGFloat = 56.0;
const PAD_X: CGFloat = 11.0; // NSTextContainer adds another 5 pt.
/// Length of the fades above and below the script.
const FADE: CGFloat = 28.0;
/// Room above and below the script, so its first and last lines sit clear of the fades.
const TEXT_INSET: CGFloat = FADE + 8.0;
/// How far down the viewport the line being read is kept, from its top.
const FOCUS: f64 = 0.42;
/// Opacity of the microphone glow when the microphone is live but quiet,
/// and when it is at full level.
const GLOW_REST: f32 = 0.10;
const GLOW_FULL: f32 = 0.30;
/// Opacity of the outline around the status text, which sits on the glow.
const STATUS_HALO: f32 = 0.7;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GlidePrompterTarget"]
    pub struct Target;

    impl Target {
        #[unsafe(method(closePreview:))]
        fn close_preview(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::ClosePrompterPreview);
        }
        #[unsafe(method(options:))]
        fn options(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::PrompterOptions);
        }
        #[unsafe(method(opacity:))]
        fn opacity(&self, sender: &AnyObject) {
            // SAFETY: the action is only wired to an NSSlider.
            let value: f64 = unsafe { msg_send![sender, doubleValue] };
            super::push(Cmd::PrompterOpacity(value as f32));
        }
        #[unsafe(method(blur:))]
        fn blur(&self, sender: &AnyObject) {
            // SAFETY: the action is only wired to an NSSlider.
            let value: f64 = unsafe { msg_send![sender, doubleValue] };
            super::push(Cmd::PrompterBlur(value as f32));
        }
        #[unsafe(method(cancel:))]
        fn cancel(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::Cancel);
        }
        #[unsafe(method(restart:))]
        fn restart(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::Restart);
        }
        #[unsafe(method(togglePause:))]
        fn toggle_pause(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::TogglePause);
        }
        #[unsafe(method(stop:))]
        fn stop(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::ToggleRecording);
        }
        #[unsafe(method(hidePrompter:))]
        fn hide_prompter(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::TogglePrompter);
        }
        #[unsafe(method(cyclePlacement:))]
        fn cycle_placement(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::CyclePrompterPlacement);
        }
        #[unsafe(method(toggleAutoScroll:))]
        fn toggle_auto_scroll(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::PrompterToggleAutoScroll);
        }
        #[unsafe(method(prevWord:))]
        fn prev_word(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::PrompterStepWord(-3));
        }
        #[unsafe(method(nextWord:))]
        fn next_word(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::PrompterStepWord(3));
        }
        #[unsafe(method(resetScript:))]
        fn reset_script(&self, _s: Option<&AnyObject>) {
            super::push(Cmd::PrompterReset);
        }
    }
);

define_class!(
    /// Transparent rounded container that lets the user drag the panel anywhere.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GlidePrompterBackground"]
    pub struct Background;

    impl Background {
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            true
        }
    }
);

/// The window's tint and hairline border as a picture for a layer: AppKit
/// draws this reliably where it would not paint the layer's own color.
fn tint_image(size: CGSize, shade: CGFloat, alpha: CGFloat) -> Retained<NSImage> {
    NSImage::imageWithSize_flipped_drawingHandler(size, false, &RcBlock::new(move |bounds: NSRect| -> Bool {
        let fill = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, 14.0, 14.0);
        NSColor::colorWithWhite_alpha(shade, alpha).setFill();
        fill.fill();
        let edge = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            CGRect::new(
                CGPoint::new(bounds.origin.x + 0.5, bounds.origin.y + 0.5),
                CGSize::new(bounds.size.width - 1.0, bounds.size.height - 1.0),
            ),
            13.5,
            13.5,
        );
        edge.setLineWidth(1.0);
        NSColor::colorWithWhite_alpha(1.0, 0.14).setStroke();
        edge.stroke();
        true.into()
    }))
}

/// A soft yellow glow as a picture for a layer: capsules that shrink
/// towards the middle, so it is brightest over the text and fades at its
/// ends. Its peak is a little under full opacity, which the layer's own
/// opacity (the microphone level) then scales.
fn glow_image(size: CGSize) -> Retained<NSImage> {
    NSImage::imageWithSize_flipped_drawingHandler(size, false, &RcBlock::new(move |bounds: NSRect| -> Bool {
        let tint = |alpha: CGFloat| NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 218.0 / 255.0, 51.0 / 255.0, alpha);
        const STEPS: usize = 6;
        for step in 0..STEPS {
            let left = 1.0 - step as CGFloat / STEPS as CGFloat;
            let inset = (1.0 - left) * (bounds.size.height / 2.0 - 1.0);
            let capsule = CGRect::new(
                CGPoint::new(bounds.origin.x + inset, bounds.origin.y + inset),
                CGSize::new(bounds.size.width - 2.0 * inset, bounds.size.height - 2.0 * inset),
            );
            let radius = capsule.size.height / 2.0;
            tint(0.3 * left * left.sqrt()).setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(capsule, radius, radius).fill();
        }
        true.into()
    }))
}

fn cg(c: &NSColor) -> Retained<CGColor> {
    c.CGColor()
}

/// Colors as the array Core Animation takes.
fn cg_colors(colors: &[Retained<CGColor>]) -> Retained<NSArray<AnyObject>> {
    // SAFETY: a Core Foundation color is an Objective-C object.
    let objects: Vec<&AnyObject> = colors
        .iter()
        .map(|c| unsafe { &*(c.as_ref() as *const CGColor as *const AnyObject) })
        .collect();
    NSArray::from_slice(&objects)
}

fn rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn button(
    title: &str,
    tip: &str,
    action: Sel,
    target: &Target,
    frame: CGRect,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    // SAFETY: target outlives the button (both owned by Prompter).
    let b = unsafe {
        NSButton::buttonWithTitle_target_action(&ns(title), Some(target), Some(action), mtm)
    };
    b.setBezelStyle(NSBezelStyle::AccessoryBarAction);
    b.setFont(Some(&appkit_font::font(13., Weight::Medium)));
    b.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.88)));
    b.setToolTip(Some(&ns(tip)));
    b.setFrame(frame);
    super::macos::button_cursor(&b, mtm);
    b
}

fn pulse(layer: &AnyObject, on: bool) {
    // SAFETY: CALayer / CABasicAnimation messages with matching types.
    unsafe {
        let key = ns("pulse");
        if !on || crate::hw::light() {
            let _: () = msg_send![layer, removeAnimationForKey: &*key];
            return;
        }
        let Some(cls) = AnyClass::get(c"CABasicAnimation") else {
            return;
        };
        let anim: Retained<AnyObject> = msg_send![cls, animationWithKeyPath: &*ns("opacity")];
        let _: () = msg_send![&*anim, setFromValue: &*NSNumber::new_f64(1.0)];
        let _: () = msg_send![&*anim, setToValue: &*NSNumber::new_f64(0.3)];
        let _: () = msg_send![&*anim, setDuration: 0.85f64];
        let _: () = msg_send![&*anim, setAutoreverses: true];
        let _: () = msg_send![&*anim, setRepeatCount: f32::INFINITY];
        let _: () = msg_send![layer, addAnimation: &*anim, forKey: &*key];
    }
}

/// Query the target screen's full frame, visible frame, and notch inset (in points).
fn screen_metrics(mtm: MainThreadMarker, display: u32) -> (ScreenRect, ScreenRect, f64) {
    let screens = NSScreen::screens(mtm);
    let id_of = |s: &NSScreen| -> Option<u32> {
        let n = s.deviceDescription().objectForKey(&ns("NSScreenNumber"))?;
        n.downcast::<NSNumber>().ok().map(|n| n.unsignedIntValue())
    };
    let screen = screens
        .iter()
        .find(|s| display != 0 && id_of(s) == Some(display))
        .or_else(|| screens.iter().next());
    let Some(s) = screen else {
        let f = ScreenRect::new(0.0, 0.0, 1440.0, 900.0);
        return (f, f, 0.0);
    };
    let f = s.frame();
    let v = s.visibleFrame();
    // macOS 12+ reports the notch height via safeAreaInsets.top.
    let notch_top: f64 = unsafe {
        let insets: NSEdgeInsets = msg_send![&*s, safeAreaInsets];
        insets.top
    };
    (
        ScreenRect::new(f.origin.x, f.origin.y, f.size.width, f.size.height),
        ScreenRect::new(v.origin.x, v.origin.y, v.size.width, v.size.height),
        notch_top.max(0.0),
    )
}

fn move_label(placement: Placement) -> String {
    match placement.next() {
        Placement::Floating => "Float teleprompter".into(),
        next => format!("Move to {}", next.label().to_lowercase()),
    }
}

fn cue(
    s: &crate::engine::prompter::TrackerSnapshot,
    paused: bool,
    countdown: bool,
    mic: bool,
) -> String {
    if countdown {
        "Get ready".into()
    } else if paused {
        "Resume when ready".into()
    } else if s.total_words == 0 {
        "No script".into()
    } else if s.word_index + 1 == s.total_words {
        "Last word".into()
    } else if !s.auto_scroll {
        format!("Manual · Word {} of {}", s.word_index + 1, s.total_words)
    } else if !mic {
        "Mic unavailable · Use the arrows".into()
    } else if s.pause_remaining > 0.0 {
        format!("Pause · {}s", s.pause_remaining.ceil().max(1.0) as u64)
    } else {
        let state = if s.speaking {
            "Scrolling"
        } else {
            "Speak to scroll"
        };
        format!(
            "{state} · {} left",
            format_duration(s.remaining_secs.max(1.))
        )
    }
}

fn script_text(script: &str, preview: bool) -> &str {
    if preview && script.trim().is_empty() {
        "This is a sample script. Take a breath, look at the camera, and try reading aloud. You can adjust the text size and position as you go."
    } else {
        script
    }
}

/// An egui color as an AppKit color.
fn native(color: egui::Color32) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(color.r()) / 255.,
        f64::from(color.g()) / 255.,
        f64::from(color.b()) / 255.,
        1.,
    )
}

/// The ring around the pause button: how far it is filled, and how bright
/// its unfilled track and its fill are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ring {
    /// Where the filled part ends, from the top clockwise (`0.0..=1.0`).
    pub end: f64,
    /// Opacity of the unfilled part.
    pub track: f32,
    /// Opacity of the filled part.
    pub fill: f32,
}

/// The ring is dim until reading starts, then fills with the tracker's progress.
pub(crate) fn ring(progress: f64, started: bool) -> Ring {
    if started {
        Ring { end: progress.clamp(0.0, 1.0), track: 0.22, fill: 1.0 }
    } else {
        Ring { end: 0.0, track: 0.14, fill: 0.0 }
    }
}

/// Opacity of the glow behind the status text. It brightens with the live
/// microphone level while the microphone is live and tracking, and goes
/// out when it is muted, unavailable or not tracking.
pub(crate) fn glow_alpha(level: f32, live: bool) -> f32 {
    if !live {
        return 0.0;
    }
    // Speech is around 0.05 RMS and up; the square root keeps quiet speech visible.
    let loud = (level.clamp(0.0, 0.25) / 0.25).sqrt();
    GLOW_REST + (GLOW_FULL - GLOW_REST) * loud
}

/// Opacity of the dark outline around the window's white text. The more
/// see-through the window, the more a bright or busy desktop needs it.
pub(crate) fn halo(opacity: f32) -> f32 {
    0.9 * ((0.6 - opacity) / 0.35).clamp(0.0, 1.0)
}

/// The color behind the window's text: the desktop (`backdrop`, opaque, as
/// sRGB in `0..1`) seen through the window's tint, with the glow over it.
/// It is the model the contrast test checks the window's paint against.
#[cfg(test)]
fn behind(backdrop: [f32; 3], opacity: f32, glow: f32) -> [f32; 3] {
    let over = |under: [f32; 3], top: [f32; 3], alpha: f32| {
        std::array::from_fn(|i| under[i] + (top[i] - under[i]) * alpha)
    };
    // The window is tinted with white at 12 % brightness.
    let panel = over(backdrop, [0.12, 0.12, 0.12], opacity.clamp(0.25, 0.95));
    over(panel, [1.0, 218.0 / 255.0, 51.0 / 255.0], glow)
}

/// The part of the viewport that the fades leave clear.
#[cfg(test)]
fn fade_free(viewport: CGFloat) -> std::ops::Range<CGFloat> {
    FADE..(viewport - FADE).max(FADE)
}

/// Whether the line being read stays clear of both fades when the viewport
/// is `viewport` points tall and a line is `line_height` points tall. The
/// scroll keeps that line at `FOCUS` of the viewport.
#[cfg(test)]
fn line_clear_of_fades(line_height: CGFloat, viewport: CGFloat) -> bool {
    let center = viewport * FOCUS;
    let free = fade_free(viewport);
    center - line_height / 2.0 >= free.start && center + line_height / 2.0 <= free.end
}

/// Change layers, animated over `secs` seconds unless Reduce Motion is on.
fn animate(secs: f64, change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(super::macos::prefers_reduced_motion());
    CATransaction::setAnimationDuration(secs);
    change();
    CATransaction::commit();
}

/// A capsule outline that starts at its top center and runs clockwise.
/// `line` is the stroke's width, which the outline keeps inside `bounds`.
fn capsule(bounds: CGRect, line: CGFloat) -> Option<CFRetained<CGPath>> {
    let half = line / 2.0;
    let rect = CGRect {
        origin: CGPoint::new(bounds.origin.x + half, bounds.origin.y + half),
        size: CGSize::new(bounds.size.width - line, bounds.size.height - line),
    };
    if rect.size.width < 0.0 || rect.size.height < 0.0 {
        return None;
    }
    let radius = rect.size.height / 2.0;
    let (min_x, max_x) = (rect.origin.x, rect.origin.x + rect.size.width);
    let (min_y, max_y) = (rect.origin.y, rect.origin.y + rect.size.height);
    let path = CGMutablePath::new();
    let arc = |x: CGFloat, y: CGFloat, from: CGFloat, to: CGFloat| {
        // SAFETY: the transform pointer is null.
        unsafe { CGMutablePath::add_arc(Some(&path), std::ptr::null(), x, y, radius, from, to, true) };
    };
    // SAFETY: the transform pointer is null.
    unsafe { CGMutablePath::move_to_point(Some(&path), std::ptr::null(), rect.origin.x + radius, max_y) };
    // Over the top right corner, then down, along the bottom and back up.
    arc(max_x - radius, max_y - radius, std::f64::consts::FRAC_PI_2, 0.0);
    arc(max_x - radius, min_y + radius, 0.0, -std::f64::consts::FRAC_PI_2);
    arc(min_x + radius, min_y + radius, -std::f64::consts::FRAC_PI_2, -std::f64::consts::PI);
    arc(min_x + radius, max_y - radius, std::f64::consts::PI, std::f64::consts::FRAC_PI_2);
    CGMutablePath::close_subpath(Some(&path));
    CGPath::new_copy(Some(&path))
}

pub struct Prompter {
    preview: bool,
    panel: Retained<NSPanel>,
    status_label: Retained<NSTextField>,
    /// The view that shows the soft glow behind the status text.
    glow_view: Retained<Background>,
    /// The window's tint, over its blur and under everything drawn in it.
    tint: Retained<Background>,
    /// The size of the window, for the tint and glow pictures.
    size: CGSize,
    /// The layer that blurs the desktop and the filter that sets how much
    /// (`None` when this macOS has no backdrop blur). The layer is in the
    /// window only while `blurring`.
    backdrop: Option<(Retained<CALayer>, Retained<AnyObject>)>,
    blurring: bool,
    opacity: f32,
    /// Capsule around the pause button: its dim track and the part filled
    /// as the script is read.
    ring: Retained<CAShapeLayer>,
    ring_fill: Retained<CAShapeLayer>,
    ring_view: Retained<Background>,
    options: Retained<NSView>,
    options_btn: Retained<NSButton>,
    opacity_slider: Retained<NSSlider>,
    blur_slider: Retained<NSSlider>,
    opacity_value: Retained<NSTextField>,
    blur_value: Retained<NSTextField>,
    scroll: Retained<NSScrollView>,
    prev: Retained<NSButton>,
    beginning: Retained<NSButton>,
    next: Retained<NSButton>,
    mic_available: bool,
    place_btn: Retained<NSButton>,
    auto_btn: Retained<NSButton>,
    text_view: Retained<NSTextView>,
    /// Badge images by label and text size.
    pills: HashMap<(String, u32), Retained<NSImage>>,
    rec_dot: Retained<NSView>,
    timer: Retained<NSTextField>,
    pause_btn: Retained<NSButton>,
    restart_btn: Retained<NSButton>,
    stop_btn: Retained<NSButton>,
    cancel_btn: Retained<NSButton>,
    _target: Retained<Target>,
    display: u32,
    placement: Placement,
    font_size: f64,
    tracker: Tracker,
    last_word: Option<usize>,
    last_speaking: Option<bool>,
    last_auto: Option<bool>,
    last_clock: String,
    last_paused: bool,
    pause_hint: String,
    last_countdown: Option<u64>,
    last_glow: Option<f32>,
    last_ring: Option<Ring>,
    visible: bool,
}

impl Prompter {
    pub fn new(
        mtm: MainThreadMarker,
        display: u32,
        settings: &super::home::TeleprompterSettings,
        stop_hint: &str,
        pause_hint: &str,
        preview: bool,
    ) -> Prompter {
        let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
        let placement = settings.placement_enum();
        let (full, vis, notch_top) = screen_metrics(mtm, display);
        let size = default_size(placement);
        let frame = panel_rect(
            placement,
            full,
            vis,
            notch_top,
            size,
            settings.custom_origin,
        );
        let (w, h) = (frame.w, frame.h);

        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(frame.x, frame.y, w, h),
            style,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: plain configuration of an owned panel.
        unsafe {
            panel.setReleasedWhenClosed(false);
            panel.setFloatingPanel(true);
            panel.setBecomesKeyOnlyIfNeeded(true);
            panel.setHidesOnDeactivate(false);
            panel.setLevel(NSStatusWindowLevel);
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            panel.setHasShadow(true);
            panel.setMovableByWindowBackground(true);
            if std::env::var_os("GLIDE_SELFTEST_SHOTS").is_none() {
                panel.setSharingType(NSWindowSharingType::None);
            }
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            if let Some(dark) = NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua) {
                panel.setAppearance(Some(&dark));
            }
        }

        // Translucent dark rounded container, clipped to its corners.
        let bg: Retained<Background> =
            unsafe { msg_send![Background::alloc(mtm), initWithFrame: rect(0.0, 0.0, w, h)] };
        bg.setWantsLayer(true);
        if let Some(l) = bg.layer() {
            l.setCornerRadius(14.0);
            l.setMasksToBounds(true);
        }
        let whole = rect(0.0, 0.0, w, h);
        // Each is a view under everything drawn in the window, showing a
        // picture. The blur of the desktop goes under the tint, in the
        // container's own layer.
        let tint: Retained<Background> = unsafe { msg_send![Background::alloc(mtm), initWithFrame: whole] };
        tint.setWantsLayer(true);
        if let Some(l) = tint.layer() {
            // SAFETY: an image is a valid layer contents.
            unsafe { l.setContents(Some(&tint_image(CGSize::new(w, h), 0.12, 1.0))) };
        }
        let glow_view: Retained<Background> =
            unsafe { msg_send![Background::alloc(mtm), initWithFrame: rect(2.0, h - HEADER_H + 2.0, 120.0, 44.0)] };
        glow_view.setWantsLayer(true);
        if let Some(l) = glow_view.layer() {
            l.setOpacity(0.0);
        }
        let backdrop = backdrop(whole);
        panel.setContentView(Some(&bg));

        // Top header bar.
        let header_y = h - HEADER_H;
        let status_label = NSTextField::labelWithString(&ns(""), mtm);
        status_label.setFont(Some(&appkit_font::font(13.0, Weight::Medium)));
        status_label.setTextColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.88)));
        status_label.setFrame(rect(14., header_y + 15., w - 228., 18.));
        bg.addSubview(&status_label);
        bg.addSubview_positioned_relativeTo(&glow_view, NSWindowOrderingMode::Below, Some(&status_label));
        bg.addSubview_positioned_relativeTo(&tint, NSWindowOrderingMode::Below, Some(&glow_view));

        let top = |offset| rect(w - offset, header_y + 9., 30., 30.);
        let icon_button = |icon, tip, action, frame| {
            let b = button("", tip, action, &target, frame, mtm);
            b.setImage(appkit_icons::image(icon, tip, 12.).as_deref());
            b.setImagePosition(NSCellImagePosition::ImageOnly);
            if matches!(icon, Icon::AngleLeft | Icon::AngleRight | Icon::SkipBackward) {
                b.setBezelStyle(NSBezelStyle::FlexiblePush);
            } else {
                b.setShowsBorderOnlyWhileMouseInside(true);
            }
            b.setAccessibilityLabel(Some(&ns(tip)));
            bg.addSubview(&b);
            b
        };
        let beginning = icon_button(Icon::SkipBackward, "Return to first word", sel!(resetScript:), top(204.));
        let prev = icon_button(
            Icon::AngleLeft,
            "Back 3 words",
            sel!(prevWord:),
            top(170.),
        );
        let next = icon_button(
            Icon::AngleRight,
            "Forward 3 words",
            sel!(nextWord:),
            top(136.),
        );
        let options_btn = button(
            "Options",
            "Script and recording options",
            sel!(options:),
            &target,
            rect(w - 90., header_y + 9., 74., 30.),
            mtm,
        );
        bg.addSubview(&options_btn);

        // Script viewport between header and controls.
        let body_h = (h - HEADER_H - CONTROLS_H).max(60.0);
        let scroll_view =
            NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(0.0, CONTROLS_H, w, body_h));
        scroll_view.setBorderType(NSBorderType::NoBorder);
        scroll_view.setDrawsBackground(false);
        scroll_view.setHasVerticalScroller(false);
        scroll_view.setHasHorizontalScroller(false);

        let text_view =
            NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, w, body_h));
        text_view.setEditable(false);
        text_view.setSelectable(false);
        text_view.setDrawsBackground(false);
        // Room above and below the script keeps its first and last lines
        // clear of the fades at the viewport's edges.
        text_view.setTextContainerInset(NSSize::new(PAD_X, TEXT_INSET));
        text_view.setHorizontallyResizable(false);
        text_view.setVerticallyResizable(true);
        // SAFETY: the newly created text view owns its default text system.
        if let Some(container) = unsafe { text_view.textContainer() } {
            container.setWidthTracksTextView(true);
        }
        scroll_view.setDocumentView(Some(&text_view));
        // Lines fade out as they reach the top and bottom edges. A mask
        // fades the text itself, so the window stays as translucent as set.
        let fade = CAGradientLayer::layer();
        fade.setFrame(scroll_view.frame());
        let colors = cg_colors(&[
            cg(&NSColor::clearColor()),
            cg(&NSColor::whiteColor()),
            cg(&NSColor::whiteColor()),
            cg(&NSColor::clearColor()),
        ]);
        // SAFETY: an array of colors, as the method expects.
        unsafe { fade.setColors(Some(&colors)) };
        fade.setStartPoint(CGPoint::new(0.5, 0.0));
        fade.setEndPoint(CGPoint::new(0.5, 1.0));
        let share = (FADE / body_h).clamp(0.0, 0.5);
        let (start, faded, clear_again, end) =
            (NSNumber::new_f64(0.0), NSNumber::new_f64(share), NSNumber::new_f64(1.0 - share), NSNumber::new_f64(1.0));
        fade.setLocations(Some(&NSArray::from_slice(&[&*start, &*faded, &*clear_again, &*end])));
        if let Some(l) = scroll_view.layer() {
            // SAFETY: the fade outlives the scroll view (both are owned by the panel's content view).
            unsafe { l.setMask(Some(&fade)) };
        }
        bg.addSubview(&scroll_view);

        // Keep secondary commands inside the excluded panel. A separate menu
        // window could appear in a capture already in progress.
        let options = NSView::initWithFrame(NSView::alloc(mtm), scroll_view.frame());
        let col = (w - 40.) / 2.;
        // Four rows of controls, from the top.
        let row_y = |row: CGFloat| body_h - 33. - row * 36.;
        let option = |title: &str, action, x, row: CGFloat| {
            let b = button(
                title,
                title,
                action,
                &target,
                rect(
                    16. + x * (col + 8.),
                    row_y(row),
                    col,
                    30.,
                ),
                mtm,
            );
            if row >= 2. {
                b.setContentTintColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
                    1., 0.65, 0.62, 1.,
                )));
            }
            options.addSubview(&b);
            b
        };
        let text_color = NSColor::colorWithWhite_alpha(1.0, 0.88);
        // Opacity and blur while reading: a label, a slider and its value.
        let appearance = |title: &str, action: Sel, value: f64, unit: &str, x: CGFloat| {
            let left = 16. + x * (col + 8.);
            let y = row_y(1.);
            let label = NSTextField::labelWithString(&ns(title), mtm);
            label.setFont(Some(&appkit_font::font(13., Weight::Medium)));
            label.setTextColor(Some(&text_color));
            label.setFrame(rect(left, y + 7., 56., 16.));
            options.addSubview(&label);
            let slider = NSSlider::initWithFrame(
                NSSlider::alloc(mtm),
                rect(left + 58., y + 9., col - 58. - 46., 12.),
            );
            slider.setControlSize(NSControlSize::Mini);
            slider.setContinuous(true);
            // SAFETY: the target outlives the slider (both are owned by the prompter).
            unsafe {
                slider.setTarget(Some(&target));
                slider.setAction(Some(action));
            }
            slider.setDoubleValue(value);
            options.addSubview(&slider);
            let shown = NSTextField::labelWithString(&ns(&format!("{value}{unit}")), mtm);
            shown.setFont(Some(&appkit_font::font(13., Weight::Medium)));
            shown.setTextColor(Some(&text_color));
            shown.setAlignment(NSTextAlignment::Right);
            shown.setFrame(rect(left + col - 44., y + 7., 44., 16.));
            options.addSubview(&shown);
            (slider, shown)
        };
        let auto_btn = option("Use manual scrolling", sel!(toggleAutoScroll:), 0., 0.);
        let place_btn = option(&move_label(placement), sel!(cyclePlacement:), 1., 0.);
        let (opacity_slider, opacity_value) = appearance(
            "Opacity",
            sel!(opacity:),
            (f64::from(settings.opacity) * 100.).round().clamp(25., 95.),
            "%",
            0.,
        );
        opacity_slider.setMinValue(25.);
        opacity_slider.setMaxValue(95.);
        opacity_slider.setAllowsTickMarkValuesOnly(true);
        let (blur_slider, blur_value) = appearance(
            "Blur",
            sel!(blur:),
            f64::from(settings.blur.clamp(0., 60.)).round(),
            " px",
            1.,
        );
        blur_slider.setMinValue(0.);
        blur_slider.setMaxValue(60.);
        blur_slider.setAllowsTickMarkValuesOnly(true);
        option("Hide teleprompter", sel!(hidePrompter:), 0., 2.);
        let restart_btn = option("Discard and restart recording", sel!(restart:), 1., 2.);
        option("Discard recording", sel!(cancel:), 0., 3.);
        options.setHidden(true);
        bg.addSubview(&options);

        // Integrated recording controls bar (matching RecordBar).
        let rec_dot = NSView::initWithFrame(NSView::alloc(mtm), rect(16., 24., 8., 8.));
        rec_dot.setWantsLayer(true);
        if let Some(l) = rec_dot.layer() {
            l.setCornerRadius(4.0);
            l.setBackgroundColor(Some(&cg(&NSColor::systemRedColor())));
        }
        bg.addSubview(&rec_dot);

        let timer = NSTextField::labelWithString(&ns("00:00"), mtm);
        timer.setFont(Some(&appkit_font::font(13.0, Weight::SemiBold)));
        timer.setTextColor(Some(&NSColor::whiteColor()));
        timer.setFrame(rect(30., 19., w - 226., 18.));
        bg.addSubview(&timer);

        let ctrl_y = (CONTROLS_H - 30.0) / 2.0;
        let stop_btn = unsafe {
            NSButton::buttonWithTitle_target_action(
                &ns("Stop"),
                Some(&target),
                Some(sel!(stop:)),
                mtm,
            )
        };
        stop_btn.setImage(appkit_icons::image(Icon::Stop, "Stop recording", 16.0).as_deref());
        stop_btn.setImagePosition(NSCellImagePosition::ImageLeft);
        stop_btn.setImageHugsTitle(true);
        stop_btn.setFont(Some(&appkit_font::font(13.0, Weight::SemiBold)));
        stop_btn.setBordered(false);
        stop_btn.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.15, 1.)));
        stop_btn.setToolTip(Some(&ns(&format!("Stop and edit  {stop_hint}"))));
        stop_btn.setFrame(rect(w - 100., ctrl_y, 84., 30.));
        super::macos::button_cursor(&stop_btn, mtm);
        stop_btn.setWantsLayer(true);
        if let Some(l) = stop_btn.layer() {
            l.setCornerRadius(8.);
            l.setBackgroundColor(Some(&cg(&NSColor::colorWithWhite_alpha(0.94, 1.))));
        }
        bg.addSubview(&stop_btn);
        let cancel_btn = button(
            "Cancel",
            "Cancel countdown",
            sel!(cancel:),
            &target,
            stop_btn.frame(),
            mtm,
        );
        cancel_btn.setHidden(true);
        bg.addSubview(&cancel_btn);

        let pause_btn = button(
            "Pause",
            &format!("Pause  {pause_hint}"),
            sel!(togglePause:),
            &target,
            rect(w - 192., ctrl_y, 84., 30.),
            mtm,
        );
        bg.addSubview(&pause_btn);
        // Progress runs around the pause button, just outside it, in a
        // view of its own under the button.
        let ring = CAShapeLayer::layer();
        let ring_fill = CAShapeLayer::layer();
        let (line, grow) = (2.0, 4.0);
        let around = pause_btn.frame();
        let ring_frame = rect(
            around.origin.x - grow,
            around.origin.y - grow,
            around.size.width + 2.0 * grow,
            around.size.height + 2.0 * grow,
        );
        let ring_bounds = rect(0.0, 0.0, ring_frame.size.width, ring_frame.size.height);
        for layer in [&ring, &ring_fill] {
            layer.setFrame(ring_bounds);
            if let Some(path) = capsule(ring_bounds, line) {
                layer.setPath(Some(&path));
            }
            layer.setLineWidth(line);
            // SAFETY: a static string Core Animation defines.
            layer.setLineCap(unsafe { kCALineCapRound });
            layer.setFillColor(None);
        }
        ring.setStrokeColor(Some(&cg(&NSColor::colorWithWhite_alpha(1.0, 0.14))));
        ring.setStrokeEnd(1.0);
        ring_fill.setStrokeColor(Some(&cg(&native(super::theme::YELLOW))));
        ring_fill.setStrokeEnd(0.0);
        ring.addSublayer(&ring_fill);
        let ring_view: Retained<Background> = unsafe { msg_send![Background::alloc(mtm), initWithFrame: ring_frame] };
        ring_view.setWantsLayer(true);
        if let Some(l) = ring_view.layer() {
            l.addSublayer(&ring);
        }
        bg.addSubview_positioned_relativeTo(&ring_view, NSWindowOrderingMode::Below, Some(&pause_btn));

        if preview {
            for b in [&pause_btn, &stop_btn, &options_btn] {
                b.setHidden(true);
            }
            ring_view.setHidden(true);
            rec_dot.setHidden(true);
            timer.setFrame(rect(14., 19., w - 158., 18.));
            timer.setStringValue(&ns("Preview · Not recording"));
            prev.setFrame(top(80.));
            next.setFrame(top(46.));
            beginning.setFrame(top(114.));
            let close = button(
                "Close",
                "Close teleprompter preview",
                sel!(closePreview:),
                &target,
                rect(w - 90., ctrl_y, 74., 30.),
                mtm,
            );
            bg.addSubview(&close);
        }
        let tracker = Tracker::new(
            script_text(&settings.script, preview),
            settings.wpm as f64,
            settings.auto_scroll,
        );

        let mut p = Prompter {
            preview,
            panel,
            status_label,
            glow_view,
            tint,
            size: CGSize::new(w, h),
            backdrop,
            blurring: false,
            opacity: settings.opacity.clamp(0.25, 0.95),
            ring,
            ring_fill,
            ring_view,
            options,
            options_btn,
            opacity_slider,
            blur_slider,
            opacity_value,
            blur_value,
            scroll: scroll_view,
            prev,
            beginning,
            next,
            mic_available: true,
            place_btn,
            auto_btn,
            text_view,
            pills: HashMap::new(),
            rec_dot,
            timer,
            pause_btn,
            restart_btn,
            stop_btn,
            cancel_btn,
            _target: target,
            display,
            placement,
            font_size: (settings.font_size as f64).clamp(14.0, 34.0),
            tracker,
            last_word: None,
            last_speaking: None,
            last_auto: None,
            last_clock: String::new(),
            last_paused: false,
            pause_hint: pause_hint.to_owned(),
            last_countdown: None,
            last_glow: None,
            last_ring: None,
            visible: true,
        };
        p.set_opacity(settings.opacity);
        p.set_blur(settings.blur);
        p.render_script(true);
        p.update_status();
        p.panel.orderFrontRegardless();
        p
    }

    pub fn is_preview(&self) -> bool {
        self.preview
    }

    /// Update an existing rehearsal in place so sliders don't reset the reader.
    /// Returns whether the microphone meter needs to change.
    pub fn update_preview(&mut self, settings: &super::home::TeleprompterSettings) -> bool {
        assert!(self.preview);
        let changed = self.tracker.auto_scroll != settings.auto_scroll;
        self.tracker.set_auto_scroll(settings.auto_scroll);
        self.tracker.set_wpm(settings.wpm.into());
        let text = script_text(&settings.script, true);
        if self.tracker.script().text != text {
            self.tracker.set_script(text);
            self.tracker.reset();
        }
        self.font_size = f64::from(settings.font_size).clamp(14., 34.);
        self.set_opacity(settings.opacity);
        self.set_blur(settings.blur);
        if self.placement != settings.placement_enum() {
            self.set_placement(settings.placement_enum(), settings.custom_origin);
        } else {
            self.render_script(true);
        }
        self.last_word = None;
        self.update_status();
        changed
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, show: bool) {
        self.close_options();
        self.visible = show;
        if show {
            self.panel.orderFrontRegardless();
        } else {
            self.panel.orderOut(None);
        }
    }

    pub fn placement(&self) -> Placement {
        self.placement
    }

    pub fn origin(&self) -> [f64; 2] {
        let o = self.panel.frame().origin;
        [o.x, o.y]
    }

    pub fn set_placement(&mut self, placement: Placement, custom_origin: Option<[f64; 2]>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        self.placement = placement;
        let (full, vis, notch_top) = screen_metrics(mtm, self.display);
        let size = default_size(placement);
        let frame = panel_rect(placement, full, vis, notch_top, size, custom_origin);
        self.panel
            .setFrame_display(rect(frame.x, frame.y, frame.w, frame.h), true);
        self.place_btn.setTitle(&ns(&move_label(placement)));
        self.place_btn.setToolTip(Some(&ns(&move_label(placement))));
        self.render_script(true);
    }

    /// Change how see-through the window is while it is open.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.25, 0.95);
        let percent = (f64::from(self.opacity) * 100.).round();
        if let Some(l) = self.tint.layer() {
            // SAFETY: an image is a valid layer contents.
            unsafe { l.setContents(Some(&tint_image(self.size, 0.12, percent / 100.))) };
        }
        self.opacity_slider.setDoubleValue(percent);
        self.opacity_value.setStringValue(&ns(&format!("{percent}%")));
        // The outline that keeps the text readable depends on it.
        self.last_speaking = None;
        self.render_script(true);
    }

    /// Change the blur of what is behind the window while it is open.
    pub fn set_blur(&mut self, blur: f32) {
        let radius = f64::from(blur.clamp(0., 60.)).round();
        self.blur_slider.setDoubleValue(radius);
        self.blur_value.setStringValue(&ns(&format!("{} px", radius as i64)));
        if let Some((_, filter)) = &self.backdrop {
            // SAFETY: the filter is a gaussian blur whose `inputRadius` key
            // was checked when it was made.
            let _: () = unsafe { msg_send![&**filter, setValue: &*NSNumber::new_f64(radius), forKey: &*ns("inputRadius")] };
        }
        let blurring = radius > 0.0 && self.backdrop.is_some();
        if blurring == self.blurring {
            return;
        }
        self.blurring = blurring;
        if let Some((layer, _)) = &self.backdrop {
            if blurring {
                // Under the tint and everything else in the window.
                if let Some(container) = self.panel.contentView().and_then(|v| v.layer()) {
                    container.insertSublayer_atIndex(layer, 0);
                }
            } else {
                layer.removeFromSuperlayer();
            }
        }
    }

    pub fn reset_script(&mut self) {
        self.close_options();
        self.tracker.reset();
        self.render_script(true);
        self.update_status();
    }

    pub fn step_word(&mut self, delta: isize) {
        self.tracker.step_word(delta);
        self.render_script(true);
        self.update_status();
    }

    pub fn toggle_options(&mut self) {
        if self.preview {
            return;
        }
        let open = self.options.isHidden();
        self.options.setHidden(!open);
        self.scroll.setHidden(open);
        self.prev.setHidden(open);
        self.beginning.setHidden(open);
        self.next.setHidden(open);
        self.options_btn
            .setTitle(&ns(if open { "Done" } else { "Options" }));
        self.last_speaking = None;
        self.update_status();
        self.options_btn.setToolTip(Some(&ns(if open {
            "Return to script"
        } else {
            "Script and recording options"
        })));
    }

    fn close_options(&mut self) {
        if !self.options.isHidden() {
            self.toggle_options();
        }
    }

    pub fn set_mic_available(&mut self, available: bool) {
        if available != self.mic_available {
            self.mic_available = available;
            self.last_speaking = None;
        }
    }

    pub fn toggle_auto_scroll(&mut self) -> bool {
        self.close_options();
        let next = !self.tracker.auto_scroll;
        self.tracker.set_auto_scroll(next);
        self.update_status();
        next
    }

    /// Feed live elapsed time, mic RMS, and recording status into the prompter.
    pub fn tick(&mut self, dt: f64, rms: f32, clock: &str, paused: bool, countdown: Option<u64>) {
        let word_changed = self.tracker.update(
            dt,
            rms,
            paused || countdown.is_some() || !self.options.isHidden(),
        );
        if word_changed || self.last_word.is_none() {
            self.render_script(false);
        }
        if !self.preview {
            self.update_controls(clock, paused, countdown);
        }
        self.update_status();
    }

    fn update_status(&mut self) {
        let snap = self.tracker.snapshot();
        self.update_glow(&snap);
        self.update_ring(&snap);
        if self.last_speaking == Some(snap.speaking)
            && self.last_auto == Some(snap.auto_scroll)
            && self.last_word == Some(snap.word_index)
        {
            return;
        }
        self.last_speaking = Some(snap.speaking);
        self.last_auto = Some(snap.auto_scroll);
        self.last_word = Some(snap.word_index);

        let tip = if snap.auto_scroll {
            "Use manual scrolling"
        } else {
            "Use voice scrolling"
        };
        self.auto_btn.setTitle(&ns(tip));
        self.auto_btn.setToolTip(Some(&ns(tip)));
        self.prev.setEnabled(snap.word_index > 0);
        self.beginning.setEnabled(snap.word_index > 0);
        self.next.setEnabled(snap.word_index + 1 < snap.total_words);
        let label = if self.options.isHidden() {
            cue(
                &snap,
                self.last_paused,
                self.last_countdown.is_some(),
                self.mic_available,
            )
        } else {
            "Teleprompter options".into()
        };
        self.status_label.setAttributedStringValue(&status_text(&label));
        // The glow covers the text and a little around it.
        let frame = self.status_label.frame();
        let glow = CGSize::new(status_width(&label) + 24.0, frame.size.height + 26.0);
        self.glow_view.setFrame(rect(frame.origin.x - 12.0, frame.origin.y - 13.0, glow.width, glow.height));
        if let Some(l) = self.glow_view.layer() {
            // SAFETY: an image is a valid layer contents.
            unsafe { l.setContents(Some(&glow_image(glow))) };
        }
    }

    /// The glow behind the status text follows the live microphone level
    /// while the microphone is live and tracking.
    fn update_glow(&mut self, snap: &TrackerSnapshot) {
        let live = self.mic_available
            && snap.auto_scroll
            && !self.last_paused
            && self.last_countdown.is_none()
            && self.options.isHidden();
        let alpha = glow_alpha(snap.level, live);
        if self.last_glow != Some(alpha) {
            self.last_glow = Some(alpha);
            if let Some(layer) = self.glow_view.layer() {
                animate(0.2, || layer.setOpacity(alpha));
            }
        }
    }

    /// The ring around the pause button fills as the script is read.
    fn update_ring(&mut self, snap: &TrackerSnapshot) {
        let ring = ring(snap.progress, snap.speaking || snap.word_index > 0);
        if self.last_ring != Some(ring) {
            self.last_ring = Some(ring);
            let (track, fill) = (&self.ring, &self.ring_fill);
            animate(0.3, || {
                track.setStrokeColor(Some(&cg(&NSColor::colorWithWhite_alpha(1.0, f64::from(ring.track)))));
                fill.setStrokeEnd(ring.end);
                fill.setOpacity(ring.fill);
            });
        }
    }

    fn update_controls(&mut self, clock: &str, paused: bool, countdown: Option<u64>) {
        if self.last_clock == clock
            && self.last_paused == paused
            && self.last_countdown == countdown
        {
            return;
        }
        let was_countdown = self.last_countdown.is_some();
        let was_paused = self.last_paused;
        self.last_clock = clock.to_string();
        self.last_paused = paused;
        self.last_countdown = countdown;

        let Some(dot) = self.rec_dot.layer() else {
            return;
        };
        if let Some(n) = countdown {
            self.last_speaking = None;
            self.timer.setStringValue(&ns(&format!("Starts in {n}")));
            dot.setBackgroundColor(Some(&cg(&NSColor::systemGrayColor())));
            pulse(&dot, false);
            self.pause_btn.setHidden(true);
            self.ring_view.setHidden(true);
            self.stop_btn.setHidden(true);
            self.restart_btn.setEnabled(false);
            self.cancel_btn.setHidden(false);
            return;
        }
        let state = if paused { "Paused" } else { "Recording" };
        self.timer.setStringValue(&ns(&format!("{state}  {clock}")));
        if was_countdown {
            self.pause_btn.setHidden(false);
            self.ring_view.setHidden(false);
            self.stop_btn.setHidden(false);
            self.restart_btn.setEnabled(true);
            self.cancel_btn.setHidden(true);
        }
        if was_countdown || paused != was_paused {
            self.last_speaking = None;
            let (color, tip) = if paused {
                (NSColor::systemOrangeColor(), "Resume")
            } else {
                (NSColor::systemRedColor(), "Pause")
            };
            dot.setBackgroundColor(Some(&cg(&color)));
            pulse(&dot, !paused);
            self.pause_btn
                .setToolTip(Some(&ns(&format!("{tip}  {}", self.pause_hint))));
            self.pause_btn.setTitle(&ns(tip));
        }
    }

    fn render_script(&mut self, force: bool) {
        let script = self.tracker.script();
        let active = self.tracker.word_index();
        if !force && self.last_word == Some(active) {
            return;
        }

        let shown = Display::new(script);
        let placeholder = "Add your script in recording setup before pressing Record.";
        let text = if script.is_empty() { placeholder } else { &shown.text };
        let attr = NSMutableAttributedString::initWithString(NSMutableAttributedString::alloc(), &ns(text));
        let full = NSRange::new(0, utf16_len(text));

        let regular = appkit_font::font(self.font_size, Weight::Regular);
        let strong = appkit_font::font(self.font_size, Weight::SemiBold);
        let upcoming_color = NSColor::colorWithWhite_alpha(1.0, 0.90);
        let past_color = NSColor::colorWithWhite_alpha(1.0, 0.56);
        let active_color = native(super::theme::ON_YELLOW);
        let active_bg = native(super::theme::YELLOW);

        let style = NSMutableParagraphStyle::new();
        style.setLineSpacing(6.0);

        unsafe {
            attr.addAttribute_value_range(NSFontAttributeName, &regular, full);
            attr.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &upcoming_color,
                full,
            );
            attr.addAttribute_value_range(NSParagraphStyleAttributeName, &style, full);
            // Over a bright or busy desktop, a thin dark outline keeps the
            // white text readable however see-through the window is.
            let outline = halo(self.opacity);
            if outline > 0.0 {
                let width = (self.font_size * 0.09).max(1.0);
                let color = NSColor::colorWithWhite_alpha(0.0, f64::from(outline));
                attr.addAttribute_value_range(NSStrokeWidthAttributeName, &NSNumber::new_f64(-width), full);
                attr.addAttribute_value_range(NSStrokeColorAttributeName, &color, full);
            }
        }

        // SAFETY: the retained text view still owns its original text system.
        let storage = unsafe { self.text_view.textStorage() };
        if !script.is_empty() {
            let active_word = &script.words[active];
            let before = shown.at(active_word.start);
            let active_range = NSRange::new(before, shown.at(active_word.end) - before);

            unsafe {
                if before > 0 {
                    attr.addAttribute_value_range(
                        NSForegroundColorAttributeName,
                        &past_color,
                        NSRange::new(0, before),
                    );
                }
                // Emphasized words are bold and in the accent color.
                for e in script.emphasis() {
                    let range = NSRange::new(shown.at(e.start), shown.at(e.end) - shown.at(e.start));
                    attr.addAttribute_value_range(NSFontAttributeName, &strong, range);
                    attr.addAttribute_value_range(NSForegroundColorAttributeName, &active_bg, range);
                }
                attr.addAttribute_value_range(
                    NSForegroundColorAttributeName,
                    &active_color,
                    active_range,
                );
                attr.addAttribute_value_range(
                    NSBackgroundColorAttributeName,
                    &active_bg,
                    active_range,
                );
            }

            // Each piece of markup is one badge.
            for (at, mark) in &shown.badges {
                let (image, size) = pill(&mut self.pills, mark, self.font_size);
                let attachment = NSTextAttachment::new();
                attachment.setImage(Some(&image));
                // Centred a little above the baseline, on the body of the text.
                attachment.setBounds(rect(
                    0.0,
                    self.font_size * 0.27 - size.height / 2.0,
                    size.width,
                    size.height,
                ));
                let badge = NSMutableAttributedString::initWithString(
                    NSMutableAttributedString::alloc(),
                    &ns("\u{FFFC}"),
                );
                unsafe {
                    badge.addAttribute_value_range(NSAttachmentAttributeName, &attachment, NSRange::new(0, 1));
                    badge.addAttribute_value_range(NSParagraphStyleAttributeName, &style, NSRange::new(0, 1));
                    attr.replaceCharactersInRange_withAttributedString(NSRange::new(*at, 1), &badge);
                }
            }

            if let Some(storage) = storage {
                storage.setAttributedString(&attr);
            }
            // Keep the line being read at its place in the viewport, clear
            // of the fades at the edges.
            // SAFETY: the text view still owns its layout manager and container.
            let (layout, container) = unsafe { (self.text_view.layoutManager(), self.text_view.textContainer()) };
            if let (Some(layout), Some(container)) = (layout, container) {
                layout.ensureLayoutForTextContainer(&container);
                let glyphs = unsafe { layout.glyphRangeForCharacterRange_actualCharacterRange(active_range, std::ptr::null_mut()) };
                // SAFETY: the effective-range pointer is null.
                let line = unsafe { layout.lineFragmentRectForGlyphAtIndex_effectiveRange(glyphs.location, std::ptr::null_mut()) };
                let clip = self.scroll.contentView();
                let viewport = clip.bounds().size.height;
                let used = layout.usedRectForTextContainer(&container);
                let content = used.origin.y + used.size.height + TEXT_INSET;
                let top = target_scroll_y(
                    line.origin.y,
                    line.size.height,
                    viewport,
                    content,
                    FOCUS,
                );
                scroll_to(&clip, CGPoint::new(0.0, top));
            }
        } else if let Some(storage) = storage {
            storage.setAttributedString(&attr);
        }
    }
}

/// The script as its text view shows it: each piece of markup replaced by
/// one attachment character, the asterisks around emphasized text left
/// out, and a way back to the original text.
struct Display<'a> {
    script: &'a Script,
    text: String,
    /// Where each badge is, in UTF-16 units of `text`, and its markup.
    badges: Vec<(usize, &'a Mark)>,
    /// Where each stretch of shown text or skipped markup starts: its byte
    /// offset in the script, its UTF-16 offset in `text`, and whether it
    /// starts markup that is skipped.
    stops: Vec<(usize, usize, bool)>,
}

impl<'a> Display<'a> {
    fn new(script: &'a Script) -> Self {
        // Skipped ranges of the script, in order: markup (shown as a badge)
        // and the asterisks around emphasized text (shown by its styling).
        let mut skips: Vec<(usize, usize, Option<&'a Mark>)> = script
            .marks()
            .iter()
            .map(|mark| (mark.start, mark.end, Some(mark)))
            .collect();
        for e in script.emphasis() {
            skips.push((e.start - 1, e.start, None));
            skips.push((e.end, e.end + 1, None));
        }
        skips.sort_by_key(|(start, _, _)| *start);

        let mut shown = Display { script, text: String::new(), badges: Vec::new(), stops: vec![(0, 0, false)] };
        let mut at = 0;
        for (start, end, mark) in skips {
            if start < at {
                continue;
            }
            shown.text.push_str(&script.text[at..start]);
            shown.stops.push((start, utf16_len(&shown.text), true));
            if let Some(mark) = mark {
                shown.badges.push((utf16_len(&shown.text), mark));
                shown.text.push('\u{FFFC}');
            }
            shown.stops.push((end, utf16_len(&shown.text), false));
            at = end;
        }
        shown.text.push_str(&script.text[at..]);
        shown
    }

    /// Where a byte of the script is shown, in UTF-16 units of `text`.
    /// A byte inside skipped markup is where that markup was.
    fn at(&self, byte: usize) -> usize {
        let index = self.stops.partition_point(|(raw, _, _)| *raw <= byte).saturating_sub(1);
        let (raw, shown, skipped) = self.stops[index];
        if skipped && self.stops.get(index + 1).is_some_and(|(end, _, _)| byte < *end) {
            return shown;
        }
        shown + utf16_len(&self.script.text[raw..byte])
    }
}

/// The status text, with the outline that keeps it readable over the glow
/// and whatever is behind the window.
fn status_text(label: &str) -> Retained<NSAttributedString> {
    let text = NSMutableAttributedString::initWithString(NSMutableAttributedString::alloc(), &ns(label));
    let full = NSRange::new(0, utf16_len(label));
    unsafe {
        text.addAttribute_value_range(NSFontAttributeName, &appkit_font::font(13.0, Weight::Medium), full);
        text.addAttribute_value_range(NSForegroundColorAttributeName, &NSColor::colorWithWhite_alpha(1.0, 0.88), full);
        // A thin dark outline keeps the text readable over the glow, whatever
        // is behind the window.
        text.addAttribute_value_range(NSStrokeWidthAttributeName, &NSNumber::new_f64(-1.2), full);
        text.addAttribute_value_range(NSStrokeColorAttributeName, &NSColor::colorWithWhite_alpha(0.0, f64::from(STATUS_HALO)), full);
    }
    Retained::into_super(text)
}

/// Text attributes as AppKit measures and draws them.
fn attributes(pairs: &[(&'static NSAttributedStringKey, &AnyObject)]) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
    let keys: Vec<&NSAttributedStringKey> = pairs.iter().map(|(key, _)| *key).collect();
    let values: Vec<&AnyObject> = pairs.iter().map(|(_, value)| *value).collect();
    NSDictionary::from_slices(&keys, &values)
}

/// How wide the status text is.
fn status_width(label: &str) -> CGFloat {
    let font = appkit_font::font(13.0, Weight::Medium);
    let color = NSColor::colorWithWhite_alpha(1.0, 0.88);
    // SAFETY: AppKit's attribute names are static strings.
    let attrs = unsafe { attributes(&[(NSFontAttributeName, &*font), (NSForegroundColorAttributeName, &*color)]) };
    // SAFETY: the dictionary holds a font and a color under their keys.
    unsafe { ns(label).sizeWithAttributes(Some(&attrs)) }.width
}

/// A badge for one piece of markup: a small rounded pill with white capital
/// letters, gray for a pause and blue for slow or fast. Images are reused
/// for the same label and text size.
fn pill(
    cache: &mut HashMap<(String, u32), Retained<NSImage>>,
    mark: &Mark,
    font_size: CGFloat,
) -> (Retained<NSImage>, CGSize) {
    let label = mark.label();
    let key = (label.clone(), font_size.round() as u32);
    if let Some(image) = cache.get(&key) {
        return (image.clone(), image.size());
    }
    let label_font = appkit_font::font((font_size * 0.56).clamp(9.0, 12.0), Weight::SemiBold);
    let letter_space = NSNumber::new_f64(0.5);
    let white = NSColor::whiteColor();
    // SAFETY: AppKit's attribute names are static strings.
    let attrs = unsafe {
        attributes(&[
            (NSFontAttributeName, &*label_font),
            (NSKernAttributeName, &*letter_space),
            (NSForegroundColorAttributeName, &*white),
        ])
    };
    let text = ns(&label);
    // SAFETY: the dictionary holds a font and a color under their keys.
    let measured = unsafe { text.sizeWithAttributes(Some(&attrs)) };
    let pad = (font_size * 0.45).clamp(5.0, 9.0);
    let size = CGSize::new((measured.width + 2.0 * pad).ceil(), (measured.height + 7.0).ceil());
    let fill = native(if matches!(mark.kind, MarkKind::Pause(_)) { PAUSE_BADGE } else { PACE_BADGE });
    let image = NSImage::imageWithSize_flipped_drawingHandler(size, false, &RcBlock::new(move |bounds: NSRect| -> Bool {
        let pill = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            bounds,
            bounds.size.height / 2.0,
            bounds.size.height / 2.0,
        );
        fill.setFill();
        pill.fill();
        let origin = CGPoint::new(
            bounds.origin.x + (bounds.size.width - measured.width) / 2.0,
            bounds.origin.y + (bounds.size.height - measured.height) / 2.0,
        );
        // SAFETY: the dictionary holds a font and a color under their keys.
        unsafe { text.drawAtPoint_withAttributes(origin, Some(&attrs)) };
        true.into()
    }));
    cache.insert(key, image.clone());
    (image, size)
}

/// The layer that blurs what is behind the window over `bounds`, and the
/// filter that sets how much. The layer is the private backdrop layer
/// AppKit builds its own vibrancy on. `None` when this macOS doesn't have
/// it, which leaves the window translucent without blur.
fn backdrop(bounds: CGRect) -> Option<(Retained<CALayer>, Retained<AnyObject>)> {
    let layer_class = AnyClass::get(c"CABackdropLayer")?;
    let filter_class = AnyClass::get(c"CAFilter")?;
    // SAFETY: both classes were just looked up, and the filter's keys are
    // checked before any value is set for one (an unknown key would throw).
    unsafe {
        let filter: Retained<AnyObject> = msg_send![filter_class, filterWithType: &*ns("gaussianBlur")];
        let keys: Retained<NSArray<NSString>> = msg_send![&*filter, inputKeys];
        let has = |key: &str| keys.iter().any(|k| k.to_string() == key);
        if !has("inputRadius") || !has("inputNormalizeEdges") {
            return None;
        }
        let _: () = msg_send![&*filter, setValue: &*NSNumber::new_f64(0.0), forKey: &*ns("inputRadius")];
        // Without this the blur stops short of the window's edges.
        let _: () = msg_send![&*filter, setValue: &*NSNumber::new_bool(true), forKey: &*ns("inputNormalizeEdges")];
        let filters = NSArray::from_slice(&[&*filter]);
        let layer: Retained<AnyObject> = msg_send![layer_class, layer];
        let _: () = msg_send![&*layer, setFrame: bounds];
        let _: () = msg_send![&*layer, setFilters: &*filters];
        Some((Retained::cast_unchecked(layer), filter))
    }
}

/// Bring the line being read to its place in the viewport, gliding there
/// unless Reduce Motion is on.
fn scroll_to(clip: &NSClipView, origin: CGPoint) {
    NSAnimationContext::runAnimationGroup(&RcBlock::new(|context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes a valid context.
        unsafe { context.as_ref() }.setDuration(if super::macos::prefers_reduced_motion() { 0.0 } else { 0.3 });
        clip.animator().setBoundsOrigin(origin);
    }));
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

#[test]
fn preview_sample_never_becomes_the_recording_script() {
    for empty in ["", " \n  "] {
        assert!(!script_text(empty, true).trim().is_empty());
        assert_eq!(script_text(empty, false), empty);
    }
    for preview in [true, false] {
        assert_eq!(script_text("My script", preview), "My script");
    }
}

#[test]
fn reading_cues_follow_the_recording_and_script() {
    let mut s = Tracker::new("One two three", 120., true).snapshot();
    assert_eq!(cue(&s, false, true, true), "Get ready");
    assert_eq!(cue(&s, true, false, true), "Resume when ready");
    assert!(cue(&s, false, false, true).starts_with("Speak to scroll"));
    assert!(cue(&s, false, false, false).contains("Use the arrows"));
    s.speaking = true;
    assert!(cue(&s, false, false, true).starts_with("Scrolling"));
    s.auto_scroll = false;
    assert_eq!(cue(&s, false, false, false), "Manual · Word 1 of 3");
    s.word_index = 2;
    assert_eq!(cue(&s, false, false, false), "Last word");
    let empty = Tracker::new("", 120., true).snapshot();
    assert_eq!(cue(&empty, false, false, true), "No script");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance([r, g, b]: [f32; 3]) -> f32 {
        let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    /// Contrast between two opaque sRGB colors.
    fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// `top` at `alpha` over `under`, as layers are composited.
    fn over(under: [f32; 3], top: [f32; 3], alpha: f32) -> [f32; 3] {
        std::array::from_fn(|i| under[i] + (top[i] - under[i]) * alpha)
    }

    #[test]
    fn ring_is_dim_until_reading_starts_then_fills_with_progress() {
        let dim = ring(0.4, false);
        assert_eq!(dim, Ring { end: 0.0, track: 0.14, fill: 0.0 });
        assert_eq!(ring(0.4, true), Ring { end: 0.4, track: 0.22, fill: 1.0 });
        assert!(dim.track < 0.22, "the ring is dim before reading starts");
        assert_eq!(ring(-1.0, true).end, 0.0);
        assert_eq!(ring(2.0, true).end, 1.0);
    }

    #[test]
    fn glow_brightens_with_the_live_microphone_and_goes_out_otherwise() {
        assert_eq!(glow_alpha(0.0, false), 0.0);
        assert_eq!(glow_alpha(0.3, false), 0.0, "a muted or unavailable microphone has no glow");
        assert_eq!(glow_alpha(0.0, true), GLOW_REST);
        assert!((glow_alpha(0.25, true) - GLOW_FULL).abs() < 1e-6);
        assert_eq!(glow_alpha(1.0, true), GLOW_FULL, "the level is capped");
        let levels = [0.0, 0.01, 0.05, 0.1, 0.25];
        let alphas: Vec<f32> = levels.iter().map(|&l| glow_alpha(l, true)).collect();
        assert!(alphas.windows(2).all(|w| w[0] < w[1]), "{alphas:?}");
    }

    #[test]
    fn status_text_stays_readable_over_the_glow() {
        // The status text is white at 88 %, outlined in black, over what is
        // painted behind it.
        let text = |painted: [f32; 3]| over(over(painted, [0.0; 3], STATUS_HALO), [1.0; 3], 0.88);
        for backdrop in [[0.0; 3], [0.1; 3], [0.2; 3], [0.35; 3], [0.7; 3], [1.0; 3]] {
            for opacity in [0.25, 0.72, 0.95] {
                for glow in [0.0, GLOW_REST, GLOW_FULL] {
                    let painted = behind(backdrop, opacity, glow);
                    let ratio = contrast(text(painted), over(painted, [0.0; 3], STATUS_HALO));
                    assert!(ratio >= 4.5, "backdrop {backdrop:?} opacity {opacity} glow {glow}: {ratio}");
                }
            }
        }
        // Over dark content at the default opacity the glow is soft enough
        // on its own: the text would read without the outline.
        for backdrop in [[0.0; 3], [0.1; 3], [0.2; 3]] {
            let painted = behind(backdrop, 0.72, GLOW_FULL);
            let ratio = contrast(over(painted, [1.0; 3], 0.88), painted);
            assert!(ratio >= 4.5, "glow over {backdrop:?}: {ratio}");
        }
        // The script's outline grows as the window becomes see-through.
        assert_eq!(halo(0.72), 0.0, "an opaque-enough window needs none");
        assert!((halo(0.25) - 0.9).abs() < 1e-6);
        let white = [1.0; 3];
        let bright = behind(white, 0.25, 0.0);
        assert!(contrast(over(bright, [1.0; 3], 0.9), bright) < 4.5, "the outline is needed over a white desktop");
        let outlined = over(bright, [0.0; 3], halo(0.25));
        assert!(contrast(over(outlined, [1.0; 3], 0.9), outlined) >= 4.5);
    }

    #[test]
    fn the_line_being_read_stays_clear_of_the_fades() {
        for viewport in [144.0, 200.0, 320.0] {
            for line_height in [18.0, 24.0, 34.0, 46.0, 56.0] {
                assert!(line_clear_of_fades(line_height, viewport), "{line_height} pt line in {viewport} pt");
            }
            assert!(!line_clear_of_fades(viewport * 0.9, viewport), "a line nearly as tall as the viewport can't be");
        }
        // Every line of a script, from its first to its last: the scroll
        // keeps each one between the fades.
        for viewport in [144.0, 200.0] {
            for line_height in [24.0, 40.0] {
                let lines = 12;
                let content = 2.0 * TEXT_INSET + lines as f64 * f64::from(line_height);
                for index in 0..lines {
                    let top = TEXT_INSET + index as f64 * f64::from(line_height);
                    let scroll = target_scroll_y(top, f64::from(line_height), f64::from(viewport), content, FOCUS);
                    let shown = top - scroll;
                    let free = fade_free(viewport);
                    assert!(
                        shown + f64::from(line_height) / 2.0 > free.start && shown + f64::from(line_height) / 2.0 < free.end,
                        "line {index} ({line_height} pt in {viewport} pt) is at {shown}",
                    );
                    assert!(shown >= free.start || index == 0, "the line's top is faded: {shown}");
                    assert!(shown + f64::from(line_height) <= free.end || index + 1 == lines, "the line's bottom is faded");
                }
            }
        }
    }

    #[test]
    fn badges_take_the_place_of_markup_and_text_keeps_its_place() {
        let script = Script::parse("Grüße [pause 2] von *hier* [slow] bis [/slow] dort");
        let shown = Display::new(&script);
        // Markup becomes one attachment each and emphasis loses its asterisks.
        assert_eq!(shown.text, "Grüße \u{FFFC} von hier \u{FFFC} bis \u{FFFC} dort");
        assert_eq!(shown.badges.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [6, 17, 23]);
        let word = |norm: &str| script.words.iter().find(|w| w.norm == norm).unwrap();
        let range = |w: &crate::engine::prompter::Word| (shown.at(w.start), shown.at(w.end));
        // Byte offsets become UTF-16 units: "Grüße" is five units.
        assert_eq!(range(word("grüße")), (0, 5));
        assert_eq!(range(word("von")), (8, 11));
        assert_eq!(range(word("hier")), (12, 16));
        assert_eq!(range(word("bis")), (19, 22));
        assert_eq!(range(word("dort")), (25, 29));
        let emphasized = &script.emphasis()[0];
        let (from, until) = (shown.at(emphasized.start), shown.at(emphasized.end));
        assert_eq!(shown.text.chars().skip(from).take(until - from).collect::<String>(), "hier");
        // Markup inside a badge maps to the badge.
        let pause = &script.marks()[0];
        assert_eq!(shown.at(pause.start), shown.at(pause.end - 1));
    }

    #[test]
    fn reading_cues_show_a_script_pause() {
        let mut s = Tracker::new("one two [pause 3] three", 120., true).snapshot();
        assert!(cue(&s, false, false, true).starts_with("Speak to scroll"));
        s.pause_remaining = 1.4;
        assert_eq!(cue(&s, false, false, true), "Pause · 2s");
        s.auto_scroll = false;
        assert!(cue(&s, false, false, false).starts_with("Manual"));
    }
}

impl Drop for Prompter {
    fn drop(&mut self) {
        self.panel.orderOut(None);
        self.panel.close();
    }
}
