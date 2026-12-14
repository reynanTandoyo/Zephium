//! Fork (T-948): the dim behind a Glance. Page windows are siblings and do
//! not blend, so the dim is drawn by composition above each split page's
//! WebView2, on the page's own layer (see `page_layer`), where it takes no
//! input. Each page keeps one dim; it fades in and out.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use windows::core::HSTRING;
use windows::Foundation::TimeSpan;
use windows::Win32::Foundation::HWND;
use windows::UI::Color;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows_numerics::Vector2;

use super::page_layer::PageLayer;

const FADE: Duration = Duration::from_millis(160);
/// How dark the dim is over a dark and over a light window.
const OPACITY_DARK: f32 = 0.5;
const OPACITY_LIGHT: f32 = 0.34;

struct Scrim {
    layer: Rc<PageLayer>,
    root: ContainerVisual,
    shown: Cell<bool>,
    generation: Rc<Cell<u64>>,
    removal: RefCell<Option<super::ContentPolicyTimeout>>,
}

thread_local! {
    static SCRIMS: RefCell<HashMap<isize, Scrim>> = RefCell::new(HashMap::new());
}

impl Scrim {
    fn new(container: HWND) -> Option<Self> {
        let compositor = super::page_layer::compositor()?;
        let layer = super::page_layer::layer(container)?;
        let root = compositor.CreateContainerVisual().ok()?;
        root.SetOpacity(0.0).ok()?;
        // The dim fills the page's whole window, however it is resized.
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })
            .ok()?;
        let sprite: SpriteVisual = compositor.CreateSpriteVisual().ok()?;
        sprite
            .SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })
            .ok()?;
        let fill = compositor
            .CreateColorBrushWithColor(Color {
                A: 255,
                R: 0,
                G: 0,
                B: 0,
            })
            .ok()?;
        sprite.SetBrush(&fill).ok()?;
        root.Children().ok()?.InsertAtTop(&sprite).ok()?;
        Some(Self {
            layer,
            root,
            shown: Cell::new(false),
            generation: Rc::new(Cell::new(0)),
            removal: RefCell::new(None),
        })
    }

    fn show(&self, opacity: f32) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.removal.borrow_mut().take();
        if !self.shown.replace(true) {
            let _ = self.layer.attach(&self.root);
        }
        let _ = self.fade(opacity);
    }

    fn hide(&self) {
        if !self.shown.replace(false) {
            return;
        }
        let _ = self.fade(0.0);
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let current = self.generation.clone();
        let (layer, root) = (self.layer.clone(), self.root.clone());
        *self.removal.borrow_mut() =
            super::schedule_browser_timeout(FADE + Duration::from_millis(50), move || {
                if current.get() == generation {
                    layer.detach(&root);
                }
            });
    }

    fn fade(&self, to: f32) -> Option<()> {
        let compositor = super::page_layer::compositor()?;
        let animation = compositor.CreateScalarKeyFrameAnimation().ok()?;
        animation.InsertKeyFrame(1.0, to).ok()?;
        animation.SetDuration(TimeSpan::from(FADE)).ok()?;
        self.root
            .StartAnimation(&HSTRING::from("Opacity"), &animation)
            .ok()
    }
}

impl Drop for Scrim {
    fn drop(&mut self) {
        self.layer.detach(&self.root);
    }
}

/// Dims each of `pages` and takes the dim off every other page window.
pub(super) fn cast(pages: &[HWND], dark: bool) {
    let opacity = if dark { OPACITY_DARK } else { OPACITY_LIGHT };
    SCRIMS.with(|scrims| {
        let mut scrims = scrims.borrow_mut();
        let present: Vec<isize> = pages.iter().map(|page| page.0 as isize).collect();
        for (key, scrim) in scrims.iter() {
            if !present.contains(key) {
                scrim.hide();
            }
        }
        for page in pages {
            let key = page.0 as isize;
            if let std::collections::hash_map::Entry::Vacant(slot) = scrims.entry(key) {
                match Scrim::new(*page) {
                    Some(scrim) => {
                        slot.insert(scrim);
                    }
                    None => eprintln!("engine: glance dim could not be made for a page"),
                }
            }
            if let Some(scrim) = scrims.get(&key) {
                scrim.show(opacity);
            }
        }
    });
}

/// Fades the dim from every page.
pub(super) fn lift() {
    SCRIMS.with(|scrims| scrims.borrow().values().for_each(Scrim::hide));
}

/// Drops the dim on a page window that is going away.
pub(super) fn forget(container: HWND) {
    let removed = SCRIMS.with(|scrims| scrims.borrow_mut().remove(&(container.0 as isize)));
    drop(removed);
}
