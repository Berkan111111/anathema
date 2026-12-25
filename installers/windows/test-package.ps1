<#
  Unpacks the zip as a person would and checks what they meet: one program at the top, no language folders, a window
  when it is opened, and no terminal when the helper is opened by itself. Takes pictures of the folder and the windows.
#>
param(
    [Parameter(Mandatory = $true)][string]$Zip,
    [Parameter(Mandatory = $true)][string]$Out
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type -Name Win -Namespace Press -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr SendMessage(System.IntPtr h, int message, System.IntPtr w, System.IntPtr l);'
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$dir = Join-Path $env:RUNNER_TEMP "as a person unpacks it"
Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
Expand-Archive -LiteralPath $Zip -DestinationPath $dir

function Fail($text) { throw "test-package: $text" }

# ---- the folder ----
$top = Get-ChildItem -LiteralPath $dir
$top | ForEach-Object { $_.Name } | Tee-Object -FilePath (Join-Path $Out "folder.txt")
$want = "Anathema.exe", "files", "LICENSE", "THIRD_PARTY.txt", "THIRD_PARTY_CRATES.txt"
$diff = Compare-Object ($top.Name | Sort-Object) ($want | Sort-Object)
if ($diff) { Fail "the top folder is not what a person should see: $($diff | Out-String)" }
if (@($top | Where-Object { $_.Extension -eq ".exe" }).Count -ne 1) { Fail "more than one program at the top" }
$languages = @(Get-ChildItem -LiteralPath (Join-Path $dir "files") -Directory -Recurse | Where-Object { $_.Name -match '^[a-z]{2,3}(-[A-Za-z]{2,8})+$' -and $_.Name -ne "en-us" })
if ($languages.Count) { Fail "language folders: $($languages.Name -join ', ')" }
foreach ($f in "createdump.exe", "RestartAgent.exe") {
    if (Test-Path -LiteralPath (Join-Path $dir "files\$f")) { Fail "$f is in the package" }
}
$version = (Get-Item -LiteralPath (Join-Path $dir "Anathema.exe")).VersionInfo
if ($version.ProductName -ne "Anathema USB Installer" -or -not $version.FileVersion) { Fail "the program's name or version is wrong: $($version | Out-String)" }

# ---- pictures ----
function Screen([string]$name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $p = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($p)
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $p.Save((Join-Path $Out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $p.Dispose()
}
Start-Process explorer.exe -ArgumentList "`"$dir`""
Start-Sleep -Seconds 6
Screen "folder"

$auto = [System.Windows.Automation.AutomationElement]
function Window-Of([int]$id) {
    for ($i = 0; $i -lt 120; $i++) {
        $w = $auto::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children, (New-Object System.Windows.Automation.PropertyCondition($auto::ProcessIdProperty, $id)))
        if ($w) { return $w }
        Start-Sleep -Milliseconds 500
    }
    return $null
}
function App-Processes { @(Get-CimInstance Win32_Process -Filter "Name = 'Anathema.exe'" | Where-Object { $_.ExecutablePath -eq (Join-Path $dir "files\Anathema.exe") }) }
function Stop-All {
    Get-CimInstance Win32_Process -Filter "Name = 'Anathema.exe' OR Name = 'anathema-flash.exe'" |
        Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($dir) } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 1
}
function Wait-App([string]$picture) {
    for ($i = 0; $i -lt 120 -and -not (App-Processes).Count; $i++) { Start-Sleep -Milliseconds 500 }
    $found = App-Processes
    if (-not $found.Count) { Fail "the app did not start" }
    $w = Window-Of $found[0].ProcessId
    if (-not $w) { Fail "the app showed no window" }
    Start-Sleep -Seconds 3
    Screen $picture
}

# ---- the program a person opens ----
Start-Process -FilePath (Join-Path $dir "Anathema.exe")
try { Wait-App "app" } finally { Stop-All }

# ---- the program moved out of its folder ----
$alone = Join-Path $env:RUNNER_TEMP "moved out"
New-Item -ItemType Directory -Force -Path $alone | Out-Null
Copy-Item -LiteralPath (Join-Path $dir "Anathema.exe") -Destination $alone
$moved = Start-Process -FilePath (Join-Path $alone "Anathema.exe") -PassThru
try {
    $said = $null
    for ($i = 0; $i -lt 120 -and -not $said; $i++) {
        Start-Sleep -Milliseconds 500
        $w = Window-Of $moved.Id
        if ($w) { $said = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like 'Anathema.exe needs the folder "files" beside it.*' } }
    }
    if (-not $said) { Fail "moved out of its folder, Anathema.exe did not say what it needs" }
    Screen "moved-out"
} finally { Stop-Process -Id $moved.Id -Force -ErrorAction SilentlyContinue }

# ---- the helper, double clicked ----
$helper = Start-Process -FilePath (Join-Path $dir "files\anathema-flash.exe") -PassThru
try {
    $said = $null
    for ($i = 0; $i -lt 120 -and -not $said; $i++) {
        Start-Sleep -Milliseconds 500
        $w = Window-Of $helper.Id
        if ($w) { $said = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -eq "Open Anathema.exe instead." } }
    }
    if (-not $said) { Fail "opened by itself, the helper did not say which program to open" }
    Screen "helper"
    $ok = $w.FindFirst([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition($auto::NameProperty, "OK")))
    if (-not $ok -or -not $ok.Current.NativeWindowHandle) { Fail "the message has no OK button" }
    # BM_CLICK: PowerShell's UI Automation gives the buttons of a plain message box no way to be pressed
    [void][Press.Win]::SendMessage([IntPtr]$ok.Current.NativeWindowHandle, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
    Wait-App "app-from-the-helper"
} finally { Stop-All }
Write-Host "test-package: ok"
