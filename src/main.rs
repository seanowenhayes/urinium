//! Urinium - A faithful Uridium (C64, 1986) remake
//!
//! Entry point for desktop and web (built with macroquad's `#[macroquad::main]`,
//! which produces a `main` export the standard `mq_js_bundle.js` can load).

use macroquad::prelude::*;
use urinium::game::scroll::ScrollGame;

fn window_conf() -> Conf {
    Conf {
        window_title: "Urinium - Uridium Remake".to_string(),
        window_width: 960,
        window_height: 600,
        fullscreen: false,
        window_resizable: true,
        high_dpi: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .init();
        tracing::info!("Starting Urinium...");
    }

    let mut game = ScrollGame::new();
    game.run().await;
}
