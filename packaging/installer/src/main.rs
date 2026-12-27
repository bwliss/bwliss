use glint::auth_field::{
    draw_auth_field, elide_to_width, AuthFieldColors, AuthFieldMetrics, AuthFieldSpec, LockField,
};
use glint::desktop_widgets::text_width;
use glint::motion::{MotionRole, MotionScheme, Spring};
use glint::render::{
    icon_vcenter, text_vcenter, with_alpha, BlurClip, FontFamily, Rect, Renderer, Rgba, Scene,
    TextAnchor,
};
use glint::shapes::MaterialShape;
use glint::theme::iris_bloom_dark;
use glint::widgets::RippleTween;
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, TextInputOptions, TextInputType};
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use std::collections::HashMap;
use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;
use zeroize::{Zeroize, Zeroizing};

const BACKEND: &str = include_str!("../install.sh");
const WIDTH: u32 = 680;
const HEIGHT: u32 = 388;
const STEPS: usize = 4;
const PRIMARY: Rect = Rect {
    x: 520.0,
    y: 324.0,
    w: 120.0,
    h: 38.0,
};
const BACK: Rect = Rect {
    x: 40.0,
    y: 324.0,
    w: 96.0,
    h: 38.0,
};
const OPTION: Rect = Rect {
    x: 64.0,
    y: 211.0,
    w: 552.0,
    h: 50.0,
};
const PASSWORD: Rect = Rect {
    x: 64.0,
    y: 177.0,
    w: 552.0,
    h: 54.0,
};
const CARD: Rect = Rect {
    x: 40.0,
    y: 150.0,
    w: 600.0,
    h: 138.0,
};

type Install = Receiver<Result<(), String>>;

