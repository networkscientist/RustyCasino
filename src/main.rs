use eframe::egui;
use rand::Rng;

const SYMBOLS: [&str; 6] = ["🍒", "🍋", "🍊", "🍇", "🔔", "💎"];
/// Payout multipliers for a 3-of-a-kind, indexed by symbol.
const PAYOUTS: [i32; 6] = [5, 8, 10, 15, 25, 50];
const TWO_MATCH_MULTIPLIER: i32 = 2;
const START_BALANCE: i32 = 1000;
const MIN_BET: i32 = 1;
const MAX_BET: i32 = 100;
const SPIN_DURATION: f32 = 1.5;

#[derive(Clone, Copy, PartialEq)]
enum SpinState {
    Idle,
    Spinning(f32), // seconds remaining
}

struct SlotMachine {
    balance: i32,
    bet: i32,
    reel1: usize,
    reel2: usize,
    reel3: usize,
    /// Locked ("static") reels: they are not shuffled while spinning.
    static_reels: [bool; 3],
    spin_state: SpinState,
    message: String,
}

impl Default for SlotMachine {
    fn default() -> Self {
        Self {
            balance: START_BALANCE,
            bet: 10,
            reel1: 0,
            reel2: 1,
            reel3: 2,
            static_reels: [false; 3],
            spin_state: SpinState::Idle,
            message: "Set your bet, then press PLAY!".to_string(),
        }
    }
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
            self.message = "Static slots are reset once all three symbols match.".to_string();
        }
    }

    fn start_spin(&mut self) {
        let bet = self.bet.clamp(MIN_BET, self.balance);
        if self.balance >= bet && self.spin_state == SpinState::Idle {
            self.bet = bet;
            self.balance -= bet;
            self.spin_state = SpinState::Spinning(SPIN_DURATION);
            self.message = "Spinning...".to_string();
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
                self.reel1 = rng.gen_range(0..SYMBOLS.len());
            }
            if !self.static_reels[1] {
                self.reel2 = rng.gen_range(0..SYMBOLS.len());
            }
            if !self.static_reels[2] {
                self.reel3 = rng.gen_range(0..SYMBOLS.len());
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
            self.message = format!(
                "JACKPOT! {}{}{} — you win {}! (static slots reset)",
                SYMBOLS[a], SYMBOLS[a], SYMBOLS[a], win
            );
        } else if a == b || b == c || a == c {
            let win = (self.bet as f32 * TWO_MATCH_MULTIPLIER as f32 * factor).floor() as i32;
            self.balance += win;
            self.message = format!("Two match — you win {}!", win);
        } else {
            self.message = "No luck this time. Try again!".to_string();
        }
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
                ui.heading("🎰 Rusty Casino — One-Armed Bandit 🎰");
                ui.add_space(12.0);

                ui.label(
                    egui::RichText::new(format!("💰 Balance: {} credits", self.balance))
                        .size(20.0),
                );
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
                                egui::Button::new(
                                    egui::RichText::new(SYMBOLS[reel]).size(52.0),
                                )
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
                    });
                });
                ui.small(format!(
                    "Click a reel to mark it static ({:.0}% payout)",
                    self.payout_factor() * 100.0
                ));

                ui.add_space(18.0);

                // Bet slider (disabled while the reels are spinning),
                // pinned to a fixed width so it sits in the horizontal center.
                let spinning = self.spin_state != SpinState::Idle;
                let slider_label = format!("🎲 Bet: {} credits", self.bet);
                let slider_width = 300.0;
                ui.add_enabled_ui(!spinning, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - slider_width) / 2.0);
                        ui.add_sized(
                            [slider_width, 22.0],
                            egui::Slider::new(&mut self.bet, MIN_BET..=MAX_BET)
                                .text(slider_label),
                        );
                    });
                });

                ui.add_space(10.0);

                let play_enabled = self.balance >= self.bet && !spinning;
                ui.add_enabled_ui(play_enabled, |ui| {
                    let resp = ui.add_sized(
                        [220.0, 48.0],
                        egui::Button::new(egui::RichText::new("▶  PLAY").size(22.0)),
                    );
                    if resp.clicked() {
                        self.start_spin();
                    }
                });

                if self.balance < MIN_BET && !spinning {
                    ui.add_space(8.0);
                    if ui.button("Insert credits (reset)").clicked() {
                        *self = SlotMachine::default();
                    }
                }

                ui.add_space(12.0);
                ui.label(egui::RichText::new(&self.message).size(16.0));

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!(
                        "3-of-a-kind pays ×{}…×{} the bet · 2 match pays ×{}",
                        PAYOUTS[0], PAYOUTS[5], TWO_MATCH_MULTIPLIER
                    ))
                    .small(),
                );
            });
        });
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
