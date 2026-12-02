## Summary

<!-- What does this change do, and why? Keep it to a few sentences. -->

Closes #<!-- issue number, if any. New views, settings or CLI commands need an issue first. -->

## Type of change

- [ ] Bug fix
- [ ] Robustness (gortex JSON parsing, error handling, timeouts)
- [ ] New feature (linked issue above)
- [ ] Accessibility
- [ ] Docs only
- [ ] Packaging / build

## Screenshots

<!-- Required when the UI moved. Before/after screenshots or a short clip.
     GX_SHOT=/tmp/shot.png pnpm start produces a popover screenshot. -->

## How I tested it

<!-- macOS version, `gortex version`, and what you clicked through. -->

- macOS:
- gortex:

## Checklist

- [ ] `pnpm start` works from a clean install.
- [ ] The popover renders with the daemon both up and down (`GX_SHOT_OFFLINE=1 pnpm start`).
- [ ] `node --check` passes on every JavaScript file I touched.
- [ ] `pnpm build` succeeds (required if I changed `package.json`, `assets/`, `scripts/` or anything under `src/main/`).
- [ ] No new runtime dependency, renderer build step, or remote asset.
- [ ] Commands are spawned with argument arrays and `shell: false`; new IPC actions and paths are validated in `src/main/ipc.js`.
- [ ] README and CONTRIBUTING are updated if behaviour, settings or commands changed.
