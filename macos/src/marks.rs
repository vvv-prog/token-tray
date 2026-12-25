//! Monochrome, bundled SVGs. The main thread owns the AppKit image cache.
use crate::{ns, rect, Main, TOOLS};
use objc2::{rc::Retained, AnyThread, MainThreadOnly};
use objc2_app_kit::{NSColor, NSImage, NSImageView, NSView};
use objc2_foundation::{NSData, NSSize};
use std::cell::OnceCell;

fn artwork(id: &str) -> Option<&'static [u8]> {
    Some(match id {
        "codex" => include_bytes!("marks/codex.svg"),
        "agy" => include_bytes!("marks/antigravity.svg"),
        "grok" => include_bytes!("marks/grok.svg"),
        "claude" => include_bytes!("marks/claudecode.svg"),
        "cursor-agent" => include_bytes!("marks/cursor.svg"),
        "gemini" => include_bytes!("marks/geminicli.svg"),
        "gemini-api" => include_bytes!("marks/gemini.svg"),
        "opencode" => include_bytes!("marks/opencode.svg"),
        "kimi" => include_bytes!("marks/kimi.svg"),
        "aider" => include_bytes!("marks/aider.svg"),
        "qwen" => include_bytes!("marks/qwen.svg"),
        "copilot" => include_bytes!("marks/githubcopilot.svg"),
        "cline" => include_bytes!("marks/cline.svg"),
        "goose" => include_bytes!("marks/goose.svg"),
        "ego-browser" => include_bytes!("marks/ego.svg"),
        _ => return None,
    })
}
thread_local! {
    static ICONS:[OnceCell<Option<Retained<NSImage>>>;TOOLS.len()]=const{[const { OnceCell::new() };TOOLS.len()]};
}
pub fn icon(index: usize, _m: Main) -> Option<Retained<NSImage>> {
    ICONS.with(|cache| {
        cache[index]
            .get_or_init(|| {
                let data = NSData::with_bytes(artwork(TOOLS[index].0)?);
                let image = NSImage::initWithData(NSImage::alloc(), &data)?;
                if !image.isValid() {
                    return None;
                }
                image.setSize(NSSize::new(17., 17.));
                image.setTemplate(true);
                Some(image)
            })
            .clone()
    })
}
pub fn add(view: &NSView, index: usize, x: f64, y: f64) {
    let m = view.mtm();
    let mark = NSImageView::initWithFrame(NSImageView::alloc(m), rect(x, y, 18., 18.));
    let image = icon(index, m)
        .or_else(|| NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("app"), None));
    mark.setImage(image.as_deref());
    mark.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    view.addSubview(&mark);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_tools_have_distinct_self_contained_paths() {
        let mut marks = std::collections::HashSet::new();
        for &(id, _) in TOOLS {
            let svg = std::str::from_utf8(artwork(id).unwrap()).unwrap();
            assert!(marks.insert(svg), "{id}");
            assert!(
                svg.contains("<path ") && !svg.contains("href=") && !svg.contains("url("),
                "{id}"
            );
            // Compressed arc flags render incorrectly on some CoreSVG versions.
            for path in svg.split(" d=\"").skip(1) {
                assert!(
                    !path.split('"').next().unwrap().contains(['A', 'a']),
                    "{id}"
                );
            }
        }
    }
}
