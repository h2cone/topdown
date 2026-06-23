# topdown

A Godot 4.6 top-down puzzle adventure prototype powered by a Rust GDExtension turn engine and LDtk-authored rooms.

## Overview

This repository combines a Godot project with a Rust gameplay core. The Rust crate implements grid movement, block pushing, key and door logic, pressure buttons, room transitions, LDtk world loading, and the Godot-facing rendering/input node.

The playable Godot scene loads `godot/pipeline/ldtk/tilemap.ldtk` and uses the generated GDExtension library from `rust/target`.

## Repository Layout

- `godot/` - Godot 4.6 project, main scene, LDtk content, and vendored editor addons.
- `rust/` - Rust GDExtension crate for the game simulation and Godot bindings.
- `xtask/` - Project maintenance CLI, currently used to update Godot addons.
- `.cargo/config.toml` - Adds the `cargo xtask` alias.

## Requirements

- Godot 4.6 or newer
- Rust toolchain with Cargo

## Development

Build the Rust extension before opening or running the Godot project:

```sh
cargo build --manifest-path rust/Cargo.toml
```

Run the Rust tests:

```sh
cargo test --manifest-path rust/Cargo.toml
cargo test --manifest-path xtask/Cargo.toml
```

Open `godot/project.godot` in Godot and run the `main.tscn` scene. Movement supports arrow keys and WASD.

Update vendored Godot addons with:

```sh
cargo xtask update-godot-addons
```

Use `--dry-run` to preview addon updates without changing files.

## License

This project is licensed under the MIT License. Third-party addons under `godot/addons` retain their upstream licenses.
