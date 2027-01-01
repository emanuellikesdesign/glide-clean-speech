use super::*;

/// Scripted run for `GLIDE_GUI_SELFTEST=1` (scripts/selftest.sh): record a
/// test pattern, stop, open it in the editor, export, check and quit. Never
/// touches the mouse or needs permissions.
pub(super) struct SelfTest {
    phase: u8,
    at: Instant,
    paused_at: Option<Instant>,
    resumed: bool,
    /// The recording made by the test.
    package: Option<PathBuf>,
}

fn log(msg: &str) {
    eprintln!("selftest: {msg}");
}

/// Scripted playback check for `GLIDE_GUI_PLAYTEST=<package>`
/// (scripts/selftest.sh): open the project and play it through the
/// speakers (while the script records what the Mac plays), checking that
/// the output follows the volume, mute and playhead. Logs `playtest:` lines
/// and exits non-zero on failure.
pub(super) struct PlayTest {
    path: PathBuf,
    phase: u8,
    at: Instant,
    started: Instant,
    /// Seconds to play before changing anything.
    secs: f64,
    /// Seconds to wait before opening the project (GLIDE_PLAYTEST_DELAY).
    delay: f64,
    max_drift: f64,
    loud_db: f32,
    volume: f64,
}

fn plog(msg: &str) {
    eprintln!("playtest: {msg}");
}

