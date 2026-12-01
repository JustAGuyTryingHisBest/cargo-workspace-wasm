{
  mkShell,
  cargo,
  cargo-nextest,
  clippy,
  rust-analyzer,
  rustc,
  rustfmt,
}:

mkShell {
  packages = [
    cargo
    cargo-nextest
    clippy
    rust-analyzer
    rustc
    # Links the resolver for wasm32-unknown-unknown.
    rustc.llvmPackages.lld
    rustfmt
  ];
}
