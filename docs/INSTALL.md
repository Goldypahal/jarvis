# Installation Guide for Jarvis & Oblivion

This guide covers everything needed to install, build, and verify Jarvis and the Oblivion agent engine on Windows, Linux, and macOS.

---

## 1. Prerequisites

Before installing, ensure your development environment satisfies the following requirements:

- **Operating System**: Windows 11 / Windows 10 (64-bit), Ubuntu 22.04+ / Debian 12+, or macOS 13+ (Ventura).
- **Rust Toolchain**: Stable **Rust 1.82+** with `cargo` and `rustfmt`. Install via [rustup.rs](https://rustup.rs).
- **Python Runtime**: **Python 3.12** (3.12.x recommended).
- **Git**: Git 2.30+ for repository worktree management and version control.
- **Hardware Recommendations**:
  - *Minimum*: 8 GB RAM, 4 CPU cores, 10 GB free disk space.
  - *Recommended*: 16+ GB RAM, dedicated NVIDIA GPU (6+ GB VRAM) for local model inference via Ollama.

---

## 2. Quick Start: Building from Source

Building Oblivion from source produces a single, highly optimized standalone binary containing the engine, CLI, and embedded desktop interface.

### Step 1: Clone the Repository
```bash
git clone https://github.com/Goldypahal/jarvis.git D:\Jarvis
cd D:\Jarvis
```

### Step 2: Build the Oblivion Rust Engine
```bash
cargo build --release --manifest-path oblivion/Cargo.toml -p oblivion-cli
```
On Windows, the compiled binary is located at:
`oblivion\target\release\oblivion.exe`

### Step 3: Install Python Dependencies (for Flask Desktop & Test Kit)
```bash
python -m pip install --upgrade pip
pip install -r requirements.txt
```

---

## 3. First-Run Setup Wizard

Oblivion includes an interactive Setup Wizard that automatically detects hardware capabilities (RAM, GPU, VRAM), recommends optimal models, and configures provider keys.

### Running via Terminal
```bash
cargo run --release --manifest-path oblivion/Cargo.toml -p oblivion-cli -- --wizard
```
The wizard prompts you for:
1. **Model Source**: Local (Ollama) or Cloud (Groq, OpenRouter, Gemini).
2. **Offline Mode**: Toggle complete network egress isolation.
3. **Approval Policy**: Choose default approval mode (`ask`, `auto-edit`, or `yolo`).
4. **Workspace Path**: Set default working directory.

### Running via Web Desktop
Start the Oblivion web server:
```bash
oblivion --web --port 7878
```
Navigate to `http://127.0.0.1:7878` in your browser. If no configuration exists, the Setup Wizard modal automatically opens to guide you through first-run configuration.

---

## 4. Configuring Autostart (Windows)

You can configure Oblivion to run silently in the background on user login:

### Enable Background Autostart
```bash
oblivion --autostart on
```
This registers an entry in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` to start `oblivion --web` on login.

### Check Autostart Status
```bash
oblivion --autostart status
```

### Disable Autostart
```bash
oblivion --autostart off
```

---

## 5. Building the Windows Installer (MSI)

For enterprise and single-click consumer installations, an automated WiX toolset packaging script is provided in `installer/`:

```powershell
# From repository root in PowerShell:
powershell -ExecutionPolicy Bypass -File installer/build_installer.ps1
```
The script compiles the release binary, bundles static assets, compiles the WiX XML specification (`installer/jarvis.wxs`), and outputs `dist/JarvisSetup.msi`.

---

## 6. Verification & Health Checks

Verify your installation by running the following commands:

```bash
# 1. Check version and build info
oblivion --version

# 2. Test hardware specs detection
oblivion --hardware

# 3. Execute a basic single-turn prompt
oblivion "What version of Oblivion is running?"

# 4. Run quality gates test suite
cargo test --manifest-path oblivion/Cargo.toml --workspace
python -m pytest -q tests
```
If all tests pass, your Jarvis + Oblivion installation is complete and ready for production use.
