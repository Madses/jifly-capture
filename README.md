# Jifly Capture

Saw something worth a GIF? Press **Ctrl+Shift+G**, drag a box around it, hit Record. When you stop,
the clip opens in the [Jifly](https://jifly.app) editor, ready to trim, caption and share.

Free, open source (MIT), Windows for now. Download it at [jifly.app/download](https://jifly.app/download).

## What it does

- Lives in the system tray. Ctrl+Shift+G or a click on the tray icon starts a recording.
- Records only the area you pick, up to 20 seconds, as an MP4.
- Uploads the clip to Jifly and opens it in your browser. The upload can be opened once and is
  deleted after that, or after an hour if nobody opens it.
- Can start with Windows (tray menu, "Start with Windows").

That's all it does: no tracking, no account, nothing sent besides the clip you record. Read
[`src-tauri/src/upload.rs`](src-tauri/src/upload.rs) to see exactly what goes out. Privacy policy:
[jifly.app/privacy#jifly-capture](https://jifly.app/privacy#jifly-capture).

## Build it yourself

Needs [Node 22+](https://nodejs.org), [pnpm](https://pnpm.io), [Rust](https://rustup.rs) and the
Visual Studio C++ build tools.

```bash
pnpm install
pnpm dev                    # run the app, with the picker and bar reloading on change
pnpm app                    # installer in src-tauri/target/release/bundle/nsis
pnpm test                   # area maths (vitest)
cd src-tauri && cargo test  # Rust tests
```

Set `JIFLY_API_URL` at build time to send recordings to another server (default
`https://api.jifly.app`).

## Files

- `index.html`, `src/picker.ts`: the see-through picker over the screen.
- `bar.html`, `src/bar.ts`: the record bar (time, Stop); left out of the recording itself.
- `src-tauri/src/lib.rs`: tray, shortcut, windows, commands.
- `src-tauri/src/capture.rs`: recording an area to MP4.
- `src-tauri/src/upload.rs`: sending it to Jifly; only Jifly editor links are opened.
- `src-tauri/src/autostart.rs`: the "Start with Windows" option.

Built with [Tauri 2](https://tauri.app) and
[windows-capture](https://github.com/NiiightmareXD/windows-capture).

## License

The code is [MIT](LICENSE). The Jifly name and logo aren't covered by the license: please don't
use them for your own versions.
