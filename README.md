# cargo-workspace-wasm

Resolve Cargo workspaces inside Nix evaluation and build every crate with
`buildRustCrate`, without a generated `Cargo.nix`.

This is a port of [cargo-nix-plugin](https://github.com/anthropics/cargo-nix-plugin)
that runs its resolver as a WebAssembly module through
[`builtins.wasm`](https://determinate.systems/blog/builtins-wasm) instead of a
native Nix plugin. There is no `plugin-files` setting and nothing to rebuild
when Nix is upgraded.

## Requirements

[Determinate Nix](https://docs.determinate.systems/determinate-nix) 3.17 or
later with the `wasm-builtin` experimental feature:

```ini
# nix.conf
extra-experimental-features = wasm-builtin
```

## Usage

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    cargo-workspace-wasm.url = "path:/path/to/cargo-workspace-wasm";
  };

  outputs =
    { nixpkgs, cargo-workspace-wasm, ... }:
    let
      pkgs = import nixpkgs { system = "x86_64-linux"; };

      cargoNix = cargo-workspace-wasm.lib {
        inherit pkgs;
        src = ./.; # must contain Cargo.toml + Cargo.lock
      };
    in
    {
      packages.x86_64-linux.default = cargoNix.rootCrate.build;
    };
}
```

The result has the same interface as cargo-nix-plugin:
`workspaceMembers.<name>.{build,runTests,doctest,verify,verifyTests}`,
`rootCrate`, `clippy`, and the options `rootFeatures`, `noDefaultFeatures`,
`crateOverrides`, `target`, `extraCfgs`, `gitSources`, `clippyArgs` and so on.
See the comments at the top of [`nix/lib/default.nix`](nix/lib/default.nix) and the
upstream README for the details of each.

### Tests

`workspaceMembers.<name>.runTests` runs the member's unit and integration
tests with [cargo-nextest](https://nexte.st), against test binaries Nix
already built. A `.config/nextest.toml` in `src` is honoured, and extra
arguments go through `withArgs`:

```nix
checks.x86_64-linux.my-crate-tests =
  cargoNix.workspaceMembers.my-crate.runTests.withArgs [ "--profile" "ci" ];
```

Test targets with `harness = false` are not run, because nextest needs the
standard test harness; run those from `.buildTests` (`$out/tests/*`).

### Explicit metadata

To skip lockfile resolution, pass `cargo metadata` output:

```bash
nix run .#generate-metadata -- > metadata.json
```

```nix
cargoNix = cargo-workspace-wasm.lib {
  inherit pkgs;
  metadata = builtins.readFile ./metadata.json;
  cargoLock = builtins.readFile ./Cargo.lock;
  src = ./.;
};
```

## How it works

1. `nix/lib/` calls `builtins.wasm` with the resolver module, the workspace `src`,
   and two callbacks.
2. The resolver reads `Cargo.toml` and `Cargo.lock` out of `src` through Nix
   path values. For each crates.io package it asks Nix for the `.crate` file
   (`builtins.fetchurl`, pinned to the checksum in `Cargo.lock`) and reads the
   `Cargo.toml` inside it. Git dependencies are fetched with
   `builtins.fetchGit` and read the same way.
3. It evaluates `cfg()` expressions for the target, resolves features, and
   returns the crate graph, which `nix/lib/` wires into `buildRustCrate`.

Every fetch is pinned by a hash or revision from `Cargo.lock`, so this works
in pure evaluation (flakes) without `--impure`.

## Differences from cargo-nix-plugin

| | cargo-nix-plugin | cargo-workspace-wasm |
|---|---|---|
| Resolver runs as | native plugin, built per Nix version | wasm module, any Nix with `builtins.wasm` |
| Registry metadata | sparse index over HTTP, cached in `$CARGO_HOME` | `Cargo.toml` from each `.crate`, fetched by Nix |
| Evaluation purity | reads the network and `$CARGO_HOME` | hash-pinned fetches only |
| Proc-macro detection for registry crates | `procMacroCrates` hint | read from the manifest |
| `cargoHome`, `cargo-nix-prefetch` | yes | removed, not needed |
| `runTests` | runs test binaries in a loop | cargo-nextest (upstream's `nextestRun`) |
| mold on Linux | always on | opt-in with `useMold` |

## Limitations

- **crates.io only.** A crate from another registry fails evaluation with a
  clear message. Mirrors configured in `.cargo/config.toml` are not consulted.
- **The first evaluation downloads every `.crate`** in `Cargo.lock`, including
  ones only used on other platforms. Later evaluations reuse Nix's fetch cache
  but still decompress each archive to find its manifest.
- **The resolver is built during evaluation** (import-from-derivation) unless
  you pass a prebuilt `resolverWasm`:

  ```nix
  cargoNix = cargo-workspace-wasm.lib {
    inherit pkgs;
    src = ./.;
    resolverWasm = ./cargo_workspace_wasm.wasm; # from `nix build .#resolver-wasm`
  };
  ```

- Path dependencies outside `src` are rejected unless `allowExternalPathDeps`
  is set, and even then the resolver cannot read them.
- Inherited from upstream: per-`[[bin]]` unit tests are not compiled, and tests
  under `examples/` and `benches/` are not discovered.

## Development

```bash
nix develop
cd rust
cargo test                                             # resolver unit tests
cargo build --release --target wasm32-unknown-unknown  # the module
nix flake check                                        # end-to-end builds
```

## License

Apache License 2.0. Derived from cargo-nix-plugin, Copyright 2026 Anthropic,
PBC; see [NOTICE](NOTICE).
