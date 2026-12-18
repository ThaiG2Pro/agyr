$ErrorActionPreference = "Stop"

$Repo = if ($env:AGYR_REPO) { $env:AGYR_REPO } else { "ThaiG2Pro/agyr" }
$InstallDir = if ($env:AGYR_INSTALL_DIR) { $env:AGYR_INSTALL_DIR } else { Join-Path $HOME ".local\bin" }
$BinName = "agyr.exe"

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

# Local source build if inside the cloned repo
if ((Test-Path ".\Cargo.toml") -and (Select-String -Path ".\Cargo.toml" -Pattern '^name = "agyr"' -Quiet) -and (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Building agyr from local source..."
    cargo build --release
    Copy-Item -Force ".\target\release\$BinName" (Join-Path $InstallDir $BinName)
    Write-Host "Installed $(Join-Path $InstallDir $BinName)"
    exit 0
}

$Asset = "agyr-x86_64-pc-windows-msvc.zip"
$Url = "https://github.com/$Repo/releases/latest/download/$Asset"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("agyr-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $Asset
    Write-Host "Downloading $Url..."
    Invoke-WebRequest -Uri $Url -OutFile $ZipPath
    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    Copy-Item -Force (Join-Path $TmpDir $BinName) (Join-Path $InstallDir $BinName)
    Write-Host "Installed $(Join-Path $InstallDir $BinName)"
} catch {
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        Write-Host "Prebuilt binary unavailable. Falling back to cargo install..."
        cargo install --git "https://github.com/$Repo.git" --locked
        exit 0
    }
    throw
} finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
    Write-Host "Added $InstallDir to your User PATH. Restart your terminal to use `agyr`."
}
