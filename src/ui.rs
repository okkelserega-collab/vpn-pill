use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin,
    PointerButton, Pos2, RichText, Sense, Shape, Stroke, Ui, ViewportCommand,
};
use tokio::sync::mpsc;

use crate::network::{NetworkState, VpnStatus};

pub const PILL_WIDTH: f32 = 332.0;
pub const PILL_HEIGHT: f32 = 42.0;

const PILL_ROUNDING: u8 = 20;
const COPIED_TOAST_DURATION: Duration = Duration::from_millis(1500);

// Dark Glassmorphism palette (from_rgba_unmultiplied is non-const in epaint 0.32)
fn glass_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(20, 20, 25, 220)
}
fn border_idle() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 34)
}
fn border_hover() -> Color32 {
    Color32::from_rgba_unmultiplied(150, 195, 255, 130)
}
fn text_separator() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 64)
}

const STATUS_GREEN: Color32 = Color32::from_rgb(0, 230, 118); // #00E676
const STATUS_RED: Color32 = Color32::from_rgb(255, 82, 82); // #FF5252
const STATUS_YELLOW: Color32 = Color32::from_rgb(255, 215, 64); // #FFD740

const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 244, 248);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(176, 182, 196);

pub struct VpnPillApp {
    state: Arc<Mutex<NetworkState>>,
    refresh_tx: mpsc::UnboundedSender<()>,
    copied_until: Option<Instant>,
}

impl VpnPillApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        state: Arc<Mutex<NetworkState>>,
        refresh_tx: mpsc::UnboundedSender<()>,
    ) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = Color32::TRANSPARENT;
        visuals.window_stroke = Stroke::NONE;
        cc.egui_ctx.set_visuals(visuals);

        Self {
            state,
            refresh_tx,
            copied_until: None,
        }
    }

    fn is_copied_toast_active(&mut self, ctx: &egui::Context) -> bool {
        if let Some(deadline) = self.copied_until {
            let now = Instant::now();
            if now < deadline {
                ctx.request_repaint_after(deadline.saturating_duration_since(now));
                return true;
            }
            self.copied_until = None;
        }
        false
    }
}

impl eframe::App for VpnPillApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snapshot = self
            .state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        let is_hovered = ctx.input(|i| i.pointer.hover_pos().is_some());
        let copied_active = self.is_copied_toast_active(ctx);

        if snapshot.is_refreshing {
            ctx.request_repaint();
        }

        let border_color = if is_hovered {
            border_hover()
        } else {
            border_idle()
        };

        let mut start_drag = false;
        let mut trigger_refresh = false;
        let mut trigger_close = false;
        let mut copy_ip: Option<String> = None;

        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::same(1)))
            .show(ctx, |ui| {
                let pill_frame = Frame::NONE
                    .fill(glass_bg())
                    .corner_radius(CornerRadius::same(PILL_ROUNDING))
                    .stroke(Stroke::new(1.2_f32, border_color))
                    .inner_margin(Margin::symmetric(14, 0));

                pill_frame.show(ui, |ui| {
                    ui.set_min_size(vec2(PILL_WIDTH - 30.0, PILL_HEIGHT - 2.0));

                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;

                        // 1. Status indicator dot (green = VPN ON, red = VPN OFF, yellow = checking)
                        let (dot_color, status_text, status_color) = if snapshot.is_refreshing
                            || snapshot.vpn_status == VpnStatus::Checking
                        {
                            let label = match snapshot.vpn_status {
                                VpnStatus::Connected => "VPN ON",
                                VpnStatus::Disconnected => "VPN OFF",
                                VpnStatus::Checking => "CHECKING",
                            };
                            (STATUS_YELLOW, label, STATUS_YELLOW)
                        } else {
                            match snapshot.vpn_status {
                                VpnStatus::Connected => (STATUS_GREEN, "VPN ON", STATUS_GREEN),
                                VpnStatus::Disconnected => (STATUS_RED, "VPN OFF", STATUS_RED),
                                VpnStatus::Checking => (STATUS_YELLOW, "CHECKING", STATUS_YELLOW),
                            }
                        };

                        draw_status_dot(ui, dot_color);

                        // 2. Bold VPN status text
                        ui.add(
                            egui::Label::new(
                                RichText::new(status_text)
                                    .font(FontId::proportional(12.5))
                                    .strong()
                                    .color(status_color),
                            )
                            .selectable(false),
                        );

                        // 3. Vertical separator
                        ui.add(
                            egui::Label::new(
                                RichText::new("|")
                                    .font(FontId::proportional(13.0))
                                    .color(text_separator()),
                            )
                            .selectable(false),
                        );

                        // 4. External IPv4 + country code (click to copy, drag still moves widget)
                        let ip_can_copy = !snapshot.ip.is_empty()
                            && snapshot.ip != "Checking..."
                            && snapshot.ip != "Offline";

                        let formatted_ip = format_ip_for_pill(&snapshot.ip);
                        let ip_display = if copied_active {
                            "Copied!".to_string()
                        } else if snapshot.country.is_empty() {
                            formatted_ip
                        } else {
                            format!("{formatted_ip} ({})", snapshot.country)
                        };

                        let ip_color = if copied_active {
                            STATUS_GREEN
                        } else {
                            TEXT_PRIMARY
                        };

                        let ip_resp = ui.add(
                            egui::Label::new(
                                RichText::new(ip_display)
                                    .font(FontId::monospace(12.2))
                                    .color(ip_color),
                            )
                            .selectable(false)
                            .sense(Sense::click_and_drag()),
                        );

                        if ip_resp.hovered() && ip_can_copy {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }

                        if ip_resp.clicked() && ip_can_copy {
                            copy_ip = Some(snapshot.ip.clone());
                        } else if ip_resp.drag_started_by(PointerButton::Primary) {
                            start_drag = true;
                        }

                        let mut over_action_button = false;

                        // 5. Hover action buttons on the right: Refresh (↻) and Close (×)
                        if is_hovered {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;

                                let close_resp = draw_icon_button(ui, IconKind::Close, false);
                                if close_resp.hovered() {
                                    over_action_button = true;
                                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if close_resp.clicked() {
                                    trigger_close = true;
                                }

                                let refresh_resp = draw_icon_button(
                                    ui,
                                    IconKind::Refresh,
                                    snapshot.is_refreshing,
                                );
                                if refresh_resp.hovered() {
                                    over_action_button = true;
                                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if refresh_resp.clicked() {
                                    trigger_refresh = true;
                                }
                            });
                        }

                        // Allow dragging the pill from any non-button area on primary press.
                        if is_hovered
                            && !over_action_button
                            && !ip_resp.hovered()
                            && ctx.input(|i| i.pointer.primary_pressed())
                        {
                            start_drag = true;
                        }
                    });
                });
            });

        if let Some(ip) = copy_ip {
            ctx.copy_text(ip);
            self.copied_until = Some(Instant::now() + COPIED_TOAST_DURATION);
            ctx.request_repaint();
        }

        if trigger_refresh {
            let _ = self.refresh_tx.send(());
        }

        if trigger_close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if start_drag {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }
}

