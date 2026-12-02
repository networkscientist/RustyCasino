use eframe::egui;
use rand::Rng;
use std::collections::HashMap;

const SYMBOLS: [&str; 6] = ["🍒", "🍋", "🍊", "🍇", "🔔", "💎"];
/// Embedded Keep-a-Changelog changelog (rendered by the version popup).
const CHANGELOG_MD: &str = include_str!("../CHANGELOG.md");
/// Payout multipliers for a 3-of-a-kind, indexed by symbol.
/// Rare symbols (high index) pay more, but appear rarely (see REEL_WEIGHTS).
const PAYOUTS: [u8; 6] = [8, 12, 15, 22, 35, 60];
/// Fraction of the bet paid back for exactly two matching reels.
/// Deliberately below 1.0: a "win" that slowly drains the balance.
const TWO_MATCH_PAYOUT: f32 = 0.6;
/// Reel weights (out of 100): common cheap symbols, rare expensive ones.
const REEL_WEIGHTS: [u8; 6] = [30, 25, 20, 15, 8, 2];
const START_BALANCE: i32 = 100;
const MIN_BET: u8 = 1;
const MAX_BET: u8 = 100;
const SPIN_DURATION: f32 = 1.5;
/// Total of REEL_WEIGHTS; the weights are percentages of 100.
const REEL_TOTAL_WEIGHT: u32 = 100;

/// Intro tour: 0 = welcome … 5 = play button.
const INTRO_LAST_STEP: usize = 5;

// ---------------------------------------------------------------------------
// Localization
// ---------------------------------------------------------------------------

/// Supported languages. The files are embedded at compile time via
/// include_str!, so the wasm build ships them baked in — no runtime file
/// loading is needed, which keeps desktop and web behavior identical.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Lang {
    English,
    German,
}

impl Lang {
    fn all() -> [Lang; 2] {
        [Lang::English, Lang::German]
    }

    /// Label shown in the language dropdown.
    fn label(self, dicts: &HashMap<Lang, Dict>) -> String {
        t(
            dicts,
            self,
            if self == Lang::English {
                "lang_english"
            } else {
                "lang_german"
            },
        )
    }
}

/// One flat string table per language: "key = value" lines.
/// "{}" is a placeholder that `get_fmt` fills in order.
type Dict = HashMap<String, String>;

/// Parse a simple "key = value" locale file into a dictionary.
fn parse_locale(text: &str) -> Dict {
    let mut dict = Dict::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue; // comments and blank lines
        }
        if let Some((key, value)) = line.split_once('=') {
            dict.insert(key.trim().to_owned(), value.trim().to_owned());
        }
    }
    dict
}

/// Load all embedded locales at startup. English doubles as the fallback
/// for missing keys.
fn load_dicts() -> HashMap<Lang, Dict> {
    let mut map = HashMap::new();
    map.insert(
        Lang::English,
        parse_locale(include_str!("../assets/locales/en.txt")),
    );
    map.insert(
        Lang::German,
        parse_locale(include_str!("../assets/locales/de.txt")),
    );
    map
}

/// Look up a translated string, falling back to English, then to the key
/// itself (so a missing translation is visible, not a crash).
fn t(dicts: &HashMap<Lang, Dict>, lang: Lang, key: &str) -> String {
    dicts
        .get(&lang)
        .and_then(|d| d.get(key))
        .or_else(|| dicts.get(&Lang::English).and_then(|d| d.get(key)))
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}

/// Like `t`, but substitutes "{}" placeholders in order.
fn t_fmt(dicts: &HashMap<Lang, Dict>, lang: Lang, key: &str, args: &[&str]) -> String {
    let mut out = t(dicts, lang, key);
    for arg in args {
        if let Some(pos) = out.find("{}") {
            out.replace_range(pos..pos + 2, arg);
        }
    }
    out
}

fn intro_title_key(step: usize) -> &'static str {
    match step {
        0 => "intro_welcome_title",
        1 => "intro_balance_title",
        2 => "intro_reels_title",
        3 => "intro_static_title",
        4 => "intro_bet_title",
        _ => "intro_play_title",
    }
}

