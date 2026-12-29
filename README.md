# Radicle Hub

This is a one-stop shop for git repository management with the following properties:

- git storage is based on radicle
- all configuration is stored in a git repo
- web frontend with issue/PRs/project
- CI/CD pipelines with secrets
- easy to move elsewhere

The main use-case is this:

- have a main CI/CD enabled place to show your git repos, have issues/PRs/projects
- use your identity (probably based on something git-radicle) in other radicle-hubs
- if your main CI/CD is down, spin up another temporarily until the other is up

## Quickstart (v1)

```sh
devbox run -- cargo test --workspace     # build + test the Rust workspace
devbox run -- npm --prefix web run check # type-check the web UI
```

First setup of a hub (create identity + private config repo, connect, run):
see [docs/setup.md](docs/setup.md). The v1 build plan with phases and tasks is
[spec/plan-v1.md](spec/plan-v1.md).

## Specification

The specification starts at [spec/index.md](spec/index.md). To browse it with clickable diagrams, open the repo root as a vault in Obsidian.

## Spikes

`spikes/` holds throwaway experiments that check technical assumptions in the spec. Each folder has a README with run instructions and findings. Tooling comes from `devbox.json`; run spikes with `devbox run -- spikes/<name>/run.sh`.

## License

GPL-3.0-only, see [LICENSE](LICENSE). The web UI reuses components from [radicle-explorer](https://github.com/radicle-dev/radicle-explorer), which is also GPLv3.
