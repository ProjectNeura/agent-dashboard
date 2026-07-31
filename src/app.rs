use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Color32, ComboBox, CornerRadius, FontFamily, FontId, Frame, Key, Layout, Margin,
    RichText, Sense, Stroke, Vec2,
};
use serde::{Deserialize, Serialize};

use crate::monitor::{AgentKind, AgentSelection, AgentSnapshot, AgentStatus, Monitor, age_label};

const BG: Color32 = Color32::from_rgb(7, 10, 15);
const PANEL: Color32 = Color32::from_rgb(14, 19, 27);
const PANEL_LIFTED: Color32 = Color32::from_rgb(18, 24, 34);
const BORDER: Color32 = Color32::from_rgb(38, 47, 60);
const TEXT: Color32 = Color32::from_rgb(235, 239, 244);
const MUTED: Color32 = Color32::from_rgb(130, 143, 160);
const DIM: Color32 = Color32::from_rgb(67, 76, 90);
const GREEN: Color32 = Color32::from_rgb(65, 220, 137);
const ORANGE: Color32 = Color32::from_rgb(255, 170, 60);
const RED: Color32 = Color32::from_rgb(255, 82, 92);
const BLUE: Color32 = Color32::from_rgb(98, 151, 255);
const TOP_BAR_LABEL_SIZE: f32 = 13.0;
const TOP_BAR_CONTROL_SIZE: f32 = 14.0;
const TOP_BAR_SELECTOR_SIZE: f32 = 15.0;
const BOTTOM_BAR_TEXT_SIZE: f32 = 13.0;

#[derive(Clone, Debug)]
pub struct LaunchOptions {
    pub windowed: bool,
    pub selection: Option<AgentSelection>,
    pub demo: Option<AgentStatus>,
    pub screen: usize,
    pub size: Option<[f32; 2]>,
    pub screenshot: Option<PathBuf>,
}

impl LaunchOptions {
    pub fn from_env() -> Self {
        Self::parse(env::args().skip(1))
    }

    fn parse(arguments: impl IntoIterator<Item = String>) -> Self {
        let mut windowed = false;
        let mut selection = None;
        let mut demo = None;
        let mut screen = 2;
        let mut size = None;
        let mut screenshot = None;
        let mut arguments = arguments.into_iter();

        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--windowed" => windowed = true,
                "--agent" => {
                    selection = arguments.next().and_then(|value| match value.as_str() {
                        "auto" => Some(AgentSelection::Auto),
                        "claude" => Some(AgentSelection::Claude),
                        "codex" => Some(AgentSelection::Codex),
                        _ => None,
                    });
                }
                "--demo" => {
                    demo = arguments.next().and_then(|value| match value.as_str() {
                        "working" => Some(AgentStatus::Working),
                        "waiting" => Some(AgentStatus::Waiting),
                        "stopped" => Some(AgentStatus::Stopped),
                        _ => None,
                    });
                }
                "--screen" => {
                    screen = arguments
                        .next()
                        .and_then(|value| value.parse::<usize>().ok())
                        .filter(|value| *value > 0)
                        .unwrap_or(2);
                }
                "--size" => {
                    size = arguments.next().and_then(|value| {
                        let (width, height) = value.split_once('x')?;
                        Some([width.parse().ok()?, height.parse().ok()?])
                    });
                }
                "--screenshot" => screenshot = arguments.next().map(PathBuf::from),
                _ => {}
            }
        }

        Self {
            windowed,
            selection,
            demo,
            screen,
            size,
            screenshot,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Preferences {
    selection: AgentSelection,
}

pub struct AgentDashboardApp {
    monitor: Monitor,
    snapshot: AgentSnapshot,
    selection: AgentSelection,
    fullscreen: bool,
    last_refresh: Instant,
    demo: Option<AgentStatus>,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    rendered_frames: u8,
    display_count: usize,
}

impl AgentDashboardApp {
    pub fn new(context: &eframe::CreationContext<'_>, launch: LaunchOptions) -> Self {
        configure_style(&context.egui_ctx);
        let display_count = context
            .winit_window()
            .map(|window| window.available_monitors().count())
            .unwrap_or(1);

        let preferences = load_preferences();
        let selection = launch.selection.unwrap_or(preferences.selection);
        let monitor = Monitor;
        let mut snapshot = monitor.snapshot(selection);
        if let Some(status) = launch.demo {
            snapshot = demo_snapshot(status);
        }

        Self {
            monitor,
            snapshot,
            selection,
            fullscreen: !launch.windowed,
            last_refresh: Instant::now(),
            demo: launch.demo,
            screenshot: launch.screenshot,
            screenshot_requested: false,
            rendered_frames: 0,
            display_count,
        }
    }

    fn refresh(&mut self) {
        if self.last_refresh.elapsed() < Duration::from_millis(650) {
            return;
        }
        self.snapshot = self
            .demo
            .map(demo_snapshot)
            .unwrap_or_else(|| self.monitor.snapshot(self.selection));
        self.last_refresh = Instant::now();
    }

    fn toggle_fullscreen(&mut self, context: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        context.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn move_to_next_display(&mut self, frame: &eframe::Frame) {
        let Some(window) = frame.winit_window() else {
            return;
        };
        let monitors = ordered_monitors(window);
        if monitors.len() < 2 {
            return;
        }
        let current = window.current_monitor();
        let current_index = current
            .as_ref()
            .and_then(|current| monitors.iter().position(|monitor| monitor == current))
            .unwrap_or(0);
        let target = monitors[(current_index + 1) % monitors.len()].clone();
        window.set_outer_position(target.position());
        if self.fullscreen {
            window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(Some(target))));
        }
    }
}

