// SPDX-License-Identifier: MPL-2.0
//! Bwliss Setup graphical installer.

use glint::auth_field::{
    draw_auth_field, elide_to_width, AuthFieldColors, AuthFieldMetrics, AuthFieldSpec, LockField,
};
use glint::desktop_widgets::text_width;
use glint::icons::IconAsset;
use glint::motion::{MotionRole, MotionScheme, Spring};
use glint::render::{
    icon_vcenter, text_vcenter, with_alpha, FontFamily, Rect, Renderer, Rgba, Scene, TextAnchor,
};
use glint::shapes::MaterialShape;
use glint::theme::{iris_bloom_dark, ThemePalette};
use glint::widgets::{press_ripple, RippleTween};
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, Mod, TextInputOptions, TextInputType};
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use std::collections::HashMap;
use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Instant;
use zeroize::{Zeroize, Zeroizing};

const BACKEND: &str = include_str!("../install.sh");
const WIDTH: u32 = 920;
const HEIGHT: u32 = 580;
const STEPS: usize = 5;
const VERSION_ROW_H: f32 = 36.0;
const VERSION_MAX_ROWS: usize = 6;
const GROUP_W: f32 = 580.0;

enum InstallEvent {
    Stage(String),
    Done(Result<(), String>),
}

type InstallRx = Receiver<InstallEvent>;
type ReleasesRx = Receiver<Result<Vec<ReleaseOption>, String>>;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReleaseOption {
    tag: String,
    prerelease: bool,
}

impl ReleaseOption {
    fn channel_label(&self) -> &'static str {
        if self.tag.contains("-alpha") {
            "Alpha"
        } else if self.tag.contains("-beta") {
            "Beta"
        } else if self.tag.contains("-rc") {
            "RC"
        } else if self.tag.contains("-preview") {
            "Preview"
        } else if self.prerelease {
            "Pre-release"
        } else {
            "Release"
        }
    }
}

enum ReleaseState {
    Loading(ReleasesRx),
    Ready(Vec<ReleaseOption>),
    Unavailable(String),
}

enum Page {
    Welcome,
    Review,
    Authorise(Option<String>),
    Installing { rx: InstallRx, stage: String },
    Failed(String),
    Done,
    Unsupported(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Hit {
    StartSetup,
    Primary,
    Back,
    Option,
    VersionTrigger,
    VersionOption(usize),
    RefreshReleases,
    Eye,
    StepDot(usize),
}

fn page_step(page: &Page) -> usize {
    match page {
        Page::Welcome | Page::Unsupported(_) => 0,
        Page::Review => 1,
        Page::Authorise(_) => 2,
        Page::Installing { .. } | Page::Failed(_) => 3,
        Page::Done => 4,
    }
}

fn rgba(rgb: [u8; 3], alpha: f32) -> Rgba {
    [
        f32::from(rgb[0]) / 255.0,
        f32::from(rgb[1]) / 255.0,
        f32::from(rgb[2]) / 255.0,
        alpha.clamp(0.0, 1.0),
    ]
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

fn ellipsize(text: &str, size: f32, weight: u16, max_w: f32) -> String {
    if text_width(text, size, weight) <= max_w {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        next.push('…');
        if text_width(&next, size, weight) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn valid_tag(tag: &str) -> bool {
    let Some(rest) = tag.strip_prefix('v') else {
        return false;
    };
    let (core, suffix) = match rest.split_once('-') {
        Some((c, s)) => (c, Some(s)),
        None => (rest, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    if let Some(suf) = suffix {
        let segs: Vec<&str> = suf.split('.').collect();
        if segs.iter().any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        }) {
            return false;
        }
    }
    true
}

fn bash() -> &'static str {
    if Path::new("/run/current-system/sw/bin/bash").exists() {
        "/run/current-system/sw/bin/bash"
    } else {
        "/bin/bash"
    }
}

fn platform() -> Result<String, String> {
    let output = Command::new(bash())
        .args(["-c", BACKEND, "bwliss-setup", "--detect"])
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn host_arch() -> &'static str {
    std::env::consts::ARCH
}

fn repository_info(platform: &str) -> (&'static str, &'static str, &'static str) {
    match platform {
        "arch" => (
            "Arch · Pacman",
            "Pacman updates the system before installing.",
            "deployed_code",
        ),
        "fedora" => (
            "Fedora · DNF",
            "Uses the signed Bwliss RPM snapshot.",
            "deployed_code",
        ),
        "opensuse" => (
            "openSUSE Tumbleweed · Zypper",
            "Uses the signed Bwliss RPM snapshot.",
            "deployed_code",
        ),
        "debian" => (
            "Debian 13 · APT",
            "Uses the signed Bwliss APT snapshot.",
            "deployed_code",
        ),
        "ubuntu" => (
            "Ubuntu 26.04 · APT",
            "Uses the signed Bwliss APT snapshot.",
            "deployed_code",
        ),
        _ => (
            "Nix binary cache",
            "Installs from the signed Nix cache closure.",
            "terminal",
        ),
    }
}

fn fetch_releases_from(url: &str) -> Result<Vec<ReleaseOption>, String> {
    let output = Command::new("curl")
        .args([
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "Accept: application/json",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    if !output.status.success() {
        return Err("Request failed".into());
    }
    let parsed: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| "Invalid release list".to_owned())?;
    let Some(items) = parsed.as_array() else {
        return Err("Invalid release list".into());
    };
    let mut out = Vec::new();
    for rel in items {
        if rel.get("draft").and_then(serde_json::Value::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(tag) = rel.get("tag_name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if !valid_tag(tag) {
            continue;
        }
        let assets = rel
            .get("assets")
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let has_repos = assets.iter().any(|a| {
            let name = a.get("name").and_then(serde_json::Value::as_str).unwrap_or("");
            name == "bwliss-repositories.tar.xz"
                || (name.starts_with("bwliss-repo-") && name.ends_with(".tar"))
        });
        let has_sums = assets
            .iter()
            .any(|a| a.get("name").and_then(serde_json::Value::as_str) == Some("SHA256SUMS.txt"));
        if !has_repos || !has_sums {
            continue;
        }
        let prerelease = rel
            .get("prerelease")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
            || tag.contains('-');
        out.push(ReleaseOption {
            tag: tag.to_owned(),
            prerelease,
        });
    }
    Ok(out)
}

fn spawn_release_fetch() -> ReleasesRx {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut last_err = "Could not load releases".to_owned();
        for url in [
            "https://api.github.com/repos/bwliss/bwliss/releases?per_page=20",
            "https://git.buwryy.net/api/v1/repos/bwliss/bwliss/releases?limit=20",
        ] {
            match fetch_releases_from(url) {
                Ok(list) if !list.is_empty() => {
                    let _ = tx.send(Ok(list));
                    return;
                }
                Ok(_) => last_err = "No published releases found".to_owned(),
                Err(err) => last_err = err,
            }
        }
        let _ = tx.send(Err(last_err));
    });
    rx
}

fn install(
    platform: String,
    xwayland: bool,
    tag: String,
    mut password: Zeroizing<String>,
) -> InstallRx {
    let (send, recv) = mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| {
            let sudo = if Path::new("/run/wrappers/bin/sudo").exists() {
                "/run/wrappers/bin/sudo"
            } else {
                "/usr/bin/sudo"
            };
            let mut child = Command::new(sudo)
                .args([
                    "-S",
                    "-k",
                    "-p",
                    "",
                    "--",
                    bash(),
                    "-c",
                    BACKEND,
                    "bwliss-setup",
                    &platform,
                    if xwayland { "true" } else { "false" },
                    &tag,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|error| format!("Could not start sudo. {error}"))?;
            if let Some(mut input) = child.stdin.take() {
                let _ = input
                    .write_all(password.as_bytes())
                    .and_then(|()| input.write_all(b"\n"));
            }
            password.zeroize();

            let stderr_handle = child.stderr.take().map(|err| {
                std::thread::spawn(move || {
                    let mut buf = String::new();
                    let _ = std::io::Read::read_to_string(&mut BufReader::new(err), &mut buf);
                    buf
                })
            });

            let mut started = false;
            let mut stdout_log = String::new();
            if let Some(out) = child.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if line == "BWLISS_INSTALL_STARTED" {
                        started = true;
                        let _ = send.send(InstallEvent::Stage("Preparing installation…".into()));
                    } else if let Some(stage) = line.strip_prefix("BWLISS_STAGE:") {
                        let label = match stage {
                            "downloading" => "Downloading release…",
                            "verifying" => "Verifying checksum…",
                            "installing" => "Installing packages…",
                            _ => "Working…",
                        };
                        let _ = send.send(InstallEvent::Stage(label.into()));
                    } else {
                        stdout_log.push_str(&line);
                        stdout_log.push('\n');
                    }
                }
            }

            let status = child.wait().map_err(|error| error.to_string())?;
            let stderr_log = stderr_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            if status.success() {
                let _ = send.send(InstallEvent::Stage("Configuring defaults…".into()));
                configure_user_defaults();
                return Ok(());
            }
            eprintln!("{stdout_log}{stderr_log}");
            if !started {
                return Err(
                    "Sudo did not authorise the install. Check your password and sudo access."
                        .into(),
                );
            }
            Err("The package manager stopped. See the terminal for details.".into())
        })();
        let _ = send.send(InstallEvent::Done(result));
    });
    recv
}

fn configure_user_defaults() {
    for candidate in [
        "configure-system",
        "/nix/var/nix/profiles/default/bin/configure-system",
    ] {
        let ran = Command::new(candidate)
            .arg("--init-defaults")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if ran.is_ok_and(|status| status.success()) {
            break;
        }
    }
}

fn build_deband_noise_asset(size: u32) -> Option<Arc<IconAsset>> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let mut seed: u32 = 0x9e37_79b9;
    for chunk in pixels.chunks_exact_mut(4) {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let v = (seed & 0xff) as u8;
        chunk[0] = v;
        chunk[1] = v;
        chunk[2] = v;
        chunk[3] = 255;
    }
    IconAsset::from_premultiplied_rgba(size, size, pixels)
        .ok()
        .map(Arc::new)
}

struct PaintCtx {
    w: f32,
    h: f32,
    t: f32,
    primary: Rgba,
    primary_c: Rgba,
    secondary_c: Rgba,
    on_primary: Rgba,
    on_primary_c: Rgba,
    error: Rgba,
    error_c: Rgba,
    ink: Rgba,
    dim: Rgba,
    surface_card: Rgba,
    surface_chip: Rgba,
    border_subtle: Rgba,
    intro_t: f32,
}

