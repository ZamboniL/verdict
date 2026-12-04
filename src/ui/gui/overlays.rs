// SPDX-License-Identifier: GPL-3.0-or-later
//! Floating overlays for the review window:
//! - Quick-Open fuzzy file & `@symbol` jump (`Ctrl+P`).
//! - Peek Definition & Find References popup (`d` / `Ctrl+Click` / right-click).

use super::App;
use super::theme::{Palette, mono_light, mono_medium, sans_semibold};
use crate::nav::{self, Peek, PeekGo, PeekHit, PeekTab, QuickItem};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Key, Order, Rect, RichText, Sense, Stroke,
    TextFormat, pos2, text::LayoutJob, vec2,
};

/// State for the `Ctrl+P` / `@symbol` fuzzy Quick-Open palette.
#[derive(Default)]
pub(super) struct QuickOpenState {
    pub open: bool,
    pub query: String,
    pub focus_input: bool,
    pub selected: usize,
    pub items: Vec<QuickItem>,
}

/// State for the `Ctrl+Shift+P` searchable Command Palette.
#[derive(Default)]
pub(super) struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub focus_input: bool,
    pub selected: usize,
}

/// The Peek Definition & Find References popup, when it's open.
#[derive(Default)]
pub(super) struct PeekState {
    pub popup: Option<Peek>,
    /// Give the picker's text box the keyboard on the next frame.
    pub focus_picker: bool,
}

impl App {
    /// Open the Quick-Open (`Ctrl+P`) palette, indexing the current diff's files and symbols.
    pub(super) fn open_quick_open(&mut self) {
        self.peek.popup = None;
        self.cmd_palette.open = false;
        self.quick_open.items = nav::collect_quick_items(&self.r.files);
        self.quick_open.query.clear();
        self.quick_open.selected = 0;
        self.quick_open.focus_input = true;
        self.quick_open.open = true;
    }

    /// Open the Command Palette (`Ctrl+Shift+P`).
    pub(super) fn open_command_palette(&mut self) {
        self.peek.popup = None;
        self.quick_open.open = false;
        self.cmd_palette.query.clear();
        self.cmd_palette.selected = 0;
        self.cmd_palette.focus_input = true;
        self.cmd_palette.open = true;
    }

    /// Render the Command Palette (`Ctrl+Shift+P`) floating modal when open.
    pub(super) fn command_palette_overlay(&mut self, ctx: &egui::Context, pal: &Palette) {
        if !self.cmd_palette.open {
            return;
        }
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("cmd_palette_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let resp = ui.allocate_response(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0, Color32::from_black_alpha(110));
                if resp.clicked() {
                    self.cmd_palette.open = false;
                }
            });
        if !self.cmd_palette.open {
            return;
        }

        let w = (screen.width() - 64.0).clamp(380.0, 640.0);
        let x = screen.center().x - w / 2.0;
        let y = (screen.top() + 72.0).min(screen.bottom() - 260.0).max(24.0);

        let (up, down, enter, esc) = ctx.input(|i| {
            let up = i.key_pressed(Key::ArrowUp) || (i.modifiers.ctrl && i.key_pressed(Key::P));
            let down = i.key_pressed(Key::ArrowDown) || (i.modifiers.ctrl && i.key_pressed(Key::N));
            let enter = i.key_pressed(Key::Enter);
            let esc = i.key_pressed(Key::Escape);
            (up, down, enter, esc)
        });
        if esc {
            self.cmd_palette.open = false;
            return;
        }

        let filtered = crate::ui::keys::filter_palette(&self.cmd_palette.query, true);
        let count = filtered.len();
        let mut run_cmd: Option<crate::ui::keys::Command> = None;
        let mut close = false;