impl eframe::App for AgentDashboardApp {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.refresh();
        context.request_repaint_after(Duration::from_millis(250));

        if context.input(|input| input.key_pressed(Key::F11)) {
            self.toggle_fullscreen(context);
        }
        if self.fullscreen && context.input(|input| input.key_pressed(Key::Escape)) {
            self.toggle_fullscreen(context);
        }

        if let Some(path) = &self.screenshot {
            let captured = context.input(|input| {
                input.raw.events.iter().find_map(|event| match event {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = captured
                && save_screenshot(path, &image).is_ok()
            {
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        let short = ui.available_height() < 540.0;
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::same(if short { 14 } else { 30 })),
            )
            .show(ui, |ui| {
                let compact = ui.available_width() < 1050.0 || ui.available_height() < 690.0;
                self.header(ui, &context, frame, compact, short);
                ui.add_space(if short {
                    8.0
                } else if compact {
                    16.0
                } else {
                    28.0
                });
                self.dashboard(ui, compact, short);
                ui.add_space(if short {
                    6.0
                } else if compact {
                    12.0
                } else {
                    20.0
                });
                self.footer(ui, compact, short);
            });

        self.rendered_frames = self.rendered_frames.saturating_add(1);
        if self.screenshot.is_some() && !self.screenshot_requested && self.rendered_frames >= 1 {
            context.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.screenshot_requested = true;
        }
    }
}

impl AgentDashboardApp {
    fn header(
        &mut self,
        ui: &mut egui::Ui,
        context: &egui::Context,
        frame: &eframe::Frame,
        compact: bool,
        short: bool,
    ) {
        ui.horizontal(|ui| {
            let logo_size = if short {
                34.0
            } else if compact {
                42.0
            } else {
                52.0
            };
            let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(logo_size), Sense::hover());
            ui.painter().rect_filled(
                logo_rect,
                CornerRadius::same(13),
                Color32::from_rgb(24, 33, 47),
            );
            let center = logo_rect.center();
            ui.painter().circle_filled(
                center,
                logo_size * 0.21,
                status_color(self.snapshot.status),
            );
            ui.painter().circle_stroke(
                center,
                logo_size * 0.30,
                Stroke::new(1.5, status_color(self.snapshot.status).gamma_multiply(0.45)),
            );

            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("AGENT SIGNAL")
                        .font(FontId::new(
                            if short {
                                20.0
                            } else if compact {
                                22.0
                            } else {
                                27.0
                            },
                            FontFamily::Monospace,
                        ))
                        .strong()
                        .color(TEXT),
                );
                if !short {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("SECOND-SCREEN OPERATIONS")
                            .font(FontId::new(TOP_BAR_LABEL_SIZE, FontFamily::Monospace))
                            .color(MUTED),
                    );
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let fullscreen_label = if self.fullscreen {
                    "Exit full screen  F11"
                } else {
                    "Full screen  F11"
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(fullscreen_label)
                                .font(FontId::new(TOP_BAR_CONTROL_SIZE, FontFamily::Monospace))
                                .color(TEXT),
                        )
                        .fill(PANEL_LIFTED)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(9))
                        .min_size(Vec2::new(if compact { 120.0 } else { 160.0 }, 38.0)),
                    )
                    .clicked()
                {
                    self.toggle_fullscreen(context);
                }

                ui.add_space(8.0);
                let move_response = ui.add_enabled(
                    self.display_count > 1,
                    egui::Button::new(
                        RichText::new("Move display")
                            .font(FontId::new(TOP_BAR_CONTROL_SIZE, FontFamily::Monospace))
                            .color(TEXT),
                    )
                    .fill(PANEL_LIFTED)
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(if compact { 104.0 } else { 126.0 }, 38.0)),
                );
                let move_response = if self.display_count > 1 {
                    move_response.on_hover_text("Move the dashboard to the next connected display")
                } else {
                    move_response.on_hover_text(
                        "Only one desktop is available. In macOS Displays, set the external screen to Extended Display.",
                    )
                };
                if move_response.clicked()
                {
                    self.move_to_next_display(frame);
                }

                ui.add_space(10.0);
                let previous = self.selection;
                ComboBox::from_id_salt("agent-selection")
                    .selected_text(
                        RichText::new(self.selection.label())
                            .font(FontId::new(TOP_BAR_SELECTOR_SIZE, FontFamily::Monospace))
                            .color(TEXT),
                    )
                    .width(if compact { 140.0 } else { 176.0 })
                    .show_ui(ui, |ui| {
                        for selection in AgentSelection::ALL {
                            ui.selectable_value(
                                &mut self.selection,
                                selection,
                                RichText::new(selection.label()).font(FontId::new(
                                    TOP_BAR_SELECTOR_SIZE,
                                    FontFamily::Monospace,
                                )),
                            );
                        }
                    });
                if previous != self.selection {
                    save_preferences(self.selection);
                    self.last_refresh = Instant::now() - Duration::from_secs(1);
                    self.refresh();
                }

                ui.add_space(8.0);
                ui.label(
                    RichText::new("MONITOR")
                        .font(FontId::new(TOP_BAR_LABEL_SIZE, FontFamily::Monospace))
                        .color(MUTED),
                );
            });
        });
    }

    fn dashboard(&self, ui: &mut egui::Ui, compact: bool, short: bool) {
        let available = ui.available_size();
        let footer_allowance = if short {
            24.0
        } else if compact {
            55.0
        } else {
            72.0
        };
        let panel_height = if short {
            (available.y - footer_allowance).max(250.0)
        } else {
            (available.y - footer_allowance).max(if compact { 430.0 } else { 560.0 })
        };
        let gap = if compact { 14.0 } else { 22.0 };
        let status_width = (available.x * if compact { 0.34 } else { 0.31 }).clamp(300.0, 440.0);

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(status_width, panel_height),
                Layout::top_down(Align::Center),
                |ui| self.status_card(ui, panel_height, compact, short),
            );
            ui.add_space(gap);
            let summary_width = (available.x - status_width - gap).max(460.0);
            ui.allocate_ui_with_layout(
                Vec2::new(summary_width, panel_height),
                Layout::top_down(Align::Min),
                |ui| self.summary_card(ui, panel_height, compact, short),
            );
        });
    }

    fn status_card(&self, ui: &mut egui::Ui, height: f32, compact: bool, short: bool) {
        let width = ui.available_width();
        let padding = if short {
            13
        } else if compact {
            20
        } else {
            28
        };
        Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(Margin::same(padding))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(
                    width - 2.0 * padding as f32,
                    height - 2.0 * padding as f32,
                ));
                ui.label(
                    RichText::new("LIVE STATE")
                        .font(FontId::new(11.0, FontFamily::Monospace))
                        .color(MUTED),
                );
                ui.add_space(if short {
                    6.0
                } else if compact {
                    12.0
                } else {
                    22.0
                });
                ui.vertical_centered(|ui| {
                    traffic_light(ui, self.snapshot.status, compact, short);
                    ui.add_space(if short {
                        6.0
                    } else if compact {
                        12.0
                    } else {
                        18.0
                    });
                    ui.label(
                        RichText::new(self.snapshot.status.label().to_uppercase())
                            .font(FontId::new(
                                if short {
                                    19.0
                                } else if compact {
                                    22.0
                                } else {
                                    28.0
                                },
                                FontFamily::Proportional,
                            ))
                            .strong()
                            .color(status_color(self.snapshot.status)),
                    );
                    ui.add_space(if short { 2.0 } else { 6.0 });
                    ui.label(
                        RichText::new(format!(
                            "{} · updated {}",
                            self.snapshot.agent.label(),
                            age_label(self.snapshot.updated_at)
                        ))
                        .font(FontId::new(12.0, FontFamily::Monospace))
                        .color(MUTED),
                    );
                });
            });
    }

    fn summary_card(&self, ui: &mut egui::Ui, height: f32, compact: bool, short: bool) {
        let width = ui.available_width();
        let padding = if short {
            15
        } else if compact {
            24
        } else {
            34
        };
        Frame::new()
            .fill(PANEL_LIFTED)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(Margin::same(padding))
            .show(ui, |ui| {
                let inner_height = height - 2.0 * padding as f32;
                ui.set_min_size(Vec2::new(width - 2.0 * padding as f32, inner_height));

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("CURRENT PROGRESS")
                            .font(FontId::new(11.0, FontFamily::Monospace))
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(&self.snapshot.project)
                                .font(FontId::new(12.0, FontFamily::Monospace))
                                .color(BLUE),
                        );
                    });
                });

                ui.add_space(if short {
                    10.0
                } else if compact {
                    28.0
                } else {
                    46.0
                });
                ui.label(
                    RichText::new(&self.snapshot.summary)
                        .font(FontId::new(
                            if short {
                                23.0
                            } else if compact {
                                26.0
                            } else {
                                35.0
                            },
                            FontFamily::Proportional,
                        ))
                        .color(TEXT)
                        .line_height(Some(if short {
                            28.0
                        } else if compact {
                            34.0
                        } else {
                            45.0
                        })),
                );

                let metadata_height = if short {
                    68.0
                } else if compact {
                    118.0
                } else {
                    132.0
                };
                let used = ui.min_rect().height();
                let spacer =
                    (inner_height - used - metadata_height).max(if short { 5.0 } else { 18.0 });
                ui.add_space(spacer);
                ui.separator();
                ui.add_space(if short {
                    6.0
                } else if compact {
                    14.0
                } else {
                    20.0
                });

                ui.columns(2, |columns| {
                    metadata(
                        &mut columns[0],
                        "MODEL",
                        &self.snapshot.model,
                        compact,
                        short,
                    );
                    metadata(
                        &mut columns[1],
                        "EFFORT",
                        &self.snapshot.effort,
                        compact,
                        short,
                    );
                });
            });
    }

    fn footer(&self, ui: &mut egui::Ui, compact: bool, short: bool) {
        ui.horizontal(|ui| {
            legend_item(ui, GREEN, "WORKING");
            ui.add_space(if short {
                12.0
            } else if compact {
                18.0
            } else {
                28.0
            });
            legend_item(ui, ORANGE, "APPROVAL");
            ui.add_space(if short {
                12.0
            } else if compact {
                18.0
            } else {
                28.0
            });
            legend_item(ui, RED, "STOPPED");

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(if self.display_count > 1 {
                        "LOCAL SESSION DATA · REFRESH 650 MS"
                    } else {
                        "ONE DESKTOP DETECTED · USE EXTENDED DISPLAY MODE"
                    })
                    .font(FontId::new(BOTTOM_BAR_TEXT_SIZE, FontFamily::Monospace))
                    .color(if self.display_count > 1 { DIM } else { ORANGE }),
                );
            });
        });
    }
}