fn intro_body_key(step: usize) -> &'static str {
    match step {
        0 => "intro_welcome_body",
        1 => "intro_balance_body",
        2 => "intro_reels_body",
        3 => "intro_static_body",
        4 => "intro_bet_body",
        _ => "intro_play_body",
    }
}

fn intro_target(step: usize) -> Option<&'static str> {
    match step {
        1 => Some("balance"),
        2 | 3 => Some("reels"),
        4 => Some("slider"),
        5 => Some("play"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Minimal Markdown rendering for the changelog panel
// ---------------------------------------------------------------------------

/// Flatten a chunk of Keep-a-Changelog markdown into plain text lines:
/// headings lose their `#` marks, bullet points get "• ", emphasis and
/// inline links are reduced to their visible text.
fn flatten_markdown(md: &str) -> Vec<String> {
    md.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| {
            // Section headings ("### Added" etc.)
            let line = line.trim_start_matches('#').trim();
            // Bullet points ("- foo" / "* foo")
            if let Some(item) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
                format!("• {}", render_inline(item))
            } else {
                render_inline(line)
            }
        })
        .collect()
}

/// Strip simple inline markdown: `code`, **bold**, *italic* and
/// [text](url) links become their plain visible text.
fn render_inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '`' | '*' | '_' => {} // emphasis / code markers: drop
            '[' => {
                // Link: keep text until ']', skip "(url)"
                let mut text = String::new();
                for lc in chars.by_ref() {
                    if lc == ']' {
                        break;
                    }
                    text.push(lc);
                }
                // consume the "(...)" part if present
                if chars.peek() == Some(&'(') {
                    for pc in chars.by_ref() {
                        if pc == ')' {
                            break;
                        }
                    }
                }
                out.push_str(&text);
            }
            _ => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum SpinState {
    Idle,
    Spinning(f32), // seconds remaining
}

struct SlotMachine {
    balance: i32,
    bet: u8,
    reel1: usize,
    reel2: usize,
    reel3: usize,
    /// Locked ("static") reels: they are not shuffled while spinning.
    static_reels: [bool; 3],
    spin_state: SpinState,
    message: String,
    /// Guided intro state.
    intro_active: bool,
    intro_step: usize,
    /// Screen rects of key UI elements, captured each frame for the intro tour.
    element_rects: HashMap<&'static str, egui::Rect>,
    /// All language dictionaries (embedded at compile time).
    dicts: HashMap<Lang, Dict>,
    /// Currently selected UI language.
    lang: Lang,
    /// Changelog panel visibility (opened by clicking the version number).
    changelog_open: bool,
    /// Whether the dark theme is active (default: dark).
    dark_mode: bool,
    /// Last theme pushed to the browser (wasm only), to avoid repeated calls.
    applied_theme: Option<String>,
}

impl Default for SlotMachine {
    fn default() -> Self {
        let dicts = load_dicts();
        Self {
            balance: START_BALANCE,
            bet: 10,
            reel1: 0,
            reel2: 1,
            reel3: 2,
            static_reels: [false; 3],
            spin_state: SpinState::Idle,
            message: t(&dicts, Lang::English, "default_message"),
            intro_active: true,
            intro_step: 0,
            element_rects: HashMap::new(),
            dicts,
            lang: Lang::English,
            changelog_open: false,
            dark_mode: true,
            applied_theme: None,
        }
    }
}

/// Draw a symbol index with the weighted distribution of REEL_WEIGHTS.
fn weighted_reel(rng: &mut impl Rng) -> usize {
    let roll: u32 = rng.gen_range(0..REEL_TOTAL_WEIGHT);
    let mut acc = 0u32;
    for (idx, &w) in REEL_WEIGHTS.iter().enumerate() {
        acc += w as u32;
        if roll < acc {
            return idx;
        }
    }
    SYMBOLS.len() - 1 // unreachable; REEL_WEIGHTS sums to REEL_TOTAL_WEIGHT
}

