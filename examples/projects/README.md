# Example projects

Open them with File → Open in PatioCNC.

- `oval-sign.project.json`: an oval plate (260 × 170 × 15 mm wood). "PatioCNC" is V-carved in the middle (60° V-bit), and "design and CAM" and "free open source software" follow the inside of the oval (30° engraving bit). A fine border line is engraved, and the oval is cut out last with four holding tabs. The text is stored as outlines, so it looks the same without the fonts (Inter SemiBold and Inter Regular, bundled in `assets/fonts/`). `cargo run --release --example ovalsign` built the plate with PutiaCNC's words and fonts; `cargo run --release --example gallery -- --relay-oval-sample` re-lays that lettering as PatioCNC's.