fn format_ip_for_pill(ip: &str) -> String {
    if ip.chars().count() <= 16 {
        ip.to_string()
    } else {
        let prefix: String = ip.chars().take(15).collect();
        format!("{prefix}…")
    }
}

fn draw_status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    let center = rect.center();
    let painter = ui.painter();

    // Subtle outer glow
    let glow = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 58);
    painter.circle_filled(center, 6.0, glow);

    // Core indicator dot
    painter.circle_filled(center, 4.0, color);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconKind {
    Refresh,
    Close,
}

fn draw_icon_button(ui: &mut Ui, kind: IconKind, spinning: bool) -> egui::Response {
    let size = vec2(20.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let center = rect.center();

    let bg = if response.is_pointer_button_down_on() {
        match kind {
            IconKind::Close => Color32::from_rgba_unmultiplied(255, 82, 82, 160),
            IconKind::Refresh => Color32::from_rgba_unmultiplied(255, 255, 255, 65),
        }
    } else if response.hovered() {
        match kind {
            IconKind::Close => Color32::from_rgba_unmultiplied(255, 82, 82, 110),
            IconKind::Refresh => Color32::from_rgba_unmultiplied(255, 255, 255, 42),
        }
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    };

    let fg = if response.hovered() {
        Color32::WHITE
    } else {
        TEXT_SECONDARY
    };

    painter.circle_filled(center, 9.5, bg);

    match kind {
        IconKind::Close => {
            let d = 3.6;
            let stroke = Stroke::new(1.5_f32, fg);
            painter.line_segment(
                [pos2(center.x - d, center.y - d), pos2(center.x + d, center.y + d)],
                stroke,
            );
            painter.line_segment(
                [pos2(center.x + d, center.y - d), pos2(center.x - d, center.y + d)],
                stroke,
            );
        }
        IconKind::Refresh => {
            let angle_offset = if spinning {
                (ui.input(|i| i.time) as f32 * 5.0) % TAU
            } else {
                0.0
            };
            draw_refresh_arrow(painter, center, 4.6, angle_offset, fg);
        }
    }

    response
}

fn draw_refresh_arrow(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    angle_offset: f32,
    color: Color32,
) {
    let start_angle = -0.35 + angle_offset;
    let sweep = TAU * 0.76;
    let segments = 16;

    let mut points = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let angle = start_angle + t * sweep;
        points.push(pos2(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }

    let stroke = Stroke::new(1.4_f32, color);
    painter.add(Shape::line(points, stroke));

    // Draw small arrowhead at the end of the arc.
    let end_angle = start_angle + sweep;
    let tip = pos2(
        center.x + radius * end_angle.cos(),
        center.y + radius * end_angle.sin(),
    );
    let tangent = vec2(-end_angle.sin(), end_angle.cos());
    let radial = vec2(end_angle.cos(), end_angle.sin());

    let wing1 = tip - tangent * 2.8 + radial * 2.1;
    let wing2 = tip - tangent * 2.6 - radial * 2.1;

    painter.line_segment([tip, wing1], stroke);
    painter.line_segment([tip, wing2], stroke);
}
