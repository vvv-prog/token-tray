# Mac localization

The Mac crate embeds this catalog. Keep the order in `mod.rs` stable. TokenTrayLanguage 1 and 2 preserve English and Simplified Chinese preferences. Removing the key selects the first preferred language on startup or when choosing System default.

The source pairs Simplified Chinese and English. Each UTF-8 row contains English keys separated by `¦`, then eight pipe-separated translations in zh-TW, ja, ko, de, fr, es, pt-BR and ru order. Translate display text only. Preserve command tokens, external diagnostics, identifiers, JSON and stored receipts.

From macos run `python3 check-languages.py`, `cargo test --locked`, `sh build.sh` and `sh test-languages.sh`. The last check uses a temporary home and an isolated defaults suite. Inspect visual layout separately.