struct Setup {
    page: Page,
    platform: String,
    xwayland: bool,
    releases: ReleaseState,
    release_idx: usize,
    dropdown_open: bool,
    dropdown_anchor: Rect,
    dropdown_panel: Rect,
    dropdown_scroll: f32,
    dropdown_scroll_target: f32,
    dropdown_sb_track: Rect,
    dropdown_sb_drag: bool,
    password: LockField,
    password_rect: Rect,
    pointer: (f32, f32),
    pointer_norm_x: Spring,
    pointer_norm_y: Spring,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    hover_anim: HashMap<Hit, f32>,
    press_anim: HashMap<Hit, f32>,
    cta_hover: Spring,
    cta_press: Spring,
    cta_mag_x: Spring,
    cta_mag_y: Spring,
    cta_center: (f32, f32),
    ripples: Vec<(Hit, (f32, f32), RippleTween)>,
    regions: Vec<(Rect, Hit)>,
    step: usize,
    step_dir: f32,
    step_anim: Spring,
    bg_blur: Spring,
    intro_started: Instant,
    step_started: Instant,
    dot_widths: [Spring; STEPS],
    toggle_spring: Spring,
    deband_asset: Option<Arc<IconAsset>>,
    time: f32,
    last_tick: Instant,
}

impl Setup {
    fn new() -> Self {
        let (platform, page, releases) = match platform() {
            Ok(platform) => (
                platform,
                Page::Welcome,
                ReleaseState::Loading(spawn_release_fetch()),
            ),
            Err(error) => (
                String::new(),
                Page::Unsupported(error),
                ReleaseState::Unavailable(String::new()),
            ),
        };
        let now = Instant::now();
        let step = page_step(&page);
        let dot_widths = std::array::from_fn(|index| {
            Spring::spatial(
                if index == step { 34.0 } else { 10.0 },
                MotionScheme::Expressive,
                MotionRole::FastSpatial,
            )
        });
        let mut step_anim =
            Spring::spatial(0.0, MotionScheme::Expressive, MotionRole::DefaultSpatial);
        step_anim.retarget(1.0);
        Self {
            page,
            platform,
            xwayland: true,
            releases,
            release_idx: 0,
            dropdown_open: false,
            dropdown_anchor: Rect::new(0.0, 0.0, 0.0, 0.0),
            dropdown_panel: Rect::new(0.0, 0.0, 0.0, 0.0),
            dropdown_scroll: 0.0,
            dropdown_scroll_target: 0.0,
            dropdown_sb_track: Rect::new(0.0, 0.0, 0.0, 0.0),
            dropdown_sb_drag: false,
            password: LockField::default(),
            password_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            pointer: (WIDTH as f32 * 0.5, HEIGHT as f32 * 0.5),
            pointer_norm_x: Spring::spatial(
                0.0,
                MotionScheme::Expressive,
                MotionRole::DefaultSpatial,
            ),
            pointer_norm_y: Spring::spatial(
                0.0,
                MotionScheme::Expressive,
                MotionRole::DefaultSpatial,
            ),
            hover: None,
            pressed: None,
            hover_anim: HashMap::new(),
            press_anim: HashMap::new(),
            cta_hover: Spring::spatial(0.0, MotionScheme::Expressive, MotionRole::FastSpatial),
            cta_press: Spring::spatial(0.0, MotionScheme::Expressive, MotionRole::FastSpatial),
            cta_mag_x: Spring::spatial(0.0, MotionScheme::Expressive, MotionRole::FastSpatial),
            cta_mag_y: Spring::spatial(0.0, MotionScheme::Expressive, MotionRole::FastSpatial),
            cta_center: (WIDTH as f32 * 0.5, HEIGHT as f32 * 0.72),
            ripples: Vec::new(),
            regions: Vec::new(),
            step,
            step_dir: 1.0,
            step_anim,
            bg_blur: Spring::effects(28.0, MotionScheme::Expressive, MotionRole::SlowEffects),
            intro_started: now,
            step_started: now,
            dot_widths,
            toggle_spring: Spring::spatial(1.0, MotionScheme::Expressive, MotionRole::FastSpatial),
            deband_asset: build_deband_noise_asset(128),
            time: 0.0,
            last_tick: now,
        }
    }

    fn now_ms(&self) -> u64 {
        (self.time * 1000.0).max(0.0) as u64
    }

    fn selected_tag(&self) -> String {
        match &self.releases {
            ReleaseState::Ready(list) => list
                .get(self.release_idx)
                .map(|r| r.tag.clone())
                .unwrap_or_else(|| "latest".into()),
            _ => "latest".into(),
        }
    }

    fn selected_release_label(&self) -> String {
        match &self.releases {
            ReleaseState::Loading(_) => "Latest".into(),
            ReleaseState::Ready(list) => list
                .get(self.release_idx)
                .map(|r| r.tag.clone())
                .unwrap_or_else(|| "Latest".into()),
            ReleaseState::Unavailable(_) => "Latest".into(),
        }
    }

    fn release_list_len(&self) -> usize {
        match &self.releases {
            ReleaseState::Ready(list) => list.len(),
            _ => 0,
        }
    }

    fn set_page(&mut self, page: Page) {
        let next_step = page_step(&page);
        let blur_target = match &page {
            Page::Welcome | Page::Done => 28.0,
            _ => 40.0,
        };
        self.bg_blur.retarget(blur_target);
        self.page = page;
        self.hover = None;
        self.pressed = None;
        self.dropdown_open = false;
        self.dropdown_sb_drag = false;
        if next_step != self.step {
            self.step_dir = if next_step > self.step { 1.0 } else { -1.0 };
            self.step = next_step;
            self.step_started = Instant::now();
            self.step_anim =
                Spring::spatial(0.0, MotionScheme::Expressive, MotionRole::DefaultSpatial);
            self.step_anim.retarget(1.0);
            for (index, dot) in self.dot_widths.iter_mut().enumerate() {
                dot.retarget(if index == next_step { 34.0 } else { 10.0 });
            }
        }
    }

    fn has_password(&self) -> bool {
        matches!(self.page, Page::Authorise(_))
    }

    fn busy(&self) -> bool {
        matches!(self.page, Page::Installing { .. })
    }

    fn option_visible(&self) -> bool {
        matches!(self.page, Page::Review) && self.platform != "nix" && !self.platform.is_empty()
    }

