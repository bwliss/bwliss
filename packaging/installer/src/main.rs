use glint::render::{FontFamily, Rect, Renderer, Scene, TextAnchor};
use glint::theme::iris_bloom_dark;
use glint::widgets::{button, rgba, switch, ButtonVariant, ControlState};
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, TextInputOptions, TextInputType};
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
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

type Install = Receiver<Result<(), String>>;

enum Page {
    Review,
    Authorise(Option<String>),
    Installing(Install),
    Failed(String),
    Done,
    Unsupported(String),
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

struct Setup {
    page: Page,
    platform: String,
    xwayland: bool,
    password: Zeroizing<String>,
    pointer: (f32, f32),
}

impl Setup {
    fn new() -> Self {
        let (platform, page) = match platform() {
            Ok(platform) => (platform, Page::Review),
            Err(error) => (String::new(), Page::Unsupported(error)),
        };
        Self {
            page,
            platform,
            xwayland: true,
            password: Zeroizing::default(),
            pointer: (-1.0, -1.0),
        }
    }

    fn has_password(&self) -> bool {
        matches!(self.page, Page::Authorise(_))
    }

    fn busy(&self) -> bool {
        matches!(self.page, Page::Installing(_))
    }

    fn activate(&mut self) -> bool {
        self.page = match &self.page {
            Page::Review => Page::Authorise(None),
            Page::Authorise(_) => Page::Installing(install(
                self.platform.clone(),
                self.xwayland && self.platform != "nix",
                std::mem::take(&mut self.password),
            )),
            Page::Failed(_) => Page::Authorise(None),
            Page::Done | Page::Unsupported(_) => return false,
            Page::Installing(_) => return true,
        };
        true
    }

    fn poll_install(&mut self) -> bool {
        let Page::Installing(recv) = &self.page else {
            return false;
        };
        self.page = match recv.try_recv() {
            Ok(Ok(())) => Page::Done,
            Ok(Err(error)) if error.starts_with("Sudo did not") => Page::Authorise(Some(error)),
            Ok(Err(error)) => Page::Failed(error),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Page::Failed("The install ended unexpectedly.".into())
            }
        };
        true
    }

    fn back(&mut self) -> bool {
        if self.has_password() || matches!(self.page, Page::Failed(_)) {
            self.password.zeroize();
            self.page = Page::Review;
            true
        } else {
            self.busy()
        }
    }