fn configure_style(context: &egui::Context) {
    let mut style = (*context.style_of(egui::Theme::Dark)).clone();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = Color32::from_rgb(10, 14, 21);
    style.visuals.widgets.inactive.bg_fill = PANEL_LIFTED;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(27, 36, 49);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BLUE.gamma_multiply(0.7));
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(31, 42, 58);
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    context.set_style_of(egui::Theme::Dark, style);
}

fn save_screenshot(path: &PathBuf, screenshot: &egui::ColorImage) -> Result<(), image::ImageError> {
    let mut rgba = Vec::with_capacity(screenshot.pixels.len() * 4);
    for pixel in &screenshot.pixels {
        rgba.extend_from_slice(&pixel.to_array());
    }
    image::save_buffer(
        path,
        &rgba,
        screenshot.size[0] as u32,
        screenshot.size[1] as u32,
        image::ColorType::Rgba8,
    )
}

pub fn display_position(screen: usize) -> Option<[f32; 2]> {
    let executable = env::current_exe().ok()?;
    let helper_name = if cfg!(target_os = "windows") {
        "agent-dashboard-bridge.exe"
    } else {
        "agent-dashboard-bridge"
    };
    let helper = executable.with_file_name(helper_name);
    let output = std::process::Command::new(helper)
        .arg("screen-position")
        .arg(screen.to_string())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let mut values = stdout.split_whitespace();
    Some([
        values.next()?.parse::<f32>().ok()?,
        values.next()?.parse::<f32>().ok()?,
    ])
}