    fn primary_action(&self) -> Option<&'static str> {
        match &self.page {
            Page::Welcome => None,
            Page::Review => Some("Continue"),
            Page::Authorise(_) => Some("Install"),
            Page::Installing { .. } => None,
            Page::Failed(_) => Some("Retry"),
            Page::Done => None,
            Page::Unsupported(_) => Some("Close"),
        }
    }

    fn back_visible(&self) -> bool {
        matches!(self.page, Page::Review | Page::Authorise(_) | Page::Failed(_))
    }

    fn poll_background(&mut self) {
        let fetched = match &self.releases {
            ReleaseState::Loading(rx) => match rx.try_recv() {
                Ok(res) => Some(res),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("Release check stopped".into())),
            },
            _ => None,
        };
        if let Some(res) = fetched {
            match res {
                Ok(list) => {
                    self.release_idx = 0;
                    self.releases = ReleaseState::Ready(list);
                }
                Err(err) => {
                    self.releases = ReleaseState::Unavailable(err);
                }
            }
        }

        let mut next_stage = None;
        let mut done = None;
        if let Page::Installing { rx, .. } = &self.page {
            loop {
                match rx.try_recv() {
                    Ok(InstallEvent::Stage(s)) => next_stage = Some(s),
                    Ok(InstallEvent::Done(res)) => {
                        done = Some(Ok(res));
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        done = Some(Err(()));
                        break;
                    }
                }
            }
        }
        if let Some(stage_label) = next_stage {
            if let Page::Installing { stage, .. } = &mut self.page {
                *stage = stage_label;
            }
        }
        if let Some(result) = done {
            match result {
                Ok(Ok(())) => self.set_page(Page::Done),
                Ok(Err(error)) if error.starts_with("Sudo did not") => {
                    self.set_page(Page::Authorise(Some(error)));
                }
                Ok(Err(error)) => self.set_page(Page::Failed(error)),
                Err(()) => {
                    self.set_page(Page::Failed("The install ended unexpectedly.".into()));
                }
            }
        }
    }

    fn activate_page(&mut self) -> bool {
        match &self.page {
            Page::Welcome => self.set_page(Page::Review),
            Page::Review => self.set_page(Page::Authorise(None)),
            Page::Authorise(_) => {
                let now_ms = self.now_ms();
                self.password.reveal = false;
                let secret = Zeroizing::new(std::mem::take(&mut self.password.text));
                self.password.clear();
                self.password.sync_beads(now_ms);
                let tag = self.selected_tag();
                let rx = install(
                    self.platform.clone(),
                    self.xwayland && self.platform != "nix",
                    tag,
                    secret,
                );
                self.set_page(Page::Installing {
                    rx,
                    stage: "Authorising…".into(),
                });
            }
            Page::Failed(_) => self.set_page(Page::Authorise(None)),
            Page::Done | Page::Unsupported(_) => return false,
            Page::Installing { .. } => return true,
        }
        true
    }

    fn back(&mut self) -> bool {
        if self.dropdown_open {
            self.dropdown_open = false;
            self.dropdown_sb_drag = false;
            return true;
        }
        match &self.page {
            Page::Review => {
                self.set_page(Page::Welcome);
                true
            }
            Page::Authorise(_) | Page::Failed(_) => {
                self.password.reveal = false;
                self.password.clear();
                let now_ms = self.now_ms();
                self.password.sync_beads(now_ms);
                self.set_page(Page::Review);
                true
            }
            Page::Installing { .. } => true,
            Page::Welcome | Page::Done | Page::Unsupported(_) => false,
        }
    }

    fn toggle_dropdown(&mut self) {
        let len = self.release_list_len();
        if len == 0 {
            return;
        }
        if self.dropdown_open {
            self.dropdown_open = false;
            self.dropdown_sb_drag = false;
        } else {
            self.dropdown_open = true;
            self.dropdown_sb_drag = false;
            let shown = len.clamp(1, VERSION_MAX_ROWS) as f32;
            let max_scroll = ((len as f32 * VERSION_ROW_H) - (shown * VERSION_ROW_H)).max(0.0);
            let target = (self.release_idx as f32 - (shown - 1.0) * 0.5) * VERSION_ROW_H;
            self.dropdown_scroll = target.clamp(0.0, max_scroll);
            self.dropdown_scroll_target = self.dropdown_scroll;
        }
    }

    fn on_scroll(&mut self, delta_y: f32) {
        if !self.dropdown_open {
            return;
        }
        let len = self.release_list_len();
        let max_scroll =
            ((len as f32 * VERSION_ROW_H) - (self.dropdown_panel.h - 12.0)).max(0.0);
        self.dropdown_scroll_target =
            (self.dropdown_scroll_target - delta_y * 32.0).clamp(0.0, max_scroll);
    }

    fn scroll_dropdown_to_y(&mut self, y: f32) {
        let len = self.release_list_len();
        let visible_h = (self.dropdown_panel.h - 12.0).max(VERSION_ROW_H);
        let max_scroll = ((len as f32 * VERSION_ROW_H) - visible_h).max(0.0);
        if max_scroll <= 0.5 || self.dropdown_sb_track.h <= 1.0 {
            return;
        }
        let frac = ((y - self.dropdown_sb_track.y) / self.dropdown_sb_track.h).clamp(0.0, 1.0);
        self.dropdown_scroll_target = frac * max_scroll;
        self.dropdown_scroll = self.dropdown_scroll_target;
    }

    fn tick(&mut self, dt_override: Option<f32>) {
        let now = Instant::now();
        let dt = dt_override
            .unwrap_or_else(|| now.saturating_duration_since(self.last_tick).as_secs_f32())
            .clamp(0.001, 0.05);
        self.last_tick = now;
        self.time += dt;

        self.step_anim.step(dt);
        self.bg_blur.step(dt);
        self.pointer_norm_x.step(dt);
        self.pointer_norm_y.step(dt);
        self.toggle_spring
            .retarget(if self.xwayland { 1.0 } else { 0.0 });
        self.toggle_spring.step(dt);
        for dot in &mut self.dot_widths {
            dot.step(dt);
        }

        let dd_k = 1.0 - (-dt * 16.0).exp();
        self.dropdown_scroll += (self.dropdown_scroll_target - self.dropdown_scroll) * dd_k;
        if (self.dropdown_scroll_target - self.dropdown_scroll).abs() < 0.1 {
            self.dropdown_scroll = self.dropdown_scroll_target;
        }

        let hov_k = 1.0 - (-dt * 18.0).exp();
        let prs_k = 1.0 - (-dt * 24.0).exp();
        if let Some(hit) = self.hover {
            self.hover_anim.entry(hit).or_insert(0.0);
        }
        for (key, value) in self.hover_anim.iter_mut() {
            let target = if self.hover == Some(*key) { 1.0 } else { 0.0 };
            *value += (target - *value) * hov_k;
        }
        self.hover_anim
            .retain(|key, value| *value > 0.005 || self.hover == Some(*key));

        if let Some(hit) = self.pressed {
            self.press_anim.entry(hit).or_insert(0.0);
        }
        for (key, value) in self.press_anim.iter_mut() {
            let target = if self.pressed == Some(*key) { 1.0 } else { 0.0 };
            *value += (target - *value) * prs_k;
        }
        self.press_anim
            .retain(|key, value| *value > 0.005 || self.pressed == Some(*key));

        let cta_h = matches!(self.hover, Some(Hit::StartSetup))
            || (matches!(self.page, Page::Done) && self.hover == Some(Hit::Primary));
        let cta_p = matches!(self.pressed, Some(Hit::StartSetup))
            || (matches!(self.page, Page::Done) && self.pressed == Some(Hit::Primary));
        self.cta_hover.retarget(if cta_h { 1.0 } else { 0.0 });
        self.cta_press.retarget(if cta_p { 1.0 } else { 0.0 });
        self.cta_hover.step(dt);
        self.cta_press.step(dt);
        if cta_h {
            let (cx, cy) = self.cta_center;
            self.cta_mag_x
                .retarget(((self.pointer.0 - cx) / 140.0).clamp(-1.0, 1.0) * 10.0);
            self.cta_mag_y
                .retarget(((self.pointer.1 - cy) / 60.0).clamp(-1.0, 1.0) * 6.0);
        } else {
            self.cta_mag_x.retarget(0.0);
            self.cta_mag_y.retarget(0.0);
        }
        self.cta_mag_x.step(dt);
        self.cta_mag_y.step(dt);

        for (_, _, ripple) in &mut self.ripples {
            ripple.advance(dt);
        }
        self.ripples.retain(|(_, _, ripple)| ripple.is_active());

        let now_ms = self.now_ms();
        self.password.sync_beads(now_ms);
        self.password.tick_caret(now_ms);
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.regions
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(x, y))
            .map(|(_, hit)| *hit)
    }

    fn on_pointer_move(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        self.pointer_norm_x
            .retarget(((x / WIDTH as f32) - 0.5).clamp(-1.0, 1.0) * 2.0);
        self.pointer_norm_y
            .retarget(((y / HEIGHT as f32) - 0.5).clamp(-1.0, 1.0) * 2.0);
        if self.dropdown_sb_drag {
            self.scroll_dropdown_to_y(y);
            return;
        }
        self.hover = self.hit_at(x, y);
    }

    fn on_pointer_press(&mut self, x: f32, y: f32) {
        self.on_pointer_move(x, y);
        if self.dropdown_open {
            let sb = self.dropdown_sb_track;
            if sb.w > 0.0
                && sb.h > 0.0
                && Rect::new(sb.x - 10.0, sb.y, sb.w + 16.0, sb.h).contains(x, y)
            {
                self.dropdown_sb_drag = true;
                self.scroll_dropdown_to_y(y);
                return;
            }
            let in_panel = self.dropdown_panel.contains(x, y);
            let in_trigger = self.hover == Some(Hit::VersionTrigger);
            if !in_panel && !in_trigger {
                self.dropdown_open = false;
                self.dropdown_sb_drag = false;
                self.pressed = None;
                return;
            }
        }
        self.pressed = self.hover;
        if let Some(hit) = self.pressed {
            let mut ripple = RippleTween::new();
            ripple.start();
            self.ripples.push((hit, (x, y), ripple));
        }
    }

    fn on_pointer_release(&mut self, x: f32, y: f32) -> bool {
        if self.dropdown_sb_drag {
            self.dropdown_sb_drag = false;
            return true;
        }
        self.on_pointer_move(x, y);
        let hit = self.pressed.take();
        if let Some(hit) = hit {
            if Some(hit) == self.hover {
                return self.activate_hit(hit);
            }
        }
        true
    }

    fn activate_hit(&mut self, hit: Hit) -> bool {
        match hit {
            Hit::StartSetup | Hit::Primary => self.activate_page(),
            Hit::Back => {
                self.back();
                true
            }
            Hit::Option => {
                if self.option_visible() {
                    self.xwayland = !self.xwayland;
                }
                true
            }
            Hit::VersionTrigger => {
                self.toggle_dropdown();
                true
            }
            Hit::VersionOption(idx) => {
                if idx < self.release_list_len() {
                    self.release_idx = idx;
                }
                self.dropdown_open = false;
                self.dropdown_sb_drag = false;
                true
            }
            Hit::RefreshReleases => {
                if !matches!(self.releases, ReleaseState::Loading(_)) {
                    self.releases = ReleaseState::Loading(spawn_release_fetch());
                }
                true
            }
            Hit::Eye => {
                if self.has_password() {
                    self.password.reveal = !self.password.reveal;
                    let now_ms = self.now_ms();
                    self.password.sync_beads(now_ms);
                }
                true
            }
            Hit::StepDot(index) => {
                if index < self.step && !self.busy() && !matches!(self.page, Page::Done) {
                    match index {
                        0 => self.set_page(Page::Welcome),
                        1 => {
                            self.password.reveal = false;
                            self.password.clear();
                            let now_ms = self.now_ms();
                            self.password.sync_beads(now_ms);
                            self.set_page(Page::Review);
                        }
                        2 => self.set_page(Page::Authorise(None)),
                        _ => {}
                    }
                }
                true
            }
        }
    }

    fn hover_t(&self, hit: Hit) -> f32 {
        self.hover_anim
            .get(&hit)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
    }

    fn press_t(&self, hit: Hit) -> f32 {
        self.press_anim
            .get(&hit)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
    }

    fn paint_ripple(&self, scene: &mut Scene, rect: Rect, radii: [f32; 4], hit: Hit, tint: Rgba) {
        for (candidate, (rx, ry), tween) in &self.ripples {
            if *candidate != hit {
                continue;
            }
            let (grow, fade) = tween.progress();
            press_ripple(
                scene,
                rect,
                radii,
                (rx - rect.x, ry - rect.y),
                grow,
                fade,
                0.24,
                tint,
            );
        }
    }

    fn paint_step_header(
        &self,
        scene: &mut Scene,
        ctx: &PaintCtx,
        eyebrow: &str,
        title: &str,
        subtitle: &str,
        e0: f32,
    ) {
        let cx = ctx.w * 0.5;
        scene.text_anchored(
            cx,
            52.0 + (1.0 - e0) * 10.0,
            eyebrow,
            11.5,
            680,
            with_alpha(ctx.primary, e0 * 0.92),
            FontFamily::Sans,
            TextAnchor::Center,
        );
        scene.text_anchored(
            cx,
            72.0 + (1.0 - e0) * 14.0,
            title,
            34.0,
            720,
            with_alpha(ctx.ink, e0),
            FontFamily::Display,
            TextAnchor::Center,
        );
        if !subtitle.is_empty() {
            scene.text_anchored(
                cx,
                116.0 + (1.0 - e0) * 10.0,
                subtitle,
                14.5,
                430,
                with_alpha(ctx.dim, e0),
                FontFamily::Sans,
                TextAnchor::Center,
            );
        }
    }

    fn paint_welcome(&mut self, scene: &mut Scene, ctx: &PaintCtx, rv: impl Fn(f32) -> f32) {
        let cx = ctx.w * 0.5;
        let e0 = rv(0.0);
        let crest_base = 114.0;
        let headline_size = 50.0;
        let sub_size = 16.5;
        let btn_h_base = 56.0;
        let gap1 = 30.0;
        let gap2 = 14.0;
        let gap3 = 38.0;
        let stack_h = crest_base + gap1 + headline_size + gap2 + sub_size + gap3 + btn_h_base;
        let top_y = ((ctx.h - stack_h) * 0.48).max(48.0);
        let crest_cy = top_y + crest_base * 0.5;
        let headline_y = top_y + crest_base + gap1;
        let sub_y = headline_y + headline_size + gap2;
        let btn_cy = sub_y + sub_size + gap3 + btn_h_base * 0.5;

        let intro_bloom = 0.76 + 0.24 * ctx.intro_t;
        let crest_sz = crest_base * (0.72 + 0.28 * e0);
        let bob_y = (ctx.t * 0.65).sin() * 5.0;
        let logo_cy = crest_cy + bob_y;
        let halo_pulse = (1.0 + 0.05 * (ctx.t * 1.1).sin()) * intro_bloom;
        scene.soft_shadow_round_rect(
            cx - crest_sz * 0.68 * halo_pulse,
            logo_cy - crest_sz * 0.68 * halo_pulse,
            crest_sz * 1.36 * halo_pulse,
            crest_sz * 1.36 * halo_pulse,
            crest_sz * 0.68 * halo_pulse,
            52.0,
            with_alpha(ctx.primary, 0.08 * e0),
        );
        scene.shape_morph_rotated(
            cx - crest_sz * 0.5,
            logo_cy - crest_sz * 0.5,
            crest_sz,
            crest_sz,
            MaterialShape::Cookie12Sided,
            MaterialShape::Circle,
            0.34 + 0.14 * (ctx.t * 0.55).sin(),
            ctx.t * 0.10,
            with_alpha(ctx.primary_c, 0.94 * e0),
        );
        let mark_sz = crest_base * 0.56;
        let tint = [
            (ctx.on_primary_c[0] * 255.0).round() as u8,
            (ctx.on_primary_c[1] * 255.0).round() as u8,
            (ctx.on_primary_c[2] * 255.0).round() as u8,
        ];
        scene.mark(cx - mark_sz * 0.5, logo_cy - mark_sz * 0.5, mark_sz, Some(tint), e0);

        let e1 = rv(0.14);
        scene.text_anchored(
            cx,
            headline_y + (1.0 - e1) * 22.0,
            "Bwliss Setup",
            headline_size,
            720,
            with_alpha(ctx.ink, e1),
            FontFamily::Display,
            TextAnchor::Center,
        );
        let e2 = rv(0.26);
        scene.text_anchored(
            cx,
            sub_y + (1.0 - e2) * 14.0,
            "A blazingly fast, yet beautiful desktop for KitWM.",
            sub_size,
            430,
            with_alpha(ctx.dim, e2),
            FontFamily::Sans,
            TextAnchor::Center,
        );

        let e3 = rv(0.40);
        let cta_label = "Set up Bwliss";
        let base_w = (text_width(cta_label, 16.5, 660) + 88.0).max(236.0);
        let btn_w = base_w + self.cta_hover.value * 12.0 - self.cta_press.value * 8.0;
        let btn_h = btn_h_base + self.cta_hover.value * 3.0 - self.cta_press.value * 4.0;
        let btn_r =
            (btn_h * 0.5) * (1.0 - 0.28 * self.cta_press.value) + 12.0 * self.cta_press.value;
        let bx = cx - btn_w * 0.5 + self.cta_mag_x.value;
        let by = btn_cy - btn_h * 0.5 + (1.0 - e3) * 20.0 + self.cta_mag_y.value;
        let btn = Rect::new(bx, by, btn_w, btn_h);
        self.cta_center = (cx, btn_cy);

        let pulse = 0.5 + 0.5 * (ctx.t * 2.5).sin();
        scene.soft_shadow_round_rect(
            bx - 12.0,
            by - 8.0,
            btn_w + 24.0,
            btn_h + 18.0,
            btn_r + 10.0,
            26.0,
            with_alpha(ctx.primary, (0.08 + 0.04 * pulse + 0.06 * self.cta_hover.value) * e3),
        );
        scene.round_rect(bx, by, btn_w, btn_h, btn_r, with_alpha(ctx.primary, e3));
        let sweep = ((ctx.t * 0.48) % 1.75) - 0.35;
        if sweep > 0.0 && sweep < 1.0 {
            let sx = bx + sweep * (btn_w - 60.0);
            let sa = (1.0 - (sweep - 0.5).abs() * 2.0).max(0.0) * 0.22 * e3;
            scene.round_rect(
                sx,
                by + 4.0,
                60.0,
                btn_h - 8.0,
                (btn_h - 8.0) * 0.5,
                with_alpha([1.0, 1.0, 1.0, 1.0], sa),
            );
        }
        if self.cta_hover.value > 0.01 {
            scene.round_rect(
                bx,
                by,
                btn_w,
                btn_h,
                btn_r,
                with_alpha(ctx.on_primary, 0.08 * self.cta_hover.value),
            );
        }
        self.paint_ripple(scene, btn, [btn_r; 4], Hit::StartSetup, ctx.on_primary);
        scene.text_anchored(
            btn.cx() - 12.0,
            text_vcenter(btn.cy(), 16.5),
            cta_label,
            16.5,
            660,
            with_alpha(ctx.on_primary, e3),
            FontFamily::Sans,
            TextAnchor::Center,
        );
        let arrow_nudge = self.cta_hover.value * 5.0 + (ctx.t * 3.0).sin() * 1.4;
        scene.text_anchored(
            btn.right() - 26.0 + arrow_nudge,
            icon_vcenter(btn.cy(), 20.0),
            "arrow_forward",
            20.0,
            400,
            with_alpha(ctx.on_primary, e3),
            FontFamily::Icons,
            TextAnchor::Center,
        );
        self.regions.push((btn, Hit::StartSetup));
    }

    fn paint_group_row_bg(
        &self,
        scene: &mut Scene,
        ctx: &PaintCtx,
        rect: Rect,
        index: usize,
        count: usize,
        alpha: f32,
    ) {
        let tr = if index == 0 { 20.0 } else { 7.0 };
        let br = if index + 1 == count { 20.0 } else { 7.0 };
        scene.outlined_round_rect_radii(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            [tr, tr, br, br],
            1.0,
            with_alpha(ctx.surface_card, ctx.surface_card[3] * alpha),
            with_alpha(ctx.border_subtle, ctx.border_subtle[3] * alpha),
        );
    }

    fn paint_row_icon(&self, scene: &mut Scene, ctx: &PaintCtx, cx: f32, cy: f32, glyph: &str, alpha: f32) {
        let sz = 38.0;
        scene.round_rect(
            cx - sz * 0.5,
            cy - sz * 0.5,
            sz,
            sz,
            12.0,
            with_alpha(ctx.primary_c, 0.72 * alpha),
        );
        scene.text_anchored(
            cx,
            icon_vcenter(cy, 19.0),
            glyph,
            19.0,
            400,
            with_alpha(ctx.on_primary_c, alpha),
            FontFamily::Icons,
            TextAnchor::Center,
        );
    }

    fn paint_review(&mut self, scene: &mut Scene, ctx: &PaintCtx, rv: impl Fn(f32) -> f32) {
        let cx = ctx.w * 0.5;
        let x = cx - GROUP_W * 0.5;
        let e0 = rv(0.0);
        self.paint_step_header(scene, ctx, "STEP 1 OF 3", "Ready to install", "", e0);

        let show_xwayland = self.option_visible();
        let row_count = if show_xwayland { 3 } else { 2 };
        let row_h = 74.0;
        let gap = 5.0;
        let group_h = row_count as f32 * row_h + (row_count - 1) as f32 * gap;
        let footer_top = ctx.h - 90.0;
        let header_bottom = 136.0;
        let start_y = header_bottom + ((footer_top - header_bottom - group_h) * 0.44).max(18.0);

        let (repo_name, repo_sub, repo_glyph) = repository_info(&self.platform);
        let er0 = rv(0.06);
        let r0 = Rect::new(x, start_y + (1.0 - er0) * 14.0, GROUP_W, row_h);
        self.paint_group_row_bg(scene, ctx, r0, 0, row_count, er0);
        self.paint_row_icon(scene, ctx, r0.x + 36.0, r0.cy(), repo_glyph, er0);
        scene.text(
            r0.x + 68.0,
            text_vcenter(r0.y + row_h * 0.35, 14.5),
            repo_name,
            14.5,
            640,
            with_alpha(ctx.ink, er0),
            FontFamily::Sans,
        );
        scene.text(
            r0.x + 68.0,
            text_vcenter(r0.y + row_h * 0.68, 12.5),
            repo_sub,
            12.5,
            430,
            with_alpha(ctx.dim, er0),
            FontFamily::Sans,
        );
        scene.text_anchored(
            r0.right() - 22.0,
            text_vcenter(r0.cy(), 12.5),
            host_arch(),
            12.5,
            560,
            with_alpha(ctx.dim, er0 * 0.85),
            FontFamily::Mono,
            TextAnchor::End,
        );

        let er1 = rv(0.12);
        let r1 = Rect::new(
            x,
            start_y + row_h + gap + (1.0 - er1) * 14.0,
            GROUP_W,
            row_h,
        );
        self.paint_group_row_bg(scene, ctx, r1, 1, row_count, er1);
        self.paint_row_icon(scene, ctx, r1.x + 36.0, r1.cy(), "sell", er1);
        scene.text(
            r1.x + 68.0,
            text_vcenter(r1.y + row_h * 0.35, 14.5),
            "Version",
            14.5,
            640,
            with_alpha(ctx.ink, er1),
            FontFamily::Sans,
        );
        match &self.releases {
            ReleaseState::Loading(_) => {
                scene.ring_arc(
                    r1.x + 68.0,
                    r1.y + row_h * 0.68 - 6.0,
                    12.0,
                    12.0,
                    1.8,
                    ctx.t * 5.0,
                    4.0,
                    with_alpha(ctx.primary, er1),
                );
                scene.text(
                    r1.x + 86.0,
                    text_vcenter(r1.y + row_h * 0.68, 12.5),
                    "Checking releases…",
                    12.5,
                    430,
                    with_alpha(ctx.dim, er1),
                    FontFamily::Sans,
                );
            }
            ReleaseState::Ready(list) => {
                let sub = list
                    .get(self.release_idx)
                    .map(|r| r.channel_label())
                    .unwrap_or("Release");
                scene.text(
                    r1.x + 68.0,
                    text_vcenter(r1.y + row_h * 0.68, 12.5),
                    sub,
                    12.5,
                    430,
                    with_alpha(ctx.dim, er1),
                    FontFamily::Sans,
                );
            }
            ReleaseState::Unavailable(reason) => {
                let text = if reason.contains("No published releases") {
                    "No releases yet · will install latest"
                } else {
                    "Offline · will install latest"
                };
                scene.text(
                    r1.x + 68.0,
                    text_vcenter(r1.y + row_h * 0.68, 12.5),
                    text,
                    12.5,
                    430,
                    with_alpha(ctx.dim, er1),
                    FontFamily::Sans,
                );
            }
        }

        let can_pick = self.release_list_len() > 0;
        let show_refresh = matches!(self.releases, ReleaseState::Unavailable(_));
        let trigger_w = 210.0;
        let trigger_h = 38.0;
        let right_pad = if show_refresh { 58.0 } else { 20.0 };
        let trig_hov = self.hover_t(Hit::VersionTrigger);
        let trig_prs = self.press_t(Hit::VersionTrigger);
        let trig = Rect::new(
            r1.right() - right_pad - trigger_w + trig_prs * 1.0,
            r1.cy() - trigger_h * 0.5 + trig_prs * 0.8,
            trigger_w - trig_prs * 2.0,
            trigger_h - trig_prs * 1.6,
        );
        self.dropdown_anchor = trig;
        scene.outlined_round_rect(
            trig.x,
            trig.y,
            trig.w,
            trig.h,
            12.0,
            if self.dropdown_open { 1.6 } else { 1.0 },
            with_alpha(ctx.surface_chip, ctx.surface_chip[3] * er1),
            with_alpha(
                if self.dropdown_open {
                    ctx.primary
                } else {
                    ctx.border_subtle
                },
                er1,
            ),
        );
        if can_pick && trig_hov > 0.01 {
            scene.round_rect(
                trig.x,
                trig.y,
                trig.w,
                trig.h,
                12.0,
                with_alpha(ctx.ink, 0.07 * trig_hov * er1),
            );
        }
        if can_pick {
            self.paint_ripple(scene, trig, [12.0; 4], Hit::VersionTrigger, ctx.primary);
        }
        let ver_label = ellipsize(&self.selected_release_label(), 13.0, 560, trig.w - 46.0);
        scene.text(
            trig.x + 14.0,
            text_vcenter(trig.cy(), 13.0),
            &ver_label,
            13.0,
            560,
            with_alpha(if can_pick { ctx.ink } else { ctx.dim }, er1),
            FontFamily::Sans,
        );
        scene.text_anchored(
            trig.right() - 18.0,
            icon_vcenter(trig.cy(), 19.0),
            if self.dropdown_open {
                "expand_less"
            } else {
                "expand_more"
            },
            19.0,
            500,
            with_alpha(ctx.dim, if can_pick { er1 } else { er1 * 0.45 }),
            FontFamily::Icons,
            TextAnchor::Center,
        );
        if can_pick {
            self.regions.push((trig, Hit::VersionTrigger));
        }

        if show_refresh {
            let ref_hov = self.hover_t(Hit::RefreshReleases);
            let ref_prs = self.press_t(Hit::RefreshReleases);
            let sz = 32.0 - ref_prs * 2.0;
            let rb = Rect::new(
                r1.right() - 18.0 - sz + ref_prs,
                r1.cy() - sz * 0.5,
                sz,
                sz,
            );
            if ref_hov > 0.01 {
                scene.round_rect(
                    rb.x,
                    rb.y,
                    rb.w,
                    rb.h,
                    rb.h * 0.5,
                    with_alpha(ctx.ink, 0.09 * ref_hov * er1),
                );
            }
            self.paint_ripple(scene, rb, [rb.h * 0.5; 4], Hit::RefreshReleases, ctx.primary);
            scene.text_anchored(
                rb.cx(),
                icon_vcenter(rb.cy(), 18.0),
                "refresh",
                18.0,
                500,
                with_alpha(ctx.dim, er1),
                FontFamily::Icons,
                TextAnchor::Center,
            );
            self.regions.push((rb, Hit::RefreshReleases));
        }

        if show_xwayland {
            let er2 = rv(0.18);
            let r2 = Rect::new(
                x,
                start_y + (row_h + gap) * 2.0 + (1.0 - er2) * 14.0,
                GROUP_W,
                row_h,
            );
            self.paint_group_row_bg(scene, ctx, r2, 2, row_count, er2);
            let row_hov = self.hover_t(Hit::Option);
            if row_hov > 0.01 {
                scene.round_rect_radii(
                    r2.x,
                    r2.y,
                    r2.w,
                    r2.h,
                    [7.0, 7.0, 20.0, 20.0],
                    with_alpha(ctx.ink, 0.035 * row_hov * er2),
                );
            }
            self.paint_row_icon(scene, ctx, r2.x + 36.0, r2.cy(), "desktop_windows", er2);
            scene.text(
                r2.x + 68.0,
                text_vcenter(r2.y + row_h * 0.35, 14.5),
                "XWayland",
                14.5,
                640,
                with_alpha(ctx.ink, er2),
                FontFamily::Sans,
            );
            scene.text(
                r2.x + 68.0,
                text_vcenter(r2.y + row_h * 0.68, 12.5),
                "Run legacy X11 applications.",
                12.5,
                430,
                with_alpha(ctx.dim, er2),
                FontFamily::Sans,
            );

            let tw = 52.0;
            let th = 30.0;
            let prs = self.press_t(Hit::Option);
            let pad = prs * 1.5;
            let tr = Rect::new(
                r2.right() - 22.0 - tw + pad,
                r2.cy() - th * 0.5 + pad,
                tw - pad * 2.0,
                th - pad * 2.0,
            );
            let anim = self.toggle_spring.value.clamp(0.0, 1.0);
            let track_col = mix(
                with_alpha(ctx.surface_chip, er2),
                with_alpha(ctx.primary, er2),
                anim,
            );
            scene.outlined_round_rect(
                tr.x,
                tr.y,
                tr.w,
                tr.h,
                tr.h * 0.5,
                1.5,
                track_col,
                if self.xwayland {
                    [0.0; 4]
                } else {
                    with_alpha(ctx.border_subtle, er2)
                },
            );
            if row_hov > 0.01 {
                scene.round_rect(
                    tr.x,
                    tr.y,
                    tr.w,
                    tr.h,
                    tr.h * 0.5,
                    with_alpha(
                        if self.xwayland {
                            ctx.on_primary
                        } else {
                            ctx.ink
                        },
                        0.08 * row_hov * er2,
                    ),
                );
            }
            self.paint_ripple(
                scene,
                tr,
                [tr.h * 0.5; 4],
                Hit::Option,
                with_alpha(
                    if self.xwayland {
                        ctx.on_primary
                    } else {
                        ctx.primary
                    },
                    er2,
                ),
            );
            let thumb_sz = (18.0 + 6.0 * anim + row_hov * 1.5 + prs * 2.0).min(tr.h - 4.0);
            let thumb_x = tr.x + 6.0 + anim * (tr.w - 12.0 - thumb_sz);
            let thumb_y = tr.cy() - thumb_sz * 0.5;
            scene.round_rect(
                thumb_x,
                thumb_y,
                thumb_sz,
                thumb_sz,
                thumb_sz * 0.5,
                with_alpha(
                    if self.xwayland {
                        ctx.on_primary
                    } else {
                        ctx.dim
                    },
                    er2,
                ),
            );
            if anim > 0.6 {
                scene.check_mark(
                    thumb_x + 5.0,
                    thumb_y + 5.0,
                    thumb_sz - 10.0,
                    2.0,
                    ((anim - 0.6) / 0.4).clamp(0.0, 1.0),
                    with_alpha(ctx.primary, er2),
                );
            }
            if !self.dropdown_open {
                self.regions.push((r2, Hit::Option));
            }
        }
    }

    fn paint_version_dropdown(&mut self, scene: &mut Scene, ctx: &PaintCtx) {
        let ReleaseState::Ready(list) = &self.releases else {
            return;
        };
        if list.is_empty() {
            return;
        }
        let anchor = self.dropdown_anchor;
        let shown_rows = list.len().clamp(1, VERSION_MAX_ROWS);
        let panel_h = shown_rows as f32 * VERSION_ROW_H + 12.0;
        let space_below = ctx.h - 90.0 - anchor.bottom();
        let py = if space_below >= panel_h + 8.0 {
            anchor.bottom() + 6.0
        } else {
            (anchor.y - panel_h - 6.0).max(16.0)
        };
        let panel = Rect::new(anchor.x, py, anchor.w, panel_h);
        self.dropdown_panel = panel;

        scene.soft_shadow_round_rect(
            panel.x,
            panel.y + 6.0,
            panel.w,
            panel.h,
            16.0,
            24.0,
            with_alpha([0.0, 0.0, 0.0, 1.0], 0.48),
        );
        scene.outlined_round_rect(
            panel.x,
            panel.y,
            panel.w,
            panel.h,
            16.0,
            1.2,
            with_alpha(ctx.surface_card, 0.98),
            ctx.border_subtle,
        );

        let max_scroll = ((list.len() as f32 * VERSION_ROW_H) - (panel_h - 12.0)).max(0.0);
        self.dropdown_scroll = self.dropdown_scroll.clamp(0.0, max_scroll);
        let first_idx = (self.dropdown_scroll / VERSION_ROW_H).floor() as usize;

        for (offset, (idx, rel)) in list
            .iter()
            .enumerate()
            .skip(first_idx)
            .take(VERSION_MAX_ROWS)
            .enumerate()
        {
            let ry = panel.y + 6.0 + offset as f32 * VERSION_ROW_H;
            let r = Rect::new(panel.x + 6.0, ry, panel.w - 12.0, VERSION_ROW_H);
            let active = idx == self.release_idx;
            let hovered = self.hover == Some(Hit::VersionOption(idx));
            if active || hovered {
                scene.round_rect(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    10.0,
                    if active {
                        ctx.secondary_c
                    } else {
                        with_alpha(ctx.ink, 0.08)
                    },
                );
            }
            self.paint_ripple(
                scene,
                r,
                [10.0; 4],
                Hit::VersionOption(idx),
                if active { ctx.primary } else { ctx.ink },
            );
            let label = ellipsize(&rel.tag, 13.0, if active { 640 } else { 520 }, r.w - 72.0);
            scene.text(
                r.x + 12.0,
                text_vcenter(r.cy(), 13.0),
                &label,
                13.0,
                if active { 640 } else { 520 },
                if active { ctx.on_primary_c } else { ctx.ink },
                FontFamily::Sans,
            );
            if active {
                scene.text_anchored(
                    r.right() - 14.0,
                    icon_vcenter(r.cy(), 17.0),
                    "check",
                    17.0,
                    600,
                    ctx.primary,
                    FontFamily::Icons,
                    TextAnchor::Center,
                );
            } else if rel.prerelease {
                scene.text_anchored(
                    r.right() - 12.0,
                    text_vcenter(r.cy(), 11.5),
                    rel.channel_label(),
                    11.5,
                    500,
                    ctx.dim,
                    FontFamily::Sans,
                    TextAnchor::End,
                );
            }
            self.regions.push((r, Hit::VersionOption(idx)));
        }

        if max_scroll > 1.0 {
            let track_h = panel_h - 16.0;
            let track_x = panel.right() - 8.0;
            let track_y = panel.y + 8.0;
            let sb_w = if self.dropdown_sb_drag { 6.0 } else { 4.0 };
            self.dropdown_sb_track = Rect::new(track_x, track_y, 8.0, track_h);
            scene.round_rect(
                track_x + (8.0 - sb_w) * 0.5,
                track_y,
                sb_w,
                track_h,
                sb_w * 0.5,
                with_alpha(ctx.ink, 0.08),
            );
            let thumb_h =
                (track_h * (shown_rows as f32 / list.len().max(1) as f32)).clamp(24.0, track_h);
            let ty = track_y + (self.dropdown_scroll / max_scroll) * (track_h - thumb_h);
            scene.round_rect(
                track_x + (8.0 - sb_w) * 0.5,
                ty,
                sb_w,
                thumb_h,
                sb_w * 0.5,
                with_alpha(
                    if self.dropdown_sb_drag {
                        ctx.primary
                    } else {
                        ctx.ink
                    },
                    if self.dropdown_sb_drag { 0.85 } else { 0.36 },
                ),
            );
        } else {
            self.dropdown_sb_track = Rect::new(0.0, 0.0, 0.0, 0.0);
        }
    }

    fn paint_authorise(
        &mut self,
        scene: &mut Scene,
        ctx: &PaintCtx,
        theme: &ThemePalette,
        error_message: Option<&str>,
        rv: impl Fn(f32) -> f32,
    ) {
        let cx = ctx.w * 0.5;
        let e0 = rv(0.0);
        self.paint_step_header(
            scene,
            ctx,
            "STEP 2 OF 3",
            "Authorise installation",
            "Enter your sudo password to install the packages.",
            e0,
        );
        let e1 = rv(0.08);
        let card_h = if error_message.is_some() { 132.0 } else { 102.0 };
        let footer_top = ctx.h - 90.0;
        let header_bottom = 152.0;
        let card_y =
            header_bottom + ((footer_top - header_bottom - card_h) * 0.42).max(24.0) + (1.0 - e1) * 14.0;
        let card = Rect::new(cx - GROUP_W * 0.5, card_y, GROUP_W, card_h);
        scene.outlined_round_rect(
            card.x,
            card.y,
            card.w,
            card.h,
            24.0,
            1.0,
            with_alpha(ctx.surface_card, ctx.surface_card[3] * e1),
            with_alpha(ctx.border_subtle, ctx.border_subtle[3] * e1),
        );

        let field = Rect::new(card.x + 24.0, card.y + 24.0, card.w - 48.0, 54.0);
        self.password_rect = field;
        let eye = Rect::new(field.right() - 46.0, field.cy() - 20.0, 40.0, 40.0);
        let eye_hov = self.hover_t(Hit::Eye);
        if eye_hov > 0.01 {
            scene.round_rect(
                eye.x,
                eye.y,
                eye.w,
                eye.h,
                20.0,
                with_alpha(ctx.ink, 0.08 * eye_hov),
            );
        }
        self.paint_ripple(scene, eye, [20.0; 4], Hit::Eye, ctx.primary);
        let metrics = AuthFieldMetrics {
            dp_scale: 1.0,
            fs_scale: 1.0,
            ms_scale: 1.0,
            pill_scale: 1.0,
        };
        let colors = AuthFieldColors {
            accent: ctx.primary,
            on_accent: ctx.on_primary,
            success: ctx.primary,
            on_success: ctx.on_primary,
            error: ctx.error,
            text: ctx.ink,
            subtext: ctx.dim,
            surface_highest: rgba(theme.surface_container_highest, 1.0),
            outline: rgba(theme.outline_variant, 1.0),
        };
        let measure = |text: &str, size: f32| text_width(text, size, 420);
        let spec = AuthFieldSpec {
            field: &self.password,
            now_ms: self.now_ms(),
            placeholder: "Sudo password",
            leading_glyph: "lock",
            focused: true,
            good: false,
            bad: error_message.is_some(),
            busy: false,
            show_placeholder: true,
            eye: Some(self.password.reveal),
            submit: None,
            metrics,
            measure: &measure,
            good_since_ms: None,
            success_text: "",
        };
        let _ = draw_auth_field(scene, field, &spec, &colors, theme);
        self.regions.push((eye, Hit::Eye));

        if let Some(message) = error_message {
            let shown = elide_to_width(message, card.w - 48.0, 13.0);
            scene.text_anchored(
                cx,
                text_vcenter(card.bottom() - 26.0, 13.0),
                shown,
                13.0,
                500,
                ctx.error,
                FontFamily::Sans,
                TextAnchor::Center,
            );
        }
    }

    fn paint_installing(&self, scene: &mut Scene, ctx: &PaintCtx, stage_text: &str, rv: impl Fn(f32) -> f32) {
        let cx = ctx.w * 0.5;
        let e0 = rv(0.0);
        self.paint_step_header(
            scene,
            ctx,
            "STEP 3 OF 3",
            "Installing Bwliss",
            "Keep this window open until installation finishes.",
            e0,
        );
        let e1 = rv(0.08);
        let card_h = 224.0;
        let footer_top = ctx.h - 90.0;
        let header_bottom = 152.0;
        let card_y =
            header_bottom + ((footer_top - header_bottom - card_h) * 0.42).max(20.0) + (1.0 - e1) * 14.0;
        let card = Rect::new(cx - GROUP_W * 0.5, card_y, GROUP_W, card_h);
        scene.outlined_round_rect(
            card.x,
            card.y,
            card.w,
            card.h,
            24.0,
            1.0,
            with_alpha(ctx.surface_card, ctx.surface_card[3] * e1),
            with_alpha(ctx.border_subtle, ctx.border_subtle[3] * e1),
        );

        let cy = card.y + 76.0;
        let spin_sz = 54.0 + 3.0 * (ctx.t * 2.2).sin();
        let morph = 0.34 + 0.14 * (ctx.t * 0.7).sin();
        scene.soft_shadow_round_rect(
            cx - spin_sz * 0.85,
            cy - spin_sz * 0.85,
            spin_sz * 1.7,
            spin_sz * 1.7,
            spin_sz * 0.85,
            32.0,
            with_alpha(ctx.primary, 0.10 * e1),
        );
        scene.shape_morph_rotated(
            cx - spin_sz * 0.5,
            cy - spin_sz * 0.5,
            spin_sz,
            spin_sz,
            MaterialShape::Clover8Leaf,
            MaterialShape::Circle,
            morph,
            ctx.t * 0.55,
            with_alpha(ctx.primary_c, e1),
        );
        let mark_sz = spin_sz * 0.44;
        let tint = [
            (ctx.on_primary_c[0] * 255.0).round() as u8,
            (ctx.on_primary_c[1] * 255.0).round() as u8,
            (ctx.on_primary_c[2] * 255.0).round() as u8,
        ];
        scene.mark(cx - mark_sz * 0.5, cy - mark_sz * 0.5, mark_sz, Some(tint), e1);
        scene.ring_arc(
            cx - 42.0,
            cy - 42.0,
            84.0,
            84.0,
            2.6,
            ctx.t * 4.0,
            4.2,
            with_alpha(ctx.primary, 0.88 * e1),
        );

        scene.text_anchored(
            cx,
            text_vcenter(card.y + 144.0, 14.5),
            stage_text,
            14.5,
            560,
            with_alpha(ctx.ink, e1),
            FontFamily::Sans,
            TextAnchor::Center,
        );
        let (repo_name, _, _) = repository_info(&self.platform);
        let meta = format!("{} · {}", self.selected_release_label(), repo_name);
        scene.text_anchored(
            cx,
            text_vcenter(card.y + 168.0, 12.5),
            &meta,
            12.5,
            440,
            with_alpha(ctx.dim, e1),
            FontFamily::Sans,
            TextAnchor::Center,
        );

        let track = Rect::new(card.x + 48.0, card.bottom() - 26.0, card.w - 96.0, 6.0);
        scene.round_rect(
            track.x,
            track.y,
            track.w,
            track.h,
            3.0,
            with_alpha(ctx.surface_chip, 0.85 * e1),
        );
        let phase = (ctx.t * 0.48).fract();
        let seg_w = 156.0;
        let travel = (track.w - seg_w).max(0.0);
        let seg_x = track.x + travel * (0.5 - 0.5 * (phase * std::f32::consts::TAU).cos());
        scene.soft_shadow_round_rect(
            seg_x,
            track.y - 3.0,
            seg_w,
            track.h + 6.0,
            6.0,
            10.0,
            with_alpha(ctx.primary, 0.28 * e1),
        );
        scene.round_rect(
            seg_x,
            track.y,
            seg_w,
            track.h,
            3.0,
            with_alpha(ctx.primary, e1),
        );
    }

    fn paint_done(&mut self, scene: &mut Scene, ctx: &PaintCtx, rv: impl Fn(f32) -> f32) {
        let cx = ctx.w * 0.5;
        let e0 = rv(0.0);
        let sz_base = 104.0;
        let headline_size = 44.0;
        let sub_size = 15.0;
        let extra_h = if self.platform == "nix" { 52.0 } else { 0.0 };
        let btn_h_base = 54.0;
        let stack_h = sz_base + 28.0 + headline_size + 14.0 + sub_size + extra_h + 36.0 + btn_h_base;
        let top_y = ((ctx.h - stack_h) * 0.48).max(52.0);
        let crest_cy = top_y + sz_base * 0.5;
        let headline_y = top_y + sz_base + 28.0;
        let sub_y = headline_y + headline_size + 14.0;

        let sz = sz_base * (0.72 + 0.28 * e0);
        scene.soft_shadow_round_rect(
            cx - sz * 0.7,
            crest_cy - sz * 0.7,
            sz * 1.4,
            sz * 1.4,
            sz * 0.7,
            48.0,
            with_alpha(ctx.primary, 0.11 * e0),
        );
        scene.shape_morph_rotated(
            cx - sz * 0.5,
            crest_cy - sz * 0.5,
            sz,
            sz,
            MaterialShape::Cookie9Sided,
            MaterialShape::Circle,
            0.22,
            ctx.t * 0.16,
            with_alpha(ctx.primary, e0),
        );
        scene.check_mark(cx - 21.0, crest_cy - 21.0, 42.0, 4.8, e0, ctx.on_primary);

        let e1 = rv(0.14);
        scene.text_anchored(
            cx,
            headline_y + (1.0 - e1) * 18.0,
            "Bwliss is installed",
            headline_size,
            720,
            with_alpha(ctx.ink, e1),
            FontFamily::Display,
            TextAnchor::Center,
        );
        let sub = if self.platform == "nix" {
            "From a TTY, start your session with:"
        } else {
            "Sign out and choose Bwliss from your login screen."
        };
        scene.text_anchored(
            cx,
            sub_y,
            sub,
            sub_size,
            440,
            with_alpha(ctx.dim, e1),
            FontFamily::Sans,
            TextAnchor::Center,
        );

        if self.platform == "nix" {
            let cmd = "/nix/var/nix/profiles/default/bin/bwliss-session";
            let cw = (text_width(cmd, 13.0, 520) + 40.0).min(GROUP_W);
            let box_rect = Rect::new(cx - cw * 0.5, sub_y + 28.0, cw, 38.0);
            scene.outlined_round_rect(
                box_rect.x,
                box_rect.y,
                box_rect.w,
                box_rect.h,
                12.0,
                1.0,
                with_alpha(ctx.surface_card, 0.9 * e1),
                with_alpha(ctx.border_subtle, e1),
            );
            scene.text_anchored(
                box_rect.cx(),
                text_vcenter(box_rect.cy(), 13.0),
                cmd,
                13.0,
                520,
                with_alpha(ctx.primary, e1),
                FontFamily::Mono,
                TextAnchor::Center,
            );
        }

        let btn_cy = sub_y + sub_size + extra_h + 36.0 + btn_h_base * 0.5;
        let btn_w = (text_width("Done", 16.0, 660) + 84.0).max(180.0)
            + self.cta_hover.value * 12.0
            - self.cta_press.value * 8.0;
        let btn_h = btn_h_base - self.cta_press.value * 4.0;
        let btn_r = btn_h * 0.5;
        let bx = cx - btn_w * 0.5 + self.cta_mag_x.value;
        let by = btn_cy - btn_h * 0.5 + self.cta_mag_y.value;
        let btn = Rect::new(bx, by, btn_w, btn_h);
        self.cta_center = (cx, btn_cy);
        scene.soft_shadow_round_rect(
            bx - 8.0,
            by - 6.0,
            btn_w + 16.0,
            btn_h + 14.0,
            30.0,
            24.0,
            with_alpha(ctx.primary, 0.10 + 0.05 * self.cta_hover.value),
        );
        scene.round_rect(bx, by, btn_w, btn_h, btn_r, with_alpha(ctx.primary, e1));
        if self.cta_hover.value > 0.01 {
            scene.round_rect(
                bx,
                by,
                btn_w,
                btn_h,
                btn_r,
                with_alpha(ctx.on_primary, 0.08 * self.cta_hover.value),
            );
        }
        self.paint_ripple(scene, btn, [btn_r; 4], Hit::Primary, ctx.on_primary);
        scene.text_anchored(
            btn.cx(),
            text_vcenter(btn.cy(), 16.0),
            "Done",
            16.0,
            660,
            with_alpha(ctx.on_primary, e1),
            FontFamily::Sans,
            TextAnchor::Center,
        );
        self.regions.push((btn, Hit::Primary));
    }

    fn paint_error(
        &self,
        scene: &mut Scene,
        ctx: &PaintCtx,
        title: &str,
        message: &str,
        rv: impl Fn(f32) -> f32,
    ) {
        let cx = ctx.w * 0.5;
        let e0 = rv(0.0);
        let cy = ctx.h * 0.44;
        scene.round_rect(
            cx - 42.0,
            cy - 108.0,
            84.0,
            84.0,
            28.0,
            with_alpha(ctx.error_c, 0.88 * e0),
        );
        scene.text_anchored(
            cx,
            icon_vcenter(cy - 66.0, 36.0),
            "error",
            36.0,
            400,
            with_alpha(ctx.error, e0),
            FontFamily::Icons,
            TextAnchor::Center,
        );
        let e1 = rv(0.12);
        scene.text_anchored(
            cx,
            cy + 4.0 + (1.0 - e1) * 14.0,
            title,
            34.0,
            720,
            with_alpha(ctx.ink, e1),
            FontFamily::Display,
            TextAnchor::Center,
        );
        let shown = ellipsize(message, 14.5, 450, GROUP_W);
        scene.text_anchored(
            cx,
            text_vcenter(cy + 60.0, 14.5),
            &shown,
            14.5,
            450,
            with_alpha(ctx.dim, rv(0.20)),
            FontFamily::Sans,
            TextAnchor::Center,
        );
    }

    fn paint_footer(&mut self, scene: &mut Scene, ctx: &PaintCtx) {
        let y = ctx.h - 62.0;
        if self.back_visible() {
            let b_hov = self.hover_t(Hit::Back);
            let b_prs = self.press_t(Hit::Back);
            let width = (text_width("Back", 13.5, 580) + 46.0).max(96.0) - b_prs * 4.0;
            let height = 38.0 - b_prs * 2.0;
            let back = Rect::new(40.0 + b_prs * 2.0, y - 2.0 + b_prs * 1.0, width, height);
            scene.outlined_round_rect(
                back.x,
                back.y,
                back.w,
                back.h,
                height * 0.5,
                1.0,
                ctx.surface_chip,
                ctx.border_subtle,
            );
            if b_hov > 0.01 {
                scene.round_rect(
                    back.x,
                    back.y,
                    back.w,
                    back.h,
                    height * 0.5,
                    with_alpha(ctx.ink, 0.08 * b_hov),
                );
            }
            self.paint_ripple(scene, back, [height * 0.5; 4], Hit::Back, ctx.primary);
            scene.text_anchored(
                back.cx(),
                text_vcenter(back.cy(), 13.5),
                "Back",
                13.5,
                580,
                ctx.ink,
                FontFamily::Sans,
                TextAnchor::Center,
            );
            self.regions.push((back, Hit::Back));
        }

        if let Some(label) = self.primary_action() {
            let width = (text_width(label, 13.5, 640) + 48.0).max(116.0);
            let base = Rect::new(ctx.w - 40.0 - width, y - 2.0, width, 38.0);
            let n_hov = self.hover_t(Hit::Primary);
            let n_prs = self.press_t(Hit::Primary);
            let next = Rect::new(
                base.x + n_prs * 2.0 - n_hov * 2.0,
                base.y + n_prs * 1.0,
                base.w - n_prs * 4.0 + n_hov * 4.0,
                base.h - n_prs * 2.0,
            );
            scene.round_rect(next.x, next.y, next.w, next.h, next.h * 0.5, ctx.primary);
            if n_hov > 0.01 {
                scene.round_rect(
                    next.x,
                    next.y,
                    next.w,
                    next.h,
                    next.h * 0.5,
                    with_alpha(ctx.on_primary, 0.09 * n_hov),
                );
            }
            self.paint_ripple(scene, next, [next.h * 0.5; 4], Hit::Primary, ctx.on_primary);
            scene.text_anchored(
                next.cx(),
                text_vcenter(next.cy(), 13.5),
                label,
                13.5,
                640,
                ctx.on_primary,
                FontFamily::Sans,
                TextAnchor::Center,
            );
            self.regions.push((next, Hit::Primary));
        }
    }

    fn build_layers(&mut self) -> Vec<Scene> {
        self.regions.clear();
        let theme = iris_bloom_dark();
        let w = WIDTH as f32;
        let h = HEIGHT as f32;
        let t = self.time;

        let primary = rgba(theme.primary, 1.0);
        let secondary = rgba(theme.secondary, 1.0);
        let tertiary = rgba(theme.tertiary, 1.0);
        let primary_c = rgba(theme.primary_container, 1.0);
        let secondary_c = rgba(theme.secondary_container, 1.0);
        let on_primary = rgba(theme.on_primary, 1.0);
        let on_primary_c = rgba(theme.on_primary_container, 1.0);
        let error = rgba(theme.error, 1.0);
        let error_c = rgba(theme.error_container, 1.0);
        let ink = rgba(theme.on_surface, 1.0);
        let dim = rgba(theme.on_surface_variant, 1.0);
        let surface_card = with_alpha(rgba(theme.surface_container, 1.0), 0.688);
        let surface_chip = with_alpha(rgba(theme.surface_container_high, 1.0), 0.828);
        let border_subtle = with_alpha(rgba(theme.outline_variant, 1.0), 0.38);

        let px = self.pointer_norm_x.value;
        let py = self.pointer_norm_y.value;

        let mut bg = Scene::new([0.0, 0.0, 0.0, 1.0]);
        let aura_a = 0.070;
        let ox1 = w * (0.24 + 0.09 * (t * 0.25).sin()) - px * 24.0;
        let oy1 = h * (0.26 + 0.08 * (t * 0.19).cos()) - py * 18.0;
        let r1 = w.max(h) * 0.44;
        bg.soft_shadow_round_rect(
            ox1 - r1 * 0.5,
            oy1 - r1 * 0.5,
            r1,
            r1,
            r1 * 0.5,
            r1 * 0.38,
            with_alpha(primary, aura_a),
        );
        let ox2 = w * (0.76 + 0.08 * (t * 0.17 + 1.8).cos()) - px * 28.0;
        let oy2 = h * (0.70 + 0.08 * (t * 0.21 + 0.9).sin()) - py * 20.0;
        let r2 = w.max(h) * 0.40;
        bg.soft_shadow_round_rect(
            ox2 - r2 * 0.5,
            oy2 - r2 * 0.5,
            r2,
            r2,
            r2 * 0.5,
            r2 * 0.36,
            with_alpha(tertiary, aura_a * 0.80),
        );
        let ox3 = w * (0.50 + 0.10 * (t * 0.14 + 3.1).sin()) + px * 14.0;
        let oy3 = h * (0.48 + 0.09 * (t * 0.16 + 2.0).cos()) + py * 12.0;
        let r3 = w.max(h) * 0.30;
        bg.soft_shadow_round_rect(
            ox3 - r3 * 0.5,
            oy3 - r3 * 0.5,
            r3,
            r3,
            r3 * 0.5,
            r3 * 0.32,
            with_alpha(secondary, aura_a * 0.50),
        );

        let step_shapes = [
            MaterialShape::Cookie12Sided,
            MaterialShape::Puffy,
            MaterialShape::Clover8Leaf,
            MaterialShape::Flower,
            MaterialShape::Cookie9Sided,
        ];
        let shape = step_shapes[self.step.min(step_shapes.len() - 1)];
        let soften_t = 0.38 + 0.08 * (t * 0.55).sin();
        let bg_sh_sz = (w.min(h) * 0.30).clamp(170.0, 290.0);
        bg.shape_morph_rotated(
            w * 0.90 - bg_sh_sz * 0.5 - px * 18.0,
            h * 0.12 - bg_sh_sz * 0.5 - py * 14.0,
            bg_sh_sz,
            bg_sh_sz,
            shape,
            MaterialShape::Circle,
            soften_t,
            t * 0.10,
            with_alpha(primary, 0.048),
        );
        let bg_sh_sz2 = bg_sh_sz * 0.78;
        bg.shape_morph_rotated(
            w * 0.08 - bg_sh_sz2 * 0.5 + px * 12.0,
            h * 0.88 - bg_sh_sz2 * 0.5 + py * 10.0,
            bg_sh_sz2,
            bg_sh_sz2,
            shape,
            MaterialShape::Circle,
            0.42 - 0.06 * (t * 0.55).sin(),
            -t * 0.12,
            with_alpha(tertiary, 0.040),
        );
        for i in 0..10 {
            let fi = i as f32;
            let px_i = w * (0.08 + 0.84 * (0.5 + 0.5 * (t * (0.11 + fi * 0.015) + fi * 1.9).sin()));
            let py_i = h * (0.10 + 0.80 * (0.5 + 0.5 * (t * (0.14 + fi * 0.012) + fi * 2.7).cos()));
            let sz = 2.4 + (fi % 3.0) * 1.6;
            let pulse = 0.25 + 0.75 * (0.5 + 0.5 * (t * 1.0 + fi).sin());
            let color = match i % 3 {
                0 => primary,
                1 => secondary,
                _ => tertiary,
            };
            bg.round_rect(
                px_i,
                py_i,
                sz,
                sz,
                sz * 0.5,
                with_alpha(color, 0.11 * pulse),
            );
        }

        let blur_r = self.bg_blur.value.max(0.0);
        let bg_layer = if blur_r > 0.5 { bg.blurred(blur_r) } else { bg };

        let ctx = PaintCtx {
            w,
            h,
            t,
            primary,
            primary_c,
            secondary_c,
            on_primary,
            on_primary_c,
            error,
            error_c,
            ink,
            dim,
            surface_card,
            surface_chip,
            border_subtle,
            intro_t: (self.intro_started.elapsed().as_secs_f32() / 1.3).clamp(0.0, 1.0),
        };

        let s_prog = self.step_anim.value;
        let step_alpha = s_prog.clamp(0.0, 1.0);
        let step_scale = 0.93 + 0.07 * s_prog;
        let slide_x = (1.0 - s_prog) * 86.0 * self.step_dir;
        let slide_y = (1.0 - s_prog) * 16.0;
        let mut stage = Scene::new([0.0; 4]);
        let step_elapsed = self.step_started.elapsed().as_secs_f32();
        let rv = move |delay: f32| {
            let u = ((step_elapsed - delay) / 0.52).clamp(0.0, 1.0);
            1.0 - (1.0 - u).powi(5)
        };

        match &self.page {
            Page::Welcome => self.paint_welcome(&mut stage, &ctx, rv),
            Page::Review => self.paint_review(&mut stage, &ctx, rv),
            Page::Authorise(err) => {
                let err_owned = err.clone();
                self.paint_authorise(&mut stage, &ctx, &theme, err_owned.as_deref(), rv);
            }
            Page::Installing { stage: label, .. } => {
                let label_owned = label.clone();
                self.paint_installing(&mut stage, &ctx, &label_owned, rv);
            }
            Page::Done => self.paint_done(&mut stage, &ctx, rv),
            Page::Failed(msg) => {
                let msg_owned = msg.clone();
                self.paint_error(&mut stage, &ctx, "Installation stopped", &msg_owned, rv);
            }
            Page::Unsupported(msg) => {
                let msg_owned = msg.clone();
                self.paint_error(&mut stage, &ctx, "Distribution unavailable", &msg_owned, rv);
            }
        }

        let mut fg = Scene::new([0.0; 4]);
        fg.append_scaled_transformed(
            &stage,
            (w * 0.5, h * 0.5),
            step_scale,
            (slide_x, slide_y),
            step_alpha,
        );

        if self.step > 0 && !matches!(self.page, Page::Unsupported(_)) {
            let gap = 8.0;
            let total_w: f32 =
                self.dot_widths.iter().map(|d| d.value).sum::<f32>() + gap * (STEPS as f32 - 1.0);
            let mut dx = w * 0.5 - total_w * 0.5;
            for i in 0..STEPS {
                let dw = self.dot_widths[i].value.max(8.0);
                let dot = Rect::new(dx, 24.0, dw, 8.0);
                let active = i == self.step;
                let done = i < self.step;
                let color = if active {
                    primary
                } else if done {
                    with_alpha(primary, 0.55)
                } else {
                    with_alpha(ink, 0.18)
                };
                fg.round_rect(dot.x, dot.y, dot.w, dot.h, 4.0, color);
                self.regions.push((
                    Rect::new(dot.x - 4.0, dot.y - 10.0, dot.w + 8.0, 28.0),
                    Hit::StepDot(i),
                ));
                dx += dw + gap;
            }
        }

        self.paint_footer(&mut fg, &ctx);

        let mut overlay = Scene::new([0.0; 4]);
        if self.dropdown_open && matches!(self.page, Page::Review) {
            self.paint_version_dropdown(&mut overlay, &ctx);
        }

        let mut layers = Vec::with_capacity(4);
        layers.push(bg_layer);
        if let Some(noise) = self.deband_asset.clone() {
            let mut grain = Scene::new([0.0; 4]);
            let tile = 128.0;
            let mut gy = 0.0;
            while gy < h {
                let mut gx = 0.0;
                while gx < w {
                    grain.image_rounded(gx, gy, tile, tile, 0.0, noise.clone(), 0.007);
                    gx += tile;
                }
                gy += tile;
            }
            layers.push(grain);
        }
        layers.push(fg);
        if !overlay.rects.is_empty() || !overlay.texts.is_empty() || !overlay.images.is_empty() {
            layers.push(overlay);
        }
        layers
    }
}