enum Page {
    Review,
    Authorise(Option<String>),
    Installing(Install),
    Failed(String),
    Done,
    Unsupported(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Hit {
    Primary,
    Back,
    Option,
    Eye,
    StepDot(usize),
}

fn page_step(page: &Page) -> usize {
    match page {
        Page::Review | Page::Unsupported(_) => 0,
        Page::Authorise(_) => 1,
        Page::Installing(_) | Page::Failed(_) => 2,
        Page::Done => 3,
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

fn repository_name(platform: &str) -> &str {
    match platform {
        "arch" => "Arch · Pacman",
        "fedora" => "Fedora · DNF",
        "opensuse" => "openSUSE Tumbleweed · Zypper",
        "debian" => "Debian 13 · APT",
        "ubuntu" => "Ubuntu 26.04 · APT",
        _ => "Nix binary cache",
    }
}

fn install(platform: String, xwayland: bool, mut password: Zeroizing<String>) -> Install {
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
            let output = child
                .wait_with_output()
                .map_err(|error| error.to_string())?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if output.status.success() {
                configure_user_defaults();
                return Ok(());
            }
            eprintln!("{stdout}{stderr}");
            if !stdout.lines().any(|line| line == "BWLISS_INSTALL_STARTED") {
                return Err(
                    "Sudo did not authorise the install. Check your password and sudo access."
                        .into(),
                );
            }
            Err("The package manager stopped. See the terminal for details.".into())
        })();
        let _ = send.send(result);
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

struct Setup {
    page: Page,
    platform: String,
    xwayland: bool,
    password: LockField,
    pointer: (f32, f32),
    pointer_norm_x: Spring,
    pointer_norm_y: Spring,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    hover_anim: HashMap<Hit, f32>,
    press_anim: HashMap<Hit, f32>,
    ripples: Vec<(Hit, (f32, f32), RippleTween)>,
    step: usize,
    step_dir: f32,
    step_anim: Spring,
    step_started: Instant,
    dot_widths: [Spring; STEPS],
    toggle_spring: Spring,
    time: f32,
    last_tick: Instant,
}

impl Setup {
    fn new() -> Self {
        let (platform, page) = match platform() {
            Ok(platform) => (platform, Page::Review),
            Err(error) => (String::new(), Page::Unsupported(error)),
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
            password: LockField::default(),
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
            ripples: Vec::new(),
            step,
            step_dir: 1.0,
            step_anim,
            step_started: now,
            dot_widths,
            toggle_spring: Spring::spatial(1.0, MotionScheme::Expressive, MotionRole::FastSpatial),
            time: 0.0,
            last_tick: now,
        }
    }

    fn now_ms(&self) -> u64 {
        (self.time * 1000.0).max(0.0) as u64
    }

    fn set_page(&mut self, page: Page) {
        let next_step = page_step(&page);
        self.page = page;
        self.hover = None;
        self.pressed = None;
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
        matches!(self.page, Page::Installing(_))
    }

    fn primary_action(&self) -> Option<(&'static str, bool)> {
        match &self.page {
            Page::Review => Some(("Continue", false)),
            Page::Authorise(_) => Some(("Install", false)),
            Page::Failed(_) => Some(("Retry", false)),
            Page::Done => Some(("Done", true)),
            Page::Unsupported(_) => Some(("Close", true)),
            Page::Installing(_) => None,
        }
    }

    fn back_visible(&self) -> bool {
        self.has_password() || matches!(self.page, Page::Failed(_))
    }

    fn option_visible(&self) -> bool {
        matches!(self.page, Page::Review) && self.platform != "nix" && !self.platform.is_empty()
    }

    fn page_header(&self) -> (String, &'static str, &'static str) {
        let eyebrow = format!("STEP {} OF {STEPS}", self.step + 1);
        match &self.page {
            Page::Review => (
                eyebrow,
                "Install Bwliss",
                "Add the Bwliss desktop and KitWM compositor.",
            ),
            Page::Authorise(_) => (
                eyebrow,
                "Authorise installation",
                "Enter your sudo password to install the packages.",
            ),
            Page::Installing(_) => (
                eyebrow,
                "Installing Bwliss",
                "Keep this window open until the package manager finishes.",
            ),
            Page::Failed(_) => (
                eyebrow,
                "Installation stopped",
                "Check the terminal for the package manager’s error.",
            ),
            Page::Done => (
                eyebrow,
                "Bwliss is installed",
                "Onboarding opens the first time you start Bwliss.",
            ),
            Page::Unsupported(_) => (eyebrow, "Distribution unavailable", ""),
        }
    }

    fn password_eye_rect(&self) -> Option<Rect> {
        self.has_password().then(|| {
            let size = 40.0;
            Rect::new(
                PASSWORD.right() - 6.0 - size,
                PASSWORD.cy() - size * 0.5,
                size,
                size,
            )
        })
    }

    fn step_dot_rects(&self) -> Vec<Rect> {
        let gap = 8.0;
        let total_w: f32 =
            self.dot_widths.iter().map(|dot| dot.value).sum::<f32>() + gap * (STEPS as f32 - 1.0);
        let mut x = WIDTH as f32 * 0.5 - total_w * 0.5;
        let mut out = Vec::with_capacity(STEPS);
        for dot in &self.dot_widths {
            let width = dot.value.max(8.0);
            out.push(Rect::new(x, 24.0, width, 8.0));
            x += width + gap;
        }
        out
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        if self.primary_action().is_some() && PRIMARY.contains(x, y) {
            return Some(Hit::Primary);
        }
        if self.back_visible() && BACK.contains(x, y) {
            return Some(Hit::Back);
        }
        if self.option_visible() && OPTION.contains(x, y) {
            return Some(Hit::Option);
        }
        if let Some(eye) = self.password_eye_rect() {
            if eye.contains(x, y) {
                return Some(Hit::Eye);
            }
        }
        for (index, rect) in self.step_dot_rects().iter().enumerate() {
            if Rect::new(rect.x - 4.0, rect.y - 10.0, rect.w + 8.0, 28.0).contains(x, y) {
                return Some(Hit::StepDot(index));
            }
        }
        None
    }

    fn activate_page(&mut self) -> bool {
        match &self.page {
            Page::Review => self.set_page(Page::Authorise(None)),
            Page::Authorise(_) => {
                let now_ms = self.now_ms();
                self.password.reveal = false;
                let secret = Zeroizing::new(std::mem::take(&mut self.password.text));
                self.password.clear();
                self.password.sync_beads(now_ms);
                let page = Page::Installing(install(
                    self.platform.clone(),
                    self.xwayland && self.platform != "nix",
                    secret,
                ));
                self.set_page(page);
            }
            Page::Failed(_) => self.set_page(Page::Authorise(None)),
            Page::Done | Page::Unsupported(_) => return false,
            Page::Installing(_) => return true,
        }
        true
    }

    fn poll_install(&mut self) -> bool {
        let result = match &self.page {
            Page::Installing(recv) => match recv.try_recv() {
                Ok(result) => Some(Ok(result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(())),
            },
            _ => return false,
        };
        let Some(result) = result else {
            return false;
        };
        match result {
            Ok(Ok(())) => self.set_page(Page::Done),
            Ok(Err(error)) if error.starts_with("Sudo did not") => {
                self.set_page(Page::Authorise(Some(error)));
            }
            Ok(Err(error)) => self.set_page(Page::Failed(error)),
            Err(()) => self.set_page(Page::Failed("The install ended unexpectedly.".into())),
        }
        true
    }

    fn back(&mut self) -> bool {
        if self.has_password() || matches!(self.page, Page::Failed(_)) {
            self.password.reveal = false;
            self.password.clear();
            let now_ms = self.now_ms();
            self.password.sync_beads(now_ms);
            self.set_page(Page::Review);
            true
        } else {
            self.busy()
        }
    }

    fn tick(&mut self, dt_override: Option<f32>) {
        let now = Instant::now();
        let dt = dt_override
            .unwrap_or_else(|| now.saturating_duration_since(self.last_tick).as_secs_f32())
            .clamp(0.001, 0.05);
        self.last_tick = now;
        self.time += dt;

        self.step_anim.step(dt);
        self.pointer_norm_x.step(dt);
        self.pointer_norm_y.step(dt);
        self.toggle_spring
            .retarget(if self.xwayland { 1.0 } else { 0.0 });
        self.toggle_spring.step(dt);
        for dot in &mut self.dot_widths {
            dot.step(dt);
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

        for (_, _, ripple) in &mut self.ripples {
            ripple.advance(dt);
        }
        self.ripples.retain(|(_, _, ripple)| ripple.is_active());

        let now_ms = self.now_ms();
        self.password.sync_beads(now_ms);
        self.password.tick_caret(now_ms);
    }

    fn on_pointer_move(&mut self, x: f32, y: f32) {
        let w = WIDTH as f32;
        let h = HEIGHT as f32;
        self.pointer = (x, y);
        self.pointer_norm_x
            .retarget(((x / w) - 0.5).clamp(-1.0, 1.0) * 2.0);
        self.pointer_norm_y
            .retarget(((y / h) - 0.5).clamp(-1.0, 1.0) * 2.0);
        self.hover = self.hit_at(x, y);
    }

    fn on_pointer_press(&mut self, x: f32, y: f32) {
        self.on_pointer_move(x, y);
        self.pressed = self.hover;
        if let Some(hit) = self.pressed {
            let mut ripple = RippleTween::new();
            ripple.start();
            self.ripples.push((hit, (x, y), ripple));
        }
    }

    fn on_pointer_release(&mut self, x: f32, y: f32) {
        self.on_pointer_move(x, y);
        let hit = self.pressed.take();
        if let Some(hit) = hit {
            if Some(hit) == self.hover {
                self.activate_hit(hit);
            }
        }
    }

    fn activate_hit(&mut self, hit: Hit) {
        match hit {
            Hit::Primary => {
                self.activate_page();
            }
            Hit::Back => {
                self.back();
            }
            Hit::Option => {
                if self.option_visible() {
                    self.xwayland = !self.xwayland;
                }
            }
            Hit::Eye => {
                if self.has_password() {
                    self.password.reveal = !self.password.reveal;
                    let now_ms = self.now_ms();
                    self.password.sync_beads(now_ms);
                }
            }
            Hit::StepDot(index) => {
                if index < self.step && !self.busy() && !matches!(self.page, Page::Done) {
                    match index {
                        0 => {
                            self.password.reveal = false;
                            self.password.clear();
                            let now_ms = self.now_ms();
                            self.password.sync_beads(now_ms);
                            self.set_page(Page::Review);
                        }
                        1 => self.set_page(Page::Authorise(None)),
                        _ => {}
                    }
                }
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

    fn paint_widget_ripple(
        &self,
        scene: &mut Scene,
        rect: Rect,
        radius: f32,
        hit: Hit,
        color: Rgba,
    ) {
        let matching: Vec<_> = self
            .ripples
            .iter()
            .filter(|(candidate, _, _)| *candidate == hit)
            .collect();
        if matching.is_empty() {
            return;
        }
        let mut sub = Scene::new([0.0; 4]);
        for (_, (rx, ry), tween) in matching {
            let (grow, fade) = tween.progress();
            let max_r = (rect.w * rect.w + rect.h * rect.h).sqrt() * 0.65;
            let r = (grow * max_r).max(1.0);
            let alpha = (1.0 - fade) * 0.28;
            if alpha > 0.004 {
                sub.round_rect(
                    rx - r,
                    ry - r,
                    r * 2.0,
                    r * 2.0,
                    r,
                    with_alpha(color, alpha),
                );
            }
        }
        if !sub.rects.is_empty() {
            let clipped = sub.clipped_rounded(
                0.0,
                BlurClip {
                    rect: [rect.x, rect.y, rect.w, rect.h],
                    radius,
                    feather: 0.0,
                },
            );
            scene.append_transformed(&clipped, (0.0, 0.0), 1.0);
        }
    }

    fn paint_step_header(
        &self,
        scene: &mut Scene,
        w: f32,
        theme: &glint::theme::ThemePalette,
        eyebrow: &str,
        title: &str,
        subtitle: &str,
        e0: f32,
    ) {
        let cx = w * 0.5;
        scene.text_anchored(
            cx,
            46.0 + (1.0 - e0) * 10.0,
            eyebrow,
            11.5,
            680,
            with_alpha(rgba(theme.primary, 1.0), e0 * 0.92),
            FontFamily::Sans,
            TextAnchor::Center,
        );
        scene.text_anchored(
            cx,
            64.0 + (1.0 - e0) * 14.0,
            title,
            34.0,
            720,
            with_alpha(rgba(theme.on_surface, 1.0), e0),
            FontFamily::Display,
            TextAnchor::Center,
        );
        if !subtitle.is_empty() {
            scene.text_anchored(
                cx,
                108.0 + (1.0 - e0) * 10.0,
                subtitle,
                14.0,
                430,
                with_alpha(rgba(theme.on_surface_variant, 1.0), e0),
                FontFamily::Sans,
                TextAnchor::Center,
            );
        }
    }

    fn paint_card(
        &self,
        scene: &mut Scene,
        rect: Rect,
        radius: f32,
        fill: Rgba,
        border: Rgba,
        alpha: f32,
    ) {
        scene.outlined_round_rect(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            radius,
            1.0,
            with_alpha(fill, fill[3] * alpha),
            with_alpha(border, border[3] * alpha),
        );
    }

    fn paint_toggle_row(
        &self,
        scene: &mut Scene,
        theme: &glint::theme::ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        on: bool,
        anim_t: f32,
        alpha: f32,
    ) {
        let row_h = 34.0;
        let cy = y + row_h * 0.5;
        let ink = rgba(theme.on_surface, 1.0);
        let dim = rgba(theme.on_surface_variant, 1.0);
        let primary = rgba(theme.primary, 1.0);
        let on_primary = rgba(theme.on_primary, 1.0);
        let surface_chip = with_alpha(rgba(theme.surface_container_high, 1.0), 0.83);
        let border_subtle = with_alpha(rgba(theme.outline_variant, 1.0), 0.38);
        scene.text(
            x,
            text_vcenter(cy, 14.0),
            label,
            14.0,
            580,
            with_alpha(ink, alpha),
            FontFamily::Sans,
        );
        let tw = 52.0;
        let th = 30.0;
        let hov = self.hover_t(Hit::Option);
        let prs = self.press_t(Hit::Option);
        let tr_pad = prs * 1.5;
        let tr = Rect::new(
            x + w - tw + tr_pad,
            cy - th * 0.5 + tr_pad,
            tw - tr_pad * 2.0,
            th - tr_pad * 2.0,
        );
        let t = anim_t.clamp(0.0, 1.0);
        let track_col = mix(
            with_alpha(surface_chip, alpha),
            with_alpha(primary, alpha),
            t,
        );
        scene.outlined_round_rect(
            tr.x,
            tr.y,
            tr.w,
            tr.h,
            tr.h * 0.5,
            1.5,
            track_col,
            if on {
                [0.0; 4]
            } else {
                with_alpha(border_subtle, alpha)
            },
        );
        if hov > 0.01 {
            scene.round_rect(
                tr.x,
                tr.y,
                tr.w,
                tr.h,
                tr.h * 0.5,
                with_alpha(if on { on_primary } else { ink }, 0.08 * hov * alpha),
            );
        }
        self.paint_widget_ripple(
            scene,
            tr,
            tr.h * 0.5,
            Hit::Option,
            with_alpha(if on { on_primary } else { primary }, alpha),
        );
        let thumb_sz = (18.0 + 6.0 * t + hov * 1.5 + prs * 2.0).min(tr.h - 4.0);
        let thumb_x = tr.x + 6.0 + t * (tr.w - 12.0 - thumb_sz);
        let thumb_y = tr.cy() - thumb_sz * 0.5;
        scene.round_rect(
            thumb_x,
            thumb_y,
            thumb_sz,
            thumb_sz,
            thumb_sz * 0.5,
            with_alpha(if on { on_primary } else { dim }, alpha),
        );
        if t > 0.6 {
            scene.check_mark(
                thumb_x + 5.0,
                thumb_y + 5.0,
                thumb_sz - 10.0,
                2.0,
                ((t - 0.6) / 0.4).clamp(0.0, 1.0),
                with_alpha(primary, alpha),
            );
        }
    }

    fn paint_footer(&self, scene: &mut Scene, w: f32, h: f32, theme: &glint::theme::ThemePalette) {
        let y = h - 62.0;
        let ink = rgba(theme.on_surface, 1.0);
        let dim = rgba(theme.on_surface_variant, 1.0);
        let primary = rgba(theme.primary, 1.0);
        let on_primary = rgba(theme.on_primary, 1.0);
        let surface_chip = with_alpha(rgba(theme.surface_container_high, 1.0), 0.83);
        let border_subtle = with_alpha(rgba(theme.outline_variant, 1.0), 0.38);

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
                surface_chip,
                border_subtle,
            );
            if b_hov > 0.01 {
                scene.round_rect(
                    back.x,
                    back.y,
                    back.w,
                    back.h,
                    height * 0.5,
                    with_alpha(ink, 0.08 * b_hov),
                );
            }
            self.paint_widget_ripple(scene, back, height * 0.5, Hit::Back, primary);
            scene.text_anchored(
                back.cx(),
                text_vcenter(back.cy(), 13.5),
                "Back",
                13.5,
                580,
                ink,
                FontFamily::Sans,
                TextAnchor::Center,
            );
        }
        if let Some((label, _)) = self.primary_action() {
            let width = (text_width(label, 13.5, 640) + 48.0).max(116.0);
            let base = Rect::new(w - 40.0 - width, y - 2.0, width, 38.0);
            let n_hov = self.hover_t(Hit::Primary);
            let n_prs = self.press_t(Hit::Primary);
            let next = Rect::new(
                base.x + n_prs * 2.0 - n_hov * 2.0,
                base.y + n_prs * 1.0,
                base.w - n_prs * 4.0 + n_hov * 4.0,
                base.h - n_prs * 2.0,
            );
            scene.round_rect(next.x, next.y, next.w, next.h, next.h * 0.5, primary);
            if n_hov > 0.01 {
                scene.round_rect(
                    next.x,
                    next.y,
                    next.w,
                    next.h,
                    next.h * 0.5,
                    with_alpha(on_primary, 0.09 * n_hov),
                );
            }
            self.paint_widget_ripple(scene, next, next.h * 0.5, Hit::Primary, on_primary);
            scene.text_anchored(
                next.cx(),
                text_vcenter(next.cy(), 13.5),
                label,
                13.5,
                640,
                on_primary,
                FontFamily::Sans,
                TextAnchor::Center,
            );
        }
        let _ = dim;
    }

    fn scene(&self, seconds: f32) -> Scene {
        let theme = iris_bloom_dark();
        let w = WIDTH as f32;
        let h = HEIGHT as f32;
        let t = seconds;
        let primary = rgba(theme.primary, 1.0);
        let secondary = rgba(theme.secondary, 1.0);
        let tertiary = rgba(theme.tertiary, 1.0);
        let primary_c = rgba(theme.primary_container, 1.0);
        let on_primary_c = rgba(theme.on_primary_container, 1.0);
        let error = rgba(theme.error, 1.0);
        let error_container = rgba(theme.error_container, 1.0);
        let ink = rgba(theme.on_surface, 1.0);
        let dim = rgba(theme.on_surface_variant, 1.0);
        let surface_card = with_alpha(rgba(theme.surface_container, 1.0), 0.688);
        let surface_chip = with_alpha(rgba(theme.surface_container_high, 1.0), 0.828);
        let border_subtle = with_alpha(rgba(theme.outline_variant, 1.0), 0.38);

        let px = self.pointer_norm_x.value;
        let py = self.pointer_norm_y.value;

        let mut bg = Scene::new([0.0, 0.0, 0.0, 1.0]);
        let aura_a = 0.09;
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
        ];
        let shape = step_shapes[self.step.min(step_shapes.len() - 1)];
        let soften_t = 0.38 + 0.08 * (t * 0.55).sin();
        let bg_sh_sz = (w.min(h) * 0.30).clamp(190.0, 360.0);
        bg.shape_morph_rotated(
            w * 0.85 - bg_sh_sz * 0.5 - px * 20.0,
            h * 0.17 - bg_sh_sz * 0.5 - py * 16.0,
            bg_sh_sz,
            bg_sh_sz,
            shape,
            MaterialShape::Circle,
            soften_t,
            t * 0.10,
            with_alpha(primary, 0.06),
        );
        let bg_sh_sz2 = bg_sh_sz * 0.78;
        bg.shape_morph_rotated(
            w * 0.13 - bg_sh_sz2 * 0.5 + px * 14.0,
            h * 0.81 - bg_sh_sz2 * 0.5 + py * 10.0,
            bg_sh_sz2,
            bg_sh_sz2,
            shape,
            MaterialShape::Circle,
            0.42 - 0.06 * (t * 0.55).sin(),
            -t * 0.12,
            with_alpha(tertiary, 0.05),
        );
        for i in 0..10 {
            let fi = i as f32;
            let px_i = w * (0.08 + 0.84 * (0.5 + 0.5 * (t * (0.11 + fi * 0.015) + fi * 1.9).sin()));
            let py_i = h * (0.10 + 0.80 * (0.5 + 0.5 * (t * (0.14 + fi * 0.012) + fi * 2.7).cos()));
            let sz = 2.5 + (fi % 3.0) * 1.8;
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

        let (eyebrow, title, subtitle) = self.page_header();
        self.paint_step_header(&mut stage, w, &theme, &eyebrow, title, subtitle, rv(0.0));

        let e_card = rv(0.04);
        let card = Rect {
            x: CARD.x,
            y: CARD.y + (1.0 - e_card) * 14.0,
            w: CARD.w,
            h: CARD.h,
        };
        self.paint_card(&mut stage, card, 22.0, surface_card, border_subtle, e_card);

        match &self.page {
            Page::Review => {
                let e1 = rv(0.12);
                let e2 = rv(0.18);
                let e3 = rv(0.24);
                stage.text(
                    64.0,
                    text_vcenter(card.y + 31.0, 17.0),
                    repository_name(&self.platform),
                    17.0,
                    650,
                    with_alpha(ink, e1),
                    FontFamily::Sans,
                );
                if self.platform == "arch" {
                    stage.text(
                        64.0,
                        text_vcenter(card.y + 55.0, 13.0),
                        "Pacman updates the system before installing.",
                        13.0,
                        430,
                        with_alpha(dim, e2),
                        FontFamily::Sans,
                    );
                } else if self.platform == "nix" || self.platform.is_empty() {
                    stage.text(
                        64.0,
                        text_vcenter(card.y + 55.0, 13.0),
                        if self.platform == "nix" {
                            "Uses the signed Nix binary cache."
                        } else {
                            ""
                        },
                        13.0,
                        430,
                        with_alpha(dim, e2),
                        FontFamily::Sans,
                    );
                }
                if self.option_visible() {
                    let row_y = card.y + 70.0;
                    let row_rect = Rect::new(
                        card.x + 12.0,
                        row_y - 3.0,
                        card.w - 24.0,
                        card.h - 70.0 - 6.0,
                    );
                    let row_hover = self.hover_t(Hit::Option);
                    if row_hover > 0.01 {
                        stage.round_rect(
                            row_rect.x,
                            row_rect.y,
                            row_rect.w,
                            row_rect.h,
                            18.0,
                            with_alpha(ink, 0.045 * row_hover * e3),
                        );
                    }
                    self.paint_toggle_row(
                        &mut stage,
                        &theme,
                        64.0,
                        row_y + 3.0,
                        552.0,
                        "Install XWayland for X11 apps",
                        self.xwayland,
                        self.toggle_spring.value,
                        e3,
                    );
                }
            }
            Page::Authorise(error_message) => {
                let now_ms = self.now_ms();
                let metrics = AuthFieldMetrics {
                    dp_scale: 1.0,
                    fs_scale: 1.0,
                    ms_scale: 1.0,
                    pill_scale: 1.0,
                };
                let colors = AuthFieldColors {
                    accent: primary,
                    on_accent: rgba(theme.on_primary, 1.0),
                    success: primary,
                    on_success: rgba(theme.on_primary, 1.0),
                    error,
                    text: ink,
                    subtext: dim,
                    surface_highest: rgba(theme.surface_container_highest, 1.0),
                    outline: rgba(theme.outline_variant, 1.0),
                };
                let measure = |text: &str, size: f32| text_width(text, size, 420);
                let spec = AuthFieldSpec {
                    field: &self.password,
                    now_ms,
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
                let field = Rect::new(PASSWORD.x, card.y + 27.0, PASSWORD.w, PASSWORD.h);
                if let Some(eye) = self.password_eye_rect() {
                    if self.hover == Some(Hit::Eye) {
                        stage.round_rect(
                            eye.x,
                            eye.y,
                            eye.w,
                            eye.h,
                            eye.h * 0.5,
                            with_alpha(ink, 0.08),
                        );
                    }
                }
                let _ = draw_auth_field(&mut stage, field, &spec, &colors, &theme);
                if let Some(message) = error_message {
                    let shown = elide_to_width(message, 540.0, 13.0);
                    stage.text_anchored(
                        340.0,
                        text_vcenter(card.bottom() - 32.0, 13.0),
                        shown,
                        13.0,
                        500,
                        error,
                        FontFamily::Sans,
                        TextAnchor::Center,
                    );
                }
            }
            Page::Installing(_) => {
                let cx = w * 0.5;
                let cy = card.y + 48.0;
                let spin_sz = 42.0 + 3.0 * (t * 2.2).sin();
                let morph = 0.34 + 0.14 * (t * 0.7).sin();
                stage.soft_shadow_round_rect(
                    cx - spin_sz * 0.9,
                    cy - spin_sz * 0.9,
                    spin_sz * 1.8,
                    spin_sz * 1.8,
                    spin_sz * 0.9,
                    28.0,
                    with_alpha(primary, 0.10),
                );
                stage.shape_morph_rotated(
                    cx - spin_sz * 0.5,
                    cy - spin_sz * 0.5,
                    spin_sz,
                    spin_sz,
                    shape,
                    MaterialShape::Circle,
                    morph,
                    t * 0.55,
                    primary_c,
                );
                let mark_sz = spin_sz * 0.42;
                let tint = [
                    (on_primary_c[0] * 255.0).round() as u8,
                    (on_primary_c[1] * 255.0).round() as u8,
                    (on_primary_c[2] * 255.0).round() as u8,
                ];
                stage.mark(
                    cx - mark_sz * 0.5,
                    cy - mark_sz * 0.5,
                    mark_sz,
                    Some(tint),
                    1.0,
                );
                stage.ring_arc(
                    cx - spin_sz * 0.78,
                    cy - spin_sz * 0.78,
                    spin_sz * 1.56,
                    spin_sz * 1.56,
                    2.5,
                    t * 4.2,
                    4.4,
                    with_alpha(primary, 0.85),
                );
                stage.text_anchored(
                    cx,
                    text_vcenter(card.y + 103.0, 13.0),
                    "Working with your package manager…",
                    13.0,
                    500,
                    dim,
                    FontFamily::Sans,
                    TextAnchor::Center,
                );
                let track = Rect::new(64.0, card.bottom() - 14.0, 552.0, 6.0);
                stage.round_rect(
                    track.x,
                    track.y,
                    track.w,
                    track.h,
                    track.h * 0.5,
                    with_alpha(surface_chip, 0.85),
                );
                let phase = (t * 0.5).fract();
                let seg_w = 168.0;
                let travel = (track.w - seg_w).max(0.0);
                let seg_x = track.x + travel * (0.5 - 0.5 * (phase * std::f32::consts::TAU).cos());
                stage.soft_shadow_round_rect(
                    seg_x,
                    track.y - 3.0,
                    seg_w,
                    track.h + 6.0,
                    track.h * 0.5,
                    8.0,
                    with_alpha(primary, 0.30),
                );
                stage.round_rect(seg_x, track.y, seg_w, track.h, track.h * 0.5, primary);
            }
            Page::Done if self.platform == "nix" => {
                let e1 = rv(0.12);
                let e2 = rv(0.2);
                stage.text(
                    64.0,
                    text_vcenter(card.y + 36.0, 14.0),
                    "From a TTY, run",
                    14.0,
                    430,
                    with_alpha(dim, e1),
                    FontFamily::Sans,
                );
                stage.text(
                    64.0,
                    text_vcenter(card.y + 68.0, 14.0),
                    "/nix/var/nix/profiles/default/bin/bwliss-session",
                    14.0,
                    520,
                    with_alpha(primary, e2),
                    FontFamily::Mono,
                );
            }
            Page::Done => {
                let e1 = rv(0.12);
                let e2 = rv(0.22);
                let cx = w * 0.5;
                let cy = card.y + 44.0;
                let pulse = 0.5 + 0.5 * (t * 2.0).sin();
                stage.soft_shadow_round_rect(
                    cx - 34.0,
                    cy - 34.0,
                    68.0,
                    68.0,
                    34.0,
                    26.0,
                    with_alpha(primary, (0.16 + 0.08 * pulse) * e1),
                );
                stage.circle(cx, cy, 23.0, with_alpha(primary, e1));
                stage.check_mark(
                    cx - 9.0,
                    cy - 9.0,
                    18.0,
                    2.4,
                    rv(0.28),
                    with_alpha(rgba(theme.on_primary, 1.0), e1),
                );
                stage.text_anchored(
                    cx,
                    text_vcenter(card.y + 93.0, 14.0),
                    "Sign out and choose Bwliss from your login screen.",
                    14.0,
                    530,
                    with_alpha(ink, e2),
                    FontFamily::Sans,
                    TextAnchor::Center,
                );
            }
            Page::Failed(error_message) | Page::Unsupported(error_message) => {
                let e1 = rv(0.12);
                let e2 = rv(0.2);
                let cx = w * 0.5;
                let cy = card.y + 43.0;
                stage.circle(cx, cy, 21.0, with_alpha(error_container, 0.86 * e1));
                stage.text_anchored(
                    cx,
                    icon_vcenter(cy, 22.0),
                    "error",
                    22.0,
                    500,
                    with_alpha(error, e1),
                    FontFamily::Icons,
                    TextAnchor::Center,
                );
                stage.icon_fill(1.0);
                let shown = elide_to_width(error_message, 540.0, 14.0);
                stage.text_anchored(
                    cx,
                    text_vcenter(card.y + 95.0, 14.0),
                    shown,
                    14.0,
                    500,
                    with_alpha(ink, e2),
                    FontFamily::Sans,
                    TextAnchor::Center,
                );
            }
        }

        let mut scene = bg;
        scene.append_scaled_transformed(
            &stage,
            (w * 0.5, h * 0.5),
            step_scale,
            (slide_x, slide_y),
            step_alpha,
        );

        let gap = 8.0;
        let total_w: f32 =
            self.dot_widths.iter().map(|dot| dot.value).sum::<f32>() + gap * (STEPS as f32 - 1.0);
        let mut dx = w * 0.5 - total_w * 0.5;
        for index in 0..STEPS {
            let dw = self.dot_widths[index].value.max(8.0);
            let dot = Rect::new(dx, 24.0, dw, 8.0);
            let active = index == self.step;
            let done = index < self.step;
            let color = if active {
                primary
            } else if done {
                with_alpha(primary, 0.55)
            } else {
                with_alpha(ink, 0.18)
            };
            scene.round_rect(dot.x, dot.y, dot.w, dot.h, 4.0, color);
            dx += dw + gap;
        }

        self.paint_footer(&mut scene, w, h, &theme);
        scene
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let smoke_test = std::env::args().nth(1).as_deref() == Some("--smoke-test");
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
    let mut setup = Setup::new();
    let mut events = sdl.event_pump()?;

    loop {
        setup.poll_install();
        let input = video.text_input();
        if setup.has_password() && !input.is_active(canvas.window()) {
            input.start_with_options(
                canvas.window(),
                TextInputOptions {
                    input_type: Some(TextInputType::PasswordHidden),
                    autocorrect: Some(false),
                    ..Default::default()
                },
            )?;
        } else if !setup.has_password() && input.is_active(canvas.window()) {
            input.stop(canvas.window());
        }
        setup.tick(None);
        let scene = setup.scene(setup.time);
        let image = renderer.render_to_image(&scene, WIDTH, HEIGHT)?;
        texture.update(None, &image.rgba, WIDTH as usize * 4)?;
        canvas.copy(&texture, None, None)?;
        canvas.present();
        if smoke_test {
            return Ok(());
        }

        let Some(event) = events.wait_event_timeout_ms(16) else {
            continue;
        };
        match event {
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } if !setup.busy() => return Ok(()),
            Event::Window {
                win_event: WindowEvent::Exposed,
                ..
            } => {}
            Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } => {
                if !setup.back() {
                    return Ok(());
                }
            }
            Event::KeyDown {
                keycode: Some(Keycode::Return | Keycode::KpEnter),
                repeat: false,
                ..
            } => {
                if !setup.activate_page() {
                    return Ok(());
                }
            }
            Event::KeyDown {
                keycode: Some(Keycode::Backspace),
                ..
            } if setup.has_password() => {
                setup.password.backspace();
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
                ..
            } if setup.has_password() => {
                setup.password.move_left(false);
            }
            Event::KeyDown {
                keycode: Some(Keycode::Right),
                ..
            } if setup.has_password() => {
                setup.password.move_right(false);
            }
            Event::KeyDown {
                keycode: Some(Keycode::Home),
                ..
            } if setup.has_password() => {
                setup.password.move_home(false);
            }
            Event::KeyDown {
                keycode: Some(Keycode::End),
                ..
            } if setup.has_password() => {
                setup.password.move_end(false);
            }
            Event::KeyDown {
                keycode: Some(Keycode::Space),
                repeat: false,
                ..
            } if setup.option_visible() && setup.hover != Some(Hit::Eye) => {
                if !setup.has_password() {
                    setup.xwayland = !setup.xwayland;
                }
            }
            Event::TextInput { mut text, .. } if setup.has_password() => {
                setup.password.insert_text(&text);
                let now_ms = setup.now_ms();
                setup.password.reset_caret_blink(now_ms);
                text.zeroize();
            }
            Event::MouseMotion { x, y, .. } => {
                if x.is_finite() && y.is_finite() {
                    setup.on_pointer_move(x, y);
                }
            }
            Event::MouseButtonDown {
                x,
                y,
                mouse_btn: MouseButton::Left,
                ..
            } => {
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
                if x.is_finite() && y.is_finite() {
                    setup.on_pointer_release(x, y);
                }
            }
            _ => continue,
        }
    }
}
