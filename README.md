# ErFlasher MDM Tools v3.0 — Rust Edition

**Bypass MDM enrollment on iOS devices** — single native binary, no Python/runtime needed.

Built by **Erzambayu** — rewritten in Rust from [v2.0 Python edition](https://github.com/Erzambayu/ErFlasher-MDM-Tools/releases/tag/v2.0.1).

---

## What Changed from v2.0 (Python)

| Aspect | v2.0 (Python) | v3.0 (Rust) |
|--------|---------------|-------------|
| Runtime | Python + PyInstaller | Native binary, no runtime |
| Binary size | ~50-80MB | ~5-15MB |
| Startup | 3-5s (Python warmup) | Instant |
| Dependencies | pip install, iTunes | iTunes only (Windows) |
| GUI | CustomTkinter | egui (native GPU-accelerated) |
| Reverse-resistance | Easy to decompile | Much harder |

## User Requirements

### Windows
1. **iTunes** — install from [apple.com/itunes](https://www.apple.com/itunes/) (provides USB driver)
2. **ErFlasher-MDM-Tools.exe** — download from Releases
3. That's it. Double-click and go.

### Linux
1. `sudo apt install libimobiledevice-utils usbmuxd`
2. `sudo systemctl start usbmuxd`
3. `./ErFlasher-MDM-Tools`

### Device State
- Device at Hello screen (Setup Assistant)
- Do NOT connect to Wi-Fi
- Screen unlocked, display on
- "Trust this computer?" → tap Trust

---

## Build from Source

### Prerequisites
- [Rust toolchain](https://rustup.rs/) (stable)
- Resource files in `resources/` (see below)

### Resource Files
Copy from the Python project's `src/resources/`:
```
resources/extension1.pdf
resources/extension2.pdf
resources/libiMobileeDevice.dylib
```

### Build

```bash
# debug build
cargo build

# release build (optimized, stripped)
cargo build --release

# output: target/release/erflasher-mdm-tools(.exe)
```

### Cross-compile

```bash
# from Linux, build Windows binary
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu

# from Windows, build Linux binary (needs cross-linker)
rustup target add x86_64-unknown-linux-gnu
cargo build --release --target x86_64-unknown-linux-gnu
```

---

## Architecture

```
src/
├── main.rs              # entry point + GUI launch
├── crypto/
│   ├── mod.rs
│   └── rncryptor.rs     # RNCryptor v3 AES-256-CBC decrypt + byte swap
├── device/
│   ├── mod.rs
│   ├── info.rs          # device info via ideviceinfo CLI
│   ├── restore.rs       # backup restore via idevicebackup2 CLI
│   └── usb.rs           # USB device polling/detection
├── patcher/
│   ├── mod.rs
│   └── plist.rs         # plist template patching + orchestration
└── gui/
    ├── mod.rs
    └── app.rs           # egui native GUI
```

Resources (`extension1.pdf`, `extension2.pdf`, `libiMobileeDevice.dylib`) are embedded
into the binary at compile time via `include_bytes!()` — no external files needed at runtime.

---

## License

MIT — [github.com/Erzambayu/ErFlasher-MDM-Tools](https://github.com/Erzambayu/ErFlasher-MDM-Tools)