fn sync_text_input(video: &sdl3::VideoSubsystem, window: &sdl3::video::Window, setup: &Setup) {
    let input = video.text_input();
    if setup.has_password() {
        if !input.is_active(window) {
            let started = input.start_with_options(
                window,
                TextInputOptions {
                    input_type: Some(TextInputType::PasswordHidden),
                    autocorrect: Some(false),
                    ..Default::default()
                },
            );
            if started.is_err() {
                input.start(window);
            }
        }
        if setup.password_rect.w > 0.0 && setup.password_rect.h > 0.0 {
            let rect = sdl3::rect::Rect::new(
                setup.password_rect.x.round() as i32,
                setup.password_rect.y.round() as i32,
                setup.password_rect.w.round() as u32,
                setup.password_rect.h.round() as u32,
            );
            let cursor = (setup.password.cursor as i32 * 8)
                .clamp(0, setup.password_rect.w.round() as i32);
            input.set_rect(window, rect, cursor);
        }
    } else if input.is_active(window) {
        input.stop(window);
    }
}

fn handle_event(event: Event, setup: &mut Setup, pending_motion: &mut Option<(f32, f32)>) -> bool {
    match event {
        Event::Quit { .. }
        | Event::Window {
            win_event: WindowEvent::CloseRequested,
            ..
        } if !setup.busy() => return false,
        Event::Window {
            win_event: WindowEvent::Exposed,
            ..
        } => {}
        Event::KeyDown {
            keycode: Some(Keycode::Escape),
            ..
        } => {
            if !setup.back() {
                return false;
            }
        }
        Event::KeyDown {
            keycode: Some(Keycode::Return | Keycode::KpEnter),
            repeat: false,
            ..
        } => {
            if setup.dropdown_open {
                setup.dropdown_open = false;
            } else if !setup.activate_page() {
                return false;
            }
        }
        Event::KeyDown {
            keycode: Some(Keycode::Up),
            ..
        } if setup.dropdown_open => {
            if setup.release_idx > 0 {
                setup.release_idx -= 1;
                let top = setup.release_idx as f32 * VERSION_ROW_H;
                if top < setup.dropdown_scroll_target {
                    setup.dropdown_scroll_target = top;
                }
            }
        }
        Event::KeyDown {
            keycode: Some(Keycode::Down),
            ..
        } if setup.dropdown_open => {
            let len = setup.release_list_len();
            if setup.release_idx + 1 < len {
                setup.release_idx += 1;
                let bot = (setup.release_idx + 1) as f32 * VERSION_ROW_H;
                let view = VERSION_MAX_ROWS as f32 * VERSION_ROW_H;
                if bot > setup.dropdown_scroll_target + view {
                    setup.dropdown_scroll_target = bot - view;
                }
            }
        }
        Event::KeyDown {
            keycode: Some(Keycode::A),
            keymod,
            ..
        } if setup.has_password() && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) => {
            setup.password.select_all();
            let now_ms = setup.now_ms();
            setup.password.sync_beads(now_ms);
        }
        Event::KeyDown {
            keycode: Some(Keycode::U),
            keymod,
            ..
        } if setup.has_password() && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) => {
            setup.password.clear();
            let now_ms = setup.now_ms();
            setup.password.sync_beads(now_ms);
            setup.password.reset_caret_blink(now_ms);
        }
        Event::KeyDown {
            keycode: Some(Keycode::Backspace),
            keymod,
            ..
        } if setup.has_password() => {
            if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) {
                setup.password.delete_word_left();
            } else {
                setup.password.backspace();
            }
            let now_ms = setup.now_ms();
            setup.password.reset_caret_blink(now_ms);
        }
        Event::KeyDown {
            keycode: Some(Keycode::Delete),
            ..
        } if setup.has_password() => {
            setup.password.delete();
            let now_ms = setup.now_ms();
            setup.password.reset_caret_blink(now_ms);
        }
        Event::KeyDown {
            keycode: Some(Keycode::Left),
            keymod,
            ..
        } if setup.has_password() => {
            setup
                .password
                .move_left(keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD));
        }
        Event::KeyDown {
            keycode: Some(Keycode::Right),
            keymod,
            ..
        } if setup.has_password() => {
            setup
                .password
                .move_right(keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD));
        }
        Event::KeyDown {
            keycode: Some(Keycode::Home),
            keymod,
            ..
        } if setup.has_password() => {
            setup
                .password
                .move_home(keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD));
        }
        Event::KeyDown {
            keycode: Some(Keycode::End),
            keymod,
            ..
        } if setup.has_password() => {
            setup
                .password
                .move_end(keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD));
        }
        Event::KeyDown {
            keycode: Some(Keycode::Space),
            repeat: false,
            ..
        } if setup.option_visible() && !setup.dropdown_open => {
            setup.xwayland = !setup.xwayland;
        }
        Event::TextInput { mut text, .. } if setup.has_password() => {
            setup.password.insert_text(&text);
            let now_ms = setup.now_ms();
            setup.password.reset_caret_blink(now_ms);
            text.zeroize();
        }
        Event::MouseWheel { y, .. } => {
            if let Some((mx, my)) = pending_motion.take() {
                setup.on_pointer_move(mx, my);
            }
            if y.is_finite() {
                setup.on_scroll(y);
            }
        }
        Event::MouseMotion { x, y, .. } => {
            if x.is_finite() && y.is_finite() {
                *pending_motion = Some((x, y));
            }
        }
        Event::MouseButtonDown {
            x,
            y,
            mouse_btn: MouseButton::Left,
            ..
        } => {
            pending_motion.take();
            if x.is_finite() && y.is_finite() {
                setup.on_pointer_press(x, y);
            }
        }
        Event::MouseButtonUp {
            x,
            y,
            mouse_btn: MouseButton::Left,
            ..
        } => {
            pending_motion.take();
            if x.is_finite() && y.is_finite() && !setup.on_pointer_release(x, y) {
                return false;
            }
        }
        _ => {}
    }
    true
}

