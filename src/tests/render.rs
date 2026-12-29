use super::*;
use crate::model::{Category, Item};
use rune::tooling::{HeadlessStepper, HeadlessStepperConfig, RgbaFrame};
use std::time::{Duration, Instant};

// Give each synthetic item a distinct path to exercise large catalogs.
fn catalog(count: usize) -> (TempDir, State) {
    let (dir, mut state) = fixture();
    let sample = state.store.images().join("test.webp");
    state.db.items = (0..count)
        .map(|index| {
            let key = format!("item-{index}");
            let image = format!("{key}.webp");
            fs::copy(&sample, state.store.images().join(&image)).unwrap();
            Item {
                key,
                image,
                category: Category::ALL[index % 3],
                source: String::new(),
                note: String::new(),
            }
        })
        .collect();
    let keys: Vec<_> = state.db.items.iter().map(|i| i.key.clone()).collect();
    state.db.current_mut().items = board::arrange(&keys, Point::default(), state.layout(SIZE).size);
    (dir, State::new(state.store, state.db))
}

fn visible(
    rt: &Runtime<State>,
    frame: &RgbaFrame,
    scale: f32,
) -> std::collections::BTreeSet<String> {
    rt.state
        .db
        .current()
        .items
        .iter()
        .filter_map(|item| {
            let (x, y) = point(rt, &format!("piece-{}", item.key));
            let (x, y) = ((x * scale) as usize, (y * scale) as usize);
            let visible = (y - 18..y + 18).any(|j| {
                (x - 18..x + 18).any(|i| {
                    let offset = 4 * (j * frame.width as usize + i);
                    frame.bytes[offset..offset + 3].iter().any(|&v| v < 242)
                })
            });
            visible.then(|| item.key.clone())
        })
        .collect()
}

fn stable(stepper: &mut HeadlessStepper<State>, scale: f32, frames: usize) {
    stepper.step_frames(8).unwrap();
    let reference = stepper.read_rgba_buffer().unwrap();
    assert_eq!(
        visible(stepper.runtime(), &reference, scale).len(),
        stepper.state().db.items.len()
    );
    // Both synchronous and worker uploads contribute to the budget. The worker's
    // per-image resident flag alone misses textures uploaded by the renderer.
    let resident = rune::ImageCache::gpu_stats().resident_bytes;
    assert!(resident > 0 && resident <= state::PHOTO_BUDGET);
    for i in 0..frames {
        stepper.update(|_, _| {});
        let (frame, _) = stepper.step_and_read_rgba().unwrap();
        assert!(
            reference == frame,
            "Image changed on idle frame {i} at {scale}x"
        );
        assert_eq!(rune::ImageCache::gpu_stats().resident_bytes, resident);
    }
    assert!(!stepper.runtime().animating());
}

#[test]
#[ignore = "requires a GPU and exclusive access to the process image cache"]
fn photos_remain_visible_across_frames() {
    for count in [24, 48] {
        let (_dir, state) = catalog(count);
        let mut stepper = HeadlessStepper::new(
            app(state).settle_ready(Duration::ZERO, |_| true),
            HeadlessStepperConfig {
                scale: 2.0,
                dark: false,
                ..Default::default()
            },
        )
        .unwrap();
        // Match Rune's native window upload path. Plain snapshots use synchronous
        // uploads, which mask the eviction and re-upload loop this guards against.
        let device = stepper.gpu().device_key().as_u64();
        let core = stepper.runtime_mut().core_mut();
        core.images.set_gpu_device_key(Some(device));
        core.set_renderer_kind(rune::RendererKind::Gpu);
        let start = Instant::now();
        let mut shown = std::collections::BTreeSet::new();
        while shown.len() < count {
            let (frame, _) = stepper.step_and_read_rgba().unwrap();
            let now = visible(stepper.runtime(), &frame, 2.0);
            assert!(shown.is_subset(&now), "Photos disappeared during startup");
            shown = now;
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "Photos never loaded"
            );
        }
        for photo in stepper.state().photos.values() {
            let [w, h] = photo.wait().unwrap();
            assert_eq!(w, h);
            assert!(w as f32 <= state::photo_side(count));
        }
        stable(&mut stepper, 2.0, 80);
        // Reusing these textures in the suggestions and on the canvas should
        // not cause another round of uploads or flicker when shuffling.
        let rt = stepper.runtime_mut();
        assert_eq!(rt.state.outfits.ideas.len(), 6);
        let start = point(rt, "outfit-0");
        drag(rt, start, (604.0, 410.0));
        let placed = rt.state.db.current().items.clone();
        assert!(placed.len() > count);
        assert_eq!(rt.state.db.current().garment_count(), count);
        click(rt, "shuffle");
        assert_eq!(rt.state.db.current().items, placed);
        stable(&mut stepper, 2.0, 24);
        let rt = stepper.runtime_mut();
        press(rt, Key::Command('z'));
        assert_eq!(rt.state.db.current().items.len(), count);
        create(rt);
        let start = point(rt, "shelf-item-0");
        drag(rt, start, (600.0, 400.0));
        assert!(rt.state.db.current().contains("item-0"));
        for factor in [0.2, 0.5, 0.8, -0.4, -0.5] {
            stepper
                .runtime_mut()
                .magnify_event(MagnifyEvent::new(factor).at(600.0, 400.0));
            let (frame, _) = stepper.step_and_read_rgba().unwrap();
            assert!(visible(stepper.runtime(), &frame, 2.0).contains("item-0"));
        }
        click(stepper.runtime_mut(), "tab-0");
        stepper.resize(SIZE, 1.0).unwrap();
        stable(&mut stepper, 1.0, 40);
    }
}
