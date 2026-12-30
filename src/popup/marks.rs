//! 64x64 alpha masks rasterized with @resvg/resvg-js 2.6.2 (fitTo width 64).
//! Sources are macos/src/marks/*.svg except zai, deepseek, minimax and workbuddy (see marks/NOTICE.txt)
//! and the generic terminal prompt. No SVG parser or asset lookup at runtime.
use super::*;

const SIDE: usize = 64;
type Mask = [u8; SIDE * SIDE];

fn artwork(id: &str) -> &'static Mask {
    match id {
        "antigravity" => include_bytes!("marks/antigravity.mask"),
        "claude" | "claude-code" => include_bytes!("marks/claudecode.mask"),
        "codex" => include_bytes!("marks/codex.mask"),
        "cursor" | "cursor-agent" => include_bytes!("marks/cursor.mask"),
        "copilot" | "copilot-cli" => include_bytes!("marks/githubcopilot.mask"),
        "minimax" | "minimax-cli" | "minimax-code" => include_bytes!("marks/minimax.mask"),
        "deepseek" | "deepseek-harness" => include_bytes!("marks/deepseek.mask"),
        "glm" | "zcode" => include_bytes!("marks/zai.mask"),
        "grok" => include_bytes!("marks/grok.mask"),
        "workbuddy" => include_bytes!("marks/workbuddy.mask"),
        "gemini-cli" => include_bytes!("marks/geminicli.mask"),
        "gemini-api-cli" => include_bytes!("marks/gemini.mask"),
        "opencode" => include_bytes!("marks/opencode.mask"),
        "qwen-code" => include_bytes!("marks/qwen.mask"),
        "aider" => include_bytes!("marks/aider.mask"),
        "kimi-cli" => include_bytes!("marks/kimi.mask"),
        "cline" => include_bytes!("marks/cline.mask"),
        "goose" => include_bytes!("marks/goose.mask"),
        _ => include_bytes!("marks/terminal.mask"),
    }
}

pub(super) unsafe fn draw(dc: HDC, id: &str, x: i32, center: i32, size: i32, fg: u32, bg: u32) {
    let mask = artwork(id);
    let n = (size as usize).clamp(1, SIDE);
    // Four samples per axis cover every source pixel at 96 DPI.
    let mut samples = [0; SIDE * 4];
    for (i, sample) in samples[..4 * n].iter_mut().enumerate() {
        *sample = (2 * i + 1) * SIDE / (8 * n);
    }
    let (fg, bg) = (bgra(fg), bgra(bg));
    let mut pixels = [0u32; SIDE * SIDE];
    for (y, ys) in samples[..4 * n].chunks_exact(4).enumerate() {
        for (x, xs) in samples[..4 * n].chunks_exact(4).enumerate() {
            let mut sum = 0;
            for row in ys {
                for col in xs {
                    sum += mask[row * SIDE + col] as u32;
                }
            }
            pixels[y * n + x] = blend(bg, fg, (sum * 256 + 2040) / 4080);
        }
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = n as i32;
    info.bmiHeader.biHeight = -(n as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    StretchDIBits(
        dc,
        x,
        center - size / 2,
        size,
        size,
        0,
        0,
        n as i32,
        n as i32,
        pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}

#[test]
fn distinct_product_marks_and_terminal_fallback() {
    let mut distinct = std::collections::HashSet::new();
    for id in crate::providers::ALL_PROVIDERS.iter().map(|p| p.id).chain([
        "gemini-cli",
        "gemini-api-cli",
        "opencode",
        "qwen-code",
        "aider",
        "kimi-cli",
        "cline",
        "goose",
        "custom",
    ]) {
        let mask = artwork(id);
        assert!(
            mask.contains(&255) && mask.contains(&0) && distinct.insert(mask),
            "{id}"
        );
    }
    for (provider, cli) in [
        ("minimax", "minimax-cli"),
        ("minimax", "minimax-code"),
        ("deepseek", "deepseek-harness"),
        ("glm", "zcode"),
        ("claude", "claude-code"),
        ("cursor", "cursor-agent"),
        ("copilot", "copilot-cli"),
        ("custom", ""),
    ] {
        assert!(artwork(provider) == artwork(cli));
    }
}
