// Dynamic colors resolve against the popover appearance, including while it is open.
use super::*;
use objc2::AnyThread;
use objc2_foundation::NSArray;
use std::ptr::NonNull;

fn pair(light: u32, dark: u32, alpha: f64) -> Retained<NSColor> {
    let provider = block2::RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // AppKit supplies the appearance for this invocation. Return a +0 NSColor.
        let is_dark = unsafe {
            let names = NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]);
            appearance
                .as_ref()
                .bestMatchFromAppearancesWithNames(&names)
                .is_some_and(|name| *name == *NSAppearanceNameDarkAqua)
        };
        let rgb = if is_dark { dark } else { light };
        let channel = |shift: u32| ((rgb >> shift) & 255) as f64 / 255.;
        let color =
            NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), alpha);
        NonNull::new(Retained::autorelease_ptr(color)).unwrap()
    });
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}
pub fn accent() -> Retained<NSColor> {
    pair(0x008569, 0x72efce, 1.)
}
pub fn background() -> Retained<NSColor> {
    let opaque = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
    pair(0xf4f8fc, 0x101e36, if opaque { 1. } else { 0.82 })
}
pub fn muted() -> Retained<NSColor> {
    pair(0x495c70, 0xb7c6dc, 1.)
}
pub fn track() -> Retained<NSColor> {
    pair(0x627893, 0xafc9ea, 0.25)
}
pub fn meter(left: f64, fresh: bool) -> Retained<NSColor> {
    if !fresh {
        NSColor::secondaryLabelColor()
    } else if left < 5. {
        pair(0xb42335, 0xff818a, 1.)
    } else if left < 10. {
        pair(0xa44b00, 0xffb56e, 1.)
    } else {
        accent()
    }
}
pub fn surface(view: &NSView, frame: NSRect, radius: f64, color: &NSColor) -> Retained<NSBox> {
    let b = NSBox::initWithFrame(NSBox::alloc(view.mtm()), frame);
    style(&b, radius, color);
    view.addSubview(&b);
    b
}
fn style(b: &NSBox, radius: f64, color: &NSColor) {
    b.setBoxType(NSBoxType::Custom);
    b.setTitlePosition(NSTitlePosition::NoTitle);
    b.setBorderWidth(0.);
    b.setCornerRadius(radius);
    b.setFillColor(color);
}
define_class!(
    #[unsafe(super=NSBox)]
    #[thread_kind=MainThreadOnly]
    struct Card;
    impl Card {
        #[unsafe(method(mouseEntered:))]
        fn enter(&self,_:&NSEvent){self.setFillColor(&pair(0xd9f4ec,0x204947,0.88));}
        #[unsafe(method(mouseExited:))]
        fn exit(&self,_:&NSEvent){self.setFillColor(&card_color());}
    }
);
fn card_color() -> Retained<NSColor> {
    pair(0xffffff, 0x263752, 0.64)
}
pub fn card(view: &NSView, frame: NSRect) {
    let card: Retained<Card> = unsafe { msg_send![Card::alloc(view.mtm()),initWithFrame:frame] };
    style(&card, 11., &card_color());
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    // The tracking area belongs to the card and is released with it.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            card.bounds(),
            options,
            Some(&card),
            None,
        )
    };
    card.addTrackingArea(&area);
    view.addSubview(&card);
}

#[derive(Default)]
pub struct Meters {
    widths: RefCell<std::collections::HashMap<(usize, String), f64>>,
    pending: RefCell<Vec<(Retained<NSBox>, NSRect)>>,
}
impl Meters {
    pub fn reset(&self) {
        self.widths.borrow_mut().clear();
        self.pending.borrow_mut().clear();
    }
    pub fn add(&self, view: &NSView, key: (usize, String), y: f64, width: f64, color: &NSColor) {
        let target = if width > 0. { width.max(3.) } else { 0. };
        let start = self.widths.borrow_mut().insert(key, target).unwrap_or(0.);
        let mut frame = rect(146., y, target, 6.);
        let animate = (start - target).abs() > 0.1
            && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        if !animate && target == 0. {
            return;
        }
        let b = surface(view, frame, 3., color);
        if animate {
            self.pending.borrow_mut().push((b.clone(), frame));
            frame.size.width = start;
            b.setFrame(frame);
        }
    }
    pub fn animate(&self) {
        if self.pending.borrow().is_empty() {
            return;
        }
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(0.32);
        for (bar, target) in self.pending.borrow_mut().drain(..) {
            bar.animator().setFrame(target);
        }
        NSAnimationContext::endGrouping();
    }
}
