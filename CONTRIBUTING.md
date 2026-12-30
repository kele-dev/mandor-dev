# Contributing

Thanks for helping with Mandor. Bug reports and ideas go in
[Issues](https://github.com/kele-dev/mandor-dev/issues), security problems go through
[SECURITY.md](SECURITY.md).

## Provider terms come first

Mandor never reads, stores or automates a provider's subscription login, and no change may do so. See
[ToS policy](docs/tos-policy.md).

## Build and test

[Development](docs/development.md) has the tools you need and how to build the desktop app.

```sh
cargo fmt --all
cargo clippy --workspace --exclude mandor-dev --all-targets --locked -- -D warnings
cargo test --workspace --exclude mandor-dev
```

For changes to the window, in `app/`:

```sh
npm ci
npm run check
npm test
npm run build
```

The tests use stand-ins for the CLIs, so they need no API key.

## Send a change

- Write commit messages as [AGENTS.md](AGENTS.md) says (Conventional Commits).
- Add a line to `CHANGELOG.md` for changes that users will notice.
- Describe new behavior on its page in `docs/`. The README stays short.
- Follow [DESIGN.md](DESIGN.md) for anything in the window.