        if count == 0 {
            self.cmd_palette.selected = 0;
        } else {
            if self.cmd_palette.selected >= count {
                self.cmd_palette.selected = count - 1;
            }
            if up {
                self.cmd_palette.selected = if self.cmd_palette.selected == 0 {
                    count - 1
                } else {
                    self.cmd_palette.selected - 1
                };
            }
            if down {
                self.cmd_palette.selected = (self.cmd_palette.selected + 1) % count;
            }
            if enter {
                run_cmd = Some(filtered[self.cmd_palette.selected].0.command);
                close = true;
            }
        }

        egui::Area::new(egui::Id::unique("cmd_palette_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(w - 24.0);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        let input_id = egui::Id::unique("cmd_palette_input");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.cmd_palette.query)
                                .id(input_id)
                                .hint_text("Type a command…")
                                .desired_width(f32::INFINITY)
                                .font(FontId::monospace(13.0)),
                        );
                        if self.cmd_palette.focus_input {
                            resp.request_focus();
                            self.cmd_palette.focus_input = false;
                        }
                        if resp.changed() {
                            self.cmd_palette.selected = 0;
                        }

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Commands ({count})"))
                                    .font(mono_light(11.0))
                                    .color(pal.muted),
                            );
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("↑↓ move · Enter run · Esc close")
                                        .font(mono_light(10.5))
                                        .color(pal.faint),
                                );
                            });
                        });

                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            ui.cursor().top(),
                            Stroke::new(1.0, pal.border),
                        );
                        ui.add_space(2.0);

                        let max_list_h = (screen.height() * 0.5).clamp(180.0, 420.0);
                        let list_h = if filtered.is_empty() {
                            40.0
                        } else {
                            (filtered.len() as f32 * 28.0).min(max_list_h)
                        };
                        egui::ScrollArea::vertical()
                            .id_salt("cmd_palette_list")
                            .min_scrolled_height(list_h)
                            .max_height(list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                if filtered.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("No matching commands.")
                                            .font(mono_light(12.0))
                                            .color(pal.muted),
                                    );
                                    ui.add_space(8.0);
                                    return;
                                }
                                for (idx, (entry, positions)) in filtered.iter().enumerate() {
                                    let is_sel = idx == self.cmd_palette.selected;
                                    let row_w = ui.available_width();
                                    let (rect, row_resp) =
                                        ui.allocate_exact_size(vec2(row_w, 26.0), Sense::click());
                                    let row_resp =
                                        row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if is_sel {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            pal.hover,
                                        );
                                        if up || down {
                                            row_resp.scroll_to_me(None);
                                        }
                                    } else if row_resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            if pal.is_light {
                                                pal.sidebar
                                            } else {
                                                pal.subtle
                                            },
                                        );
                                    }

                                    let mut rui = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
                                            .layout(egui::Layout::left_to_right(Align::Center)),
                                    );
                                    rui.style_mut().interaction.selectable_labels = false;
                                    rui.label(
                                        RichText::new(format!("{:<9}", entry.category))
                                            .font(mono_medium(10.5))
                                            .color(pal.faint),
                                    );
                                    let job = highlighted_job(
                                        entry.title,
                                        positions,
                                        FontId::proportional(12.5),
                                        sans_semibold(12.5),
                                        pal.text,
                                        pal.blue,
                                    );
                                    rui.label(job);
                                    if !entry.shortcut.is_empty() {
                                        rui.with_layout(
                                            egui::Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(entry.shortcut)
                                                        .font(mono_light(11.0))
                                                        .color(pal.muted),
                                                );
                                            },
                                        );
                                    }
                                    if row_resp.clicked() {
                                        run_cmd = Some(entry.command);
                                        close = true;
                                    }
                                }
                            });
                    });
            });

        if close {
            self.cmd_palette.open = false;
        }
        if let Some(cmd) = run_cmd {
            self.run(cmd, ctx);
        }
    }

    /// Render the Quick-Open (`Ctrl+P`) floating modal when open.
    pub(super) fn quick_open_overlay(&mut self, ctx: &egui::Context, pal: &Palette) {
        if !self.quick_open.open {
            return;
        }
        let screen = ctx.content_rect();
        // Dim scrim; clicking outside closes the palette.
        egui::Area::new(egui::Id::unique("quick_open_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let resp = ui.allocate_response(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0, Color32::from_black_alpha(110));
                if resp.clicked() {
                    self.quick_open.open = false;
                }
            });
        if !self.quick_open.open {
            return;
        }

        let w = (screen.width() - 64.0).clamp(360.0, 620.0);
        let x = screen.center().x - w / 2.0;
        let y = (screen.top() + 72.0).min(screen.bottom() - 260.0).max(24.0);

        let mut jump_to: Option<QuickItem> = None;
        let mut close = false;

        // Keyboard navigation while open.
        let (up, down, enter, esc) = ctx.input(|i| {
            let up = i.key_pressed(Key::ArrowUp) || (i.modifiers.ctrl && i.key_pressed(Key::P));
            let down = i.key_pressed(Key::ArrowDown) || (i.modifiers.ctrl && i.key_pressed(Key::N));
            let enter = i.key_pressed(Key::Enter);
            let esc = i.key_pressed(Key::Escape);
            (up, down, enter, esc)
        });
        if esc {
            self.quick_open.open = false;
            return;
        }

        let filtered = nav::filter_quick_items(&self.quick_open.items, &self.quick_open.query);
        let count = filtered.len();
        if count == 0 {
            self.quick_open.selected = 0;
        } else {
            if self.quick_open.selected >= count {
                self.quick_open.selected = count - 1;
            }
            if up {
                self.quick_open.selected = if self.quick_open.selected == 0 {
                    count - 1
                } else {
                    self.quick_open.selected - 1
                };
            }
            if down {
                self.quick_open.selected = (self.quick_open.selected + 1) % count;
            }
            if enter {
                jump_to = Some(filtered[self.quick_open.selected].0.clone());
                close = true;
            }
        }

        egui::Area::new(egui::Id::unique("quick_open_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(w - 24.0);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        // Input row
                        let input_id = egui::Id::unique("quick_open_input");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.quick_open.query)
                                .id(input_id)
                                .hint_text("Jump to changed file, or type @symbol…")
                                .desired_width(f32::INFINITY)
                                .font(FontId::monospace(13.0)),
                        );
                        if self.quick_open.focus_input {
                            resp.request_focus();
                            self.quick_open.focus_input = false;
                        }
                        if resp.changed() {
                            if let Some(rest) = self.quick_open.query.strip_prefix('>') {
                                let q = rest.to_owned();
                                self.quick_open.open = false;
                                self.cmd_palette.open = true;
                                self.cmd_palette.query = q;
                                self.cmd_palette.selected = 0;
                                self.cmd_palette.focus_input = true;
                                return;
                            }
                            self.quick_open.selected = 0;
                        }

                        // Mode hint strip
                        ui.horizontal(|ui| {
                            let is_sym = self.quick_open.query.trim_start().starts_with('@');
                            let mode = if is_sym {
                                format!("Symbols in diff ({count})")
                            } else {
                                format!("Changed files ({count})  ·  type @ for symbols")
                            };
                            ui.label(RichText::new(mode).font(mono_light(11.0)).color(pal.muted));
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("↑↓ move · Enter jump · Esc close")
                                        .font(mono_light(10.5))
                                        .color(pal.faint),
                                );
                            });
                        });

                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            ui.cursor().top(),
                            Stroke::new(1.0, pal.border),
                        );
                        ui.add_space(2.0);

                        // Results list: size explicitly from the current row count so egui's
                        // cached Area rect doesn't stay stuck at a previous narrowed search height.
                        let max_list_h = (screen.height() * 0.5).clamp(180.0, 420.0);
                        let list_h = if filtered.is_empty() {
                            40.0
                        } else {
                            (filtered.len() as f32 * 28.0).min(max_list_h)
                        };
                        egui::ScrollArea::vertical()
                            .id_salt("quick_open_list")
                            .min_scrolled_height(list_h)
                            .max_height(list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                if filtered.is_empty() {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("No matching files or symbols in this diff.")
                                            .font(mono_light(12.0))
                                            .color(pal.muted),
                                    );
                                    ui.add_space(8.0);
                                    return;
                                }
                                for (idx, (item, positions)) in filtered.iter().enumerate() {
                                    let is_sel = idx == self.quick_open.selected;
                                    let row_w = ui.available_width();
                                    let (rect, row_resp) =
                                        ui.allocate_exact_size(vec2(row_w, 26.0), Sense::click());
                                    let row_resp =
                                        row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if is_sel {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            pal.hover,
                                        );
                                        if up || down {
                                            row_resp.scroll_to_me(None);
                                        }
                                    } else if row_resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            if pal.is_light {
                                                pal.sidebar
                                            } else {
                                                pal.subtle
                                            },
                                        );
                                    }

                                    let mut rui = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
                                            .layout(egui::Layout::left_to_right(Align::Center)),
                                    );
                                    rui.style_mut().interaction.selectable_labels = false;
                                    match item {
                                        QuickItem::File {
                                            path,
                                            added,
                                            removed,
                                            ..
                                        } => {
                                            let job = highlighted_job(
                                                path,
                                                positions,
                                                mono_light(12.5),
                                                mono_medium(12.5),
                                                pal.text,
                                                pal.blue,
                                            );
                                            rui.label(job);
                                            rui.with_layout(
                                                egui::Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if *removed > 0 {
                                                        ui.label(
                                                            RichText::new(format!("-{removed}"))
                                                                .font(mono_light(11.0))
                                                                .color(pal.red),
                                                        );
                                                    }
                                                    if *added > 0 {
                                                        ui.label(
                                                            RichText::new(format!("+{added}"))
                                                                .font(mono_light(11.0))
                                                                .color(pal.green),
                                                        );
                                                    }
                                                },
                                            );
                                        }
                                        QuickItem::Symbol {
                                            name,
                                            kind,
                                            path,
                                            line_no,
                                            ..
                                        } => {
                                            rui.label(
                                                RichText::new(format!("{kind:<6}"))
                                                    .font(mono_medium(11.0))
                                                    .color(pal.blue),
                                            );
                                            let job = highlighted_job(
                                                name,
                                                positions,
                                                mono_medium(12.5),
                                                mono_medium(12.5),
                                                pal.text,
                                                pal.blue,
                                            );
                                            rui.label(job);
                                            rui.with_layout(
                                                egui::Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let loc = match line_no {
                                                        Some(n) => format!("{path}:{n}"),
                                                        None => path.clone(),
                                                    };
                                                    ui.label(
                                                        RichText::new(loc)
                                                            .font(mono_light(11.0))
                                                            .color(pal.faint),
                                                    );
                                                },
                                            );
                                        }
                                    }
                                    if row_resp.clicked() {
                                        jump_to = Some((*item).clone());
                                        close = true;
                                    }
                                }
                            });
                    });
            });

        if let Some(item) = jump_to {
            item.go(&mut self.r);
            self.follow_jump();
            ctx.request_repaint();
        }
        if close {
            self.quick_open.open = false;
        }
    }

    /// Open the Peek Definition & Find References popup for `symbol`.
    pub(super) fn open_peek(&mut self, symbol: &str, tab: PeekTab) {
        self.quick_open.open = false;
        self.cmd_palette.open = false;
        self.peek.popup = Some(Peek::search(&self.repo, &self.r, symbol.to_owned(), tab));
    }

    /// Take the background search's result once it arrives; until then keep repainting.
    fn poll_peek(&mut self, ctx: &egui::Context) {
        let Some(peek) = self.peek.popup.as_mut() else {
            return;
        };
        match peek.poll(&self.r.files) {
            Ok(_) if matches!(peek, Peek::Searching { .. }) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            Ok(_) => {}
            Err(e) => {
                self.peek.popup = None;
                self.notice = Some(format!("Peek: {e}."));
            }
        }
    }

    /// Trigger Peek from keyboard (`d`): uses the highlighted identifier if one is active,
    /// otherwise opens a quick symbol picker pre-populated from the current line/hunk.
    pub(super) fn trigger_peek_key(&mut self) {
        match Peek::start(&self.repo, &self.r) {
            Ok(peek) => {
                self.quick_open.open = false;
                self.peek = PeekState {
                    focus_picker: matches!(peek, Peek::Pick(_)),
                    popup: Some(peek),
                };
            }
            Err(e) => self.notice = Some(format!("Peek: {e}.")),
        }
    }

    /// Render the Peek Definition & Find References floating modal when open.
    pub(super) fn peek_overlay(&mut self, ctx: &egui::Context, pal: &Palette) {
        if self.peek.popup.is_none() {
            return;
        }
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("peek_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let resp = ui.allocate_response(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0, Color32::from_black_alpha(110));
                if resp.clicked() {
                    self.peek.popup = None;
                }
            });
        if matches!(self.peek.popup, Some(Peek::Pick(_))) {
            self.peek_picker_modal(ctx, screen, pal);
            return;
        }
        self.poll_peek(ctx);
        let Some(peek) = self.peek.popup.as_mut() else {
            return;
        };
        let searching = matches!(peek, Peek::Searching { .. });

        let (up, down, tab_key, enter, esc, open_ed) = ctx.input(|i| {
            let up = i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::K);
            let down = i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::J);
            let tab_key = i.key_pressed(Key::Tab);
            let enter = i.key_pressed(Key::Enter);
            let esc = i.key_pressed(Key::Escape) || i.key_pressed(Key::Q);
            let open_ed = i.key_pressed(Key::E);
            (up, down, tab_key, enter, esc, open_ed)
        });
        if esc {
            self.peek.popup = None;
            return;
        }
        if tab_key {
            peek.switch_tab();
        }
        if up {
            peek.move_by(-1);
        }
        if down {
            peek.move_by(1);
        }

        // `Enter` on the selected hit; `Some(true)` asks for the editor, as `e` does.
        let mut enter_req: Option<bool> = if open_ed {
            Some(true)
        } else {
            enter.then_some(false)
        };
        let mut switch_tab: Option<PeekTab> = None;
        let mut select_idx: Option<usize> = None;
        let mut close = false;
        let hits: &[PeekHit] = peek.hits();

        let w = (screen.width() - 72.0).clamp(520.0, 900.0);
        let h = (screen.height() - 120.0).clamp(320.0, 560.0);
        let x = screen.center().x - w / 2.0;
        let y = screen.center().y - h / 2.0;

        let symbol = peek.symbol().unwrap_or_default().to_owned();
        let (defs_len, refs_len, truncated) = peek
            .result()
            .map_or((0, 0, false), |r| (r.defs.len(), r.refs.len(), r.truncated));
        let active_tab = peek.tab();
        let sel_idx = peek.selected();
        let hits_owned: Vec<PeekHit> = hits.to_vec();

        egui::Area::new(egui::Id::unique("peek_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(w - 28.0);
                        ui.set_height(h - 28.0);
                        ui.spacing_mut().item_spacing.y = 10.0;

                        // Header bar: symbol name + tabs + close
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.label(
                                RichText::new(&symbol)
                                    .font(mono_medium(14.0))
                                    .color(pal.text),
                            );
                            for (t, label) in [
                                (PeekTab::Definitions, format!("Definitions ({defs_len})")),
                                (PeekTab::References, format!("References ({refs_len})")),
                            ] {
                                let active = active_tab == t;
                                let col = if active { pal.blue } else { pal.muted };
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(label).font(sans_semibold(12.0)).color(col),
                                    )
                                    .sense(Sense::click()),
                                );
                                if active {
                                    ui.painter().hline(
                                        resp.rect.x_range(),
                                        resp.rect.bottom() + 2.0,
                                        Stroke::new(2.0, pal.blue),
                                    );
                                }
                                if resp.clicked() {
                                    switch_tab = Some(t);
                                }
                            }
                            if truncated {
                                ui.label(
                                    RichText::new("(capped)")
                                        .font(mono_light(10.5))
                                        .color(pal.faint),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new("Esc close")
                                                .font(mono_light(11.0))
                                                .color(pal.faint),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .clicked()
                                {
                                    close = true;
                                }
                                ui.label(
                                    RichText::new("Tab switch · e editor · Enter open")
                                        .font(mono_light(10.5))
                                        .color(pal.faint),
                                );
                            });
                        });

                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            ui.cursor().top(),
                            Stroke::new(1.0, pal.border),
                        );

                        if hits_owned.is_empty() {
                            ui.add_space(16.0);
                            let msg = match active_tab {
                                _ if searching => format!("Searching for `{symbol}`…"),
                                PeekTab::Definitions => {
                                    format!(
                                        "No definitions found for `{symbol}` in this repository."
                                    )
                                }
                                PeekTab::References => {
                                    format!(
                                        "No references found for `{symbol}` in this repository."
                                    )
                                }
                            };
                            ui.label(RichText::new(msg).font(mono_light(12.5)).color(pal.muted));
                            return;
                        }

                        // Split body: left list of locations, right code snippet preview.
                        let body_h = ui.available_height().max(160.0);
                        let list_w = ((w - 28.0) * 0.42).clamp(200.0, 340.0);
                        let preview_w = (w - 28.0 - list_w - 14.0).max(200.0);

                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;

                            // Left: locations list
                            ui.allocate_ui_with_layout(
                                vec2(list_w, body_h),
                                egui::Layout::top_down(Align::Min),
                                |ui| {
                                    egui::ScrollArea::vertical()
                                        .id_salt("peek_hits_list")
                                        .max_height(body_h)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            for (idx, hit) in hits_owned.iter().enumerate() {
                                                let is_sel = idx == sel_idx;
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    vec2(ui.available_width(), 38.0),
                                                    Sense::click(),
                                                );
                                                let resp = resp
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                                if is_sel {
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        CornerRadius::same(4),
                                                        pal.hover,
                                                    );
                                                    if up || down {
                                                        resp.scroll_to_me(None);
                                                    }
                                                } else if resp.hovered() {
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        CornerRadius::same(4),
                                                        if pal.is_light {
                                                            pal.sidebar
                                                        } else {
                                                            pal.subtle
                                                        },
                                                    );
                                                }
                                                let mut rui = ui.new_child(
                                                    egui::UiBuilder::new()
                                                        .max_rect(rect.shrink2(vec2(6.0, 3.0)))
                                                        .layout(egui::Layout::top_down(Align::Min)),
                                                );
                                                rui.style_mut().interaction.selectable_labels =
                                                    false;
                                                rui.spacing_mut().item_spacing.y = 1.0;
                                                rui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}:{}",
                                                            hit.path, hit.line
                                                        ))
                                                        .font(mono_medium(11.0))
                                                        .color(if is_sel {
                                                            pal.text
                                                        } else {
                                                            pal.muted
                                                        }),
                                                    );
                                                    if hit.diff_loc.is_some() {
                                                        ui.label(
                                                            RichText::new("in diff")
                                                                .font(mono_light(10.0))
                                                                .color(pal.blue),
                                                        );
                                                    }
                                                });
                                                rui.add(
                                                    egui::Label::new(
                                                        RichText::new(hit.text.trim())
                                                            .font(mono_light(11.0))
                                                            .color(pal.faint),
                                                    )
                                                    .truncate(),
                                                );
                                                if resp.clicked() {
                                                    select_idx = Some(idx);
                                                }
                                                if resp.double_clicked() {
                                                    select_idx = Some(idx);
                                                    enter_req = Some(false);
                                                }
                                            }
                                        });
                                },
                            );

                            // Right: code snippet preview
                            ui.allocate_ui_with_layout(
                                vec2(preview_w, body_h),
                                egui::Layout::top_down(Align::Min),
                                |ui| {
                                    if let Some(hit) = hits_owned.get(sel_idx) {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("{}:{}", hit.path, hit.line))
                                                    .font(mono_medium(12.0))
                                                    .color(pal.text),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Label::new(
                                                                RichText::new("Open in editor (e)")
                                                                    .font(mono_medium(11.0))
                                                                    .color(pal.blue),
                                                            )
                                                            .sense(Sense::click()),
                                                        )
                                                        .clicked()
                                                    {
                                                        enter_req = Some(true);
                                                    }
                                                    if hit.diff_loc.is_some()
                                                        && ui
                                                            .add(
                                                                egui::Label::new(
                                                                    RichText::new(
                                                                        "Jump to diff (Enter)",
                                                                    )
                                                                    .font(mono_medium(11.0))
                                                                    .color(pal.green),
                                                                )
                                                                .sense(Sense::click()),
                                                            )
                                                            .clicked()
                                                    {
                                                        enter_req = Some(false);
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(6.0);
                                        egui::Frame::new()
                                            .fill(pal.canvas)
                                            .stroke(Stroke::new(1.0, pal.border))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(egui::Margin::same(8))
                                            .show(ui, |ui| {
                                                egui::ScrollArea::both()
                                                    .id_salt("peek_snippet")
                                                    .max_height((body_h - 44.0).max(120.0))
                                                    .auto_shrink([false, false])
                                                    .show(ui, |ui| {
                                                        ui.spacing_mut().item_spacing.y = 2.0;
                                                        for (lno, ltext) in &hit.snippet {
                                                            let is_target = *lno == hit.line;
                                                            let bg = if is_target {
                                                                pal.hover
                                                            } else {
                                                                Color32::TRANSPARENT
                                                            };
                                                            let (rect, _) = ui.allocate_exact_size(
                                                                vec2(
                                                                    ui.available_width().max(400.0),
                                                                    18.0,
                                                                ),
                                                                Sense::hover(),
                                                            );
                                                            if bg != Color32::TRANSPARENT {
                                                                ui.painter()
                                                                    .rect_filled(rect, 2, bg);
                                                            }
                                                            let mut line_ui = ui.new_child(
                                                                egui::UiBuilder::new()
                                                                    .max_rect(rect)
                                                                    .layout(
                                                                        egui::Layout::left_to_right(
                                                                            Align::Center,
                                                                        ),
                                                                    ),
                                                            );
                                                            line_ui.label(
                                                                RichText::new(format!(
                                                                    "{lno:>5}  "
                                                                ))
                                                                .font(mono_light(11.5))
                                                                .color(if is_target {
                                                                    pal.blue
                                                                } else {
                                                                    pal.faint
                                                                }),
                                                            );
                                                            line_ui.label(
                                                                RichText::new(ltext)
                                                                    .font(if is_target {
                                                                        mono_medium(12.0)
                                                                    } else {
                                                                        mono_light(12.0)
                                                                    })
                                                                    .color(pal.text),
                                                            );
                                                        }
                                                    });
                                            });
                                    }
                                },
                            );
                        });
                    });
            });

        let mut go = None;
        if let Some(peek) = self.peek.popup.as_mut() {
            if let Some(t) = switch_tab {
                peek.set_tab(t);
            }
            if let Some(idx) = select_idx {
                peek.select(idx);
            }
            if let Some(editor) = enter_req {
                go = peek.enter(&mut self.r, editor);
            }
        }
        match go {
            Some(PeekGo::Jump { .. }) => {
                self.follow_jump();
                close = true;
                ctx.request_repaint();
            }
            Some(PeekGo::Editor { path, line }) => self.open_file_in_editor(&path, line),
            None => {}
        }
        if close {
            self.peek.popup = None;
        }
    }

    /// Small symbol picker shown when `d` is pressed without a highlighted identifier.
    fn peek_picker_modal(&mut self, ctx: &egui::Context, screen: Rect, pal: &Palette) {
        let (up, down, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        if esc {
            self.peek.popup = None;
            return;
        }
        let Some(Peek::Pick(picker)) = self.peek.popup.as_mut() else {
            return;
        };
        if up {
            picker.move_by(-1);
        }
        if down {
            picker.move_by(1);
        }
        let mut picked: Option<String> = if enter { picker.picked() } else { None };
        let filtered: Vec<(String, Vec<usize>)> = picker
            .matches()
            .into_iter()
            .map(|(c, p)| (c.to_owned(), p))
            .collect();
        let picker_sel = picker.selected;
        let focus_picker = std::mem::take(&mut self.peek.focus_picker);

        let w = 420.0f32.min(screen.width() - 48.0);
        let x = screen.center().x - w / 2.0;
        let y = (screen.top() + 90.0).min(screen.bottom() - 240.0).max(24.0);

        egui::Area::new(egui::Id::unique("peek_picker_modal"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(w - 24.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut picker.query)
                                .id(egui::Id::unique("peek_picker_input"))
                                .hint_text("Peek definition / references for symbol…")
                                .desired_width(f32::INFINITY)
                                .font(FontId::monospace(13.0)),
                        );
                        if focus_picker {
                            resp.request_focus();
                        }
                        if resp.changed() {
                            picker.edited();
                        }
                        let picker_h = if filtered.is_empty() {
                            32.0
                        } else {
                            (filtered.len() as f32 * 26.0).min(260.0)
                        };
                        egui::ScrollArea::vertical()
                            .id_salt("peek_picker_list")
                            .min_scrolled_height(picker_h)
                            .max_height(picker_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for (idx, (sym, pos)) in filtered.iter().enumerate() {
                                    let is_sel = idx == picker_sel;
                                    let (rect, r) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 24.0),
                                        Sense::click(),
                                    );
                                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if is_sel {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            pal.hover,
                                        );
                                        if up || down {
                                            r.scroll_to_me(None);
                                        }
                                    } else if r.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            if pal.is_light {
                                                pal.sidebar
                                            } else {
                                                pal.subtle
                                            },
                                        );
                                    }
                                    let mut rui = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
                                            .layout(egui::Layout::left_to_right(Align::Center)),
                                    );
                                    rui.style_mut().interaction.selectable_labels = false;
                                    rui.label(highlighted_job(
                                        sym,
                                        pos,
                                        mono_light(12.5),
                                        mono_medium(12.5),
                                        pal.text,
                                        pal.blue,
                                    ));
                                    if r.clicked() {
                                        picked = Some(sym.clone());
                                    }
                                }
                            });
                    });
            });

        if let Some(sym) = picked {
            self.open_peek(&sym, PeekTab::Definitions);
        }
    }
}

/// Build a `LayoutJob` highlighting matched character indices `positions` in `accent`.
fn highlighted_job(
    text: &str,
    positions: &[usize],
    normal_font: FontId,
    bold_font: FontId,
    normal_color: Color32,
    accent: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut pi = 0;
    let mut buf = String::new();
    let mut cur_hi = false;
    for (ci, ch) in text.chars().enumerate() {
        let hi = positions.get(pi) == Some(&ci);
        if hi {
            pi += 1;
        }
        if !buf.is_empty() && hi != cur_hi {
            job.append(
                &buf,
                0.0,
                TextFormat {
                    font_id: if cur_hi {
                        bold_font.clone()
                    } else {
                        normal_font.clone()
                    },
                    color: if cur_hi { accent } else { normal_color },
                    ..Default::default()
                },
            );
            buf.clear();
        }
        cur_hi = hi;
        buf.push(ch);
    }
    if !buf.is_empty() {
        job.append(
            &buf,
            0.0,
            TextFormat {
                font_id: if cur_hi { bold_font } else { normal_font },
                color: if cur_hi { accent } else { normal_color },
                ..Default::default()
            },
        );
    }
    job
}
