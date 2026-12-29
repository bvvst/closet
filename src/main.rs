#![forbid(unsafe_code)]

mod board;
mod input;
mod model;
mod outfits;
mod state;
mod ui;

use anyhow::Result;
use model::Store;
use rune::{App, AppSpec, ColorScheme, Key};
use state::State;

fn app(state: State) -> App<State> {
    let spec = AppSpec {
        min_size: Some((740.0, 480.0)),
        setup: Some(State::load_photos),
        poll: Some(State::poll),
        ..AppSpec::without_init("Closet", (1260.0, 820.0), ui::view)
    };
    let app = spec
        .with_state(state)
        .centered()
        .image_gpu_budget(Some(rune::GpuBudget {
            resident: state::PHOTO_BUDGET,
            volatile: 0,
        }))
        .settle_ready(std::time::Duration::from_secs(5), |s| {
            s.photos
                .values()
                .all(|i| i.is_ready() || i.error().is_some())
        })
        .color_scheme(ColorScheme::Light)
        .on_key_up_capture(|s, ev, _| {
            if matches!(&ev.key, Key::Text(c) if c == " ") && s.hand {
                s.hand = false;
                return true;
            }
            false
        })
        .on_focus(|s, focused, tx| {
            if !focused {
                s.hand = false;
                s.flush(tx);
            }
        })
        .on_quit(State::flush);
    #[cfg(target_os = "macos")]
    let app = app.chrome(rune::Chrome {
        full_size_content: true,
        traffic_lights: Some((21.0, 21.0)),
        drag_regions: true,
    });
    app
}

fn main() -> Result<()> {
    if std::env::args().len() == 1 && !rune::single_instance("local.closet") {
        return Ok(());
    }
    let (store, db) = Store::open(Store::path()?)?;
    app(State::new(store, db)).run();
    Ok(())
}

#[cfg(test)]
mod tests;