impl SlotMachine {
    /// Payout multiplier: each locked ("static") reel lowers the wins.
    /// 0 locks → 1.0, 1 → 0.6, 2 → 0.3, 3 → 0.15.
    fn payout_factor(&self) -> f32 {
        let locks = self.static_reels.iter().filter(|&&s| s).count();
        match locks {
            0 => 1.0,
            1 => 0.6,
            2 => 0.3,
            _ => 0.15,
        }
    }

    fn toggle_static(&mut self, reel: usize) {
        if self.spin_state == SpinState::Idle {
            self.static_reels[reel] = !self.static_reels[reel];
            self.message = t(&self.dicts, self.lang, "static_reset_info");
        }
    }

    fn start_spin(&mut self) {
        let bet = self.bet.min(self.balance.max(0) as u8);
        if self.balance >= bet as i32 && self.spin_state == SpinState::Idle {
            self.bet = bet;
            self.balance -= bet as i32;
            self.spin_state = SpinState::Spinning(SPIN_DURATION);
            self.message = t(&self.dicts, self.lang, "spinning");
        }
    }

    /// Advance the spin animation. Unlocked reels shuffle randomly each frame;
    /// when the timer runs out, the final values are evaluated.
    fn tick(&mut self, dt: f32) {
        if let SpinState::Spinning(remaining) = self.spin_state {
            let remaining = (remaining - dt).max(0.0);
            self.spin_state = SpinState::Spinning(remaining);

            // Shuffle only the reels that are not marked static.
            let mut rng = rand::thread_rng();
            if !self.static_reels[0] {
                self.reel1 = weighted_reel(&mut rng);
            }
            if !self.static_reels[1] {
                self.reel2 = weighted_reel(&mut rng);
            }
            if !self.static_reels[2] {
                self.reel3 = weighted_reel(&mut rng);
            }

            if remaining == 0.0 {
                self.spin_state = SpinState::Idle;
                self.evaluate();
            }
        }
    }

    fn evaluate(&mut self) {
        let (a, b, c) = (self.reel1, self.reel2, self.reel3);
        let factor = self.payout_factor();

        // Static state is cleared once all three slots show the same symbol.
        if a == b && b == c {
            self.static_reels = [false; 3];
            let win = (self.bet as f32 * PAYOUTS[a] as f32 * factor).floor() as i32;
            self.balance += win;
            self.message = t_fmt(
                &self.dicts,
                self.lang,
                "jackpot",
                &[
                    SYMBOLS[a],
                    SYMBOLS[a],
                    SYMBOLS[a],
                    &win.to_string(),
                ],
            );
        } else if a == b || b == c || a == c {
            // "Losses disguised as a win": the pair pays back less than the
            // bet, keeping the balance trending towards zero overall.
            let win = (self.bet as f32 * TWO_MATCH_PAYOUT * factor).floor() as i32;
            self.balance += win;
            self.message = t_fmt(&self.dicts, self.lang, "two_match", &[&win.to_string()]);
        } else {
            self.message = t(&self.dicts, self.lang, "no_luck");
        }
    }