    fn scene(&self, seconds: f32) -> Scene {
        let theme = iris_bloom_dark();
        let ink = rgba(theme.on_surface, 1.0);
        let dim = rgba(theme.on_surface_variant, 1.0);
        let accent = rgba(theme.primary, 1.0);
        let mut scene = Scene::new(rgba(theme.surface, 1.0));
        let (title, subtitle, action) = match &self.page {
            Page::Review => (
                "Install Bwliss",
                "Add the Bwliss desktop and KitWM compositor.",
                "Continue",
            ),
            Page::Authorise(_) => (
                "Authorise installation",
                "Enter your sudo password to install the packages.",
                "Install",
            ),
            Page::Installing(_) => (
                "Installing Bwliss",
                "Keep this window open until the package manager finishes.",
                "",
            ),
            Page::Failed(_) => (
                "Installation stopped",
                "Check the terminal for the package manager’s error.",
                "Retry",
            ),
            Page::Done => (
                "Bwliss is installed",
                "Onboarding opens the first time you start Bwliss.",
                "Done",
            ),
            Page::Unsupported(_) => ("Distribution unavailable", "", "Close"),
        };
        scene.text_anchored(
            340.0,
            64.0,
            title,
            34.0,
            720,
            ink,
            FontFamily::Display,
            TextAnchor::Center,
        );
        scene.text_anchored(
            340.0,
            108.0,
            subtitle,
            14.0,
            430,
            dim,
            FontFamily::Sans,
            TextAnchor::Center,
        );
        scene.outlined_round_rect(
            40.0,
            150.0,
            600.0,
            138.0,
            24.0,
            1.0,
            rgba(theme.surface_container, 1.0),
            rgba(theme.outline_variant, 0.7),
        );
        let hover = |rect: Rect| rect.contains(self.pointer.0, self.pointer.1);
        match &self.page {
            Page::Review => {
                let repository = repository_name(&self.platform);
                scene.text(64.0, 165.0, repository, 18.0, 650, ink, FontFamily::Sans);
                if self.platform == "arch" {
                    scene.text(
                        64.0,
                        192.0,
                        "Pacman updates the system before installing.",
                        14.0,
                        430,
                        dim,
                        FontFamily::Sans,
                    );
                }
                if self.platform != "nix" {
                    scene.text(
                        64.0,
                        230.0,
                        "Install XWayland for X11 apps",
                        14.0,
                        560,
                        ink,
                        FontFamily::Sans,
                    );
                    switch(
                        &mut scene,
                        Rect::new(562.0, 221.0, 52.0, 32.0),
                        self.xwayland,
                        if self.xwayland { 1.0 } else { 0.0 },
                        &theme,
                        ControlState {
                            hovered: hover(OPTION),
                            ..Default::default()
                        },
                    );
                }
            }
            Page::Authorise(error) => {
                scene.outlined_round_rect(
                    PASSWORD.x,
                    PASSWORD.y,
                    PASSWORD.w,
                    PASSWORD.h,
                    20.0,
                    1.5,
                    rgba(theme.surface_container_high, 1.0),
                    accent,
                );
                let dots = "•".repeat(self.password.chars().count().min(32));
                let label = if dots.is_empty() {
                    "Sudo password"
                } else {
                    &dots
                };
                scene.text(82.0, 190.0, label, 18.0, 500, ink, FontFamily::Sans);
                if let Some(error) = error {
                    scene.text(
                        64.0,
                        241.0,
                        error,
                        14.0,
                        500,
                        rgba(theme.error, 1.0),
                        FontFamily::Sans,
                    );
                }
            }
            Page::Installing(_) => {
                scene.round_rect(
                    64.0,
                    214.0,
                    552.0,
                    8.0,
                    4.0,
                    rgba(theme.surface_container_highest, 1.0),
                );
                let phase = (seconds * 1.4).sin() * 0.5 + 0.5;
                scene.round_rect(64.0 + phase * 420.0, 214.0, 132.0, 8.0, 4.0, accent);
            }
            Page::Done if self.platform == "nix" => {
                scene.text(
                    64.0,
                    183.0,
                    "From a TTY, run",
                    14.0,
                    430,
                    dim,
                    FontFamily::Sans,
                );
                scene.text(
                    64.0,
                    213.0,
                    "/nix/var/nix/profiles/default/bin/bwliss-session",
                    14.0,
                    500,
                    accent,
                    FontFamily::Mono,
                );
            }
            Page::Done => {
                scene.text_anchored(
                    340.0,
                    209.0,
                    "Sign out and choose Bwliss from your login screen.",
                    14.0,
                    530,
                    ink,
                    FontFamily::Sans,
                    TextAnchor::Center,
                );
            }
            Page::Failed(error) | Page::Unsupported(error) => {
                scene.text_anchored(
                    340.0,
                    209.0,
                    error,
                    14.0,
                    500,
                    ink,
                    FontFamily::Sans,
                    TextAnchor::Center,
                );
            }
        }
        if self.has_password() || matches!(self.page, Page::Failed(_)) {
            button(
                &mut scene,
                BACK,
                "Back",
                &theme,
                ButtonVariant::Outlined,
                ControlState {
                    hovered: hover(BACK),
                    ..Default::default()
                },
                1.0,
            );
        }
        if !action.is_empty() {
            button(
                &mut scene,
                PRIMARY,
                action,
                &theme,
                ButtonVariant::Filled,
                ControlState {
                    hovered: hover(PRIMARY),
                    ..Default::default()
                },
                1.0,
            );
        }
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
    let start = Instant::now();
    let mut redraw = true;

    loop {
        redraw |= setup.poll_install() || setup.busy();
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
        if redraw {
            let image = renderer.render_to_image(
                &setup.scene(start.elapsed().as_secs_f32()),
                WIDTH,
                HEIGHT,
            )?;
            texture.update(None, &image.rgba, WIDTH as usize * 4)?;
            canvas.copy(&texture, None, None)?;
            canvas.present();
            redraw = false;
        }
        if smoke_test {
            return Ok(());
        }

        let Some(event) = events.wait_event_timeout_ms(if setup.busy() { 32 } else { 200 }) else {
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
                if !setup.activate() {
                    return Ok(());
                }
            }
            Event::KeyDown {
                keycode: Some(Keycode::Backspace),
                ..
            } if setup.has_password() => {
                setup.password.pop();
            }
            Event::KeyDown {
                keycode: Some(Keycode::Space),
                repeat: false,
                ..
            } if matches!(setup.page, Page::Review) && setup.platform != "nix" => {
                setup.xwayland = !setup.xwayland;
            }
            Event::TextInput { mut text, .. } if setup.has_password() => {
                if setup.password.len() + text.len() <= 1024 && !text.contains(['\n', '\r', '\0']) {
                    setup.password.push_str(&text);
                }
                text.zeroize();
            }
            Event::MouseMotion { x, y, .. } => setup.pointer = (x, y),
            Event::MouseButtonUp {
                x,
                y,
                mouse_btn: MouseButton::Left,
                ..
            } => {
                if PRIMARY.contains(x, y) && !setup.activate() {
                    return Ok(());
                }
                if BACK.contains(x, y)
                    && (setup.has_password() || matches!(setup.page, Page::Failed(_)))
                {
                    setup.back();
                }
                if OPTION.contains(x, y)
                    && matches!(setup.page, Page::Review)
                    && setup.platform != "nix"
                {
                    setup.xwayland = !setup.xwayland;
                }
            }
            _ => continue,
        }
        redraw = true;
    }
}
