{
  lib,
  stdenv,
  rustPlatform,
  rustc,
}:

let
  cargoToml = lib.importTOML ../../rust/Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = "${cargoToml.package.name}-resolver";
  inherit (cargoToml.package) version;

  src = ../../rust;

  cargoLock = {
    lockFile = ../../rust/Cargo.lock;
    # nix-wasm-rust is not on crates.io; its rev is pinned in Cargo.lock.
    allowBuiltinFetchGit = true;
  };

  nativeBuildInputs = [ rustc.llvmPackages.lld ];

  # The cargo hooks target the build platform; the resolver is a wasm
  # module loaded by `builtins.wasm`, so drive cargo directly.
  buildPhase = ''
    runHook preBuild
    cargo build --release --offline --target wasm32-unknown-unknown
    runHook postBuild
  '';

  # The resolver logic is target-independent, so test it natively.
  checkPhase = ''
    runHook preCheck
    cargo test --offline --target ${stdenv.hostPlatform.rust.rustcTarget}
    runHook postCheck
  '';

  installPhase = ''
    runHook preInstall
    install -Dm444 -t $out target/wasm32-unknown-unknown/release/cargo_workspace_wasm.wasm
    runHook postInstall
  '';

  allowedReferences = [ ];

  meta = {
    description = "Cargo workspace resolver for Nix's builtins.wasm";
    license = lib.licenses.asl20;
    platforms = lib.platforms.all;
  };
}
