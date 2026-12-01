{
  writeShellApplication,
  cargo,
}:

# Helper for the explicit-metadata mode.
writeShellApplication {
  name = "generate-metadata";
  runtimeInputs = [ cargo ];
  text = ''
    exec cargo metadata --format-version 1 --locked "$@"
  '';
}
