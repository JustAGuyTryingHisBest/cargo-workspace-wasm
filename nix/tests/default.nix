# Flake checks. They evaluate the wasm resolver with the Nix running the
# check, so `nix flake check` needs the `wasm-builtin` experimental feature.
{
  pkgs,
  # The wrapper, i.e. `import ../lib`.
  cargoWorkspace,
  # The resolver `.wasm` file under test.
  resolverWasm,
}:

let
  runsAndPrints =
    name: executable: expected:
    pkgs.runCommand name { } ''
      output=$(${executable})
      echo "output: $output"
      [[ "$output" == *${pkgs.lib.escapeShellArg expected}* ]]
      touch $out
    '';

  sampleProject = cargoWorkspace {
    inherit pkgs resolverWasm;
    src = ../../tests/sample-project;
  };

  # No registry dependencies; has unit and integration tests.
  sampleProjectNodeps = cargoWorkspace {
    inherit pkgs resolverWasm;
    src = ../../tests/sample-project-nodeps;
    useMold = true;
  };

  gitConsumer = cargoWorkspace {
    inherit pkgs resolverWasm;
    src = ../../tests/git-consumer;
    gitSources."file:///fake-git-repo#0000000000000000000000000000000000000000" =
      ../../tests/fake-git-repo;
  };
in
{
  # Explicit-metadata mode against the torture fixtures.
  eval-test = pkgs.writeText "cargo-workspace-wasm-eval-test" (
    import ./eval-test.nix { inherit resolverWasm; }
  );

  # Lockfile mode: registry crates resolved from their .crate manifests.
  sample-build =
    runsAndPrints "cargo-workspace-wasm-sample-build"
      "${sampleProject.workspaceMembers.sample-bin.build}/bin/sample-bin"
      "Hello from cargo-nix-plugin!";

  # runTests goes through cargo-nextest; on Linux this also links with mold.
  sample-tests = sampleProjectNodeps.workspaceMembers.nodeps-lib.runTests;

  # Lockfile mode: git crates resolved from a checkout, built from a
  # sub-directory of it.
  git-source-build =
    assert gitConsumer.resolved.crates.foo.source.subPath == "crates/foo";
    runsAndPrints "cargo-workspace-wasm-git-source-build"
      "${gitConsumer.workspaceMembers.git-consumer.build}/bin/git-consumer"
      "hello!";
}
