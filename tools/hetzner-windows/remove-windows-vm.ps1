<#
Deletes a server made by new-windows-vm.ps1 and lists what is left with the winlab label.

    .\remove-windows-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -Id <server id>
#>
param(
    [Parameter(Mandatory)][string]$TokenFile,
    [Parameter(Mandatory)][long]$Id
)
$ErrorActionPreference = 'Stop'
$main = [regex]::Match((Get-Content -Raw $TokenFile), '(?m)^MAIN TOKEN:\s*([A-Za-z0-9]{64})').Groups[1].Value
if (-not $main) { throw "no MAIN TOKEN in $TokenFile" }
$h = @{ Authorization = "Bearer $main" }
$s = (Invoke-RestMethod -Uri "https://api.hetzner.cloud/v1/servers/$Id" -Headers $h).server
if ($s.labels.purpose -ne 'winlab') { throw "server $Id ($($s.name)) is not a winlab server" }
Invoke-RestMethod -Method Delete -Uri "https://api.hetzner.cloud/v1/servers/$Id" -Headers $h | Out-Null
"deleted $Id ($($s.name))"
Start-Sleep 3
$left = (Invoke-RestMethod -Uri 'https://api.hetzner.cloud/v1/servers?label_selector=purpose%3Dwinlab' -Headers $h).servers
$keys = (Invoke-RestMethod -Uri 'https://api.hetzner.cloud/v1/ssh_keys?label_selector=purpose%3Dwinlab' -Headers $h).ssh_keys
"winlab servers left: $(@($left | Where-Object { $_.status -ne 'deleting' }).Count), keys left: $(@($keys).Count)"