    /// The guided intro: dims the game, highlights the element of the current
    /// step and shows a tooltip with Back / Next / Skip controls.
    fn draw_intro(&mut self, ctx: &egui::Context) {
        let step = self.intro_step;
        let dicts = &self.dicts;
        let lang = self.lang;
        let screen = ctx.screen_rect();
        let highlight = intro_target(step)
            .and_then(|key| self.element_rects.get(key))
            .copied()
            .map(|r| r.expand(8.0));

        // Block all clicks on the game underneath and dim the background
        // (with a cut-out window around the highlighted element).
        egui::Area::new(egui::Id::new("intro_blocker"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::LEFT_TOP, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.allocate_response(screen.size(), egui::Sense::click());
                let painter = ui.painter();
                let dim = egui::Color32::from_black_alpha(150);
                match highlight {
                    Some(hl) => {
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                screen.left_top(),
                                egui::pos2(screen.right(), hl.top()),
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(screen.left(), hl.bottom()),
                                screen.right_bottom(),
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(screen.left(), hl.top()),
                                egui::pos2(hl.left(), hl.bottom()),
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(hl.right(), hl.top()),
                                egui::pos2(screen.right(), hl.bottom()),
                            ),
                            0.0,
                            dim,
                        );
                        painter.rect_stroke(hl, 10.0, egui::Stroke::new(2.5, egui::Color32::GOLD));
                    }
                    None => {
                        painter.rect_filled(screen, 0.0, dim);
                    }
                }
            });

        // Place the tooltip next to the highlighted element
        // (above it if there is room, otherwise below).
        let (anchor, offset) = match highlight {
            Some(hl) if hl.top() > screen.center().y => (
                egui::Align2::CENTER_BOTTOM,
                [
                    hl.center().x - screen.center().x,
                    -(screen.bottom() - hl.top() + 10.0),
                ],
            ),
            Some(hl) => (
                egui::Align2::CENTER_TOP,
                [
                    hl.center().x - screen.center().x,
                    hl.bottom() - screen.top() + 10.0,
                ],
            ),
            None => (egui::Align2::CENTER_CENTER, [0.0, 0.0]),
        };

        // Drawn in the Tooltip layer order so it always paints above (and
        // clicks through to) the dim blocker below — clicking outside the
        // panel can never bury it.
        egui::Area::new(egui::Id::new("intro_tooltip"))
            .order(egui::Order::Tooltip)
            .anchor(anchor, offset)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.heading(t(dicts, lang, intro_title_key(step)));
                    ui.add_space(6.0);
                    ui.label(t(dicts, lang, intro_body_key(step)));
                    ui.add_space(6.0);
                    ui.small(t_fmt(
                        dicts,
                        lang,
                        "intro_step",
                        &[&(step + 1).to_string(), &(INTRO_LAST_STEP + 1).to_string()],
                    ));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if step > 0 && ui.button(t(dicts, lang, "intro_back")).clicked() {
                            self.intro_step -= 1;
                        }
                        if step < INTRO_LAST_STEP
                            && ui.button(t(dicts, lang, "intro_next")).clicked()
                        {
                            self.intro_step += 1;
                        }
                        if step == INTRO_LAST_STEP
                            && ui.button(t(dicts, lang, "intro_finish")).clicked()
                        {
                            self.intro_active = false;
                        }
                        if ui.button(t(dicts, lang, "intro_skip")).clicked() {
                            self.intro_active = false;
                        }
                    });
                });
            });
    }

    /// The changelog panel: dims the game (like the intro) and shows the
    /// rendered CHANGELOG.md in a scrollable popup. Clicking outside or the
    /// Close button closes it.
    fn draw_changelog(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();

        // Dim blocker that swallows clicks underneath.
        egui::Area::new(egui::Id::new("changelog_blocker"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::LEFT_TOP, [0.0, 0.0])
            .show(ctx, |ui| {
                let resp = ui.allocate_response(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(150));
                if resp.clicked() {
                    self.changelog_open = false;
                }
            });

        // The panel itself, in the Tooltip layer so it floats above the
        // dimmer and can never be buried by it (same lesson as the intro).
        egui::Window::new(t(&self.dicts, self.lang, "changelog_title"))
            .id(egui::Id::new("changelog_window"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .resizable(false)
            .collapsible(false)
            .default_width(430.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .show(ui, |ui| {
                        for line in flatten_markdown(CHANGELOG_MD) {
                            // Headings and section titles get emphasis + spacing;
                            // everything else is plain text.
                            if line == "Changelog" {
                                ui.add_space(6.0);
                                ui.heading(&line);
                            } else if line.starts_with('[')
                                || (line.starts_with(char::is_uppercase) && !line.starts_with('•'))
                            {
                                ui.add_space(8.0);
                                ui.strong(&line);
                            } else {
                                ui.label(&line);
                            }
                        }
                    });
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    if ui.button(t(&self.dicts, self.lang, "close")).clicked() {
                        self.changelog_open = false;
                    }
                });
            });
    }
}