fn ordered_monitors(window: &winit::window::Window) -> Vec<winit::monitor::MonitorHandle> {
    let launch_monitor = window
        .current_monitor()
        .or_else(|| window.primary_monitor());
    let mut monitors = window.available_monitors().collect::<Vec<_>>();
    monitors.sort_by_key(|monitor| {
        let position = monitor.position();
        (
            usize::from(launch_monitor.as_ref() != Some(monitor)),
            position.x,
            position.y,
        )
    });
    monitors
}

fn traffic_light(ui: &mut egui::Ui, status: AgentStatus, compact: bool, short: bool) {
    let size = if short {
        Vec2::new(230.0, 82.0)
    } else if compact {
        Vec2::new(116.0, 270.0)
    } else {
        Vec2::new(142.0, 330.0)
    };
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(if short { 28 } else { 40 }),
        Color32::from_rgb(5, 8, 12),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(if short { 28 } else { 40 }),
        Stroke::new(2.0, Color32::from_rgb(45, 53, 65)),
        egui::StrokeKind::Inside,
    );

    let radius = if short {
        24.0
    } else if compact {
        31.0
    } else {
        38.0
    };
    let spacing = if short { size.x / 4.0 } else { size.y / 4.0 };
    let colors = [RED, ORANGE, GREEN];
    let active_index = match status {
        AgentStatus::Stopped => 0,
        AgentStatus::Waiting => 1,
        AgentStatus::Working => 2,
    };

    for (index, color) in colors.into_iter().enumerate() {
        let center = if short {
            egui::pos2(
                rect.left() + spacing * (index as f32 + 1.0),
                rect.center().y,
            )
        } else {
            egui::pos2(rect.center().x, rect.top() + spacing * (index as f32 + 1.0))
        };
        if index == active_index {
            painter.circle_filled(center, radius * 1.42, color.gamma_multiply(0.08));
            painter.circle_filled(center, radius * 1.18, color.gamma_multiply(0.13));
            painter.circle_filled(center, radius, color);
            painter.circle_filled(
                center - Vec2::new(radius * 0.28, radius * 0.28),
                radius * 0.24,
                Color32::WHITE.gamma_multiply(0.42),
            );
        } else {
            painter.circle_filled(center, radius, color.gamma_multiply(0.11));
            painter.circle_stroke(center, radius, Stroke::new(1.0, color.gamma_multiply(0.18)));
        }
    }
}

