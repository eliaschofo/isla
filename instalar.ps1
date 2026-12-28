<#
Deja la isla andando y la abre cada vez que entrás a Windows. Sirve también para poner una versión nueva: los ajustes quedan.

  instalar.ps1          la copia a %LOCALAPPDATA%\Isla y la prende
  instalar.ps1 -Sacar   la apaga, borra la tarea y el programa, y vuelve la barra de Windows. Queda una copia de esto al lado de la isla, para cuando ya no esté el zip
#>
param([switch]$Sacar)
$ErrorActionPreference = 'Stop'
$carpeta = Join-Path $env:LOCALAPPDATA 'Isla'
$exe = Join-Path $carpeta 'isla.exe'
$otra = Get-ScheduledTask -TaskPath '\' -TaskName 'Isla' -ErrorAction SilentlyContinue
$tarea = $otra | Where-Object { $_.Actions.Execute -eq $exe }      # una que se llame igual y abra otra cosa no se toca

function Get-Isla { Get-Process isla -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } }
function Stop-Isla {
    if ($tarea) { $tarea | Disable-ScheduledTask | Out-Null }      # si no, la prende de nuevo en el medio
    if (-not (Test-Path $exe)) { return }
    & $exe --salir | Out-Null      # aunque ya no esté andando: es lo que devuelve la barra de Windows
    $tope = (Get-Date).AddSeconds(12)
    while ((Get-Isla) -and (Get-Date) -lt $tope) { Start-Sleep -Milliseconds 200 }
    if (Get-Isla) { Get-Isla | Stop-Process -Force; & $exe --salir | Out-Null }
}

if ($Sacar) {
    Stop-Isla
    if ($tarea) { $tarea | Unregister-ScheduledTask -Confirm:$false }
    # Sólo lo que puso el instalador. Tus íconos, tus ajustes y tus datos no se tocan.
    $exe, "$exe.nueva", "$carpeta\codigo.js", "$carpeta\origenes\marcas.txt", "$carpeta\instalar.ps1" | Where-Object { Test-Path $_ } | Remove-Item -Force -ErrorAction Continue
    if ((Test-Path "$carpeta\origenes") -and -not (Get-ChildItem "$carpeta\origenes" -Force)) { Remove-Item "$carpeta\origenes" }
    "Volvió la barra de Windows. Tus ajustes y tus datos quedaron en $carpeta. Si no los querés más, borrá esa carpeta."
    return
}

# Primero todo lo que puede fallar. La que está andando se apaga recién cuando la nueva ya está al lado.
$nueva = 'isla.exe', 'target\release\isla.exe' | ForEach-Object { Join-Path $PSScriptRoot $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $nueva) { throw 'Falta isla.exe. Descomprimí entero el zip de Releases, o compilala con: cargo build --release --locked' }
if ($otra -and -not $tarea) { throw 'Ya hay una tarea programada «Isla» que abre otro programa. Cambiale el nombre y corré esto de nuevo.' }
New-Item -ItemType Directory -Force "$carpeta\origenes" | Out-Null
if ($PSScriptRoot -ne $carpeta) {
    Copy-Item $PSCommandPath, "$PSScriptRoot\codigo.js" $carpeta -Force
    Copy-Item "$PSScriptRoot\origenes\*" "$carpeta\origenes" -Force
}
Copy-Item $nueva "$exe.nueva" -Force

$yo = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$cuando = (New-ScheduledTaskTrigger -AtLogOn -User $yo), (New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 1))
$como = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 5
$quien = New-ScheduledTaskPrincipal -UserId $yo -LogonType Interactive -RunLevel Limited
$que = New-ScheduledTaskAction -Execute $exe -WorkingDirectory $carpeta
Stop-Isla
try {
    Move-Item "$exe.nueva" $exe -Force
    Register-ScheduledTask -TaskName 'Isla' -Force -Trigger $cuando -Settings $como -Principal $quien -Action $que -Description 'La barra. Se saca con instalar.ps1 -Sacar' | Out-Null
} catch {
    if ($tarea) { $tarea | Enable-ScheduledTask | Out-Null; $tarea | Start-ScheduledTask }      # sigue la que había
    throw
}
Start-ScheduledTask -TaskPath '\' -TaskName 'Isla'
"Lista. Llevá el mouse al borde de abajo. Los ajustes van en $carpeta\config.json"