pub(super) fn from_env() -> (Option<SelfTest>, Option<PlayTest>) {
    let selftest = std::env::var_os("GLIDE_GUI_SELFTEST").map(|_| SelfTest { phase: 0, at: Instant::now(), paused_at: None, resumed: false, package: None });
    let playtest = std::env::var_os("GLIDE_GUI_PLAYTEST").map(|p| PlayTest {
        path: PathBuf::from(p),
        phase: 0,
        at: Instant::now(),
        started: Instant::now(),
        secs: std::env::var("GLIDE_PLAYTEST_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3.0),
        delay: std::env::var("GLIDE_PLAYTEST_DELAY").ok().and_then(|s| s.parse().ok()).unwrap_or(0.5),
        max_drift: 0.0,
        loud_db: 0.0,
        volume: 1.0,
    });
    (selftest, playtest)
}

impl App {
    pub(super) fn playtest_step(&mut self) {
        let Some(pt) = &mut self.playtest else { return };
        let since = pt.at.elapsed();
        let fail = |msg: String| {
            plog(&format!("FAIL {msg}"));
            std::process::exit(1);
        };
        if pt.started.elapsed() > Duration::from_secs(90) {
            fail(format!("timed out in phase {}", pt.phase));
        }
        if pt.phase == 0 {
            if since.as_secs_f64() > pt.delay {
                push(Cmd::Open(pt.path.clone()));
                pt.phase = 1;
                pt.at = Instant::now();
            }
            return;
        }
        let View::Editor(ed) = &mut self.view else {
            if since > Duration::from_secs(10) {
                fail(format!("couldn't open {}: {:?}", pt.path.display(), self.error));
            }
            return;
        };
        let settled = !ed.audio.mixing();
        // Edit the project the way the Audio tab does.
        let edit = |ed: &mut Editor, f: &dyn Fn(&mut crate::project::model::AudioStyle)| {
            let mut d = ed.project.clone();
            f(&mut d.style.audio);
            ed.commit(d);
            ed.audio.reset_meter();
        };
        match pt.phase {
            // Mixed: play from the start, looping so the checks below have
            // something to hear.
            1 if settled => {
                if !ed.audio.has_audio() {
                    fail("the project has nothing to hear".into());
                }
                pt.volume = ed.project.style.audio.volume;
                ed.looping = true;
                ed.playhead = 0.0;
                ed.toggle_play();
                ed.audio.reset_meter();
                plog(&format!("playing {} ({:.1} s)", pt.path.display(), ed.duration() / 1000.0));
                pt.phase = 2;
                pt.at = Instant::now();
            }
            2 => {
                if since > Duration::from_millis(500) {
                    pt.max_drift = pt.max_drift.max((ed.audio.position_ms() - ed.playhead_now()).abs());
                }
                if since.as_secs_f64() >= pt.secs {
                    let m = ed.audio.meter();
                    pt.loud_db = m.rms_db();
                    plog(&format!("output frames={} rms={:.1} dBFS peak={:.3} max_drift={:.0} ms", m.frames, m.rms_db(), m.peak, pt.max_drift));
                    if (m.frames as f64) < pt.secs * 0.7 * 44_100.0 {
                        fail(format!("the output only rendered {} frames in {:.1} s", m.frames, pt.secs));
                    }
                    if pt.loud_db < -45.0 {
                        fail(format!("playback is silent ({:.1} dBFS)", pt.loud_db));
                    }
                    if pt.max_drift > 80.0 {
                        fail(format!("audio drifted {:.0} ms from the playhead", pt.max_drift));
                    }
                    let v = pt.volume;
                    edit(ed, &|a| a.volume = v * 0.25);
                    pt.phase = 3;
                    pt.at = Instant::now();
                }
            }
            // A quarter of the volume is 12 dB down, straight away. (Measured
            // against the soundtrack, which may be quiet for a while.)
            3 if since > Duration::from_millis(700) => {
                let m = ed.audio.meter();
                let Some(gain) = m.gain_db() else {
                    if since > Duration::from_secs(4) {
                        fail("the soundtrack stayed silent".into());
                    }
                    return;
                };
                let want = 20.0 * (0.25 * pt.volume).log10() as f32;
                plog(&format!("volume x0.25 rms={:.1} dBFS, {gain:.1} dB relative to the soundtrack (want {want:.1})", m.rms_db()));
                if (gain - want).abs() > 2.0 {
                    fail("the volume didn't change what's heard".into());
                }
                let v = pt.volume;
                edit(ed, &|a| {
                    a.volume = v;
                    a.mute_system = true;
                    a.mute_mic = true;
                });
                pt.phase = 4;
                pt.at = Instant::now();
            }
            4 if settled && since > Duration::from_millis(200) => {
                ed.audio.reset_meter();
                pt.phase = 5;
                pt.at = Instant::now();
            }
            5 if since > Duration::from_millis(600) => {
                let m = ed.audio.meter();
                plog(&format!("muted rms={:.1} dBFS frames={}", m.rms_db(), m.frames));
                if m.rms_db() > -70.0 || m.frames == 0 {
                    fail("mute didn't silence playback".into());
                }
                edit(ed, &|a| {
                    a.mute_system = false;
                    a.mute_mic = false;
                });
                pt.phase = 6;
                pt.at = Instant::now();
            }
            6 if settled && since > Duration::from_millis(200) => {
                ed.audio.reset_meter();
                pt.phase = 7;
                pt.at = Instant::now();
            }
            7 if since > Duration::from_millis(600) => {
                let m = ed.audio.meter();
                let Some(gain) = m.gain_db() else {
                    if since > Duration::from_secs(4) {
                        fail("unmuting didn't bring the sound back".into());
                    }
                    return;
                };
                plog(&format!("unmuted rms={:.1} dBFS, {gain:.1} dB relative to the soundtrack", m.rms_db()));
                if m.rms_db() < -70.0 {
                    fail("unmuting didn't bring the sound back".into());
                }
                let to = ed.duration() * 0.5;
                ed.seek(to);
                pt.phase = 8;
                pt.at = Instant::now();
            }
            8 if since > Duration::from_millis(400) => {
                let now = ed.playhead_now();
                let drift = ed.audio.position_ms() - now;
                plog(&format!("after seek audio={:.0} ms playhead={now:.0} ms", ed.audio.position_ms()));
                if drift.abs() > 80.0 {
                    fail(format!("audio is {drift:.0} ms off the playhead after a seek"));
                }
                ed.toggle_play();
                ed.looping = false;
                plog("PASS");
                pt.phase = 9;
                push(Cmd::Quit);
            }
            _ => {}
        }
    }

    pub(super) fn selftest_step(&mut self) {
        let Some(st) = &mut self.selftest else { return };
        let since = st.at.elapsed();
        let fail = |msg: String| {
            log(&format!("FAIL {msg}"));
            std::process::exit(1);
        };
        if since > Duration::from_secs(120) {
            fail(format!("timed out in phase {}", st.phase));
        }
        match st.phase {
            0 if since > Duration::from_millis(800) => {
                let start = matches!(self.view, View::Start);
                // The display's live preview fills the canvas (when Screen
                // Recording is allowed); give it a few seconds to arrive.
                self.settings.source = SourceKind::Display;
                let screen = crate::capture::tcc::screen_status() == crate::capture::tcc::Status::Granted;
                if screen && self.live.tex.is_none() && since < Duration::from_secs(6) {
                    return;
                }
                let live = self.live.tex.map(|t| t.1);
                log(&format!("launched main_window={} menubar={} start_view={start} live_preview={live:?}", self.main.is_some(), self.menubar.is_some()));
                if !start {
                    fail("didn't open on recording setup".into());
                }
                if screen && live.is_none() {
                    fail("no live preview frames".into());
                }
                st.phase = 10;
                st.at = Instant::now();
                push(Cmd::SelectArea(false));
            }
            10 if since > Duration::from_millis(600) => {
                let Some(w) = self.overlays.iter().find(|w| w.display == self.area.display) else {
                    fail("area picker did not open".into());
                    return;
                };
                let size = w.window.inner_size();
                log(&format!("area picker open {}x{} px, {} displays covered", size.width, size.height, self.overlays.len()));
                if let (Some(dir), Some(num)) = (std::env::var_os("GLIDE_SELFTEST_SHOTS"), macos::window_number(&w.window)) {
                    let out = PathBuf::from(dir).join("area-picker.png");
                    let ok = std::process::Command::new("screencapture").args(["-x", "-o", "-l", &num.to_string()]).arg(&out).status().is_ok_and(|s| s.success());
                    log(&format!("area picker screenshot {} ok={ok}", out.display()));
                }
                st.phase = 11;
                st.at = Instant::now();
                self.finish_area(Some(egui::Rect::from_min_size(egui::pos2(200.0, 150.0), vec2(640.0, 400.0))));
            }
            11 if since > Duration::from_millis(300) => {
                let a = self.settings.area;
                log(&format!("area saved source={:?} area={:?} overlay_closed={}", self.settings.source, a, self.overlays.is_empty()));
                if self.settings.source != SourceKind::Area || a != [200.0, 150.0, 640.0, 400.0] || !self.overlays.is_empty() {
                    fail("area picker result".into());
                }
                st.phase = 12;
                st.at = Instant::now();
                push(Cmd::SelectWindow(false));
            }
            12 if since > Duration::from_millis(800) => {
                let (Some(w), Some(wm)) = (self.overlays.first(), &mut self.area.windows) else {
                    fail("window picker did not open".into());
                    return;
                };
                // Highlight the frontmost window first (as a click would), then
                // check again after it has been drawn.
                if wm.selected.is_none() && !wm.list.is_empty() {
                    wm.selected = wm.list.iter().find(|x| x.display == w.display).or(wm.list.first()).map(|x| x.entry.id);
                    for o in &self.overlays {
                        o.window.request_redraw();
                    }
                    st.at = Instant::now();
                    return;
                }
                log(&format!("window picker open on {} displays with {} windows, selected {:?}", self.overlays.len(), wm.list.len(), wm.selected));
                if let Some(dir) = std::env::var_os("GLIDE_SELFTEST_SHOTS") {
                    for o in &self.overlays {
                        let Some(num) = macos::window_number(&o.window) else { continue };
                        let out = PathBuf::from(&dir).join(format!("window-picker-{}.png", o.display));
                        let ok = std::process::Command::new("screencapture").args(["-x", "-o", "-l", &num.to_string()]).arg(&out).status().is_ok_and(|s| s.success());
                        log(&format!("window picker screenshot {} ok={ok}", out.display()));
                    }
                }
                st.phase = 13;
                st.at = Instant::now();
                self.finish_window(None);
            }
            13 if since > Duration::from_millis(300) => {
                log(&format!("window picker cancelled overlay_closed={} source={:?}", self.overlays.is_empty(), self.settings.source));
                if !self.overlays.is_empty() || self.settings.source != SourceKind::Area {
                    fail("window picker cancel".into());
                }
                // A real recording is of the main display; put the bar there too.
                if std::env::var_os("GLIDE_SELFTEST_REAL").is_some() {
                    self.settings.source = SourceKind::Display;
                    self.settings.display = 0;
                }
                st.phase = 1;
                st.at = Instant::now();
                push(Cmd::ToggleRecording);
            }
            1 => {
                if let Some(Recording { rec: Some(r), .. }) = &self.recording {
                    match st.paused_at {
                        None if r.elapsed() >= 1.0 => {
                            st.paused_at = Some(Instant::now());
                            push(Cmd::TogglePause);
                        }
                        Some(t) if !st.resumed && t.elapsed() > Duration::from_millis(700) => {
                            log(&format!("paused={}", r.is_paused()));
                            if !r.is_paused() {
                                fail("pause had no effect".into());
                            }
                            st.resumed = true;
                            push(Cmd::TogglePause);
                        }
                        _ => {}
                    }
                    if st.resumed && r.elapsed() >= 3.0 {
                        let live = self.live.screen.active() || self.live.camera.active() || self.live.mic.active();
                        let bar = self.bar.as_ref().map(|b| (b.window_number(), b.draggable()));
                        let at = self.bar.as_ref().map(|b| (b.origin().x.round(), b.origin().y.round()));
                        log(&format!("recording bar={bar:?} origin={at:?} elapsed={:.1}s live_preview_running={live}", r.elapsed()));
                        if let (Some(dir), Some((num, _))) = (std::env::var_os("GLIDE_SELFTEST_SHOTS"), bar) {
                            let out = PathBuf::from(dir).join("record-bar.png");
                            let ok = std::process::Command::new("screencapture").args(["-x", "-l", &num.to_string()]).arg(&out).status().is_ok_and(|s| s.success());
                            log(&format!("recording bar screenshot {} ok={ok}", out.display()));
                        }
                        if bar.is_none_or(|(_, draggable)| !draggable) {
                            fail("recording bar missing or not draggable".into());
                        }
                        if live {
                            fail("live preview kept running while recording".into());
                        }
                        st.phase = 2;
                        push(Cmd::ToggleRecording);
                    }
                }
                if let Some(e) = &self.error {
                    fail(e.clone());
                }
            }
            2 => {
                if let Some(e) = &self.error {
                    fail(e.clone());
                }
                if let View::Editor(ed) = &mut self.view {
                    log(&format!(
                        "editor opened {} duration={:.0}ms zooms={} mouse_events={}",
                        ed.package.root.display(),
                        ed.duration(),
                        ed.project.timeline.zooms.len(),
                        ed.rec.mouse.len()
                    ));
                    st.package = Some(ed.package.root.clone());
                    ed.start_export();
                    st.phase = 3;
                }
            }
            3 => {
                if let View::Editor(ed) = &self.view
                    && let Some(res) = &ed.export.result
                {
                    match res {
                        Ok((path, stats)) => {
                            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                            log(&format!("exported {} bytes={size} {stats:?}", path.display()));
                            if size == 0 {
                                fail("empty export".into());
                            }
                            st.phase = 4;
                            st.at = Instant::now();
                            push(Cmd::Back);
                        }
                        Err(e) => fail(format!("export: {e}")),
                    }
                }
            }
            // Back to recording setup; the new recording heads the recents
            // popover; reopen it from there.
            4 if since > Duration::from_millis(300) => {
                let first = self.projects.first().map(|p| p.path.clone());
                log(&format!("back start_view={} recent={:?}", matches!(self.view, View::Start), first.as_ref().map(|p| p.display().to_string())));
                if !matches!(self.view, View::Start) || first.is_none() || first != st.package {
                    fail("back to recording setup / recents".into());
                }
                st.phase = 5;
                st.at = Instant::now();
                push(Cmd::Open(first.unwrap()));
            }
            5 if since > Duration::from_millis(300) => {
                let reopened = matches!(&self.view, View::Editor(ed) if Some(&ed.package.root) == st.package.as_ref());
                log(&format!("reopened from recents={reopened}"));
                if !reopened {
                    fail("reopen from recents".into());
                }
                log("PASS");
                st.phase = 6;
                push(Cmd::Quit);
            }
            _ => {}
        }
    }
}
