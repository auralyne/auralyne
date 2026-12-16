---
name: Packaging & Distribution
description: Package and distribute software: binaries, installers, app stores, and release artifacts.
version: 1.0.0
author: Auralyne
tags: []
---

# Packaging & Distribution

## Purpose
Package software for distribution — installers, binaries, packages.

## Binary distribution

### Rust binary
```bash
# Build release
cargo build --release

# Strip symbols (smaller)
strip target/release/auralyne

# Create tarball
tar -czf auralyne-linux-x86_64.tar.gz target/release/auralyne

# Create zip
zip auralyne-windows-x86_64.zip target/release/auralyne.exe
```

### Tauri app
```bash
# Build for distribution
npm run tauri build

# Output:
# - Windows: src-tauri/target/release/bundle/nsis/*.exe
# - Linux: src-tauri/target/release/bundle/deb/*.deb
# - macOS: src-tauri/target/release/bundle/dmg/*.dmg
```

## Installer creation

### Windows (NSIS)
```nsis
; installer.nsi
Name "Auralyne"
OutFile "Auralyne-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Auralyne"

Section "Install"
    SetOutPath $INSTDIR
    File "auralyne.exe"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    CreateDesktopShortcut "$DESKTOP\Auralyne.lnk" "$INSTDIRuralyne.exe"
SectionEnd

Section "Uninstall"
    Delete "$INSTDIRuralyne.exe"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
```

### Linux (.deb)
```bash
# Create package structure
debian/
├── control
├── postinst
├── prerm
└── usr/
    └── bin/
        └── auralyne

# Build package
dpkg-deb --build debian auralyne_0.1.29_amd64.deb
```

### macOS (.dmg)
```bash
# Create DMG
hdiutil create -volname "Auralyne" -srcfolder dist/ -ov -format UDZO auralyne.dmg
```

## App stores

### Microsoft Store
- Package as MSIX.
- Submit via Partner Center.

### Mac App Store
- Package as .pkg or .app.
- Submit via App Store Connect.
- Requires code signing and notarization.

### Snap/Flatpak (Linux)
```yaml
# snapcraft.yaml
name: auralyne
version: '0.1.29'
summary: AI-powered desktop assistant

parts:
  auralyne:
    plugin: dump
    source: target/release/auralyne
    stage-packages:
      - libwebkit2gtk-4.0-37
```

## Release artifacts

### GitHub Releases
```bash
# Create release
gh release create v0.1.29   --title "Auralyne v0.1.29"   --notes "Release notes"   auralyne-windows-x86_64.zip   auralyne-linux-x86_64.tar.gz   auralyne-macos-x86_64.dmg
```

### Artifact naming
```
auralyne-0.1.29-windows-x86_64.zip
auralyne-0.1.29-windows-x86_64.exe
auralyne-0.1.29-linux-x86_64.tar.gz
auralyne-0.1.29-linux-x86_64.deb
auralyne-0.1.29-macos-x86_64.dmg
auralyne-0.1.29-macos-arm64.dmg
```

## Code signing

### Windows
```bash
# Sign with certificate
signtool sign /f certificate.pfx /p password /t http://timestamp.digicert.com auralyne.exe
```

### macOS
```bash
# Sign with Apple Developer ID
codesign --force --deep --sign "Developer ID Application: Your Name" auralyne.app

# Notarize
xcrun notarytool submit auralyne.dmg --apple-id email --password app-specific-password --team-id TEAM_ID
```

### Linux
```bash
# GPG signing
gpg --detach-sign --armor auralyne.tar.gz
```
