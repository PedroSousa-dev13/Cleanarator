$ErrorActionPreference = 'Stop'
$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$config = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
$cargoVersion = (Select-String -Path src-tauri/Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($version -ne $cargoVersion -or $version -ne $config.version -or ($env:CI_COMMIT_TAG -and $env:CI_COMMIT_TAG -ne "v$version")) {
    throw 'Versoes de npm, Cargo, Tauri ou Git incompativeis.'
}
if ($version -notmatch '^(\d+\.\d+\.\d+)(?:-beta\.(\d+))?$') {
    throw 'Formato de versao invalido.'
}
$wixVersion = "$($Matches[1]).$([int]$Matches[2])"
if ($config.bundle.windows.wix.version -ne $wixVersion) {
    throw 'Atualiza a versao do MSI em tauri.conf.json.'
}
if ($env:CI) {
    if (!(Get-Command node.exe -ErrorAction SilentlyContinue) -or [int]((node -p process.versions.node).Split('.')[0]) -lt 24) {
        choco upgrade nodejs-lts -y --no-progress
        if ($LASTEXITCODE) { throw 'Node.js indisponivel' }
        $env:PATH = "$env:ProgramFiles\nodejs;$env:PATH"
    }
    if (!(Get-Command rustup.exe -ErrorAction SilentlyContinue)) {
        choco install rustup.install -y --no-progress
        if ($LASTEXITCODE) { throw 'Rustup indisponivel' }
        $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    }
    $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
    rustup toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal
    if ($LASTEXITCODE) { throw 'Rust MSVC indisponivel' }
}
npm.cmd ci
if ($LASTEXITCODE) { throw 'npm ci falhou' }
cargo test --locked --manifest-path src-tauri/Cargo.toml
if ($LASTEXITCODE) { throw 'Os testes falharam' }
npm.cmd run tauri build -- --bundles 'nsis,msi' -- --locked
if ($LASTEXITCODE) { throw 'A compilacao falhou' }

$bundle = 'src-tauri/target/release/bundle'
$files = @(Get-Item "$bundle/nsis/Cleanarator_${version}_x64-setup.exe", "$bundle/msi/Cleanarator_${version}_x64_*.msi")
if ($files.Count -ne 2) { throw 'Esperados dois instaladores.' }
New-Item installers -ItemType Directory -Force | Out-Null
$files | Copy-Item -Destination installers
$files | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant(), $_.Name
} | Set-Content installers/SHA256SUMS.txt -Encoding ascii