fn main() -> Result<(), Box<dyn Error>> {
    let smoke_test = std::env::args().nth(1).as_deref() == Some("--smoke-test");
    if std::env::var_os("SDL_VIDEO_DRIVER").is_none()
        && std::env::var_os("SDL_VIDEODRIVER").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
    {
        sdl3::hint::set("SDL_VIDEO_DRIVER", "wayland,x11");
    }
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let window = video
        .window("Bwliss Setup", WIDTH, HEIGHT)
        .position_centered()
        .build()?;
    let mut canvas = window.into_canvas();
    let textures = canvas.texture_creator();
    let mut texture = textures.create_texture_streaming(PixelFormat::RGBA32, WIDTH, HEIGHT)?;
    let mut renderer = Renderer::new_embedded_with_software_fallback()?;
    let mut offscreen = renderer.create_offscreen_target(WIDTH, HEIGHT)?;
    let mut setup = Setup::new();
    let mut events = sdl.event_pump()?;

    loop {
        let frame_start = Instant::now();
        setup.poll_background();
        sync_text_input(&video, canvas.window(), &setup);
        setup.tick(None);
        let layers = setup.build_layers();
        let refs: Vec<&Scene> = layers.iter().collect();
        let image = renderer.render_layers_offscreen(&mut offscreen, &refs)?;
        texture.update(None, &image.rgba, WIDTH as usize * 4)?;
        canvas.copy(&texture, None, None)?;
        canvas.present();
        if smoke_test {
            return Ok(());
        }

        let frame_ms = frame_start.elapsed().as_millis().min(16) as u32;
        let wait_ms = 16u32.saturating_sub(frame_ms);
        let mut pending_motion = None;
        if let Some(first) = events.wait_event_timeout_ms(wait_ms) {
            if !handle_event(first, &mut setup, &mut pending_motion) {
                return Ok(());
            }
            while let Some(event) = events.poll_event() {
                if !handle_event(event, &mut setup, &mut pending_motion) {
                    return Ok(());
                }
            }
        }
        if let Some((mx, my)) = pending_motion {
            setup.on_pointer_move(mx, my);
        }
    }
}
