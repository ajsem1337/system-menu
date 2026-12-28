# Development

```sh
cargo test
(cd system-menu && lua5.4 ../tests/test_ui.lua)
noctalia plugins lint system-menu
```

The helper in `system-menu/bin/` is built by CI in the pinned container from
[`ci/helper.Dockerfile`](../ci/helper.Dockerfile). After changing `src/`, `Cargo.lock`
or that image, commit the `system-menu-helper-*` and `THIRD-PARTY-LICENSES`
artifacts from the Tests workflow; CI fails until the bundled files match.
