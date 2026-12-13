---
name: Installation Guides
description: Write step-by-step installation instructions for all platforms with prerequisites, troubleshooting and verification.
version: 1.0.0
author: Auralyne
tags: []
---

# Installation Guides

## Purpose
Get users from zero to running in under 10 minutes — every step clear, every
obstacle anticipated.

## Guide structure

### Prerequisites
```markdown
## Prerequisites

- **OS**: Windows 10+ (64-bit), macOS 11+, or Linux (Ubuntu 22.04+)
- **RAM**: 4GB minimum, 8GB recommended
- **Disk**: 2GB free space
- **Network**: Internet connection for initial setup
```

### Installation steps
```markdown
## Installation

### Windows
1. Download `Auralyne-Setup.exe` from [releases](link).
2. Double-click the installer.
3. If SmartScreen appears: "More info" → "Run anyway".
4. Follow wizard: choose location → select components → Install.
5. Launch from Start Menu.

### Linux
```bash
# Download
wget https://github.com/auralyne/auralyne/releases/latest/download/Auralyne_0.1.29_amd64.deb

# Install
sudo dpkg -i Auralyne_0.1.29_amd64.deb

# Or AppImage
chmod +x Auralyne-0.1.29.AppImage
./Auralyne-0.1.29.AppImage
```

### macOS
1. Download `Auralyne.dmg`.
2. Open and drag Auralyne to Applications.
3. First launch: right-click → Open (Gatekeeper bypass).
```

### Verification
```markdown
## Verify Installation

1. Launch Auralyne.
2. You should see the chat interface.
3. Check version: Settings → About → v0.1.29+.
```

### Troubleshooting
```markdown
## Troubleshooting

### Windows: "Windows protected your PC"
- Click "More info" → "Run anyway".
- This is normal for unsigned apps.

### Linux: "Unable to locate package"
- Ensure `.deb` file downloaded completely.
- Try: `sudo apt-get install -f` after dpkg.

### App won't start
- Check system requirements.
- Look for crash logs: `%APPDATA%/Auralyne/logs/` (Windows) or `~/.config/Auralyne/logs/` (Linux).
```

## Platform-specific considerations

### Windows
- SmartScreen warnings for unsigned apps.
- Antivirus false positives.
- Per-user vs. system-wide install.

### Linux
- `.deb` vs. `.rpm` vs. AppImage.
- Dependencies (webkit2gtk for Tauri apps).
- Desktop entry and icon installation.

### macOS
- Gatekeeper quarantine.
- Code signing and notarization.
- Apple Silicon vs. Intel.
