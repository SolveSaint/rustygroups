# Builds the add-on's zip and its entry for rustyfiles' add-on list, in dist\.
#   .\package.ps1                      for a try on this PC: the list dist\addons.local.json points at the zip on the disk
#   .\package.ps1 -Repo owner/name     as the release workflow does: dist\addons-entry.json points at the release of that repository
param([string]$Repo)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$cargo = "$env:USERPROFILE\.cargo\bin"
if (Test-Path $cargo) { $env:PATH = "$cargo;$env:PATH" }

# HyperGlass' crates need a dlltool, which Rust's GNU toolchain does not bring; without MinGW our own small one
if (-not (Get-Command dlltool -ErrorAction SilentlyContinue)) {
    $ErrorActionPreference = 'Continue'
    cargo build --release --locked --manifest-path "$root\tools\dlltool\Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw 'dlltool was not built' }
    $ErrorActionPreference = 'Stop'
    $env:PATH = "$root\tools\dlltool\target\release;$env:PATH"
}

# the crates' folder is named in the program's error texts: not with the name of whoever builds it
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
$ErrorActionPreference = 'Continue'   # cargo writes its progress to stderr
cargo build --release --locked --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
$ErrorActionPreference = 'Stop'

$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "(.+?)"').Groups[1].Value
$dist = "$root\dist"
$stage = "$dist\stage"
New-Item -ItemType Directory -Force $stage | Out-Null
$exe = "$stage\rustygroups.exe"
Copy-Item -Force "$root\target\release\rustygroups.exe" $exe

# The icon goes in afterwards, with Windows' own functions: the GNU toolchain has no resource compiler.
Add-Type -TypeDefinition @'
using System; using System.ComponentModel; using System.IO; using System.Runtime.InteropServices;
public static class Icon {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr BeginUpdateResource(string f, bool delete);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateResource(IntPtr h, IntPtr type, IntPtr name, ushort lang, byte[] data, int len);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool EndUpdateResource(IntPtr h, bool discard);
    static void Check(bool ok) { if (!ok) throw new Win32Exception(); }
    public static void Put(string exe, string ico) {
        byte[] b = File.ReadAllBytes(ico);
        int n = BitConverter.ToUInt16(b, 4);
        var group = new MemoryStream();
        group.Write(b, 0, 6);
        IntPtr h = BeginUpdateResource(exe, false);
        Check(h != IntPtr.Zero);
        for (int i = 0; i < n; i++) {
            int e = 6 + 16 * i, len = BitConverter.ToInt32(b, e + 8), at = BitConverter.ToInt32(b, e + 12);
            var picture = new byte[len];
            Array.Copy(b, at, picture, 0, len);
            Check(UpdateResource(h, (IntPtr)3, (IntPtr)(i + 1), 0, picture, len));
            group.Write(b, e, 12);
            group.Write(BitConverter.GetBytes((ushort)(i + 1)), 0, 2);
        }
        Check(UpdateResource(h, (IntPtr)14, (IntPtr)1, 0, group.ToArray(), (int)group.Length));
        Check(EndUpdateResource(h, false));
    }
}
'@
[Icon]::Put($exe, "$root\assets\rustygroups.ico")

$zip = "$dist\rustygroups-$version-x64.zip"
Compress-Archive -Force -DestinationPath $zip -Path $exe, "$root\LICENSE", "$root\THIRD-PARTY-NOTICES.md", "$root\README.md"
Copy-Item -Force "$root\assets\rustygroups-256.png" $dist

$text = [IO.File]::ReadAllText("$root\addon.json") | ConvertFrom-Json
$release = "https://github.com/$Repo/releases/download/v$version"
$addon = [ordered]@{
    id = 'rustygroups'; name = 'RustyGroups'; version = $version; license = 'MIT'; by = 'community'
    author = if ($Repo) { $Repo.Split('/')[0] } else { 'local' }
    experimental = $true
    source = if ($Repo) { "https://github.com/$Repo" } else { '' }
    files = [ordered]@{ x64 = [ordered]@{
        url = if ($Repo) { "$release/rustygroups-$version-x64.zip" } else { $zip }
        sha256 = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower(); size = (Get-Item $zip).Length } }
    uninstall = '--uninstall'
}
if ($Repo) { $addon.icon = "$release/rustygroups-256.png" }
$addon.summary = $text.summary; $addon.description = $text.description; $addon.usage = $text.usage
if ($Repo) { $addon.screenshots = @("https://raw.githubusercontent.com/$Repo/v$version/assets/zones.png", "https://raw.githubusercontent.com/$Repo/v$version/assets/look.png") }
if ($Repo) {
    [IO.File]::WriteAllText("$dist\addons-entry.json", ($addon | ConvertTo-Json -Depth 6))
} else {
    [IO.File]::WriteAllText("$dist\addons.local.json", (@{ addons = @($addon) } | ConvertTo-Json -Depth 6))
}
Get-ChildItem $dist -File | Select-Object Name, Length
