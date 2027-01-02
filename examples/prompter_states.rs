//! Put the real teleprompter window on screen over a synthetic backdrop, with
//! a scripted microphone level, and save a picture of each state.
//!
//! The floating window is native AppKit, so `glide snapshot` can't draw it.
//! This shows it for a few seconds and captures that part of the screen:
//!
//! ```sh
//! cargo run --example prompter_states -- <backdrop.png> <output folder>
//! ```
//!
//! The backdrop is a synthetic recording frame or an editor snapshot, never a
//! picture of a real desktop.

use std::path::Path;
use std::process::Command;

use glide::app::home::TeleprompterSettings;
use glide::app::prompter::Prompter;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask, NSImage,
    NSImageScaling, NSImageView, NSNormalWindowLevel, NSScreen, NSWindow, NSWindowStyleMask,
};
use objc2_core_graphics::{CGDisplayHideCursor, CGDisplayShowCursor};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSString};

const SCRIPT: &str = "It's one payment. [pause 2] No subscription.\n[slow]And every update is included.[/slow]\n[fast]Ship it today.[/fast]\n*Thank you* for watching.";

fn pump(mtm: MainThreadMarker, secs: f64) {
    let app = NSApplication::sharedApplication(mtm);
    let until = NSDate::dateWithTimeIntervalSinceNow(secs);
    while let Some(event) = unsafe {
        app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), NSDefaultRunLoopMode, true)
    } {
        app.sendEvent(&event);
    }
}

/// Show a picture in a plain window, as the desktop behind the prompter.
fn backdrop(mtm: MainThreadMarker, path: &Path, origin: (f64, f64), size: (f64, f64)) -> RetainedWindow {
    unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            CGRect::new(CGPoint::new(origin.0, origin.1), CGSize::new(size.0, size.1)),
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window.setLevel(NSNormalWindowLevel);
        let view = NSImageView::initWithFrame(NSImageView::alloc(mtm), window.contentRectForFrameRect(window.frame()));
        if let Some(image) = NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(&path.to_string_lossy())) {
            view.setImage(Some(&image));
        }
        view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        window.setContentView(Some(&view));
        window.orderFrontRegardless();
        window
    }
}

type RetainedWindow = objc2::rc::Retained<NSWindow>;

fn capture(top_left: (f64, f64), size: (f64, f64), out: &Path) -> std::io::Result<()> {
    let region = format!("{},{},{},{}", top_left.0, top_left.1, size.0, size.1);
    Command::new("screencapture").args(["-x", "-R", &region, &out.to_string_lossy()]).status()?;
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (Some(picture), Some(folder)) = (args.first(), args.get(1)) else {
        eprintln!("usage: prompter_states <backdrop.png> <output folder>");
        std::process::exit(2);
    };
    std::fs::create_dir_all(folder).unwrap();
    // Let the window server include the panel in the capture.
    unsafe { std::env::set_var("GLIDE_SELFTEST_SHOTS", "1") };
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();

    // Bottom-left of the main screen, clear of the menu bar and the Dock.
    let screen = NSScreen::mainScreen(mtm).expect("a display").frame();
    let (size, origin) = ((1040., 600.), (80., 140.));
    let behind = backdrop(mtm, Path::new(picture), origin, size);
    pump(mtm, 0.6);

    let mut settings = TeleprompterSettings { script: SCRIPT.into(), opacity: 0.72, blur: 0., ..Default::default() };
    settings.set_placement(glide::engine::prompter::Placement::Floating);
    settings.custom_origin = Some([origin.0 + 300., origin.1 + 180.]);
    let mut prompter = Prompter::new(mtm, 0, &settings, "⌘ ⇧ 5", "⌥ ⌘ P", false);
    prompter.set_visible(true);
    prompter.set_mic_available(true);
    // The pointer often rests inside the captured area; keep it out of the pictures.
    CGDisplayHideCursor(0);
    let shot = |name: &str| {
        pump(mtm, 0.7);
        // The capture's origin is the top-left of the screen.
        let top = screen.size.height - (origin.1 + size.1);
        capture((origin.0, top), size, &Path::new(folder).join(format!("{name}.png"))).unwrap();
    };
    let read = |prompter: &mut Prompter, secs: f64, level: f32| {
        for _ in 0..(secs * 20.) as usize {
            prompter.tick(0.05, level, "0:12", false, None);
        }
    };

    read(&mut prompter, 1., 0.);
    shot("1-idle");
    // Halfway through the script, speaking loudly.
    read(&mut prompter, 4.5, 0.9);
    shot("2-speaking-loud");
    prompter.set_blur(40.);
    shot("3-blur-40px");
    prompter.set_blur(0.);
    read(&mut prompter, 0.4, 0.04);
    shot("4-speaking-quiet");
    prompter.set_mic_available(false);
    read(&mut prompter, 0.5, 0.9);
    shot("5-mic-unavailable");
    prompter.set_mic_available(true);
    prompter.set_opacity(0.25);
    read(&mut prompter, 0.2, 0.9);
    shot("6-opacity-25");
    prompter.set_visible(false);
    behind.orderOut(None);
    CGDisplayShowCursor(0);
}
