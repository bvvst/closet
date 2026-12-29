# Closet

A macOS wardrobe and outfit board built with Rust and Rune.

## Local development

Install Rust with edition 2024 support and Xcode. From the project root, run

```sh
mkdir -p processed
test -e closet.json || printf '%s\n' '{"items":[],"collections":[{"name":"All","items":[]}]}' > closet.json
cargo run --locked
```

To add a garment, put a WebP in `processed/` and add an entry to the `items` array in `closet.json` while Closet is closed.

```json
{"key":"shirt","image":"shirt.webp","category":"top"}
```

Use a unique key and one of `top`, `bottom`, or `outerwear`. The app adds new garments to All on launch. Set `CLOSET_FILE` to open another catalog with its own adjacent `processed/` directory.

Run `cargo test --locked` for the test suite. Tests use synthetic images.

## Packaging

Install ImageMagick and select Xcode as the active developer directory. Run `scripts/package-macos.sh` for a local app bundle or `scripts/dmg.sh local` for an Apple Development signed disk image.

For distribution, install one valid Developer ID Application identity and configure a notarytool Keychain profile named `Closet` or set `NOTARY_PROFILE`. Run `scripts/dmg.sh release` to build, sign, notarize, staple, and verify `target/Closet.dmg` for the host architecture.

The DMG ships with an empty catalog. On first launch the installed app creates its writable wardrobe in `~/Library/Application Support/Closet/`. Existing catalogs are preserved.