fn metadata(ui: &mut egui::Ui, label: &str, value: &str, compact: bool, short: bool) {
    ui.label(
        RichText::new(label)
            .font(FontId::new(10.0, FontFamily::Monospace))
            .color(MUTED),
    );
    ui.add_space(if short { 2.0 } else { 6.0 });
    ui.label(
        RichText::new(value)
            .font(FontId::new(
                if short {
                    15.0
                } else if compact {
                    17.0
                } else {
                    21.0
                },
                FontFamily::Monospace,
            ))
            .strong()
            .color(TEXT),
    );
}

fn legend_item(ui: &mut egui::Ui, color: Color32, label: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    ui.label(
        RichText::new(label)
            .font(FontId::new(BOTTOM_BAR_TEXT_SIZE, FontFamily::Monospace))
            .color(MUTED),
    );
}

fn status_color(status: AgentStatus) -> Color32 {
    match status {
        AgentStatus::Working => GREEN,
        AgentStatus::Waiting => ORANGE,
        AgentStatus::Stopped => RED,
    }
}

fn preferences_path() -> PathBuf {
    if let Some(directory) = env::var_os("AGENT_DASHBOARD_CONFIG_DIR") {
        return PathBuf::from(directory).join("preferences.json");
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("agent-dashboard")
        .join("preferences.json")
}

fn load_preferences() -> Preferences {
    let Ok(contents) = fs::read_to_string(preferences_path()) else {
        return Preferences::default();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

fn save_preferences(selection: AgentSelection) {
    let path = preferences_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(contents) = serde_json::to_vec_pretty(&Preferences { selection }) {
        let _ = fs::write(path, contents);
    }
}

fn demo_snapshot(status: AgentStatus) -> AgentSnapshot {
    AgentSnapshot {
        agent: AgentKind::Codex,
        status,
        summary: match status {
            AgentStatus::Working => {
                "Implementing the cross-platform dashboard and validating the native release build."
                    .to_owned()
            }
            AgentStatus::Waiting => {
                "The agent needs your approval before installing the Rust build toolchain."
                    .to_owned()
            }
            AgentStatus::Stopped => {
                "The requested dashboard build is complete and ready to install.".to_owned()
            }
        },
        model: "gpt-5.6-sol".to_owned(),
        effort: "xhigh".to_owned(),
        session_id: "demo".to_owned(),
        project: "agent-dashboard".to_owned(),
        updated_at: SystemTime::now(),
        source: PathBuf::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_launch_options() {
        let options = LaunchOptions::parse(
            [
                "--windowed",
                "--agent",
                "claude",
                "--demo",
                "waiting",
                "--screen",
                "1",
                "--size",
                "1920x480",
                "--screenshot",
                "/tmp/dashboard.png",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        assert!(options.windowed);
        assert_eq!(options.selection, Some(AgentSelection::Claude));
        assert_eq!(options.demo, Some(AgentStatus::Waiting));
        assert_eq!(options.screen, 1);
        assert_eq!(options.size, Some([1920.0, 480.0]));
        assert_eq!(
            options.screenshot,
            Some(PathBuf::from("/tmp/dashboard.png"))
        );
    }
}