impl eframe::App for SlotMachine {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Keep animating while a spin is in progress.
        if self.spin_state != SpinState::Idle {
            let dt = ctx.input(|i| i.stable_dt.min(0.05));
            self.tick(dt);
            ctx.request_repaint();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(25.0);
                ui.heading(t(&self.dicts, self.lang, "title"));
                ui.add_space(12.0);

                let balance_resp = ui.label(
                    egui::RichText::new(t_fmt(
                        &self.dicts,
                        self.lang,
                        "balance",
                        &[&self.balance.to_string()],
                    ))
                        .size(20.0),
                );
                self.element_rects.insert("balance", balance_resp.rect);
                ui.add_space(18.0);

                // Reels display — three framed boxes side by side.
                // Click a reel to mark it static (red border, lower wins).
                let reel_size = 90.0;
                let spacing = 15.0;
                let row_width = reel_size * 3.0 + spacing * 2.0;
                let static_colors = [
                    egui::Color32::from_rgb(255, 60, 60),
                    egui::Color32::from_rgb(220, 40, 40),
                    egui::Color32::from_rgb(200, 20, 20),
                ];
                ui.allocate_ui(egui::vec2(row_width, reel_size + 8.0), |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let reels = [self.reel1, self.reel2, self.reel3];
                        for (idx, reel) in reels.into_iter().enumerate() {
                            let stroke = if self.static_reels[idx] {
                                egui::Stroke::new(4.0, static_colors[idx])
                            } else {
                                egui::Stroke::new(2.0, egui::Color32::GOLD)
                            };
                            let resp = ui.add_sized(
                                [reel_size, reel_size],
                                egui::Button::new(egui::RichText::new(SYMBOLS[reel]).size(52.0))
                                    .rounding(12.0)
                                    .stroke(stroke),
                            );
                            if resp.clicked() {
                                self.toggle_static(idx);
                            }
                            if ui.available_width() > 0.0 {
                                ui.add_space(spacing);
                            }
                        }
                        self.element_rects.insert("reels", ui.min_rect());
                    });
                });
                ui.small(t_fmt(
                    &self.dicts,
                    self.lang,
                    "static_hint",
                    &[&format!("{:.0}", self.payout_factor() * 100.0)],
                ));

                ui.add_space(18.0);

                // Bet slider (disabled while the reels are spinning),
                // pinned to a fixed width so it sits in the horizontal center.
                let spinning = self.spin_state != SpinState::Idle;
                let slider_label = t_fmt(
                    &self.dicts,
                    self.lang,
                    "bet_label",
                    &[&self.bet.to_string()],
                );
                let slider_width = 300.0;
                ui.add_enabled_ui(!spinning, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - slider_width) / 2.0);
                        let slider_resp = ui.add_sized(
                            [slider_width, 22.0],
                            egui::Slider::new(&mut self.bet, MIN_BET..=MAX_BET).text(slider_label),
                        );
                        self.element_rects.insert("slider", slider_resp.rect);
                    });
                });

                ui.add_space(10.0);

                let play_enabled = self.balance >= self.bet as i32 && !spinning;
                ui.add_enabled_ui(play_enabled, |ui| {
                    let resp = ui.add_sized(
                        [220.0, 48.0],
                        egui::Button::new(
                            egui::RichText::new(t(&self.dicts, self.lang, "play")).size(22.0),
                        ),
                    );
                    if resp.clicked() {
                        self.start_spin();
                    }
                    self.element_rects.insert("play", resp.rect);
                });

                if self.balance < MIN_BET as i32 && !spinning {
                    ui.add_space(8.0);
                    if ui
                        .button(t(&self.dicts, self.lang, "insert_credits"))
                        .clicked()
                    {
                        *self = SlotMachine::default();
                    }
                }

                ui.add_space(12.0);
                ui.label(egui::RichText::new(&self.message).size(16.0));

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(t_fmt(
                        &self.dicts,
                        self.lang,
                        "payout_info",
                        &[
                            &PAYOUTS[0].to_string(),
                            &PAYOUTS[5].to_string(),
                            &format!("{}", TWO_MATCH_PAYOUT * 100.0),
                        ],
                    ))
                        .small(),
                );
            });
        });

        // Guided intro overlay (drawn last so it sits on top of everything).
        if self.intro_active {
            self.draw_intro(ctx);
        }

        // Language switcher, top left corner. Lives in the Tooltip layer so
        // it stays clickable above the intro blocker.
        egui::Area::new(egui::Id::new("lang_selector"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::LEFT_TOP, [10.0, 10.0])
            .show(ctx, |ui| {
                let current = self.lang.label(&self.dicts);
                egui::ComboBox::from_id_salt("lang_combo")
                    .selected_text(current)
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for lang in Lang::all() {
                            let label = lang.label(&self.dicts);
                            if ui.selectable_label(lang == self.lang, label).clicked() {
                                self.lang = lang;
                                // Refresh the status message so it isn't
                                // stranded in the previous language.
                                if self.spin_state == SpinState::Idle {
                                    self.message = t(&self.dicts, self.lang, "default_message");
                                }
                            }
                        }
                    });
            });

        // Small help button to re-open the tour at any time. Also lives in
        // the Tooltip layer so it stays clickable above the intro blocker.
        egui::Area::new(egui::Id::new("help_button"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::RIGHT_TOP, [-10.0, 10.0])
            .show(ctx, |ui| {
                if ui
                    .small_button(t(&self.dicts, self.lang, "how_to_play"))
                    .clicked()
                {
                    self.intro_active = true;
                    self.intro_step = 0;
                }
            });

        // Theme toggle, bottom left corner: dark/light mode switch.
        egui::Area::new(egui::Id::new("theme_toggle"))
            .order(egui::Order::Background)
            .anchor(egui::Align2::LEFT_BOTTOM, [8.0, -6.0])
            .show(ctx, |ui| {
                let (icon, hint_key) = if self.dark_mode {
                    ("☀", "switch_to_light")
                } else {
                    ("🌙", "switch_to_dark")
                };
                let btn = ui
                    .add(egui::Button::new(icon).rounding(10.0))
                    .on_hover_text(t(&self.dicts, self.lang, hint_key));
                if btn.clicked() {
                    self.dark_mode = !self.dark_mode;
                }
            });

        // Apply the selected theme. Track the last applied theme so we only
        // ping the browser (to recolor the page background) when it changes.
        let theme = if self.dark_mode { "dark" } else { "light" };
        if self.applied_theme.as_deref() != Some(theme) {
            self.applied_theme = Some(theme.to_owned());
            #[cfg(target_arch = "wasm32")]
            set_page_theme(theme);
        }
        if self.dark_mode {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }

        // Version number, bottom right corner (read from Cargo.toml).
        // Clicking it opens the changelog panel.
        egui::Area::new(egui::Id::new("version_label"))
            .order(egui::Order::Background)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-8.0, -6.0])
            .show(ctx, |ui| {
                if ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .small()
                                .weak(),
                        )
                            .sense(egui::Sense::click()),
                    )
                    .clicked()
                {
                    self.changelog_open = true;
                }
            });

        // The changelog panel, drawn last so it sits above everything.
        if self.changelog_open {
            self.draw_changelog(ctx);
        }
    }
}

/// Recolor the surrounding web page to match the game theme, so no dark
/// slivers peek out at the edges during resizes or slow first frames.
#[cfg(target_arch = "wasm32")]
fn set_page_theme(theme: &str) {
    let color = if theme == "dark" {
        "#1b1b1f"
    } else {
        "#ffffff"
    };
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Some(root) = doc.document_element() {
            let _ = root.set_attribute(
                "style",
                &format!("background-color: {};", color),
            );
        }
    }
}

/// Desktop entry point.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([520.0, 500.0])
            .with_min_inner_size([420.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Rusty Casino",
        options,
        Box::new(|_cc| Ok(Box::new(SlotMachine::default()))),
    )
}

/// Browser entry point: boots the game inside the <canvas id="rusty-canvas">.
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().expect("no window");
    let document = window.document().expect("no document");
    let canvas = document
        .get_element_by_id("rusty-canvas")
        .expect("canvas #rusty-canvas not found")
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .expect("#rusty-canvas is not a canvas");
    wasm_bindgen_futures::spawn_local(async {
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|_cc| Ok(Box::new(SlotMachine::default()))),
            )
            .await
            .expect("failed to start eframe");
    })
}
