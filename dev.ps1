# Dot-source this file for a project-local Rust installation.
if (Test-Path "$PSScriptRoot\.tools\cargo\bin\cargo.exe") {
    $env:RUSTUP_HOME="$PSScriptRoot\.tools\rustup"
    $env:CARGO_HOME="$PSScriptRoot\.tools\cargo"
    $env:Path="$env:CARGO_HOME\bin;$env:Path"
}
